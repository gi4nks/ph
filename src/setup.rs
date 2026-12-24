use crate::config::{
    load_config_from, resolve_db_path, resolve_endpoint, save_config_to, PhConfig,
};
use owo_colors::OwoColorize;
use serde_json::{Map, Value};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

const CLAUDE_HOOK: &str = include_str!("../hooks/claude/ph-hook.sh");
const CODEX_HOOK: &str = include_str!("../hooks/codex/ph-hook.sh");
const GEMINI_HOOK: &str = include_str!("../hooks/gemini/ph-hook.sh");
const AGY_HOOK: &str = include_str!("../hooks/agy/ph-hook.sh");
const OPENCODE_PLUGIN: &str = include_str!("../hooks/opencode/ph-plugin.ts");

#[derive(Debug, Clone)]
pub struct SetupOptions {
    /// Root used to resolve host CLI config dirs (`~/.claude`, `~/.codex`, ...).
    pub host_home: PathBuf,
    pub dry_run: bool,
    pub force: bool,
}

impl Default for SetupOptions {
    fn default() -> Self {
        let host_home = std::env::var("PH_SETUP_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            host_home,
            dry_run: false,
            force: false,
        }
    }
}

struct HookTarget {
    tool: &'static str,
    file_name: &'static str,
    script_rel: &'static str,
    embedded: &'static str,
    config_rel: Option<&'static str>,
    event: Option<&'static str>,
}

const HOOK_TARGETS: &[HookTarget] = &[
    HookTarget {
        tool: "claude",
        file_name: "ph-hook.sh",
        script_rel: ".claude/ph-hook.sh",
        embedded: CLAUDE_HOOK,
        config_rel: Some(".claude/settings.json"),
        event: Some("Stop"),
    },
    HookTarget {
        tool: "codex",
        file_name: "ph-hook.sh",
        script_rel: ".codex/ph-hook.sh",
        embedded: CODEX_HOOK,
        config_rel: Some(".codex/hooks.json"),
        event: Some("Stop"),
    },
    HookTarget {
        tool: "gemini",
        file_name: "ph-hook.sh",
        script_rel: ".gemini/ph-hook.sh",
        embedded: GEMINI_HOOK,
        config_rel: Some(".gemini/settings.json"),
        event: Some("AfterAgent"),
    },
    HookTarget {
        tool: "agy",
        file_name: "ph-hook.sh",
        script_rel: ".agy/ph-hook.sh",
        embedded: AGY_HOOK,
        config_rel: Some(".agy/settings.json"),
        event: Some("Stop"),
    },
    HookTarget {
        tool: "opencode",
        file_name: "ph-plugin.ts",
        script_rel: ".config/opencode/plugins/ph-plugin.ts",
        embedded: OPENCODE_PLUGIN,
        config_rel: None,
        event: None,
    },
];

fn hook_source(spec: &HookTarget, hooks_dir: Option<&Path>) -> Result<String, String> {
    if let Some(dir) = hooks_dir {
        let path = dir.join(spec.tool).join(spec.file_name);
        return fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read hook source {}: {}", path.display(), e));
    }
    if let Ok(exe) = std::env::current_exe() {
        for base in [exe.parent(), exe.parent().and_then(|p| p.parent())]
            .into_iter()
            .flatten()
        {
            let candidate = base.join("hooks").join(spec.tool).join(spec.file_name);
            if candidate.is_file() {
                if let Ok(body) = fs::read_to_string(&candidate) {
                    return Ok(body);
                }
            }
        }
    }
    let local = Path::new("hooks").join(spec.tool).join(spec.file_name);
    if local.is_file() {
        if let Ok(body) = fs::read_to_string(&local) {
            return Ok(body);
        }
    }
    Ok(spec.embedded.to_string())
}

fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

fn ph_hook_group(tool: &str, command: &str) -> Value {
    let mut command_obj = Map::new();
    command_obj.insert("name".to_string(), Value::String(format!("ph-{}", tool)));
    command_obj.insert("type".to_string(), Value::String("command".to_string()));
    command_obj.insert("command".to_string(), Value::String(command.to_string()));
    let mut group = Map::new();
    group.insert(
        "hooks".to_string(),
        Value::Array(vec![Value::Object(command_obj)]),
    );
    Value::Object(group)
}

fn is_ph_group(group: &Value, tool: &str, command: &str) -> bool {
    let Some(hooks) = group.get("hooks").and_then(Value::as_array) else {
        return false;
    };
    let marker = format!("ph-{}", tool);
    hooks.iter().any(|h| {
        let name = h.get("name").and_then(Value::as_str);
        let cmd = h.get("command").and_then(Value::as_str);
        name == Some(marker.as_str()) || cmd == Some(command)
    })
}

fn merge_hook_config(
    config_path: &Path,
    tool: &str,
    event: &str,
    command: &str,
    force: bool,
    dry_run: bool,
) -> Result<&'static str, String> {
    let mut root: Value = if config_path.is_file() {
        let raw = fs::read_to_string(config_path)
            .map_err(|e| format!("Cannot read {}: {}", config_path.display(), e))?;
        if raw.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(&raw)
                .map_err(|e| format!("Cannot parse {}: {}", config_path.display(), e))?
        }
    } else {
        Value::Object(Map::new())
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} is not a JSON object", config_path.display()))?;
    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| Value::Object(Map::new()));
    let hooks_obj = hooks
        .as_object_mut()
        .ok_or_else(|| format!("`hooks` in {} is not a JSON object", config_path.display()))?;
    let list = hooks_obj
        .entry(event)
        .or_insert_with(|| Value::Array(Vec::new()));
    let arr = list.as_array_mut().ok_or_else(|| {
        format!(
            "`hooks.{}` in {} is not a JSON array",
            event,
            config_path.display()
        )
    })?;

    let desired = ph_hook_group(tool, command);
    if let Some(idx) = arr.iter().position(|g| is_ph_group(g, tool, command)) {
        if arr[idx] == desired {
            return Ok("unchanged");
        }
        if !force {
            return Err(format!(
                "Existing ph hook in {} differs; rerun with --force to update it",
                config_path.display()
            ));
        }
        if dry_run {
            return Ok("would update");
        }
        arr[idx] = desired;
        write_json_config(config_path, &root)?;
        return Ok("updated");
    }

    if dry_run {
        return Ok("would register");
    }
    arr.push(desired);
    write_json_config(config_path, &root)?;
    Ok("registered")
}

fn write_json_config(path: &Path, root: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {}", parent.display(), e))?;
    }
    let mut json = serde_json::to_string_pretty(root)
        .map_err(|e| format!("Cannot serialize {}: {}", path.display(), e))?;
    json.push('\n');
    fs::write(path, json).map_err(|e| format!("Cannot write {}: {}", path.display(), e))
}

fn write_hook_script(
    path: &Path,
    body: &str,
    force: bool,
    dry_run: bool,
) -> Result<&'static str, String> {
    let existed = path.is_file();
    if existed {
        let existing = fs::read_to_string(path)
            .map_err(|e| format!("Cannot read {}: {}", path.display(), e))?;
        if existing == body {
            return Ok("unchanged");
        }
        if !force {
            return Err(format!(
                "Existing hook script {} differs from bundled content; rerun with --force to overwrite",
                path.display()
            ));
        }
        if dry_run {
            return Ok("would update");
        }
    } else if dry_run {
        return Ok("would install");
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {}", parent.display(), e))?;
    }
    fs::write(path, body).map_err(|e| format!("Cannot write {}: {}", path.display(), e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    Ok(if existed { "updated" } else { "installed" })
}

/// Install hook scripts and register host hooks for `target` (`all` for every tool).
/// Returns human-readable status lines. Unknown targets fall back to `print_hook_setup`.
pub fn install_hooks(target: &str, opts: &SetupOptions) -> Result<Vec<String>, String> {
    let known: Vec<&HookTarget> = match target.to_ascii_lowercase().as_str() {
        "all" => HOOK_TARGETS.iter().collect(),
        other => match HOOK_TARGETS.iter().find(|t| t.tool == other) {
            Some(spec) => vec![spec],
            None => {
                print_hook_setup(target);
                return Err(format!(
                    "Unknown setup target `{}`. Valid: claude, codex, gemini, agy, opencode, all",
                    target
                ));
            }
        },
    };

    let hooks_dir = std::env::var("PH_HOOKS_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let mut lines = Vec::new();
    let mut errors = Vec::new();
    for spec in known {
        match install_one(spec, opts, hooks_dir.as_deref()) {
            Ok(mut out) => lines.append(&mut out),
            Err(e) => errors.push(e),
        }
    }
    if !errors.is_empty() {
        print_hook_setup(target);
        return Err(errors.join("; "));
    }
    Ok(lines)
}

fn install_one(
    spec: &HookTarget,
    opts: &SetupOptions,
    hooks_dir: Option<&Path>,
) -> Result<Vec<String>, String> {
    let body = hook_source(spec, hooks_dir)?;
    let script_path = opts.host_home.join(spec.script_rel);
    let script_status = write_hook_script(&script_path, &body, opts.force, opts.dry_run)?;
    let mut lines = vec![format!(
        "{} {}: {} hook script {}",
        "▸".cyan(),
        spec.tool.bold(),
        script_status,
        script_path.display()
    )];

    if let (Some(config_rel), Some(event)) = (spec.config_rel, spec.event) {
        let config_path = opts.host_home.join(config_rel);
        let command = shell_quote(&script_path);
        let config_status = merge_hook_config(
            &config_path,
            spec.tool,
            event,
            &command,
            opts.force,
            opts.dry_run,
        )?;
        lines.push(format!(
            "  {}: {} {} hook in {}",
            spec.tool,
            config_status,
            event,
            config_path.display()
        ));
    }
    Ok(lines)
}

fn prompt_line<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    label: &str,
    default: &str,
) -> Result<String, String> {
    if default.is_empty() {
        write!(writer, "{} ", label).map_err(|e| e.to_string())?;
    } else {
        write!(writer, "{} [{}]: ", label, default).map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let trimmed = line.trim();
    if trimmed.is_empty() {
        Ok(default.to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn prompt_bool<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    label: &str,
    default: bool,
) -> Result<bool, String> {
    let hint = if default { "Y/n" } else { "y/N" };
    write!(writer, "{} [{}]: ", label, hint).map_err(|e| e.to_string())?;
    writer.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    let trimmed = line.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return Ok(default);
    }
    Ok(matches!(
        trimmed.as_str(),
        "y" | "yes" | "on" | "true" | "1"
    ))
}

pub fn run_setup(
    home: &Path,
    target: Option<&str>,
    opts: &SetupOptions,
) -> Result<PhConfig, String> {
    if let Some(tool) = target {
        for line in install_hooks(tool, opts)? {
            println!("{}", line);
        }
        return Ok(load_config_from(home));
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    run_setup_with_io(home, &mut reader, &mut writer)
}

pub fn run_setup_with_io<R: BufRead, W: Write>(
    home: &Path,
    reader: &mut R,
    writer: &mut W,
) -> Result<PhConfig, String> {
    let mut cfg = load_config_from(home);
    let cfg_path = home.join("config.json");

    writeln!(
        writer,
        "{}\n{}",
        "PH — Interactive Setup Wizard".bright_white().bold(),
        format!("Writing configuration to {}", cfg_path.display()).dimmed()
    )
    .map_err(|e| e.to_string())?;

    let ep_default = resolve_endpoint(&cfg);
    let ep = prompt_line(
        reader,
        writer,
        "1. OpenAI-compatible endpoint URL",
        &ep_default,
    )?;
    if !ep.trim().is_empty() {
        cfg.endpoint = ep.trim_end_matches('/').to_string();
    }

    let key_hint = if cfg.api_key.is_some() {
        "saved (Enter to keep)"
    } else {
        "optional"
    };
    let key_prompt = format!("2. API key [{}]:", key_hint);
    let key_input = prompt_line(reader, writer, &key_prompt, "")?;
    if !key_input.is_empty() {
        cfg.api_key = Some(key_input);
    }

    cfg.model = prompt_line(reader, writer, "3. Default model", &cfg.model)?;

    let db_default = resolve_db_path(&cfg, home).display().to_string();
    let db_input = prompt_line(reader, writer, "4. Storage path (redb)", &db_default)?;
    cfg.db_path = if db_input == home.join("ph.redb").display().to_string() {
        None
    } else {
        Some(db_input)
    };

    cfg.redact_secrets = prompt_bool(
        reader,
        writer,
        "5. Redact detected API keys/secrets before saving?",
        cfg.redact_secrets,
    )?;

    cfg.sapiens_enabled = prompt_bool(
        reader,
        writer,
        "6. Enable Sapiens integration?",
        cfg.sapiens_enabled || cfg.sapiens_url.is_some(),
    )?;

    if cfg.sapiens_enabled {
        let sap_default = cfg.sapiens_url.clone().unwrap_or_default();
        let sap_label = if sap_default.is_empty() {
            "   Sapiens URL (e.g. http://localhost:8787):"
        } else {
            "   Sapiens URL"
        };
        let sap_url = prompt_line(reader, writer, sap_label, &sap_default)?;
        if sap_url.trim().is_empty() {
            cfg.sapiens_url = None;
        } else {
            cfg.sapiens_url = Some(sap_url);
        }
        let scope_default = cfg
            .sapiens_scope
            .clone()
            .unwrap_or_else(|| "personal".to_string());
        cfg.sapiens_scope = Some(prompt_line(
            reader,
            writer,
            "   Sapiens scope",
            &scope_default,
        )?);
        let tok_hint = if cfg.sapiens_token.is_some() {
            "saved (Enter to keep)"
        } else {
            "optional"
        };
        let tok_prompt = format!("   Sapiens Bearer token [{}]:", tok_hint);
        let tok = prompt_line(reader, writer, &tok_prompt, "")?;
        if !tok.is_empty() {
            cfg.sapiens_token = Some(tok);
        }
        cfg.sapiens_auto_sync = prompt_bool(
            reader,
            writer,
            "   Auto-sync new memories to Sapiens?",
            cfg.sapiens_auto_sync,
        )?;
    }

    save_config_to(home, &cfg)?;

    writeln!(
        writer,
        "\n{} Saved to {}\n{}",
        "✓ Setup complete!".green().bold(),
        cfg_path.display().to_string().cyan(),
        "Next: run `ph version`, `ph status`, `ph setup all`, or `ph search`.".dimmed()
    )
    .map_err(|e| e.to_string())?;

    Ok(cfg)
}

pub fn print_hook_setup(target: &str) {
    let tools: Vec<&str> = match target.to_ascii_lowercase().as_str() {
        "all" => vec!["claude", "codex", "gemini", "agy", "opencode"],
        "claude" | "codex" | "gemini" | "agy" | "opencode" => vec![target],
        other => {
            eprintln!(
                "Unknown setup target `{}`. Valid: claude, codex, gemini, agy, opencode, all",
                other
            );
            return;
        }
    };
    let home = std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    println!("{}", "PH Hook Integration Guide".bright_white().bold());
    for tool in tools {
        let script = match tool {
            "opencode" => "hooks/opencode/install.sh",
            _ => &format!("hooks/{}/ph-hook.sh", tool),
        };
        println!(
            "  {} {:<10} → hook entry: {} (binary: `ph hook {}`)",
            "▸".cyan(),
            tool.bold(),
            script.dimmed(),
            tool
        );
    }
    println!(
        "{}",
        format!("User config dir: {}", home.join(".ph").display()).dimmed()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::tempdir;

    #[test]
    fn runs_interactive_setup_and_persists_config() {
        let tmp = tempdir().unwrap();
        let input = "\
http://localhost:8000/v1
sk-test-123
qwen3.5:9b-mlx

y
y
http://localhost:8787
work
sap-tok-1
y
";
        let mut reader = Cursor::new(input.as_bytes());
        let mut out = Vec::new();
        let cfg = run_setup_with_io(tmp.path(), &mut reader, &mut out).unwrap();

        assert_eq!(cfg.endpoint, "http://localhost:8000/v1");
        assert_eq!(cfg.api_key.as_deref(), Some("sk-test-123"));
        assert_eq!(cfg.model, "qwen3.5:9b-mlx");
        assert!(cfg.redact_secrets);
        assert!(cfg.sapiens_enabled);
        assert_eq!(cfg.sapiens_url.as_deref(), Some("http://localhost:8787"));
        assert_eq!(cfg.sapiens_scope.as_deref(), Some("work"));
        assert_eq!(cfg.sapiens_token.as_deref(), Some("sap-tok-1"));
        assert!(cfg.sapiens_auto_sync);

        let reloaded = load_config_from(tmp.path());
        let mut expected = cfg.clone();
        expected.api_key = None;
        expected.sapiens_token = None;
        assert_eq!(reloaded, expected);
    }

    #[test]
    fn installs_claude_hook_idempotently_and_preserves_user_hooks() {
        let tmp = tempdir().unwrap();
        let host = tmp.path();
        fs::create_dir_all(host.join(".claude")).unwrap();
        let existing = r#"{
            "theme": "dark",
            "hooks": {
                "PreToolUse": [{"matcher":"Bash","hooks":[{"type":"command","command":"echo user"}]}],
                "Stop": [{"hooks":[{"type":"command","command":"echo keep-me"}]}]
            }
        }"#;
        fs::write(host.join(".claude/settings.json"), existing).unwrap();

        let opts = SetupOptions {
            host_home: host.to_path_buf(),
            dry_run: false,
            force: false,
        };
        let lines = install_hooks("claude", &opts).unwrap();
        assert!(lines.iter().any(|l| l.contains("installed hook script")));
        assert!(lines.iter().any(|l| l.contains("registered Stop hook")));
        assert_eq!(
            fs::read_to_string(host.join(".claude/ph-hook.sh")).unwrap(),
            CLAUDE_HOOK
        );

        let cfg: Value =
            serde_json::from_str(&fs::read_to_string(host.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert_eq!(cfg["theme"], "dark");
        assert_eq!(
            cfg["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "echo user"
        );
        let stop = cfg["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0]["hooks"][0]["command"], "echo keep-me");
        assert_eq!(stop[1]["hooks"][0]["name"], "ph-claude");
        assert!(stop[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("ph-hook.sh"));

        let second = install_hooks("claude", &opts).unwrap();
        assert!(second.iter().all(|l| l.contains("unchanged")));
        let cfg2: Value =
            serde_json::from_str(&fs::read_to_string(host.join(".claude/settings.json")).unwrap())
                .unwrap();
        assert_eq!(cfg2["hooks"]["Stop"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn dry_run_and_force_guard_modified_hook_and_config() {
        let tmp = tempdir().unwrap();
        let host = tmp.path();
        let script_path = host.join(".gemini/ph-hook.sh");
        fs::create_dir_all(script_path.parent().unwrap()).unwrap();
        fs::write(&script_path, "#!/bin/sh\n# user edit\n").unwrap();
        let config_path = host.join(".gemini/settings.json");
        fs::write(
            &config_path,
            r#"{"hooks":{"AfterAgent":[
                {"hooks":[{"type":"command","command":"echo user"}]},
                {"hooks":[{"name":"ph-gemini","type":"command","command":"'stale/path/ph-hook.sh'"}]}
            ]}}"#,
        )
        .unwrap();

        let mut opts = SetupOptions {
            host_home: host.to_path_buf(),
            dry_run: true,
            force: false,
        };
        let err = install_hooks("gemini", &opts).unwrap_err();
        assert!(err.contains("--force"));
        assert_eq!(
            fs::read_to_string(&script_path).unwrap(),
            "#!/bin/sh\n# user edit\n"
        );

        opts.force = true;
        let lines = install_hooks("gemini", &opts).unwrap();
        assert!(lines.iter().any(|l| l.contains("would update hook script")));
        assert!(lines
            .iter()
            .any(|l| l.contains("would update AfterAgent hook")));
        assert_eq!(
            fs::read_to_string(&script_path).unwrap(),
            "#!/bin/sh\n# user edit\n"
        );
        let cfg: Value = serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(
            cfg["hooks"]["AfterAgent"][1]["hooks"][0]["command"],
            "'stale/path/ph-hook.sh'"
        );

        opts.dry_run = false;
        let lines = install_hooks("gemini", &opts).unwrap();
        assert!(lines.iter().any(|l| l.contains("updated hook script")));
        assert!(lines.iter().any(|l| l.contains("updated AfterAgent hook")));
        assert_eq!(fs::read_to_string(&script_path).unwrap(), GEMINI_HOOK);
        let cfg: Value = serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        let entries = cfg["hooks"]["AfterAgent"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["hooks"][0]["command"], "echo user");
        assert_eq!(entries[1]["hooks"][0]["name"], "ph-gemini");
        assert!(entries[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("ph-hook.sh"));
    }

    #[test]
    fn installs_all_targets_and_opencode_shim() {
        let tmp = tempdir().unwrap();
        let opts = SetupOptions {
            host_home: tmp.path().to_path_buf(),
            dry_run: false,
            force: false,
        };
        let lines = install_hooks("all", &opts).unwrap();
        for spec in HOOK_TARGETS {
            assert_eq!(
                fs::read_to_string(tmp.path().join(spec.script_rel)).unwrap(),
                spec.embedded,
                "unexpected script content for {}",
                spec.tool
            );
            if let Some(config_rel) = spec.config_rel {
                assert!(tmp.path().join(config_rel).is_file());
            }
        }
        assert!(lines.iter().any(|l| l.contains("opencode")));
        let second = install_hooks("all", &opts).unwrap();
        assert_eq!(second.len(), lines.len());
        assert!(second.iter().all(|l| l.contains("unchanged")));
    }

    #[test]
    fn hook_source_prefers_explicit_hooks_dir() {
        let tmp = tempdir().unwrap();
        let custom = tmp.path().join("hooks/claude/ph-hook.sh");
        fs::create_dir_all(custom.parent().unwrap()).unwrap();
        fs::write(&custom, "#!/bin/bash\necho custom\n").unwrap();
        assert_eq!(
            hook_source(&HOOK_TARGETS[0], Some(&tmp.path().join("hooks"))).unwrap(),
            "#!/bin/bash\necho custom\n"
        );
        assert_eq!(hook_source(&HOOK_TARGETS[0], None).unwrap(), CLAUDE_HOOK);
    }
}
