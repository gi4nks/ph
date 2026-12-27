use crate::config::PhConfig;
use redb::{Database, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// Bounded exponential backoff with jitter for redb's single-writer file lock.
const OPEN_RETRY_BUDGET: Duration = Duration::from_secs(5);
const OPEN_RETRY_BASE_MS: u64 = 10;
const OPEN_RETRY_MAX_MS: u64 = 250;

const META_TABLE: TableDefinition<&str, u64> = TableDefinition::new("meta");
const COUNTER_DROPPED_CAPTURES: &str = "dropped_captures";
const COUNTER_SYNC_FAILURES: &str = "sync_failures";
const INTERACTIONS_TABLE: TableDefinition<u64, &str> = TableDefinition::new("interactions");
const HASHES_TABLE: TableDefinition<&str, u64> = TableDefinition::new("capture_hashes");
const TOKEN_INDEX_TABLE: TableDefinition<&str, &str> = TableDefinition::new("token_index");
const MEMORIES_TABLE: TableDefinition<u64, &str> = TableDefinition::new("memories");
const EMBEDDINGS_TABLE: TableDefinition<u64, &str> = TableDefinition::new("embeddings");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Interaction {
    pub id: u64,
    pub tool: String,
    pub project: String,
    pub workdir: String,
    pub prompt: String,
    pub response: String,
    pub session_id: Option<String>,
    pub capture_hash: String,
    pub starred: bool,
    #[serde(default)]
    pub synced_to_sapiens: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryRecord {
    pub id: u64,
    pub project: String,
    pub scope: String,
    pub kind: String,
    pub sensitivity: String,
    pub content: String,
    pub source_id: Option<u64>,
    pub hub_sync_status: String,
    pub forgotten: bool,
    pub created_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total_scanned: usize,
    pub truncated: bool,
    pub next_offset: Option<usize>,
}

fn page_from_all<T>(mut all: Vec<T>, offset: usize, limit: usize) -> Page<T> {
    let total_scanned = all.len();
    let items = if offset >= total_scanned {
        Vec::new()
    } else {
        all.drain(offset..).take(limit).collect()
    };
    let next_offset = if limit > 0 && offset + items.len() < total_scanned {
        Some(offset + items.len())
    } else {
        None
    };
    Page {
        items,
        total_scanned,
        truncated: next_offset.is_some(),
        next_offset,
    }
}

#[derive(Debug, Clone)]
pub struct SessionSummary {
    pub session_id: String,
    pub tool: String,
    pub project: String,
    pub count: usize,
    pub latest_at: u64,
    pub latest_prompt: String,
}

#[derive(Debug, Clone)]
pub struct DbStats {
    pub total_interactions: usize,
    pub total_memories: usize,
    pub pending_sync: usize,
    pub starred: usize,
    pub dropped_captures: u64,
    pub sync_failures: u64,
    pub by_tool: BTreeMap<String, usize>,
    pub by_project: BTreeMap<String, usize>,
}

pub struct PhStore {
    db: Database,
    redact_secrets: bool,
    // 0 = use `redact_secrets`, 1 = disabled override, 2 = enabled override
    redact_secrets_override: AtomicU8,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn compute_capture_hash(tool: &str, workdir: &str, prompt: &str, response: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(tool.as_bytes());
    hasher.update(b"\0");
    hasher.update(workdir.as_bytes());
    hasher.update(b"\0");
    hasher.update(prompt.as_bytes());
    hasher.update(b"\0");
    hasher.update(response.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{:02x}", b));
    }
    hex
}

const REDACTED: &str = "[REDACTED]";

// (prefix, minimum characters after prefix, require uppercase body)
const SECRET_PREFIXES: &[(&str, usize, bool)] = &[
    ("sk-proj-", 16, false),
    ("github_pat_", 16, false),
    ("ghp_", 7, false),
    ("glpat-", 7, false),
    ("xoxp-", 7, false),
    ("xoxb-", 7, false),
    ("xoxr-", 7, false),
    ("sk-", 7, false),
    ("AIza", 16, false),
    ("AKIA", 16, true),
];

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'+' | b'/' | b'=')
}

fn scan_token(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < bytes.len() && is_token_char(bytes[end]) {
        end += 1;
    }
    end
}

fn has_boundary_before(bytes: &[u8], pos: usize) -> bool {
    pos == 0 || !matches!(bytes[pos - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-')
}

fn pem_header_end(bytes: &[u8], start: usize) -> Option<usize> {
    const BEGIN: &[u8] = b"-----BEGIN ";
    const TAIL: &[u8] = b" PRIVATE KEY-----";
    let tail = bytes.get(start..)?;
    if !tail.starts_with(BEGIN) {
        return None;
    }
    let search_end = tail.len().min(160);
    let rel = tail[BEGIN.len()..search_end]
        .windows(TAIL.len())
        .position(|w| w == TAIL)?;
    let end = BEGIN.len() + rel + TAIL.len();
    if end <= BEGIN.len() + TAIL.len() || tail[..end].contains(&b'\n') {
        return None;
    }
    Some(start + end)
}

fn pem_block_end(bytes: &[u8], from: usize) -> Option<usize> {
    const END_START: &[u8] = b"-----END ";
    const TAIL: &[u8] = b" PRIVATE KEY-----";
    let tail = bytes.get(from..)?;
    let mut pos = 0;
    while let Some(rel) = tail[pos..]
        .windows(END_START.len())
        .position(|w| w == END_START)
    {
        let start = pos + rel;
        let rest = &tail[start + END_START.len()..];
        if let Some(end_rel) = rest.windows(TAIL.len()).position(|w| w == TAIL) {
            if !rest[..end_rel].contains(&b'\n') {
                return Some(from + start + END_START.len() + end_rel + TAIL.len());
            }
        }
        pos = start + 1;
    }
    None
}

fn pem_body_end(bytes: &[u8], from: usize) -> usize {
    let mut pos = from;
    while pos < bytes.len() && bytes[pos] != b'\n' {
        pos += 1;
    }
    while pos < bytes.len() {
        let line_start = pos;
        while pos < bytes.len()
            && bytes[pos] != b'\n'
            && (bytes[pos].is_ascii_alphanumeric()
                || matches!(bytes[pos], b'+' | b'/' | b'=' | b'\r'))
        {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'\n' {
            pos += 1;
            if pos == line_start + 1 {
                break;
            }
            continue;
        }
        break;
    }
    pos
}

pub fn redact_secrets(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"-----BEGIN ") {
            if let Some(header_end) = pem_header_end(bytes, i) {
                let stop = pem_block_end(bytes, header_end)
                    .unwrap_or_else(|| pem_body_end(bytes, header_end));
                out.push_str(REDACTED);
                i = stop;
                continue;
            }
        }
        if bytes[i..].len() >= 7
            && bytes[i..i + 7].eq_ignore_ascii_case(b"Bearer ")
            && has_boundary_before(bytes, i)
        {
            let token_end = scan_token(bytes, i + 7);
            if token_end - (i + 7) >= 8 {
                out.push_str("Bearer ");
                out.push_str(REDACTED);
                i = token_end;
                continue;
            }
        }
        let mut replaced_prefix = false;
        for (prefix, min_tail, upper_only) in SECRET_PREFIXES {
            if !has_boundary_before(bytes, i) || !bytes[i..].starts_with(prefix.as_bytes()) {
                continue;
            }
            let body_start = i + prefix.len();
            let body_end = scan_token(bytes, body_start);
            let valid_body = if *upper_only {
                bytes[body_start..body_end]
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            } else {
                true
            };
            if body_end - body_start >= *min_tail && valid_body {
                out.push_str(REDACTED);
                i = body_end;
                replaced_prefix = true;
                break;
            }
        }
        if replaced_prefix {
            continue;
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            if cur.len() >= 2 {
                tokens.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 {
        tokens.push(cur);
    }
    tokens
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f32;
    let mut na = 0.0_f32;
    let mut nb = 0.0_f32;
    for (x, y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= f32::EPSILON {
        0.0
    } else {
        dot / denom
    }
}

fn is_open_lock_contention(err: &redb::DatabaseError) -> bool {
    matches!(err, redb::DatabaseError::DatabaseAlreadyOpen)
        || err.to_string().contains("already open")
}

fn open_backoff(attempt: u32, seed: &mut u64) -> Duration {
    let cap = OPEN_RETRY_BASE_MS
        .saturating_mul(1u64 << attempt.min(5))
        .min(OPEN_RETRY_MAX_MS);
    let min = cap / 2;
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    Duration::from_millis(min + *seed % (cap - min + 1))
}

impl PhStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_with_redaction(path, true)
    }

    pub fn open_with_config(path: &Path, cfg: &PhConfig) -> Result<Self, String> {
        Self::open_with_redaction(path, crate::config::resolve_redact_secrets(cfg))
    }

    fn open_with_redaction(path: &Path, redact_secrets: bool) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {}", parent.display(), e))?;
        }
        let started = Instant::now();
        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ (std::process::id() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ 0x6a09_e667_f3bc_c909;
        if seed == 0 {
            seed = 1;
        }
        let mut attempts = 0usize;
        let mut last_err;
        loop {
            attempts += 1;
            match Database::create(path) {
                Ok(db) => {
                    let tx = db.begin_write().map_err(|e| e.to_string())?;
                    {
                        let _ = tx.open_table(META_TABLE).map_err(|e| e.to_string())?;
                        let _ = tx
                            .open_table(INTERACTIONS_TABLE)
                            .map_err(|e| e.to_string())?;
                        let _ = tx.open_table(HASHES_TABLE).map_err(|e| e.to_string())?;
                        let _ = tx
                            .open_table(TOKEN_INDEX_TABLE)
                            .map_err(|e| e.to_string())?;
                        let _ = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
                        let _ = tx.open_table(EMBEDDINGS_TABLE).map_err(|e| e.to_string())?;
                    }
                    tx.commit().map_err(|e| e.to_string())?;
                    return Ok(Self {
                        db,
                        redact_secrets,
                        redact_secrets_override: AtomicU8::new(0),
                    });
                }
                Err(e) => {
                    last_err = e.to_string();
                    if !is_open_lock_contention(&e) {
                        return Err(format!(
                            "Failed to open redb {}: {}",
                            path.display(),
                            last_err
                        ));
                    }
                    let delay = open_backoff(attempts as u32 - 1, &mut seed);
                    if started.elapsed().saturating_add(delay) >= OPEN_RETRY_BUDGET {
                        break;
                    }
                    std::thread::sleep(delay);
                }
            }
        }
        Err(format!(
            "Failed to open redb {} after {} attempts ({:?}): {}",
            path.display(),
            attempts,
            started.elapsed(),
            last_err
        ))
    }

    pub fn set_redact_secrets(&self, enabled: bool) {
        self.redact_secrets_override
            .store(if enabled { 2 } else { 1 }, Ordering::Relaxed);
    }

    pub fn redact_secrets_enabled(&self) -> bool {
        match self.redact_secrets_override.load(Ordering::Relaxed) {
            1 => false,
            2 => true,
            _ => self.redact_secrets,
        }
    }

    fn apply_redaction(&self, text: &str) -> String {
        if self.redact_secrets_enabled() {
            redact_secrets(text)
        } else {
            text.to_string()
        }
    }

    pub fn record_interaction(
        &self,
        tool: &str,
        project: &str,
        workdir: &str,
        prompt: &str,
        response: &str,
        session_id: Option<&str>,
    ) -> Result<(u64, bool), String> {
        let prompt = self.apply_redaction(prompt);
        let response = self.apply_redaction(response);
        let capture_hash = compute_capture_hash(tool, workdir, &prompt, &response);
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut meta = tx.open_table(META_TABLE).map_err(|e| e.to_string())?;
            let mut hashes = tx.open_table(HASHES_TABLE).map_err(|e| e.to_string())?;
            if let Some(existing) = hashes
                .get(capture_hash.as_str())
                .map_err(|e| e.to_string())?
            {
                return Ok((existing.value(), false));
            }
            let next_id = meta
                .get("next_interaction_id")
                .map_err(|e| e.to_string())?
                .map(|g| g.value())
                .unwrap_or(1);
            meta.insert("next_interaction_id", next_id + 1)
                .map_err(|e| e.to_string())?;

            let item = Interaction {
                id: next_id,
                tool: tool.to_string(),
                project: project.to_string(),
                workdir: workdir.to_string(),
                prompt: prompt.clone(),
                response: response.clone(),
                session_id: session_id.map(str::to_string),
                capture_hash: capture_hash.clone(),
                starred: false,
                synced_to_sapiens: false,
                created_at: now_secs(),
            };
            let json = serde_json::to_string(&item).map_err(|e| e.to_string())?;

            let mut interactions = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            interactions
                .insert(next_id, json.as_str())
                .map_err(|e| e.to_string())?;
            hashes
                .insert(capture_hash.as_str(), next_id)
                .map_err(|e| e.to_string())?;

            let mut index = tx
                .open_table(TOKEN_INDEX_TABLE)
                .map_err(|e| e.to_string())?;
            let unique_tokens: BTreeSet<String> =
                tokenize(&format!("{} {} {} {}", project, tool, prompt, response))
                    .into_iter()
                    .collect();
            // Stage all affected postings in a single read pass, then write each
            // postings list once instead of re-reading/re-serializing per token.
            let mut postings: BTreeMap<String, Vec<u64>> = BTreeMap::new();
            for entry in index.iter().map_err(|e| e.to_string())? {
                let (k, v) = entry.map_err(|e| e.to_string())?;
                if !unique_tokens.contains(k.value()) {
                    continue;
                }
                let mut ids: Vec<u64> = serde_json::from_str(v.value()).unwrap_or_default();
                if ids.last().copied() != Some(next_id) {
                    ids.push(next_id);
                }
                postings.insert(k.value().to_string(), ids);
            }
            for tok in &unique_tokens {
                postings.entry(tok.clone()).or_insert_with(|| vec![next_id]);
            }
            for (tok, ids) in postings {
                let encoded = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
                index
                    .insert(tok.as_str(), encoded.as_str())
                    .map_err(|e| e.to_string())?;
            }
            drop((meta, hashes, interactions, index));
            tx.commit().map_err(|e| e.to_string())?;
            Ok((next_id, true))
        }
    }

    pub fn get_interaction(&self, id: u64) -> Result<Option<Interaction>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        Ok(table
            .get(id)
            .map_err(|e| e.to_string())?
            .and_then(|v| serde_json::from_str(v.value()).ok()))
    }

    pub fn list_recent(
        &self,
        limit: usize,
        project_filter: Option<&str>,
        tool_filter: Option<&str>,
    ) -> Result<Vec<Interaction>, String> {
        Ok(self
            .list_recent_page(project_filter, tool_filter, 0, limit)?
            .items)
    }

    pub fn list_recent_page(
        &self,
        project_filter: Option<&str>,
        tool_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Page<Interaction>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let mut matches = Vec::new();
        for entry in table.iter().map_err(|e| e.to_string())?.rev() {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(item) = serde_json::from_str::<Interaction>(val.value()) {
                if let Some(p) = project_filter {
                    if item.project != p {
                        continue;
                    }
                }
                if let Some(t) = tool_filter {
                    if !item.tool.eq_ignore_ascii_case(t) {
                        continue;
                    }
                }
                matches.push(item);
            }
        }
        Ok(page_from_all(matches, offset, limit))
    }

    pub fn search_interactions(
        &self,
        query: &str,
        project_filter: Option<&str>,
        tool_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Interaction>, String> {
        let q_tokens: Vec<String> = tokenize(query);
        if q_tokens.is_empty() {
            return self.list_recent(limit, project_filter, tool_filter);
        }

        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let interactions = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let index = tx
            .open_table(TOKEN_INDEX_TABLE)
            .map_err(|e| e.to_string())?;

        let total_docs = interactions.len().map_err(|e| e.to_string())?.max(1) as f64;
        let mut candidate_df: HashMap<u64, f64> = HashMap::new();

        for tok in &q_tokens {
            if let Some(v) = index.get(tok.as_str()).map_err(|e| e.to_string())? {
                let ids: Vec<u64> = serde_json::from_str(v.value()).unwrap_or_default();
                let df = ids.len().max(1) as f64;
                let idf = ((total_docs - df + 0.5) / (df + 0.5) + 1.0).ln().max(0.1);
                for id in ids {
                    *candidate_df.entry(id).or_insert(0.0) += idf;
                }
            }
        }

        let mut scored: Vec<(f64, Interaction)> = Vec::new();
        for (id, base_idf) in candidate_df {
            if let Some(raw) = interactions.get(id).map_err(|e| e.to_string())? {
                if let Ok(item) = serde_json::from_str::<Interaction>(raw.value()) {
                    if let Some(p) = project_filter {
                        if item.project != p {
                            continue;
                        }
                    }
                    if let Some(t) = tool_filter {
                        if !item.tool.eq_ignore_ascii_case(t) {
                            continue;
                        }
                    }
                    let doc_tokens = tokenize(&format!(
                        "{} {} {} {}",
                        item.project, item.tool, item.prompt, item.response
                    ));
                    let doc_len = doc_tokens.len().max(1) as f64;
                    let k1 = 1.2_f64;
                    let b = 0.75_f64;
                    let norm = 1.0 - b + b * (doc_len / 120.0);
                    let mut bm25 = base_idf * 0.25;
                    for qt in &q_tokens {
                        let tf = doc_tokens.iter().filter(|t| *t == qt).count() as f64;
                        if tf > 0.0 {
                            bm25 += base_idf * ((tf * (k1 + 1.0)) / (tf + k1 * norm));
                        }
                    }
                    scored.push((bm25, item));
                }
            }
        }

        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.1.id.cmp(&a.1.id))
        });
        Ok(scored.into_iter().take(limit).map(|(_, it)| it).collect())
    }

    pub fn toggle_star(&self, id: u64) -> Result<Option<bool>, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        let new_state;
        {
            let mut table = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            let existing = table
                .get(id)
                .map_err(|e| e.to_string())?
                .and_then(|v| serde_json::from_str::<Interaction>(v.value()).ok());
            let Some(mut item) = existing else {
                return Ok(None);
            };
            item.starred = !item.starred;
            new_state = item.starred;
            let json = serde_json::to_string(&item).map_err(|e| e.to_string())?;
            table.insert(id, json.as_str()).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(Some(new_state))
    }

    pub fn cleanup_older_than(&self, days: u64, dry_run: bool) -> Result<usize, String> {
        let cutoff = now_secs().saturating_sub(days * 86_400);
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        let mut victims = Vec::new();
        {
            let table = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            for entry in table.iter().map_err(|e| e.to_string())? {
                let (k, v) = entry.map_err(|e| e.to_string())?;
                if let Ok(item) = serde_json::from_str::<Interaction>(v.value()) {
                    if !item.starred && item.created_at < cutoff {
                        victims.push((k.value(), item.capture_hash));
                    }
                }
            }
        }
        if dry_run || victims.is_empty() {
            return Ok(victims.len());
        }
        let victim_ids: BTreeSet<u64> = victims.iter().map(|(id, _)| *id).collect();
        let mut index_updates: Vec<(String, Option<String>)> = Vec::new();
        {
            let mut table = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            let mut hashes = tx.open_table(HASHES_TABLE).map_err(|e| e.to_string())?;
            let index = tx
                .open_table(TOKEN_INDEX_TABLE)
                .map_err(|e| e.to_string())?;
            for entry in index.iter().map_err(|e| e.to_string())? {
                let (k, v) = entry.map_err(|e| e.to_string())?;
                let Ok(mut ids) = serde_json::from_str::<Vec<u64>>(v.value()) else {
                    continue;
                };
                let before = ids.len();
                ids.retain(|id| !victim_ids.contains(id));
                if ids.len() != before {
                    let encoded = if ids.is_empty() {
                        None
                    } else {
                        Some(serde_json::to_string(&ids).map_err(|e| e.to_string())?)
                    };
                    index_updates.push((k.value().to_string(), encoded));
                }
            }
            drop(index);
            for (id, hash) in &victims {
                table.remove(*id).map_err(|e| e.to_string())?;
                hashes.remove(hash.as_str()).map_err(|e| e.to_string())?;
            }
            drop((table, hashes));
        }
        {
            let mut index = tx
                .open_table(TOKEN_INDEX_TABLE)
                .map_err(|e| e.to_string())?;
            for (tok, encoded) in index_updates {
                match encoded {
                    Some(encoded) => {
                        index
                            .insert(tok.as_str(), encoded.as_str())
                            .map_err(|e| e.to_string())?;
                    }
                    None => {
                        index.remove(tok.as_str()).map_err(|e| e.to_string())?;
                    }
                }
            }
            let mut embeddings = tx.open_table(EMBEDDINGS_TABLE).map_err(|e| e.to_string())?;
            for id in &victim_ids {
                embeddings.remove(*id).map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(victims.len())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_memory(
        &self,
        project: &str,
        scope: &str,
        kind: &str,
        sensitivity: &str,
        content: &str,
        source_id: Option<u64>,
        hub_sync_status: &str,
    ) -> Result<MemoryRecord, String> {
        let content = self.apply_redaction(content);
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        let record;
        {
            let mut meta = tx.open_table(META_TABLE).map_err(|e| e.to_string())?;
            let next_id = meta
                .get("next_memory_id")
                .map_err(|e| e.to_string())?
                .map(|g| g.value())
                .unwrap_or(1);
            meta.insert("next_memory_id", next_id + 1)
                .map_err(|e| e.to_string())?;

            record = MemoryRecord {
                id: next_id,
                project: project.to_string(),
                scope: scope.to_string(),
                kind: kind.to_string(),
                sensitivity: sensitivity.to_string(),
                content,
                source_id,
                hub_sync_status: hub_sync_status.to_string(),
                forgotten: false,
                created_at: now_secs(),
            };
            let json = serde_json::to_string(&record).map_err(|e| e.to_string())?;
            let mut table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
            table
                .insert(next_id, json.as_str())
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(record)
    }

    pub fn list_memories(
        &self,
        project_filter: Option<&str>,
        include_forgotten: bool,
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        Ok(self
            .list_memories_page(project_filter, include_forgotten, 0, limit)?
            .items)
    }

    pub fn list_memories_page(
        &self,
        project_filter: Option<&str>,
        include_forgotten: bool,
        offset: usize,
        limit: usize,
    ) -> Result<Page<MemoryRecord>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
        let mut matches = Vec::new();
        for entry in table.iter().map_err(|e| e.to_string())?.rev() {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(rec) = serde_json::from_str::<MemoryRecord>(val.value()) {
                if !include_forgotten && rec.forgotten {
                    continue;
                }
                if let Some(p) = project_filter {
                    if rec.project != p {
                        continue;
                    }
                }
                matches.push(rec);
            }
        }
        Ok(page_from_all(matches, offset, limit))
    }

    pub fn search_memories(
        &self,
        query: &str,
        project_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        Ok(self
            .search_memories_page(query, project_filter, 0, 1000)?
            .items
            .into_iter()
            .take(limit)
            .collect())
    }

    pub fn search_memories_page(
        &self,
        query: &str,
        project_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Page<MemoryRecord>, String> {
        let q_tokens = tokenize(query);
        let all = self
            .list_memories_page(project_filter, false, 0, usize::MAX)?
            .items;
        if q_tokens.is_empty() {
            return Ok(page_from_all(all, offset, limit));
        }
        let mut scored: Vec<(usize, MemoryRecord)> = all
            .into_iter()
            .filter_map(|m| {
                let hay = tokenize(&format!("{} {} {}", m.project, m.kind, m.content));
                let hits = q_tokens.iter().filter(|qt| hay.contains(qt)).count();
                if hits > 0 {
                    Some((hits, m))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.id.cmp(&a.1.id)));
        Ok(page_from_all(
            scored.into_iter().map(|(_, m)| m).collect(),
            offset,
            limit,
        ))
    }

    pub fn set_memory_forgotten(&self, id: u64, forgotten: bool) -> Result<bool, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
            let existing = table
                .get(id)
                .map_err(|e| e.to_string())?
                .and_then(|v| serde_json::from_str::<MemoryRecord>(v.value()).ok());
            let Some(mut rec) = existing else {
                return Ok(false);
            };
            rec.forgotten = forgotten;
            let json = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
            table.insert(id, json.as_str()).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn set_memory_sync_status(&self, id: u64, status: &str) -> Result<bool, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
            let existing = table
                .get(id)
                .map_err(|e| e.to_string())?
                .and_then(|v| serde_json::from_str::<MemoryRecord>(v.value()).ok());
            let Some(mut rec) = existing else {
                return Ok(false);
            };
            rec.hub_sync_status = status.to_string();
            let json = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
            table.insert(id, json.as_str()).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn pending_memories(&self) -> Result<Vec<MemoryRecord>, String> {
        Ok(self.pending_memories_page(0, 1000)?.items)
    }

    pub fn pending_memories_page(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Page<MemoryRecord>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
        let mut pending = Vec::new();
        for entry in table.iter().map_err(|e| e.to_string())?.rev() {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(rec) = serde_json::from_str::<MemoryRecord>(val.value()) {
                if !rec.forgotten && rec.hub_sync_status == "pending" {
                    pending.push(rec);
                }
            }
        }
        Ok(page_from_all(pending, offset, limit))
    }

    pub fn get_memory(&self, id: u64) -> Result<Option<MemoryRecord>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
        Ok(table
            .get(id)
            .map_err(|e| e.to_string())?
            .and_then(|v| serde_json::from_str(v.value()).ok()))
    }

    pub fn delete_memory(&self, id: u64) -> Result<bool, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        let removed;
        {
            let mut table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
            removed = table.remove(id).map_err(|e| e.to_string())?.is_some();
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(removed)
    }

    pub fn store_embedding(&self, interaction_id: u64, vec: &[f32]) -> Result<(), String> {
        let encoded = serde_json::to_string(vec).map_err(|e| e.to_string())?;
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = tx.open_table(EMBEDDINGS_TABLE).map_err(|e| e.to_string())?;
            table
                .insert(interaction_id, encoded.as_str())
                .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn has_embedding(&self, interaction_id: u64) -> Result<bool, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx.open_table(EMBEDDINGS_TABLE).map_err(|e| e.to_string())?;
        Ok(table
            .get(interaction_id)
            .map_err(|e| e.to_string())?
            .is_some())
    }

    pub fn search_hybrid(
        &self,
        query: &str,
        query_vec: Option<&[f32]>,
        project_filter: Option<&str>,
        tool_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Interaction>, String> {
        let text_hits = self.search_interactions(query, project_filter, tool_filter, limit * 2)?;
        let Some(qvec) = query_vec else {
            return Ok(text_hits.into_iter().take(limit).collect());
        };

        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let interactions = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let embeddings = tx.open_table(EMBEDDINGS_TABLE).map_err(|e| e.to_string())?;

        let mut vec_scored: Vec<(f32, Interaction)> = Vec::new();
        for entry in embeddings.iter().map_err(|e| e.to_string())? {
            let (id_g, v_g) = entry.map_err(|e| e.to_string())?;
            let id = id_g.value();
            let Ok(vec) = serde_json::from_str::<Vec<f32>>(v_g.value()) else {
                continue;
            };
            let sim = cosine_similarity(qvec, &vec);
            if sim <= 0.0 {
                continue;
            }
            if let Some(raw) = interactions.get(id).map_err(|e| e.to_string())? {
                if let Ok(item) = serde_json::from_str::<Interaction>(raw.value()) {
                    if let Some(p) = project_filter {
                        if item.project != p {
                            continue;
                        }
                    }
                    if let Some(t) = tool_filter {
                        if !item.tool.eq_ignore_ascii_case(t) {
                            continue;
                        }
                    }
                    vec_scored.push((sim, item));
                }
            }
        }
        vec_scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        // Reciprocal Rank Fusion (RRF, k = 60)
        let mut rrf: HashMap<u64, f64> = HashMap::new();
        let mut by_id: HashMap<u64, Interaction> = HashMap::new();
        for (rank, it) in text_hits.into_iter().enumerate() {
            *rrf.entry(it.id).or_insert(0.0) += 1.0 / (60.0 + rank as f64 + 1.0);
            by_id.insert(it.id, it);
        }
        for (rank, (_, it)) in vec_scored.into_iter().take(limit * 2).enumerate() {
            *rrf.entry(it.id).or_insert(0.0) += 1.0 / (60.0 + rank as f64 + 1.0);
            by_id.insert(it.id, it);
        }
        let mut fused: Vec<(f64, Interaction)> = by_id
            .into_iter()
            .map(|(id, it)| (rrf.get(&id).copied().unwrap_or(0.0), it))
            .collect();
        fused.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.1.id.cmp(&a.1.id))
        });
        Ok(fused.into_iter().take(limit).map(|(_, it)| it).collect())
    }

    pub fn list_sessions(
        &self,
        limit: usize,
        project_filter: Option<&str>,
    ) -> Result<Vec<SessionSummary>, String> {
        Ok(self
            .list_sessions_page(project_filter, 0, 2000)?
            .items
            .into_iter()
            .take(limit)
            .collect())
    }

    pub fn list_sessions_page(
        &self,
        project_filter: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Page<SessionSummary>, String> {
        let all = self
            .list_recent_page(project_filter, None, 0, usize::MAX)?
            .items;
        let mut map: HashMap<String, (u64, SessionSummary)> = HashMap::new();
        for it in all {
            let sid = it
                .session_id
                .clone()
                .unwrap_or_else(|| format!("unsessioned-{}", it.id));
            let newest_id = it.id;
            map.entry(sid.clone())
                .and_modify(|(_, s)| {
                    s.count += 1;
                    if it.created_at >= s.latest_at {
                        s.latest_at = it.created_at;
                        s.latest_prompt = it.prompt.clone();
                    }
                })
                .or_insert_with(|| {
                    (
                        newest_id,
                        SessionSummary {
                            session_id: sid,
                            tool: it.tool,
                            project: it.project,
                            count: 1,
                            latest_at: it.created_at,
                            latest_prompt: it.prompt,
                        },
                    )
                });
        }
        let mut out: Vec<(u64, SessionSummary)> = map.into_values().collect();
        out.sort_by(|a, b| {
            b.1.latest_at
                .cmp(&a.1.latest_at)
                .then_with(|| b.0.cmp(&a.0))
        });
        Ok(page_from_all(
            out.into_iter().map(|(_, s)| s).collect(),
            offset,
            limit,
        ))
    }

    pub fn compact(&mut self) -> Result<bool, String> {
        self.db.compact().map_err(|e| e.to_string())
    }

    pub fn unsynced_starred_interactions(
        &self,
        project_filter: Option<&str>,
    ) -> Result<Vec<Interaction>, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for entry in table.iter().map_err(|e| e.to_string())? {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(item) = serde_json::from_str::<Interaction>(val.value()) {
                if item.starred && !item.synced_to_sapiens {
                    if let Some(p) = project_filter {
                        if item.project != p {
                            continue;
                        }
                    }
                    out.push(item);
                }
            }
        }
        Ok(out)
    }

    pub fn mark_interaction_synced(&self, id: u64) -> Result<bool, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        {
            let mut table = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            let existing = table
                .get(id)
                .map_err(|e| e.to_string())?
                .and_then(|v| serde_json::from_str::<Interaction>(v.value()).ok());
            let Some(mut item) = existing else {
                return Ok(false);
            };
            item.synced_to_sapiens = true;
            let json = serde_json::to_string(&item).map_err(|e| e.to_string())?;
            table.insert(id, json.as_str()).map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn increment_meta_counter(&self, key: &str) -> Result<u64, String> {
        let tx = self.db.begin_write().map_err(|e| e.to_string())?;
        let next = {
            let mut meta = tx.open_table(META_TABLE).map_err(|e| e.to_string())?;
            let current = meta
                .get(key)
                .map_err(|e| e.to_string())?
                .map(|g| g.value())
                .unwrap_or(0);
            let next = current.saturating_add(1);
            meta.insert(key, next).map_err(|e| e.to_string())?;
            next
        };
        tx.commit().map_err(|e| e.to_string())?;
        Ok(next)
    }

    pub fn record_dropped_capture(&self) -> Result<u64, String> {
        self.increment_meta_counter(COUNTER_DROPPED_CAPTURES)
    }

    pub fn record_sync_failure(&self) -> Result<u64, String> {
        self.increment_meta_counter(COUNTER_SYNC_FAILURES)
    }

    pub fn stats(&self) -> Result<DbStats, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let meta = tx.open_table(META_TABLE).map_err(|e| e.to_string())?;
        let interactions = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let memories = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
        let counter =
            |key: &str| -> u64 { meta.get(key).ok().flatten().map(|g| g.value()).unwrap_or(0) };

        let mut total_interactions = 0usize;
        let mut starred = 0usize;
        let mut by_tool: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_project: BTreeMap<String, usize> = BTreeMap::new();

        for entry in interactions.iter().map_err(|e| e.to_string())? {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(item) = serde_json::from_str::<Interaction>(val.value()) {
                total_interactions += 1;
                if item.starred {
                    starred += 1;
                }
                *by_tool.entry(item.tool).or_insert(0) += 1;
                *by_project.entry(item.project).or_insert(0) += 1;
            }
        }

        let mut total_memories = 0usize;
        let mut pending_sync = 0usize;
        for entry in memories.iter().map_err(|e| e.to_string())? {
            let (_, val) = entry.map_err(|e| e.to_string())?;
            if let Ok(rec) = serde_json::from_str::<MemoryRecord>(val.value()) {
                if !rec.forgotten {
                    total_memories += 1;
                    if rec.hub_sync_status == "pending" {
                        pending_sync += 1;
                    }
                }
            }
        }

        Ok(DbStats {
            total_interactions,
            total_memories,
            pending_sync,
            starred,
            dropped_captures: counter(COUNTER_DROPPED_CAPTURES),
            sync_failures: counter(COUNTER_SYNC_FAILURES),
            by_tool,
            by_project,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn deduplicates_records_and_searches_with_bm25() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();

        let (id1, inserted1) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                "Refactor storage from sqlite to redb",
                "Implemented PhStore with BM25 inverted index",
                Some("s1"),
            )
            .unwrap();
        assert!(inserted1);

        let (id2, inserted2) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                "Refactor storage from sqlite to redb",
                "Implemented PhStore with BM25 inverted index",
                Some("s1"),
            )
            .unwrap();
        assert!(!inserted2);
        assert_eq!(id1, id2);

        let hits = store
            .search_interactions("redb bm25", Some("ph"), None, 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, id1);
    }

    #[test]
    fn manages_memories_forget_restore_and_sync_status() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let m = store
            .add_memory(
                "ph", "project", "decision", "normal", "Use redb", None, "pending",
            )
            .unwrap();
        assert_eq!(store.pending_memories().unwrap().len(), 1);

        store.set_memory_sync_status(m.id, "synced").unwrap();
        assert_eq!(store.pending_memories().unwrap().len(), 0);

        store.set_memory_forgotten(m.id, true).unwrap();
        assert!(store.list_memories(None, false, 10).unwrap().is_empty());

        store.set_memory_forgotten(m.id, false).unwrap();
        assert_eq!(store.list_memories(None, false, 10).unwrap().len(), 1);

        // Paginate past the legacy 1000 cap with explicit truncation metadata.
        for i in 0..1005 {
            store
                .add_memory(
                    "ph",
                    "project",
                    "decision",
                    "normal",
                    &format!("bulk memory {i}"),
                    None,
                    "pending",
                )
                .unwrap();
        }
        assert_eq!(store.pending_memories().unwrap().len(), 1000);

        let first = store.pending_memories_page(0, 1000).unwrap();
        assert_eq!(first.total_scanned, 1005);
        assert_eq!(first.items.len(), 1000);
        assert!(first.truncated);
        assert_eq!(first.next_offset, Some(1000));

        let second = store
            .pending_memories_page(first.next_offset.unwrap(), 1000)
            .unwrap();
        assert_eq!(second.total_scanned, 1005);
        assert_eq!(second.items.len(), 5);
        assert!(!second.truncated);
        assert_eq!(second.next_offset, None);

        let listed = store.list_memories_page(None, false, 1000, 1000).unwrap();
        assert_eq!(listed.total_scanned, 1006);
        assert_eq!(listed.items.len(), 6);
        assert!(!listed.truncated);
        assert_eq!(listed.next_offset, None);
    }

    #[test]
    fn records_dropped_capture_and_sync_failure_counters_in_meta() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("ph.redb");
        {
            let store = PhStore::open(&path).unwrap();
            assert_eq!(store.stats().unwrap().dropped_captures, 0);
            assert_eq!(store.stats().unwrap().sync_failures, 0);
            assert_eq!(store.record_dropped_capture().unwrap(), 1);
            assert_eq!(store.record_dropped_capture().unwrap(), 2);
            assert_eq!(store.record_sync_failure().unwrap(), 1);
        }
        // Counters survive reopen.
        let store = PhStore::open(&path).unwrap();
        let st = store.stats().unwrap();
        assert_eq!(st.dropped_captures, 2);
        assert_eq!(st.sync_failures, 1);
    }

    #[test]
    fn hybrid_search_fuses_bm25_and_cosine_embeddings_via_rrf() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();

        let (id1, _) = store
            .record_interaction("claude", "ph", "/tmp/ph", "alpha topic", "unrelated", None)
            .unwrap();
        let (id2, _) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                "beta topic",
                "vector match",
                None,
            )
            .unwrap();

        store.store_embedding(id1, &[0.0, 1.0]).unwrap();
        store.store_embedding(id2, &[1.0, 0.0]).unwrap();
        assert!(store.has_embedding(id1).unwrap());
        assert!(!store.has_embedding(999).unwrap());

        let hits = store
            .search_hybrid("alpha", Some(&[1.0, 0.0]), Some("ph"), None, 5)
            .unwrap();
        assert_eq!(hits.len(), 2);
        let ids: Vec<u64> = hits.iter().map(|i| i.id).collect();
        assert!(ids.contains(&id1));
        assert!(ids.contains(&id2));
    }

    #[test]
    fn redacts_secrets_and_preserves_normal_tokens() {
        let raw = "key=sk-1234567890abcdef gh=ghp_abcdef1234567890 short=sk-12 sha=deadbeef";
        let clean = redact_secrets(raw);
        assert!(clean.contains("key=[REDACTED]"));
        assert!(clean.contains("gh=[REDACTED]"));
        assert!(clean.contains("short=sk-12"));
        assert!(clean.contains("sha=deadbeef"));
        assert_eq!(redact_secrets(&clean), clean);

        let extra = concat!(
            "openai=sk-proj-abcdef1234567890abcdef ",
            "github=github_pat_11ABCDEFG0123456789abcdef ",
            "slackp=xoxp-1234567890abcdef ",
            "slackb=xoxb-1234567890abcdef ",
            "slackr=xoxr-1234567890abcdef ",
            "google=AIzaSyA1234567890abcdef1234567890abcdef ",
            "aws=AKIAIOSFODNN7EXAMPLE ",
            "auth=Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U ",
            "pem=-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA1234567890\n-----END RSA PRIVATE KEY-----\n",
            "plain=hello_world normal-token akiab short=AKIA"
        );
        let cleaned = redact_secrets(extra);
        for secret in [
            "sk-proj-abcdef1234567890abcdef",
            "github_pat_11ABCDEFG0123456789abcdef",
            "xoxp-1234567890abcdef",
            "xoxb-1234567890abcdef",
            "xoxr-1234567890abcdef",
            "AIzaSyA1234567890abcdef1234567890abcdef",
            "AKIAIOSFODNN7EXAMPLE",
            "eyJhbGciOiJIUzI1NiJ9",
            "MIIEpAIBAAKCAQEA1234567890",
            "BEGIN RSA PRIVATE KEY",
        ] {
            assert!(!cleaned.contains(secret), "leaked {secret}");
        }
        assert_eq!(cleaned.matches("[REDACTED]").count(), 9);
        assert!(cleaned.contains("auth=Bearer [REDACTED]"));
        assert!(cleaned.contains("plain=hello_world normal-token akiab short=AKIA"));
        assert_eq!(
            redact_secrets(&cleaned),
            cleaned,
            "redaction must be idempotent"
        );
    }

    #[test]
    fn store_redacts_at_boundary_and_hashes_redacted_text() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let secret = "sk-proj-abcdef1234567890abcdef";

        let (id, inserted) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                &format!("token={secret}"),
                "ok",
                None,
            )
            .unwrap();
        assert!(inserted);
        let saved = store.get_interaction(id).unwrap().unwrap();
        assert_eq!(saved.prompt, "token=[REDACTED]");
        assert_eq!(
            saved.capture_hash,
            compute_capture_hash("claude", "/tmp/ph", "token=[REDACTED]", "ok")
        );

        // Adapter-pre-redacted input deduplicates against raw-secret input
        let (id2, inserted2) = store
            .record_interaction("claude", "ph", "/tmp/ph", "token=[REDACTED]", "ok", None)
            .unwrap();
        assert!(!inserted2);
        assert_eq!(id, id2);

        let mem = store
            .add_memory(
                "ph",
                "project",
                "decision",
                "normal",
                &format!("use {secret}"),
                None,
                "pending",
            )
            .unwrap();
        assert_eq!(mem.content, "use [REDACTED]");
        assert_eq!(
            store.list_memories(None, false, 10).unwrap()[0].content,
            "use [REDACTED]"
        );

        store.set_redact_secrets(false);
        let (id3, inserted3) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                &format!("token={secret}"),
                "ok",
                None,
            )
            .unwrap();
        assert!(inserted3);
        assert!(store
            .get_interaction(id3)
            .unwrap()
            .unwrap()
            .prompt
            .contains(secret));
    }

    #[test]
    fn open_with_config_governs_boundary_redaction() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("ph.redb");
        let secret = "AKIAIOSFODNN7EXAMPLE";

        let off = PhStore::open_with_config(
            &path,
            &PhConfig {
                redact_secrets: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!off.redact_secrets_enabled());
        let (id, _) = off
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                &format!("key={secret}"),
                "ok",
                None,
            )
            .unwrap();
        assert_eq!(
            off.get_interaction(id).unwrap().unwrap().prompt,
            format!("key={secret}")
        );
        drop(off);

        let on = PhStore::open_with_config(&path, &PhConfig::default()).unwrap();
        assert!(on.redact_secrets_enabled());
        let (id2, inserted2) = on
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                &format!("key={secret}"),
                "ok",
                None,
            )
            .unwrap();
        assert!(inserted2);
        assert_eq!(
            on.get_interaction(id2).unwrap().unwrap().prompt,
            "key=[REDACTED]"
        );

        let mem = on
            .add_memory(
                "ph",
                "project",
                "decision",
                "normal",
                &format!("key={secret}"),
                None,
                "pending",
            )
            .unwrap();
        assert_eq!(mem.content, "key=[REDACTED]");
    }

    #[test]
    fn store_redaction_covers_token_index_and_is_idempotent() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let secret = "github_pat_11ABCDEFG0123456789abcdef";
        let bearer_token = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0";

        let (id, inserted) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                &format!("token={secret} auth=Bearer {bearer_token}"),
                "pre-redacted token=[REDACTED] auth=Bearer [REDACTED]",
                None,
            )
            .unwrap();
        assert!(inserted);
        let expected_prompt = "token=[REDACTED] auth=Bearer [REDACTED]";
        let expected_response = "pre-redacted token=[REDACTED] auth=Bearer [REDACTED]";
        let saved = store.get_interaction(id).unwrap().unwrap();
        assert_eq!(saved.prompt, expected_prompt);
        assert_eq!(saved.response, expected_response);
        assert_eq!(
            saved.capture_hash,
            compute_capture_hash("claude", "/tmp/ph", expected_prompt, expected_response)
        );

        let mem = store
            .add_memory(
                "ph",
                "project",
                "decision",
                "normal",
                &format!("token=[REDACTED] and {secret}"),
                None,
                "pending",
            )
            .unwrap();
        assert_eq!(mem.content, "token=[REDACTED] and [REDACTED]");

        let tx = store.db.begin_read().unwrap();
        let interactions = tx.open_table(INTERACTIONS_TABLE).unwrap();
        let memories = tx.open_table(MEMORIES_TABLE).unwrap();
        let index = tx.open_table(TOKEN_INDEX_TABLE).unwrap();
        let hashes = tx.open_table(HASHES_TABLE).unwrap();
        for entry in interactions.iter().unwrap() {
            let (_, v) = entry.unwrap();
            assert!(!v.value().contains("github_pat_"));
            assert!(!v.value().contains(bearer_token));
        }
        for entry in memories.iter().unwrap() {
            let (_, v) = entry.unwrap();
            assert!(!v.value().contains("github_pat_"));
            assert!(v.value().contains("token=[REDACTED]"));
        }
        for entry in index.iter().unwrap() {
            let (k, _) = entry.unwrap();
            let tok = k.value();
            assert!(!tok.contains("github_pat_"), "leaked token {tok}");
            assert!(!tok.contains(bearer_token), "leaked token {tok}");
            assert!(tok != "github_pat", "leaked token {tok}");
        }
        assert_eq!(
            hashes
                .get(saved.capture_hash.as_str())
                .unwrap()
                .unwrap()
                .value(),
            id
        );
        drop((interactions, memories, index, hashes, tx));

        let (id2, inserted2) = store
            .record_interaction(
                "claude",
                "ph",
                "/tmp/ph",
                expected_prompt,
                expected_response,
                None,
            )
            .unwrap();
        assert!(!inserted2);
        assert_eq!(id, id2);

        store.set_redact_secrets(false);
        let unredacted = store
            .add_memory(
                "ph",
                "project",
                "decision",
                "normal",
                &format!("key={secret}"),
                None,
                "pending",
            )
            .unwrap();
        assert_eq!(unredacted.content, format!("key={secret}"));
    }

    #[test]
    fn redaction_preserves_non_secrets_and_boundaries() {
        let ordinary =
            "prefix_akiab short=AKIA1234567890abc token=sk-12 word=xoxb-short bearer Bearer abc";
        assert_eq!(redact_secrets(ordinary), ordinary);
        let embedded = "not_sk-1234567890abcdef myAKIAIOSFODNN7EXAMPLE";
        assert_eq!(redact_secrets(embedded), embedded);
    }

    #[test]
    fn redact_prefix_fallback_and_idempotency() {
        // sk-proj- tail too short for its own rule, but the sk- fallback applies
        let fallback = "token=sk-proj-abcdef";
        let cleaned = redact_secrets(fallback);
        assert_eq!(cleaned, "token=[REDACTED]");
        assert_eq!(redact_secrets(&cleaned), cleaned, "must be idempotent");

        // Too short for every rule: preserved verbatim, no partial redaction
        let short = "sk-12345 xoxb-ab ghp_123 AKIA1234567890abc";
        assert_eq!(redact_secrets(short), short);

        // Mixed payload: every high-confidence secret redacted, idempotent
        let mixed = concat!(
            "a=sk-proj-abcdef1234567890abcdef ",
            "b=sk-1234567890abcdef ",
            "c=ghp_abc1234567 ",
            "d=ordinary-word not_a_secret"
        );
        let once = redact_secrets(mixed);
        assert_eq!(once.matches("[REDACTED]").count(), 3);
        assert!(once.contains("d=ordinary-word not_a_secret"));
        assert_eq!(redact_secrets(&once), once, "must be idempotent");
    }

    #[test]
    fn redaction_happens_before_capture_hash() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let secret = "sk-proj-abcdef1234567890abcdef";
        let (id, _) = store
            .record_interaction("claude", "ph", "/w", &format!("k={secret}"), "r", None)
            .unwrap();
        let rec = store.get_interaction(id).unwrap().unwrap();
        assert_eq!(rec.prompt, "k=[REDACTED]");
        assert_eq!(
            rec.capture_hash,
            compute_capture_hash("claude", "/w", "k=[REDACTED]", "r")
        );
        assert_ne!(
            rec.capture_hash,
            compute_capture_hash("claude", "/w", &format!("k={secret}"), "r")
        );
    }

    #[test]
    fn groups_sessions_toggles_star_and_runs_cleanup() {
        let tmp = tempdir().unwrap();
        let mut store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let (id1, _) = store
            .record_interaction("claude", "ph", "/tmp/ph", "first turn", "ok", Some("s-a"))
            .unwrap();
        let (id2, _) = store
            .record_interaction("claude", "ph", "/tmp/ph", "second turn", "ok", Some("s-a"))
            .unwrap();
        let (id3, _) = store
            .record_interaction(
                "codex",
                "lens",
                "/tmp/lens",
                "other turn",
                "ok",
                Some("s-b"),
            )
            .unwrap();

        let sessions = store.list_sessions(10, None).unwrap();
        assert_eq!(sessions.len(), 2);
        let sa = sessions.iter().find(|s| s.session_id == "s-a").unwrap();
        assert_eq!(sa.count, 2);

        assert_eq!(store.toggle_star(id1).unwrap(), Some(true));
        assert_eq!(store.toggle_star(id1).unwrap(), Some(false));
        assert_eq!(store.toggle_star(9999).unwrap(), None);

        // Star id2 so only non-starred recent entries exist; days=1 keeps all recent
        store.toggle_star(id2).unwrap();
        assert_eq!(store.cleanup_older_than(1, true).unwrap(), 0);
        assert!(store.get_interaction(id3).unwrap().is_some());
        let _ = store.compact().unwrap();
    }

    #[test]
    fn cleanup_removes_orphan_postings_and_embeddings() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let (old_id, _) = store
            .record_interaction("claude", "ph", "/tmp/ph", "alpha unique", "ok", None)
            .unwrap();
        let (keep_id, _) = store
            .record_interaction("claude", "ph", "/tmp/ph", "alpha shared", "ok", None)
            .unwrap();
        store.store_embedding(old_id, &[0.1, 0.2]).unwrap();
        store.store_embedding(keep_id, &[0.3, 0.4]).unwrap();

        let tx = store.db.begin_write().unwrap();
        let mut table = tx.open_table(INTERACTIONS_TABLE).unwrap();
        let mut item: Interaction =
            serde_json::from_str(table.get(old_id).unwrap().unwrap().value()).unwrap();
        item.created_at = now_secs().saturating_sub(10 * 86_400);
        let encoded = serde_json::to_string(&item).unwrap();
        table.insert(old_id, encoded.as_str()).unwrap();
        drop(table);
        tx.commit().unwrap();

        assert_eq!(store.cleanup_older_than(1, false).unwrap(), 1);
        assert!(store.get_interaction(old_id).unwrap().is_none());
        assert!(store.get_interaction(keep_id).unwrap().is_some());
        assert!(!store.has_embedding(old_id).unwrap());
        assert!(store.has_embedding(keep_id).unwrap());

        let tx = store.db.begin_read().unwrap();
        let index = tx.open_table(TOKEN_INDEX_TABLE).unwrap();
        let embeddings = tx.open_table(EMBEDDINGS_TABLE).unwrap();
        let mut postings: Vec<u64> = Vec::new();
        for entry in index.iter().unwrap() {
            let (_, v) = entry.unwrap();
            let ids: Vec<u64> = serde_json::from_str(v.value()).unwrap();
            assert!(!ids.contains(&old_id), "orphan posting for {old_id}");
            postings.extend(ids);
        }
        assert!(postings.contains(&keep_id));
        assert_eq!(embeddings.iter().unwrap().count(), 1);
        drop((index, embeddings, tx));

        let hits = store.search_interactions("shared", None, None, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, keep_id);
        let (new_id, inserted) = store
            .record_interaction("claude", "ph", "/tmp/ph", "alpha unique", "ok", None)
            .unwrap();
        assert!(inserted);
        let hits = store.search_interactions("unique", None, None, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, new_id);
    }

    #[test]
    fn open_retries_lock_contention_with_backoff() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("ph.redb");
        let holder = Database::create(&path).unwrap();
        assert!(matches!(
            Database::create(&path),
            Err(redb::DatabaseError::DatabaseAlreadyOpen)
        ));

        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            drop(holder);
        });
        let store = PhStore::open(&path).unwrap();
        release.join().unwrap();

        let (id, inserted) = store
            .record_interaction("claude", "ph", "/tmp/ph", "open retry", "ok", None)
            .unwrap();
        assert!(inserted);
        assert!(store.get_interaction(id).unwrap().is_some());
    }

    #[test]
    fn open_fails_fast_on_non_contention_errors() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("not_a_file");
        fs::create_dir(&dir).unwrap();
        let err = match PhStore::open(&dir) {
            Ok(_) => panic!("expected open to fail on a directory path"),
            Err(e) => e,
        };
        assert!(err.contains("Failed to open redb"), "{}", err);
        assert!(!err.contains("after"), "{}", err);
    }

    #[test]
    fn page_reports_truncation_and_paginates_memories_past_legacy_cap() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        for i in 0..1005 {
            store
                .add_memory(
                    "ph",
                    "project",
                    "decision",
                    "normal",
                    &format!("memory {i}"),
                    None,
                    "pending",
                )
                .unwrap();
        }

        let first = store
            .list_memories_page(Some("ph"), false, 0, 1000)
            .unwrap();
        assert_eq!(first.total_scanned, 1005);
        assert_eq!(first.items.len(), 1000);
        assert!(first.truncated);
        assert_eq!(first.next_offset, Some(1000));

        let tail = store
            .list_memories_page(Some("ph"), false, first.next_offset.unwrap(), 1000)
            .unwrap();
        assert_eq!(tail.total_scanned, 1005);
        assert_eq!(tail.items.len(), 5);
        assert!(!tail.truncated);
        assert_eq!(tail.next_offset, None);
        assert_eq!(tail.items[0].id, 5);
        assert_eq!(tail.items[4].id, 1);

        // Legacy adapters still expose their 1000-row cap.
        assert_eq!(store.pending_memories().unwrap().len(), 1000);
        assert_eq!(
            store
                .search_memories("memory", Some("ph"), 10)
                .unwrap()
                .len(),
            10
        );

        let pending = store.pending_memories_page(1000, 10).unwrap();
        assert_eq!(pending.total_scanned, 1005);
        assert_eq!(pending.items.len(), 5);
        assert!(!pending.truncated);
        assert_eq!(pending.next_offset, None);

        let search_head = store
            .search_memories_page("memory", Some("ph"), 0, 1000)
            .unwrap();
        assert_eq!(search_head.total_scanned, 1005);
        assert_eq!(search_head.items.len(), 1000);
        assert!(search_head.truncated);
        assert_eq!(search_head.next_offset, Some(1000));

        let search = store
            .search_memories_page("memory", Some("ph"), 1000, 50)
            .unwrap();
        assert_eq!(search.total_scanned, 1005);
        assert_eq!(search.items.len(), 5);
        assert!(!search.truncated);
        assert_eq!(search.next_offset, None);

        let past_end = store
            .list_memories_page(Some("ph"), false, 1005, 10)
            .unwrap();
        assert!(past_end.items.is_empty());
        assert_eq!(past_end.total_scanned, 1005);
        assert!(!past_end.truncated);
        assert_eq!(past_end.next_offset, None);
    }

    #[test]
    fn page_paginates_interactions_and_sessions_past_legacy_cap() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        for i in 0..2005 {
            let sid = (i < 5).then(|| format!("s-{i}"));
            store
                .record_interaction(
                    "claude",
                    "ph",
                    "/tmp/ph",
                    &format!("turn {i}"),
                    "ok",
                    sid.as_deref(),
                )
                .unwrap();
        }

        let first = store.list_recent_page(None, None, 1990, 10).unwrap();
        assert_eq!(first.total_scanned, 2005);
        assert_eq!(first.items.len(), 10);
        assert!(first.truncated);
        assert_eq!(first.next_offset, Some(2000));

        let tail = store
            .list_recent_page(None, None, first.next_offset.unwrap(), 10)
            .unwrap();
        assert_eq!(tail.total_scanned, 2005);
        assert_eq!(tail.items.len(), 5);
        assert!(!tail.truncated);
        assert_eq!(tail.next_offset, None);
        assert_eq!(tail.items[0].id, 5);
        assert_eq!(tail.items[4].id, 1);

        let first_sessions = store.list_sessions_page(None, 0, 2000).unwrap();
        assert_eq!(first_sessions.total_scanned, 2005);
        assert_eq!(first_sessions.items.len(), 2000);
        assert!(first_sessions.truncated);
        assert_eq!(first_sessions.next_offset, Some(2000));

        let tail_sessions = store
            .list_sessions_page(None, first_sessions.next_offset.unwrap(), 10)
            .unwrap();
        assert_eq!(tail_sessions.total_scanned, 2005);
        assert_eq!(tail_sessions.items.len(), 5);
        assert!(!tail_sessions.truncated);
        assert_eq!(tail_sessions.next_offset, None);

        let mut ids: BTreeSet<String> = first_sessions
            .items
            .iter()
            .chain(tail_sessions.items.iter())
            .map(|s| s.session_id.clone())
            .collect();
        assert_eq!(ids.len(), 2005);
        for i in 0..5 {
            assert!(ids.remove(&format!("s-{i}")));
        }
        assert_eq!(ids.len(), 2000);

        // Legacy adapters keep their caps on total returned rows.
        assert_eq!(store.list_sessions(10, None).unwrap().len(), 10);
        assert_eq!(store.list_sessions(3000, None).unwrap().len(), 2000);
    }
}
