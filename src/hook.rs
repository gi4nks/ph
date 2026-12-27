use crate::config::{resolve_redact_secrets, PhConfig};
use crate::db::{redact_secrets, PhStore};
use serde_json::Value;
use std::io::{self, IsTerminal, Read};
use std::path::Path;

pub fn project_name_from_cwd(cwd: &Path) -> String {
    cwd.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("default")
        .to_string()
}

pub fn run_hook(
    store: &PhStore,
    cfg: &PhConfig,
    tool: &str,
    prompt_arg: Option<&str>,
    response_arg: Option<&str>,
    cwd_arg: Option<&Path>,
) -> Result<(), String> {
    let default_cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    let mut stdin_raw = String::new();
    if !io::stdin().is_terminal() {
        let _ = io::stdin().read_to_string(&mut stdin_raw);
    }
    run_hook_with_stdin(
        store,
        cfg,
        tool,
        prompt_arg,
        response_arg,
        cwd_arg,
        &stdin_raw,
        &default_cwd,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_hook_with_stdin(
    store: &PhStore,
    cfg: &PhConfig,
    tool: &str,
    prompt_arg: Option<&str>,
    response_arg: Option<&str>,
    cwd_arg: Option<&Path>,
    stdin_raw: &str,
    default_cwd: &Path,
) -> Result<(), String> {
    store.set_redact_secrets(resolve_redact_secrets(cfg));
    let parsed: Option<Value> = if !stdin_raw.trim().is_empty() {
        serde_json::from_str(stdin_raw).ok()
    } else {
        None
    };

    let workdir = cwd_arg
        .map(|p| p.display().to_string())
        .or_else(|| {
            parsed
                .as_ref()
                .and_then(|v| {
                    v.get("cwd")
                        .or_else(|| v.get("workdir"))
                        .and_then(|s| s.as_str())
                })
                .map(str::to_string)
        })
        .unwrap_or_else(|| default_cwd.display().to_string());

    let project = project_name_from_cwd(Path::new(&workdir));

    let prompt_raw = prompt_arg
        .map(str::to_string)
        .or_else(|| {
            parsed.as_ref().and_then(|v| {
                v.get("prompt")
                    .or_else(|| v.get("user_prompt"))
                    .or_else(|| v.get("input"))
                    .and_then(|s| s.as_str())
                    .map(str::to_string)
            })
        })
        .unwrap_or_default();

    let response_raw = response_arg
        .map(str::to_string)
        .or_else(|| {
            parsed.as_ref().and_then(|v| {
                v.get("response")
                    .or_else(|| v.get("assistant_message"))
                    .or_else(|| v.get("output"))
                    .and_then(|s| s.as_str())
                    .map(str::to_string)
            })
        })
        .unwrap_or_default();

    if prompt_raw.trim().is_empty() && response_raw.trim().is_empty() {
        return Ok(());
    }

    let session_id = parsed
        .as_ref()
        .and_then(|v| {
            v.get("session_id")
                .or_else(|| v.get("sessionId"))
                .and_then(|s| s.as_str())
        })
        .map(str::to_string);

    let prompt = if resolve_redact_secrets(cfg) {
        redact_secrets(&prompt_raw)
    } else {
        prompt_raw
    };
    let response = if resolve_redact_secrets(cfg) {
        redact_secrets(&response_raw)
    } else {
        response_raw
    };

    let _ = store.record_interaction(
        tool,
        &project,
        &workdir,
        &prompt,
        &response,
        session_id.as_deref(),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn captures_opencode_plugin_json_payload() {
        let tmp = tempdir().unwrap();
        let store = PhStore::open(&tmp.path().join("ph.redb")).unwrap();
        let cfg = PhConfig::default();
        let workdir = tmp.path().join("example-project");
        // Mirrors the JSON written by `callPhHook` in hooks/opencode/ph-plugin.ts.
        let payload = serde_json::json!({
            "tool": "opencode",
            "prompt": "Explain the capture hook",
            "response": "It records prompts and responses into redb",
            "workdir": workdir.display().to_string(),
            "metadata": "{\"source\":\"plugin\",\"agent\":\"build\",\"model\":\"provider/model\"}",
        })
        .to_string();

        run_hook_with_stdin(
            &store,
            &cfg,
            "opencode",
            None,
            None,
            None,
            &payload,
            Path::new("/unused/cwd"),
        )
        .unwrap();

        let records = store.list_recent(10, None, Some("opencode")).unwrap();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.tool, "opencode");
        assert_eq!(record.project, "example-project");
        assert_eq!(record.workdir, workdir.display().to_string());
        assert_eq!(record.prompt, "Explain the capture hook");
        assert_eq!(
            record.response,
            "It records prompts and responses into redb"
        );
        assert_eq!(record.session_id, None);
    }
}
