use crate::config::{resolve_redact_secrets, PhConfig};
use crate::db::{redact_secrets, PhStore};
use crate::hook::project_name_from_cwd;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default)]
pub struct ImportStats {
    pub files_scanned: usize,
    pub records_found: usize,
    pub inserted: usize,
    pub duplicates: usize,
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn collect_files(root: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, ext, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(path);
        }
    }
}

fn default_tool_paths(tool: &str) -> (PathBuf, &'static str) {
    let h = home_dir();
    match tool {
        "claude" => (h.join(".claude/projects"), "jsonl"),
        "codex" => (h.join(".codex/sessions"), "jsonl"),
        "gemini" => (h.join(".gemini/tmp"), "json"),
        "agy" => (h.join(".gemini/antigravity-cli/brain"), "jsonl"),
        "opencode" => (h.join(".local/share/opencode/storage"), "json"),
        _ => (h.join(".nonexistent"), "jsonl"),
    }
}

fn extract_text_from_value(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(arr) = v.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|item| {
                item.get("text")
                    .or_else(|| item.get("content"))
                    .and_then(|t| t.as_str())
                    .map(str::to_string)
            })
            .collect();
        return parts.join("\n");
    }
    if let Some(obj) = v.as_object() {
        if let Some(s) = obj
            .get("text")
            .or_else(|| obj.get("content"))
            .and_then(|t| t.as_str())
        {
            return s.to_string();
        }
    }
    String::new()
}

fn clean_user_request(s: &str) -> String {
    s.trim()
        .strip_prefix("<USER_REQUEST>")
        .and_then(|rest| rest.strip_suffix("</USER_REQUEST>"))
        .map(|inner| inner.trim().to_string())
        .unwrap_or_else(|| s.to_string())
}

fn parse_single_json_turn(v: &Value) -> Option<(String, String, Option<String>, Option<String>)> {
    let role = v
        .get("role")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if role != "user" {
        return None;
    }
    let prompt = v
        .get("summary")
        .and_then(|s| s.get("title"))
        .and_then(|t| t.as_str())
        .map(str::to_string)
        .or_else(|| {
            v.get("content")
                .map(extract_text_from_value)
                .filter(|s| !s.is_empty())
        })?;
    if prompt.trim().is_empty() {
        return None;
    }
    let sid = v
        .get("sessionID")
        .or_else(|| v.get("sessionId"))
        .or_else(|| v.get("session_id"))
        .and_then(|x| x.as_str())
        .map(str::to_string);
    let cwd = v
        .get("path")
        .and_then(|p| p.get("cwd"))
        .or_else(|| v.get("cwd"))
        .and_then(|x| x.as_str())
        .map(str::to_string);
    Some((prompt, String::new(), cwd, sid))
}

pub fn parse_jsonl_turns(raw: &str) -> Vec<(String, String, Option<String>, Option<String>)> {
    if let Ok(single) = serde_json::from_str::<Value>(raw.trim()) {
        if let Some(turn) = parse_single_json_turn(&single) {
            return vec![turn];
        }
    }

    let mut turns = Vec::new();
    let mut pending_prompt: Option<(String, Option<String>, Option<String>)> = None;
    let mut file_cwd: Option<String> = None;
    let mut file_sid: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let line_type = v
            .get("type")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        // Codex session_meta carries session_id and cwd for the whole file
        if line_type == "session_meta" {
            if let Some(payload) = v.get("payload") {
                if file_cwd.is_none() {
                    file_cwd = payload
                        .get("cwd")
                        .and_then(|x| x.as_str())
                        .map(str::to_string);
                }
                if file_sid.is_none() {
                    file_sid = payload
                        .get("session_id")
                        .or_else(|| payload.get("id"))
                        .and_then(|x| x.as_str())
                        .map(str::to_string);
                }
            }
            continue;
        }

        // Direct `{prompt, response}` shape (e.g., normalized transcripts)
        if let (Some(p), Some(r)) = (
            v.get("prompt").and_then(|x| x.as_str()),
            v.get("response").and_then(|x| x.as_str()),
        ) {
            if !p.trim().is_empty() {
                let cwd = v
                    .get("cwd")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
                    .or_else(|| file_cwd.clone());
                let sid = v
                    .get("sessionId")
                    .or_else(|| v.get("session_id"))
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
                    .or_else(|| file_sid.clone());
                turns.push((p.to_string(), r.to_string(), cwd, sid));
                continue;
            }
        }

        // Codex `response_item` nests role/content under `payload`
        let (role, text) = if line_type == "response_item" {
            let payload = v.get("payload").unwrap_or(&Value::Null);
            let r = payload
                .get("role")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let t = payload
                .get("content")
                .map(extract_text_from_value)
                .unwrap_or_default();
            (r, t)
        } else {
            let r = v
                .get("role")
                .or_else(|| v.get("type"))
                .or_else(|| v.get("message").and_then(|m| m.get("role")))
                .and_then(|r| r.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            let t = v
                .get("message")
                .and_then(|m| m.get("content"))
                .map(extract_text_from_value)
                .filter(|s| !s.is_empty())
                .or_else(|| v.get("content").map(extract_text_from_value))
                .or_else(|| v.get("response").map(extract_text_from_value))
                .or_else(|| {
                    if r == "planner_response" {
                        v.get("thinking").map(extract_text_from_value)
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            (r, t)
        };

        if text.trim().is_empty() {
            continue;
        }
        let cwd = v
            .get("cwd")
            .or_else(|| v.get("workdir"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .or_else(|| file_cwd.clone());
        let sid = v
            .get("sessionId")
            .or_else(|| v.get("session_id"))
            .and_then(|x| x.as_str())
            .map(str::to_string)
            .or_else(|| file_sid.clone());

        if matches!(role.as_str(), "user" | "human" | "user_input") {
            if let Some((prev_p, prev_cwd, prev_sid)) = pending_prompt.take() {
                turns.push((prev_p, String::new(), prev_cwd, prev_sid));
            }
            pending_prompt = Some((clean_user_request(&text), cwd, sid));
        } else if matches!(role.as_str(), "assistant" | "model" | "planner_response") {
            if let Some((p, p_cwd, p_sid)) = pending_prompt.take() {
                turns.push((p, text, p_cwd.or(cwd), p_sid.or(sid)));
            }
        }
    }
    if let Some((p, cwd, sid)) = pending_prompt {
        turns.push((p, String::new(), cwd, sid));
    }
    turns
}

pub fn import_tool(
    store: &PhStore,
    cfg: &PhConfig,
    tool: &str,
    path_override: Option<&Path>,
    dry_run: bool,
) -> Result<ImportStats, String> {
    let tools: Vec<&str> = match tool.to_ascii_lowercase().as_str() {
        "all" => vec!["claude", "codex", "gemini", "agy", "opencode"],
        "claude" | "codex" | "gemini" | "agy" | "opencode" => vec![tool],
        other => {
            return Err(format!(
                "Unknown import tool `{}`. Valid: claude, codex, gemini, agy, opencode, all",
                other
            ));
        }
    };

    store.set_redact_secrets(resolve_redact_secrets(cfg));
    let mut stats = ImportStats::default();
    for t in tools {
        let mut files = Vec::new();
        if let Some(p) = path_override {
            if p.is_file() {
                files.push(p.to_path_buf());
            } else if p.is_dir() {
                let (_, ext) = default_tool_paths(t);
                collect_files(p, ext, &mut files);
            }
        } else {
            let (root, ext) = default_tool_paths(t);
            if root.exists() {
                collect_files(&root, ext, &mut files);
            }
        }

        for file in files {
            stats.files_scanned += 1;
            let Ok(raw) = fs::read_to_string(&file) else {
                continue;
            };
            let fallback_project = file
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("imported")
                .to_string();
            let fallback_cwd = file
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| ".".to_string());

            for (raw_p, raw_r, cwd_opt, sid_opt) in parse_jsonl_turns(&raw) {
                stats.records_found += 1;
                if dry_run {
                    continue;
                }
                let workdir = cwd_opt.unwrap_or_else(|| fallback_cwd.clone());
                let project = if workdir == fallback_cwd {
                    fallback_project.clone()
                } else {
                    project_name_from_cwd(Path::new(&workdir))
                };
                let prompt = if resolve_redact_secrets(cfg) {
                    redact_secrets(&raw_p)
                } else {
                    raw_p
                };
                let response = if resolve_redact_secrets(cfg) {
                    redact_secrets(&raw_r)
                } else {
                    raw_r
                };
                let (_, inserted) = store.record_interaction(
                    t,
                    &project,
                    &workdir,
                    &prompt,
                    &response,
                    sid_opt.as_deref(),
                )?;
                if inserted {
                    stats.inserted += 1;
                } else {
                    stats.duplicates += 1;
                }
            }
        }
    }
    Ok(stats)
}

pub fn wrap_tool(
    store: &PhStore,
    cfg: &PhConfig,
    tool: &str,
    args: &[String],
    cwd: &Path,
) -> Result<i32, String> {
    store.set_redact_secrets(resolve_redact_secrets(cfg));
    let status = Command::new(tool)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("Failed to spawn `{}`: {}", tool, e))?;

    let code = status.code().unwrap_or(1);
    let raw_prompt = if args.is_empty() {
        format!("(interactive {} session)", tool)
    } else {
        args.join(" ")
    };
    let prompt = if resolve_redact_secrets(cfg) {
        redact_secrets(&raw_prompt)
    } else {
        raw_prompt
    };
    let project = project_name_from_cwd(cwd);
    let workdir = cwd.display().to_string();
    let _ = store.record_interaction(
        tool,
        &project,
        &workdir,
        &prompt,
        &format!("exit_code={}", code),
        None,
    );
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn imports_jsonl_turns_with_deduplication() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let log_path = tmp.path().join("session.jsonl");
        let sample = "\
{\"role\":\"user\",\"content\":\"Fix redb import\",\"cwd\":\"/tmp/demo\",\"sessionId\":\"s1\"}\n\
{\"role\":\"assistant\",\"content\":\"Added importer\"}\n";
        fs::write(&log_path, sample).unwrap();

        let cfg = PhConfig::default();
        let st1 = import_tool(&store, &cfg, "claude", Some(&log_path), false).unwrap();
        assert_eq!(st1.files_scanned, 1);
        assert_eq!(st1.inserted, 1);

        let st2 = import_tool(&store, &cfg, "claude", Some(&log_path), false).unwrap();
        assert_eq!(st2.inserted, 0);
        assert_eq!(st2.duplicates, 1);
    }

    #[test]
    fn parses_direct_prompt_response_and_rejects_unknown_tool() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let log_path = tmp.path().join("direct.jsonl");
        fs::write(
            &log_path,
            r#"{"prompt":"Direct question","response":"Direct answer","cwd":"/tmp/app","session_id":"d1"}"#,
        )
        .unwrap();

        let cfg = PhConfig::default();
        let dry = import_tool(&store, &cfg, "codex", Some(&log_path), true).unwrap();
        assert_eq!(dry.records_found, 1);
        assert_eq!(dry.inserted, 0);

        let real = import_tool(&store, &cfg, "codex", Some(&log_path), false).unwrap();
        assert_eq!(real.inserted, 1);

        let err = import_tool(&store, &cfg, "unknown_tool", None, false).unwrap_err();
        assert!(err.contains("Unknown import tool"));
    }

    #[test]
    fn parses_codex_agy_and_opencode_formats() {
        let codex = concat!(
            r#"{"type":"session_meta","payload":{"session_id":"cx-1","cwd":"/tmp/cx"}}"#,
            "\n",
            r#"{"type":"response_item","payload":{"role":"user","content":[{"type":"input_text","text":"Codex prompt"}]}}"#,
            "\n",
            r#"{"type":"response_item","payload":{"role":"assistant","content":[{"type":"output_text","text":"Codex reply"}]}}"#,
            "\n"
        );
        let cx_turns = parse_jsonl_turns(codex);
        assert_eq!(cx_turns.len(), 1);
        assert_eq!(cx_turns[0].0, "Codex prompt");
        assert_eq!(cx_turns[0].1, "Codex reply");
        assert_eq!(cx_turns[0].2.as_deref(), Some("/tmp/cx"));
        assert_eq!(cx_turns[0].3.as_deref(), Some("cx-1"));

        let agy = concat!(
            r#"{"type":"USER_INPUT","content":"<USER_REQUEST>\nAGY prompt\n</USER_REQUEST>"}"#,
            "\n",
            r#"{"type":"PLANNER_RESPONSE","content":"AGY reply"}"#,
            "\n"
        );
        let agy_turns = parse_jsonl_turns(agy);
        assert_eq!(agy_turns.len(), 1);
        assert_eq!(agy_turns[0].0, "AGY prompt");
        assert_eq!(agy_turns[0].1, "AGY reply");

        let opencode = r#"{
            "id": "msg_1",
            "sessionID": "ses_1",
            "role": "user",
            "summary": { "title": "OpenCode prompt" }
        }"#;
        let oc_turns = parse_jsonl_turns(opencode);
        assert_eq!(oc_turns.len(), 1);
        assert_eq!(oc_turns[0].0, "OpenCode prompt");
        assert_eq!(oc_turns[0].3.as_deref(), Some("ses_1"));
    }

    #[test]
    fn double_redaction_preserves_surrounding_text_and_dedups() {
        let tmp = tempdir().unwrap();
        let cfg = PhConfig::default();
        let store = PhStore::open_with_config(&tmp.path().join("ph.redb"), &cfg).unwrap();
        let log_path = tmp.path().join("secrets.jsonl");
        let sample = concat!(
            r#"{"prompt":"Use token sk-proj-abcdefghijklmnopqrst then call /v1/chat","response":"Bearer abcdef1234567890 succeeded with ghp_abcdefghijklmnop","cwd":"/tmp/app"}"#,
            "\n"
        );
        fs::write(&log_path, sample).unwrap();

        let st1 = import_tool(&store, &cfg, "claude", Some(&log_path), false).unwrap();
        assert_eq!(st1.inserted, 1);

        let items = store.list_recent(10, None, None).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].prompt, "Use token [REDACTED] then call /v1/chat");
        assert_eq!(
            items[0].response,
            "Bearer [REDACTED] succeeded with [REDACTED]"
        );

        let st2 = import_tool(&store, &cfg, "claude", Some(&log_path), false).unwrap();
        assert_eq!(st2.duplicates, 1);
    }
}
