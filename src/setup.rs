use crate::config::{
    load_config_from, resolve_db_path, resolve_endpoint, save_config_to, PhConfig,
};
use owo_colors::OwoColorize;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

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

pub fn run_setup(home: &Path, target: Option<&str>) -> Result<PhConfig, String> {
    if let Some(tool) = target {
        print_hook_setup(tool);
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

fn print_hook_setup(target: &str) {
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
}
