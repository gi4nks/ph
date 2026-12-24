use crate::config::PhConfig;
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
    store.set_redact_secrets(cfg.redact_secrets);
    let default_cwd = std::env::current_dir().unwrap_or_else(|_| Path::new(".").to_path_buf());
    let mut stdin_raw = String::new();
    if !io::stdin().is_terminal() {
        let _ = io::stdin().read_to_string(&mut stdin_raw);
    }

    let parsed: Option<Value> = if !stdin_raw.trim().is_empty() {
        serde_json::from_str(&stdin_raw).ok()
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

    let prompt = if cfg.redact_secrets {
        redact_secrets(&prompt_raw)
    } else {
        prompt_raw
    };
    let response = if cfg.redact_secrets {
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
