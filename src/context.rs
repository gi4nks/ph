use crate::config::{resolve_sapiens_url, PhConfig};
use crate::db::{Interaction, MemoryRecord, PhStore};
use crate::sapiens;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ContextBundle {
    pub project: String,
    pub canonical_facts: Vec<sapiens::CanonicalFactSummary>,
    pub local_memories: Vec<MemoryRecord>,
    pub sapiens_memories: Vec<String>,
    pub interactions: Vec<Interaction>,
    pub formatted: String,
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}...", head)
    } else {
        head
    }
}

pub async fn build_project_context(
    store: &PhStore,
    cfg: &PhConfig,
    project: &str,
    query: Option<&str>,
    budget_chars: usize,
) -> Result<ContextBundle, String> {
    let q = query.unwrap_or("").trim();
    let local_memories = if q.is_empty() {
        store.list_memories(Some(project), false, 8)?
    } else {
        store.search_memories(q, Some(project), 8)?
    };
    let local_memories: Vec<MemoryRecord> = local_memories
        .into_iter()
        .filter(|m| m.sensitivity != "sensitive" && m.scope != "personal")
        .collect();

    let interactions = if q.is_empty() {
        store.list_recent(6, Some(project), None)?
    } else {
        store.search_interactions(q, Some(project), None, 6)?
    };

    let (canonical_facts, sapiens_memories) = if resolve_sapiens_url(cfg).is_some() {
        let sap_q = if q.is_empty() { project } else { q };
        let (facts, _) = sapiens::get_canonical_facts(cfg, None)
            .await
            .unwrap_or_default();
        let mems = sapiens::search_memories(cfg, sap_q, 5)
            .await
            .unwrap_or_default();
        (facts, mems)
    } else {
        (Vec::new(), Vec::new())
    };

    let mut out = format!("# Project Context: {}\n", project);
    let mut used = out.len();

    if !canonical_facts.is_empty() && used < budget_chars {
        out.push_str("\n## Canonical Facts (Sapiens Verified)\n");
        for f in &canonical_facts {
            let line = format!("- {} = {} (rev {})\n", f.key, f.value, f.revision);
            if used + line.len() > budget_chars {
                break;
            }
            used += line.len();
            out.push_str(&line);
        }
    }

    if !local_memories.is_empty() && used < budget_chars {
        out.push_str("\n## Local Memories\n");
        for m in &local_memories {
            let line = format!("- [{}] {}\n", m.kind, truncate_str(&m.content, 240));
            if used + line.len() > budget_chars {
                break;
            }
            used += line.len();
            out.push_str(&line);
        }
    }

    if !sapiens_memories.is_empty() && used < budget_chars {
        out.push_str("\n## Sapiens Shared Memories\n");
        for s in &sapiens_memories {
            let line = format!("- {}\n", truncate_str(s, 240));
            if used + line.len() > budget_chars {
                break;
            }
            used += line.len();
            out.push_str(&line);
        }
    }

    if !interactions.is_empty() && used < budget_chars {
        out.push_str("\n## Recent & Relevant Interactions\n");
        for it in &interactions {
            let line = format!(
                "- [#{} · {}] {}\n",
                it.id,
                it.tool,
                truncate_str(&it.prompt.replace('\n', " "), 200)
            );
            if used + line.len() > budget_chars {
                break;
            }
            used += line.len();
            out.push_str(&line);
        }
    }

    Ok(ContextBundle {
        project: project.to_string(),
        canonical_facts,
        local_memories,
        sapiens_memories,
        interactions,
        formatted: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn respects_budget_and_excludes_sensitive_memories() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        store
            .add_memory(
                "ph",
                "project",
                "arch",
                "normal",
                "Uses pure-Rust redb",
                None,
                "local",
            )
            .unwrap();
        store
            .add_memory(
                "ph",
                "project",
                "secret",
                "sensitive",
                "Do not leak this",
                None,
                "local",
            )
            .unwrap();
        store
            .record_interaction("claude", "ph", "/tmp/ph", "Add redb search", "Done", None)
            .unwrap();

        let cfg = PhConfig::default();
        let bundle = build_project_context(&store, &cfg, "ph", Some("redb"), 2000)
            .await
            .unwrap();
        assert!(bundle.formatted.contains("Uses pure-Rust redb"));
        assert!(!bundle.formatted.contains("Do not leak this"));
        assert!(bundle.formatted.contains("Add redb search"));
    }
}
