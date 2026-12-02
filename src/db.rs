use redb::{Database, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const META_TABLE: TableDefinition<&str, u64> = TableDefinition::new("meta");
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
    pub by_tool: BTreeMap<String, usize>,
    pub by_project: BTreeMap<String, usize>,
}

pub struct PhStore {
    db: Database,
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

pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for prefix in ["sk-", "ghp_", "glpat-", "xoxb-", "AIza"] {
        while let Some(pos) = out.find(prefix) {
            let end = out[pos..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ';'))
                .map(|rel| pos + rel)
                .unwrap_or(out.len());
            if end > pos + prefix.len() + 6 {
                out.replace_range(pos..end, "[REDACTED]");
            } else {
                break;
            }
        }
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

impl PhStore {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {}", parent.display(), e))?;
        }
        let mut last_err = String::new();
        for attempt in 0..60 {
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
                    return Ok(Self { db });
                }
                Err(e) => {
                    last_err = e.to_string();
                    if last_err.contains("already open") && attempt < 59 {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        continue;
                    }
                    break;
                }
            }
        }
        Err(format!(
            "Failed to open redb {}: {}",
            path.display(),
            last_err
        ))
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
        let capture_hash = compute_capture_hash(tool, workdir, prompt, response);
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
                prompt: prompt.to_string(),
                response: response.to_string(),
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
            for tok in unique_tokens {
                let mut ids: Vec<u64> = match index.get(tok.as_str()).map_err(|e| e.to_string())? {
                    Some(v) => serde_json::from_str(v.value()).unwrap_or_default(),
                    None => Vec::new(),
                };
                if ids.last().copied() != Some(next_id) {
                    ids.push(next_id);
                }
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
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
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
                out.push(item);
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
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
        if dry_run {
            return Ok(victims.len());
        }
        {
            let mut table = tx
                .open_table(INTERACTIONS_TABLE)
                .map_err(|e| e.to_string())?;
            let mut hashes = tx.open_table(HASHES_TABLE).map_err(|e| e.to_string())?;
            for (id, hash) in &victims {
                table.remove(*id).map_err(|e| e.to_string())?;
                hashes.remove(hash.as_str()).map_err(|e| e.to_string())?;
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
                content: content.to_string(),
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
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let table = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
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
                out.push(rec);
                if out.len() >= limit {
                    break;
                }
            }
        }
        Ok(out)
    }

    pub fn search_memories(
        &self,
        query: &str,
        project_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryRecord>, String> {
        let q_tokens = tokenize(query);
        let all = self.list_memories(project_filter, false, 1000)?;
        if q_tokens.is_empty() {
            return Ok(all.into_iter().take(limit).collect());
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
        Ok(scored.into_iter().take(limit).map(|(_, m)| m).collect())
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
        let all = self.list_memories(None, false, 1000)?;
        Ok(all
            .into_iter()
            .filter(|m| m.hub_sync_status == "pending")
            .collect())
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
        let all = self.list_recent(2000, project_filter, None)?;
        let mut map: HashMap<String, SessionSummary> = HashMap::new();
        for it in all {
            let sid = it
                .session_id
                .clone()
                .unwrap_or_else(|| format!("unsessioned-{}", it.id));
            map.entry(sid.clone())
                .and_modify(|s| {
                    s.count += 1;
                    if it.created_at >= s.latest_at {
                        s.latest_at = it.created_at;
                        s.latest_prompt = it.prompt.clone();
                    }
                })
                .or_insert_with(|| SessionSummary {
                    session_id: sid,
                    tool: it.tool,
                    project: it.project,
                    count: 1,
                    latest_at: it.created_at,
                    latest_prompt: it.prompt,
                });
        }
        let mut out: Vec<SessionSummary> = map.into_values().collect();
        out.sort_by_key(|a| std::cmp::Reverse(a.latest_at));
        Ok(out.into_iter().take(limit).collect())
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

    pub fn stats(&self) -> Result<DbStats, String> {
        let tx = self.db.begin_read().map_err(|e| e.to_string())?;
        let interactions = tx
            .open_table(INTERACTIONS_TABLE)
            .map_err(|e| e.to_string())?;
        let memories = tx.open_table(MEMORIES_TABLE).map_err(|e| e.to_string())?;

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
}
