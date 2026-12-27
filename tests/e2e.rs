use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::tempdir;

fn ph_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ph")
}

fn run_ph(home: &Path, args: &[&str], stdin_data: Option<&str>) -> Output {
    run_ph_with_env(home, args, stdin_data, &[])
}

fn run_ph_with_env(
    home: &Path,
    args: &[&str],
    stdin_data: Option<&str>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut cmd = Command::new(ph_bin());
    cmd.args(args).env("PH_HOME", home).env("NO_COLOR", "1");
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().expect("failed to spawn ph binary");
    if let Some(input) = stdin_data {
        let mut sin = child.stdin.take().unwrap();
        sin.write_all(input.as_bytes()).unwrap();
    }
    child.wait_with_output().unwrap()
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn e2e_version_config_settings_and_sapiens_toggle() {
    let tmp = tempdir().unwrap();

    let v = run_ph(tmp.path(), &["version"], None);
    assert!(v.status.success());
    assert!(stdout_str(&v).contains("sapiens:off"));

    assert!(run_ph(
        tmp.path(),
        &["config", "set", "llm_endpoint", "http://localhost:8000/v1"],
        None
    )
    .status
    .success());
    assert!(run_ph(
        tmp.path(),
        &["settings", "set", "llm_model", "qwen3.5:9b-mlx"],
        None
    )
    .status
    .success());

    assert!(run_ph(
        tmp.path(),
        &["sapiens", "url", "http://localhost:8787"],
        None
    )
    .status
    .success());
    let v_on = run_ph(tmp.path(), &["version"], None);
    assert!(stdout_str(&v_on).contains("sapiens:http://localhost:8787"));

    assert!(run_ph(tmp.path(), &["sapiens", "off"], None)
        .status
        .success());
    let v_off = run_ph(tmp.path(), &["version"], None);
    assert!(stdout_str(&v_off).contains("sapiens:off"));

    let settings = run_ph(tmp.path(), &["settings"], None);
    let s_out = stdout_str(&settings);
    assert!(s_out.contains("llm_endpoint:") && s_out.contains("http://localhost:8000/v1"));
    assert!(s_out.contains("llm_model:") && s_out.contains("qwen3.5:9b-mlx"));
    assert!(s_out.contains("sapiens_enabled:") && s_out.contains("off"));
    assert!(s_out.contains("sapiens_url:") && s_out.contains("http://localhost:8787"));
}

#[test]
fn e2e_setup_hook_dedup_search_show_star_and_cleanup() {
    let tmp = tempdir().unwrap();

    let setup_input = "\
http://localhost:8000/v1
sk-test-key
qwen3.5:9b-mlx

y
n
";
    let setup = run_ph(tmp.path(), &["setup"], Some(setup_input));
    assert!(setup.status.success());

    let hook_payload = r#"{"prompt":"Build pure Rust redb CLI with secret sk-abc1234567890","response":"Built PhStore with BM25","session_id":"e2e-sess-1"}"#;
    let cwd_str = tmp.path().to_str().unwrap();
    assert!(run_ph(
        tmp.path(),
        &["hook", "claude", "--workdir", cwd_str],
        Some(hook_payload)
    )
    .status
    .success());
    // Duplicate payload must be deduplicated via capture_hash
    assert!(run_ph(
        tmp.path(),
        &["hook", "claude", "--workdir", cwd_str],
        Some(hook_payload)
    )
    .status
    .success());

    let search = run_ph(tmp.path(), &["search", "--all", "--json", "redb"], None);
    assert!(search.status.success());
    let hits: Value = serde_json::from_str(&stdout_str(&search)).unwrap();
    let arr = hits.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert!(arr[0]["prompt"].as_str().unwrap().contains("[REDACTED]"));

    let show = run_ph(tmp.path(), &["show", "1", "--full"], None);
    assert!(show.status.success());
    assert!(stdout_str(&show).contains("Built PhStore with BM25"));

    assert!(run_ph(tmp.path(), &["star", "1"], None).status.success());
    let last = run_ph(tmp.path(), &["last", "--all", "5"], None);
    assert!(stdout_str(&last).contains("#1"));

    let status = run_ph(tmp.path(), &["status"], None);
    let st_out = stdout_str(&status);
    assert!(st_out.contains("interactions") && st_out.contains("1"));
    assert!(st_out.contains("starred") && st_out.contains("1"));

    // Cleanup with days=0 must preserve starred interaction #1
    let cleanup = run_ph(tmp.path(), &["cleanup", "--days", "0"], None);
    assert!(stdout_str(&cleanup).contains("Removed 0"));
}

#[test]
fn e2e_import_sessions_timeline_export_wrap_and_vacuum() {
    let tmp = tempdir().unwrap();
    let log_path = tmp.path().join("claude.jsonl");
    fs::write(
        &log_path,
        concat!(
            r#"{"role":"user","content":"Add sessions command","cwd":"/tmp/ph-e2e","sessionId":"sess-99"}"#,
            "\n",
            r#"{"role":"assistant","content":"Implemented sessions and export"}"#,
            "\n"
        ),
    )
    .unwrap();

    let log_str = log_path.to_str().unwrap();
    let imp1 = run_ph(tmp.path(), &["import", "claude", "--path", log_str], None);
    assert!(imp1.status.success());
    assert!(stdout_str(&imp1).contains("inserted=1 duplicates=0"));

    let imp2 = run_ph(tmp.path(), &["import", "claude", "--path", log_str], None);
    assert!(imp2.status.success());
    assert!(stdout_str(&imp2).contains("inserted=0 duplicates=1"));

    let sessions = run_ph(tmp.path(), &["sessions", "--all"], None);
    assert!(stdout_str(&sessions).contains("sess-99"));

    let timeline = run_ph(tmp.path(), &["timeline", "--all"], None);
    assert!(stdout_str(&timeline).contains("Add sessions command"));

    let export_json = run_ph(tmp.path(), &["export", "--all", "--format", "json"], None);
    let exported: Value = serde_json::from_str(&stdout_str(&export_json)).unwrap();
    assert_eq!(exported.as_array().unwrap().len(), 1);

    let wrap = run_ph(tmp.path(), &["wrap", "echo", "hello-e2e"], None);
    assert!(wrap.status.success());
    assert!(stdout_str(&wrap).contains("hello-e2e"));

    let vac = run_ph(tmp.path(), &["vacuum"], None);
    assert!(vac.status.success());
}

#[test]
fn e2e_memory_lifecycle_context_and_mcp_stdio() {
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    let tmp = tempdir().unwrap();

    // Mock Sapiens server capturing outbound proposal payloads
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured_thread = Arc::clone(&captured);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        while !stop_thread.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                    let mut req = String::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        match stream.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                req.push_str(&String::from_utf8_lossy(&buf[..n]));
                                if let Some(pos) = req.find("\r\n\r\n") {
                                    let len = req[..pos]
                                        .lines()
                                        .find_map(|l| {
                                            let (k, v) = l.split_once(':')?;
                                            if k.eq_ignore_ascii_case("content-length") {
                                                v.trim().parse::<usize>().ok()
                                            } else {
                                                None
                                            }
                                        })
                                        .unwrap_or(0);
                                    if req.len() - pos - 4 >= len {
                                        break;
                                    }
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    if req.starts_with("POST /v1/proposals") {
                        captured_thread.lock().unwrap().push(req);
                    }
                    let body = r#"{"status":"accepted"}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    assert!(run_ph(
        tmp.path(),
        &[
            "memory",
            "add",
            "--project",
            "e2eproj",
            "--kind",
            "arch",
            "redb replaces sqlite cleanly"
        ],
        None
    )
    .status
    .success());

    assert!(run_ph(
        tmp.path(),
        &[
            "memory",
            "add",
            "--project",
            "e2eproj",
            "--sensitivity",
            "sensitive",
            "top secret token value"
        ],
        None
    )
    .status
    .success());

    let ctx = run_ph(
        tmp.path(),
        &["context", "--project", "e2eproj", "redb"],
        None,
    );
    let ctx_str = stdout_str(&ctx);
    assert!(ctx_str.contains("redb replaces sqlite cleanly"));
    assert!(!ctx_str.contains("top secret token value"));

    let mem_show = run_ph(tmp.path(), &["memory", "show", "1"], None);
    assert!(stdout_str(&mem_show).contains("redb replaces sqlite cleanly"));

    // Credential in a saved memory must be redacted locally and before remote propose
    let base_url = format!("http://{}", addr);
    let cli_secret = "sk-proj-cliSecretValue1234567890";
    let cli_credential = "cli note with key sk-proj-cliSecretValue1234567890 for e2eproj";
    assert!(run_ph(tmp.path(), &["sapiens", "url", &base_url], None)
        .status
        .success());
    let cred_add = run_ph(
        tmp.path(),
        &["memory", "add", "--project", "e2eproj", cli_credential],
        None,
    );
    assert!(cred_add.status.success());
    assert!(stdout_str(&cred_add).contains("sync=synced"));

    let mem_list = run_ph(
        tmp.path(),
        &["memory", "list", "--project", "e2eproj"],
        None,
    );
    let mem_list_out = stdout_str(&mem_list);
    assert!(mem_list_out.contains("[REDACTED]"));
    assert!(mem_list_out.contains("redb replaces sqlite cleanly"));
    assert!(mem_list_out.contains("cli note with key"));
    assert!(!mem_list_out.contains(cli_secret));

    let cred_show = run_ph(tmp.path(), &["memory", "show", "3"], None);
    let cred_show_out = stdout_str(&cred_show);
    assert!(cred_show_out.contains("[REDACTED]"));
    assert!(cred_show_out.contains("cli note with key"));
    assert!(!cred_show_out.contains(cli_secret));

    let ctx_all = run_ph(tmp.path(), &["context", "--project", "e2eproj"], None);
    let ctx_all_out = stdout_str(&ctx_all);
    assert!(ctx_all_out.contains("[REDACTED]"));
    assert!(ctx_all_out.contains("redb replaces sqlite cleanly"));
    assert!(ctx_all_out.contains("cli note with key"));
    assert!(!ctx_all_out.contains(cli_secret));

    assert!(run_ph(tmp.path(), &["memory", "forget", "1"], None)
        .status
        .success());
    assert!(run_ph(tmp.path(), &["memory", "restore", "1"], None)
        .status
        .success());

    // MCP stdio 5-tool verification
    let mcp_input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"save_memory","arguments":{"content":"mcp saved fact","project":"e2eproj"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"search_memories","arguments":{"query":"mcp","project":"e2eproj"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"get_project_context","arguments":{"project":"e2eproj"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"save_memory","arguments":{"content":"mcp saved credential note sk-proj-mcpSecretValue1234567890","project":"e2eproj"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"search_memories","arguments":{"query":"credential","project":"e2eproj"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"save_memory","arguments":{"content":"mcp sensitive note never sync","project":"e2eproj","sensitivity":"sensitive"}}}"#,
        "\n"
    );
    let mcp = run_ph(tmp.path(), &["mcp"], Some(mcp_input));
    assert!(mcp.status.success());
    let mcp_out = stdout_str(&mcp);
    let lines: Vec<&str> = mcp_out.lines().collect();
    assert_eq!(lines.len(), 8);

    let list_resp: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(list_resp["result"]["tools"].as_array().unwrap().len(), 5);

    let ctx_resp: Value = serde_json::from_str(lines[4]).unwrap();
    let ctx_text = ctx_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(ctx_text.contains("mcp saved fact"));
    assert!(ctx_text.contains("[REDACTED]"));
    assert!(!ctx_text.contains(cli_secret));

    let mcp_secret = "sk-proj-mcpSecretValue1234567890";
    let save_resp: Value = serde_json::from_str(lines[5]).unwrap();
    let save_text = save_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(save_text.contains("[REDACTED]"));
    assert!(save_text.contains("mcp saved credential note"));
    assert!(!save_text.contains(mcp_secret));

    let search_resp: Value = serde_json::from_str(lines[6]).unwrap();
    let search_text = search_resp["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(search_text.contains("[REDACTED]"));
    assert!(search_text.contains("mcp saved credential note"));
    assert!(!search_text.contains(mcp_secret));
    let search_page: Value = serde_json::from_str(search_text).unwrap();
    assert!(!search_page["items"].as_array().unwrap().is_empty());
    assert!(search_page["total_scanned"].as_u64().unwrap() >= 1);
    assert!(!search_page["truncated"].as_bool().unwrap());
    assert!(search_page["next_offset"].is_null());

    // Sensitive MCP memory must stay local and never reach /v1/proposals
    let sens_resp: Value = serde_json::from_str(lines[7]).unwrap();
    let sens_text = sens_resp["result"]["content"][0]["text"].as_str().unwrap();
    let sens_rec: Value = serde_json::from_str(sens_text).unwrap();
    assert_eq!(sens_rec["hub_sync_status"].as_str().unwrap(), "local");
    assert_eq!(sens_rec["sensitivity"].as_str().unwrap(), "sensitive");

    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
    let proposals = captured.lock().unwrap();
    assert!(proposals.len() >= 2, "expected two propose payloads");
    let all_proposals = proposals.join("\n");
    assert!(all_proposals.contains("[REDACTED]"));
    assert!(all_proposals.contains("cli note with key"));
    assert!(all_proposals.contains("mcp saved credential note"));
    assert!(!all_proposals.contains(cli_secret));
    assert!(!all_proposals.contains(mcp_secret));
    assert!(!all_proposals.contains("mcp sensitive note never sync"));

    assert!(run_ph(tmp.path(), &["memory", "undo", "1"], None)
        .status
        .success());
}

#[test]
fn e2e_bare_guide_doctor_and_setup_hook_targets() {
    let tmp = tempdir().unwrap();

    let bare = run_ph(tmp.path(), &[], None);
    assert!(bare.status.success());
    assert!(stdout_str(&bare).contains("Quick workflow:"));

    let doctor = run_ph(tmp.path(), &["doctor"], None);
    assert!(doctor.status.success());
    let doc_out = stdout_str(&doctor);
    assert!(doc_out.contains("redb store ok"));
    assert!(doc_out.contains("sapiens: unconfigured"));

    let host = tempdir().unwrap();
    let setup_env = [("PH_SETUP_HOME", host.path().to_str().unwrap())];
    let setup_all = run_ph_with_env(tmp.path(), &["setup", "all"], None, &setup_env);
    assert!(setup_all.status.success());
    let all_out = stdout_str(&setup_all);
    for tool in ["claude", "codex", "gemini", "agy", "opencode"] {
        assert!(all_out.contains(tool), "missing tool {}", tool);
    }

    assert_setup_installs_hooks_and_is_idempotent();
}

fn assert_setup_installs_hooks_and_is_idempotent() {
    let tmp = tempdir().unwrap();
    let host = tempdir().unwrap();
    let env = [("PH_SETUP_HOME", host.path().to_str().unwrap())];

    let claude_script = host.path().join(".claude/ph-hook.sh");
    let claude_cfg = host.path().join(".claude/settings.json");
    fs::create_dir_all(claude_cfg.parent().unwrap()).unwrap();
    fs::write(
        &claude_cfg,
        r#"{"theme":"dark","hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo user-hook"}]}]}}"#,
    )
    .unwrap();

    let dry = run_ph_with_env(tmp.path(), &["setup", "claude", "--dry-run"], None, &env);
    assert!(dry.status.success());
    let dry_out = stdout_str(&dry);
    assert!(dry_out.contains("would install hook script"));
    assert!(dry_out.contains("would register Stop hook"));
    assert!(!claude_script.exists());

    let first = run_ph_with_env(tmp.path(), &["setup", "claude"], None, &env);
    assert!(first.status.success());
    let first_out = stdout_str(&first);
    assert!(first_out.contains("installed hook script"));
    assert!(first_out.contains("registered Stop hook"));
    assert!(claude_script.is_file());
    assert!(fs::read_to_string(&claude_script)
        .unwrap()
        .contains("ph hook claude"));

    let cfg: Value = serde_json::from_str(&fs::read_to_string(&claude_cfg).unwrap()).unwrap();
    assert_eq!(cfg["theme"], "dark");
    let stop = cfg["hooks"]["Stop"].as_array().unwrap();
    assert_eq!(stop.len(), 2);
    assert_eq!(stop[0]["hooks"][0]["command"], "echo user-hook");
    assert_eq!(stop[1]["hooks"][0]["name"], "ph-claude");
    assert!(stop[1]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .contains("ph-hook.sh"));

    let second = run_ph_with_env(tmp.path(), &["setup", "claude"], None, &env);
    assert!(second.status.success());
    assert!(stdout_str(&second).contains("unchanged"));
    let cfg2: Value = serde_json::from_str(&fs::read_to_string(&claude_cfg).unwrap()).unwrap();
    assert_eq!(cfg2["hooks"]["Stop"].as_array().unwrap().len(), 2);

    let all = run_ph_with_env(tmp.path(), &["setup", "all"], None, &env);
    assert!(all.status.success());
    for (tool, script_rel, config_rel) in [
        ("codex", ".codex/ph-hook.sh", Some(".codex/hooks.json")),
        (
            "gemini",
            ".gemini/ph-hook.sh",
            Some(".gemini/settings.json"),
        ),
        ("agy", ".agy/ph-hook.sh", Some(".agy/settings.json")),
        ("opencode", ".config/opencode/plugins/ph-plugin.ts", None),
    ] {
        let script = host.path().join(script_rel);
        let marker = format!("ph hook {}", tool);
        assert!(script.is_file(), "missing installed script {}", script_rel);
        assert!(
            fs::read_to_string(&script).unwrap().contains(&marker),
            "missing {} in {}",
            marker,
            script_rel
        );
        if let Some(config_rel) = config_rel {
            let host_cfg: Value =
                serde_json::from_str(&fs::read_to_string(host.path().join(config_rel)).unwrap())
                    .unwrap();
            let name = format!("ph-{}", tool);
            assert!(
                serde_json::to_string(&host_cfg["hooks"])
                    .unwrap()
                    .contains(&name),
                "missing {} in {}",
                name,
                config_rel
            );
        }
    }

    let all_again = run_ph_with_env(tmp.path(), &["setup", "all"], None, &env);
    assert!(all_again.status.success());
    assert!(stdout_str(&all_again)
        .lines()
        .all(|l| l.contains("unchanged")));
}

#[test]
fn e2e_search_tool_project_filters_star_toggle_and_export_md_file() {
    let tmp = tempdir().unwrap();

    let p1 = r#"{"prompt":"Rust cargo build","response":"Compiled","cwd":"/tmp/proj-a","session_id":"sa"}"#;
    let p2 =
        r#"{"prompt":"Rust cargo test","response":"Tested","cwd":"/tmp/proj-b","session_id":"sb"}"#;
    assert!(run_ph(tmp.path(), &["hook", "claude"], Some(p1))
        .status
        .success());
    assert!(run_ph(tmp.path(), &["hook", "codex"], Some(p2))
        .status
        .success());

    let by_tool = run_ph(
        tmp.path(),
        &["search", "--all", "--tool", "codex", "cargo"],
        None,
    );
    let tool_out = stdout_str(&by_tool);
    assert!(tool_out.contains("#2"));
    assert!(!tool_out.contains("#1"));

    let by_proj = run_ph(
        tmp.path(),
        &["search", "--project", "proj-a", "cargo"],
        None,
    );
    let proj_out = stdout_str(&by_proj);
    assert!(proj_out.contains("#1"));
    assert!(!proj_out.contains("#2"));

    // Toggle star on then off
    assert!(stdout_str(&run_ph(tmp.path(), &["star", "1"], None)).contains("Starred #1"));
    assert!(stdout_str(&run_ph(tmp.path(), &["star", "1"], None)).contains("Unstarred #1"));

    let md_path = tmp.path().join("export.md");
    let exp = run_ph(
        tmp.path(),
        &[
            "export",
            "--all",
            "--format",
            "md",
            "--out",
            md_path.to_str().unwrap(),
        ],
        None,
    );
    assert!(exp.status.success());
    let md_body = fs::read_to_string(&md_path).unwrap();
    assert!(md_body.contains("# PH Export"));
    assert!(md_body.contains("Rust cargo build"));
    assert!(md_body.contains("Rust cargo test"));
}

#[test]
fn e2e_sapiens_offline_queues_pending_and_handles_missing_ids() {
    let tmp = tempdir().unwrap();

    // Point Sapiens to an unused local port so network call fails fast -> pending queue
    assert!(run_ph(
        tmp.path(),
        &["sapiens", "url", "http://127.0.0.1:59999"],
        None
    )
    .status
    .success());

    let add = run_ph(
        tmp.path(),
        &["memory", "add", "--project", "offline", "queued fact"],
        None,
    );
    assert!(add.status.success());
    assert!(stdout_str(&add).contains("sync=pending"));

    let status = run_ph(tmp.path(), &["status"], None);
    let st_out = stdout_str(&status);
    assert!(st_out.contains("pending_sapiens_sync") && st_out.contains("1"));

    let sap_test = run_ph(tmp.path(), &["sapiens", "test"], None);
    assert!(!sap_test.status.success());

    let missing_show = run_ph(tmp.path(), &["show", "999"], None);
    assert!(!missing_show.status.success());

    let missing_mem = run_ph(tmp.path(), &["memory", "show", "999"], None);
    assert!(!missing_mem.status.success());
}

#[test]
fn e2e_mcp_errors_notifications_and_interaction_lookup() {
    let tmp = tempdir().unwrap();
    let payload =
        r#"{"prompt":"MCP lookup prompt","response":"MCP lookup response","cwd":"/tmp/mcp-proj"}"#;
    assert!(run_ph(tmp.path(), &["hook", "claude"], Some(payload))
        .status
        .success());

    let mcp_input = concat!(
        "{invalid json\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":10,"method":"unknown/method","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"get_interaction","arguments":{"id":1}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"search_history","arguments":{"query":"lookup"}}}"#,
        "\n"
    );

    let mcp = run_ph(tmp.path(), &["mcp"], Some(mcp_input));
    assert!(mcp.status.success());
    let out = stdout_str(&mcp);
    let lines: Vec<&str> = out.lines().collect();
    // Notification produces no output -> 5 responses for 6 input lines
    assert_eq!(lines.len(), 5);

    let parse_err: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(parse_err["error"]["code"], -32700);

    let method_err: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(method_err["error"]["code"], -32601);

    let tool_err: Value = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(tool_err["result"]["isError"], true);

    let get_ok: Value = serde_json::from_str(lines[3]).unwrap();
    assert!(get_ok["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("MCP lookup response"));

    let search_ok: Value = serde_json::from_str(lines[4]).unwrap();
    assert!(search_ok["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("MCP lookup prompt"));
}

#[test]
fn e2e_ph_db_env_override_and_external_wrap() {
    let tmp = tempdir().unwrap();
    let custom_db = tmp.path().join("custom-dir/my.redb");

    let mut cmd = Command::new(ph_bin());
    cmd.args(["echo", "external-wrap-ok"])
        .env("PH_HOME", tmp.path())
        .env("PH_DB", &custom_db)
        .env("NO_COLOR", "1");
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("external-wrap-ok"));
    assert!(custom_db.exists());
}

#[test]
fn e2e_remote_push_analyze_and_semantic_search_with_mock_servers() {
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    let tmp = tempdir().unwrap();
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let captured_srv = Arc::clone(&captured);

    // Start combined mock HTTP server handling both OpenAI-compatible AI and Sapiens endpoints
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        // Expect: models, analyze, analyze --save propose, embed-all, search --semantic,
        // remote status (/live), remote push (pending memory + starred summary)
        for _ in 0..8 {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req = String::new();
                let mut buf = [0u8; 4096];
                loop {
                    match stream.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            req.push_str(&String::from_utf8_lossy(&buf[..n]));
                            if let Some(pos) = req.find("\r\n\r\n") {
                                let len = req[..pos]
                                    .lines()
                                    .find_map(|l| {
                                        let (k, v) = l.split_once(':')?;
                                        if k.eq_ignore_ascii_case("content-length") {
                                            v.trim().parse::<usize>().ok()
                                        } else {
                                            None
                                        }
                                    })
                                    .unwrap_or(0);
                                if req.len() - pos - 4 >= len {
                                    break;
                                }
                            }
                        }
                        Err(_) => break,
                    }
                }
                let body = if req.starts_with("GET /v1/models") {
                    r#"{"data":[{"id":"mock-model"}]}"#
                } else if req.starts_with("POST /v1/chat/completions") {
                    r#"{"choices":[{"message":{"content":"{\"summary\":\"Refactored DB\",\"tags\":[\"db\"],\"memory_candidate\":\"Use redb\"}"}}]}"#
                } else if req.starts_with("POST /v1/embeddings") {
                    r#"{"data":[{"embedding":[0.6,0.8]}]}"#
                } else if req.starts_with("GET /live") {
                    r#"{"ok":true}"#
                } else {
                    r#"{"status":"accepted"}"#
                };
                captured_srv.lock().unwrap().push(req);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        }
    });

    let base_url = format!("http://{}", addr);
    let ai_url = format!("{}/v1", base_url);
    assert!(
        run_ph(tmp.path(), &["config", "set", "endpoint", &ai_url], None)
            .status
            .success()
    );
    assert!(run_ph(tmp.path(), &["sapiens", "url", &base_url], None)
        .status
        .success());
    let sap_token = "sapiens-bearer-token-e2e";
    let env_auth = [("PH_SAPIENS_TOKEN", sap_token)];

    let hook_secret = "sk-proj-e2eRemotePushSecret1234567890";
    let payload = format!(
        r#"{{"prompt":"Refactor storage with {}","response":"Moved to redb","cwd":"/tmp/e2e-rem"}}"#,
        hook_secret
    );
    assert!(run_ph(tmp.path(), &["hook", "claude"], Some(&payload))
        .status
        .success());
    assert!(run_ph(tmp.path(), &["star", "1"], None).status.success());

    // Queue a pending memory while Sapiens is unreachable so remote push sends both
    // the pending memory and the starred interaction summary.
    let dead = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://{}", dead.local_addr().unwrap());
    drop(dead);
    assert!(run_ph(tmp.path(), &["sapiens", "url", &dead_url], None)
        .status
        .success());
    let mem_secret = "ghp_e2eRemotePendingMemorySecret123";
    let mem_text = format!("pending memory uses {}", mem_secret);
    let add = run_ph_with_env(
        tmp.path(),
        &["memory", "add", "--project", "e2e-rem", &mem_text],
        None,
        &env_auth,
    );
    assert!(add.status.success());
    assert!(stdout_str(&add).contains("sync=pending"));
    assert!(run_ph(tmp.path(), &["sapiens", "url", &base_url], None)
        .status
        .success());

    let models = run_ph(tmp.path(), &["models"], None);
    assert!(stdout_str(&models).contains("mock-model"));

    let analyze = run_ph_with_env(tmp.path(), &["analyze", "1", "--save"], None, &env_auth);
    assert!(analyze.status.success());
    assert!(stdout_str(&analyze).contains("Refactored DB"));

    let emb = run_ph(tmp.path(), &["embed-all", "--all"], None);
    assert!(stdout_str(&emb).contains("Embedded 1 interactions."));

    let sem = run_ph(
        tmp.path(),
        &["search", "--all", "--semantic", "storage"],
        None,
    );
    assert!(stdout_str(&sem).contains("#1"));

    let rem_status = run_ph(tmp.path(), &["remote", "status"], None);
    assert!(stdout_str(&rem_status).contains("online"));
    assert!(stdout_str(&rem_status).contains("unsynced_starred_interactions=1"));

    let rem_push = run_ph_with_env(tmp.path(), &["remote", "push", "--all"], None, &env_auth);
    assert!(stdout_str(&rem_push).contains("memories=1"));
    assert!(stdout_str(&rem_push).contains("starred_interactions=1"));

    let _ = handle.join();
    let requests = captured.lock().unwrap();
    let proposals: Vec<&str> = requests
        .iter()
        .filter(|r| r.starts_with("POST /v1/proposals"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        proposals.len(),
        3,
        "expected analyze candidate plus pending memory and starred interaction summary pushes"
    );
    for secret in [hook_secret, mem_secret] {
        for req in requests.iter() {
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            assert!(
                !body.contains(secret),
                "raw secret leaked in outgoing Sapiens body: {}",
                body
            );
        }
    }
    let bodies = proposals
        .iter()
        .map(|r| r.split("\r\n\r\n").nth(1).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(bodies.contains("[REDACTED]"));
    assert!(bodies.contains("pending memory uses"));
    assert!(bodies.contains("Refactor storage with"));
    let auth_header = format!("authorization: bearer {}", sap_token);
    let authed: Vec<&str> = requests
        .iter()
        .filter(|r| r.to_ascii_lowercase().contains(&auth_header))
        .map(String::as_str)
        .collect();
    assert_eq!(
        authed.len(),
        3,
        "bearer auth must stay intact on proposal pushes"
    );
}

#[test]
fn e2e_paging_beyond_legacy_caps() {
    use ph::db::PhStore;

    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("ph.redb");
    let workdir = tmp.path().to_str().unwrap();
    {
        let store = PhStore::open(&db_path).unwrap();
        for i in 0..1005 {
            store
                .add_memory(
                    "pagproj",
                    "project",
                    "note",
                    "normal",
                    &format!("memory item {:04} pagingtoken", i),
                    None,
                    "local",
                )
                .unwrap();
        }
        for i in 0..2005 {
            store
                .record_interaction(
                    "claude",
                    "pagproj",
                    workdir,
                    &format!("paging interaction {:04}", i),
                    "ok",
                    Some(&format!("sess-{:04}", i)),
                )
                .unwrap();
        }
    }

    // ph memory list: explicit --limit/--offset plus stderr truncation notice.
    let list_head = run_ph(
        tmp.path(),
        &["memory", "list", "--project", "pagproj", "--limit", "1000"],
        None,
    );
    assert!(list_head.status.success());
    assert_eq!(stdout_str(&list_head).lines().count(), 1000);
    let list_err = String::from_utf8_lossy(&list_head.stderr);
    assert!(list_err.contains("Truncated"));
    assert!(list_err.contains("--offset 1000"));

    let list_tail = run_ph(
        tmp.path(),
        &[
            "memory",
            "list",
            "--project",
            "pagproj",
            "--limit",
            "1000",
            "--offset",
            "1000",
        ],
        None,
    );
    assert!(list_tail.status.success());
    assert_eq!(stdout_str(&list_tail).lines().count(), 5);
    assert!(!String::from_utf8_lossy(&list_tail.stderr).contains("Truncated"));

    // ph memory search: paginated past the legacy 1000 cap.
    let search_head = run_ph(
        tmp.path(),
        &[
            "memory",
            "search",
            "--project",
            "pagproj",
            "--limit",
            "1000",
            "pagingtoken",
        ],
        None,
    );
    assert!(search_head.status.success());
    assert_eq!(stdout_str(&search_head).lines().count(), 1000);
    assert!(String::from_utf8_lossy(&search_head.stderr).contains("--offset 1000"));

    let search_tail = run_ph(
        tmp.path(),
        &[
            "memory",
            "search",
            "--project",
            "pagproj",
            "--limit",
            "1000",
            "--offset",
            "1000",
            "pagingtoken",
        ],
        None,
    );
    assert!(search_tail.status.success());
    assert_eq!(stdout_str(&search_tail).lines().count(), 5);
    assert!(!String::from_utf8_lossy(&search_tail.stderr).contains("Truncated"));

    // ph sessions: paginated past the legacy 2000 cap.
    let sessions_head = run_ph(tmp.path(), &["sessions", "--all", "--limit", "2000"], None);
    assert!(sessions_head.status.success());
    assert_eq!(stdout_str(&sessions_head).lines().count(), 2000);
    assert!(String::from_utf8_lossy(&sessions_head.stderr).contains("--offset 2000"));

    let sessions_tail = run_ph(
        tmp.path(),
        &["sessions", "--all", "--limit", "2000", "--offset", "2000"],
        None,
    );
    assert!(sessions_tail.status.success());
    assert_eq!(stdout_str(&sessions_tail).lines().count(), 5);
    assert!(!String::from_utf8_lossy(&sessions_tail.stderr).contains("Truncated"));

    // MCP search_memories: optional offset, explicit truncation metadata, isError behavior.
    let mcp_input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_memories","arguments":{"query":"pagingtoken","project":"pagproj","limit":1000}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_memories","arguments":{"query":"pagingtoken","project":"pagproj","limit":1000,"offset":1000}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nonexistent_tool","arguments":{}}}"#,
        "\n"
    );
    let mcp = run_ph(tmp.path(), &["mcp"], Some(mcp_input));
    assert!(mcp.status.success());
    let mcp_out = stdout_str(&mcp);
    let lines: Vec<&str> = mcp_out.lines().collect();
    assert_eq!(lines.len(), 4);

    let list_resp: Value = serde_json::from_str(lines[0]).unwrap();
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    let mem_tool = tools
        .iter()
        .find(|t| t["name"] == "search_memories")
        .unwrap();
    assert!(mem_tool["inputSchema"]["properties"]["offset"].is_object());

    let first_page: Value = serde_json::from_str(lines[1]).unwrap();
    let first_text = first_page["result"]["content"][0]["text"].as_str().unwrap();
    let first: Value = serde_json::from_str(first_text).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 1000);
    assert_eq!(first["total_scanned"], 1005);
    assert_eq!(first["truncated"], true);
    assert_eq!(first["next_offset"], 1000);

    let second_page: Value = serde_json::from_str(lines[2]).unwrap();
    let second_text = second_page["result"]["content"][0]["text"]
        .as_str()
        .unwrap();
    let second: Value = serde_json::from_str(second_text).unwrap();
    assert_eq!(second["items"].as_array().unwrap().len(), 5);
    assert_eq!(second["total_scanned"], 1005);
    assert_eq!(second["truncated"], false);
    assert!(second["next_offset"].is_null());

    let err_resp: Value = serde_json::from_str(lines[3]).unwrap();
    assert_eq!(err_resp["result"]["isError"], true);
}
