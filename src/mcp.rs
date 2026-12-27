use crate::config::{resolve_redact_secrets, resolve_sapiens_url, PhConfig};
use crate::context::build_project_context;
use crate::db::{redact_secrets, PhStore};
use crate::sapiens;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub async fn run_mcp_stdio(
    store: &PhStore,
    cfg: &PhConfig,
    default_project: &str,
) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {}", e) }
                });
                writeln!(out, "{}", err_resp).map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications have no id and expect no response.
        if id.is_none() || method.starts_with("notifications/") {
            continue;
        }
        let req_id = id.unwrap_or(Value::Null);

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "ph",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "tools": [
                        {
                            "name": "search_history",
                            "description": "Search captured AI coding interactions using full-text BM25 search.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "query": { "type": "string" },
                                    "project": { "type": "string" },
                                    "tool": { "type": "string" },
                                    "limit": { "type": "integer" }
                                },
                                "required": ["query"]
                            }
                        },
                        {
                            "name": "get_interaction",
                            "description": "Retrieve a specific interaction by ID.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "id": { "type": "integer" }
                                },
                                "required": ["id"]
                            }
                        },
                        {
                            "name": "get_project_context",
                            "description": "Retrieve combined local memories, Sapiens shared memories, and recent project interactions.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "project": { "type": "string" },
                                    "query": { "type": "string" },
                                    "budget": { "type": "integer" }
                                }
                            }
                        },
                        {
                            "name": "search_memories",
                            "description": "Search durable project/work memories.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "query": { "type": "string" },
                                    "project": { "type": "string" },
                                    "limit": { "type": "integer" },
                                    "offset": { "type": "integer" }
                                },
                                "required": ["query"]
                            }
                        },
                        {
                            "name": "save_memory",
                            "description": "Save a durable memory locally and optionally sync to Sapiens.",
                            "inputSchema": {
                                "type": "object",
                                "properties": {
                                    "content": { "type": "string" },
                                    "project": { "type": "string" },
                                    "kind": { "type": "string" },
                                    "scope": { "type": "string" },
                                    "sensitivity": { "type": "string", "default": "normal" }
                                },
                                "required": ["content"]
                            }
                        }
                    ]
                }
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let result = handle_tool_call(store, cfg, default_project, tool_name, &args).await;
                match result {
                    Ok(text) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }]
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": e }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Method not found: {}", method) }
            }),
        };

        writeln!(out, "{}", resp).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

async fn handle_tool_call(
    store: &PhStore,
    cfg: &PhConfig,
    default_project: &str,
    tool_name: &str,
    args: &Value,
) -> Result<String, String> {
    match tool_name {
        "search_history" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let project = args.get("project").and_then(|v| v.as_str());
            let tool = args.get("tool").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let hits = store.search_interactions(query, project, tool, limit)?;
            serde_json::to_string_pretty(&hits).map_err(|e| e.to_string())
        }
        "get_interaction" => {
            let id = args
                .get("id")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| "Missing `id`".to_string())?;
            let item = store
                .get_interaction(id)?
                .ok_or_else(|| format!("Interaction #{} not found", id))?;
            serde_json::to_string_pretty(&item).map_err(|e| e.to_string())
        }
        "get_project_context" => {
            let project = args
                .get("project")
                .and_then(|v| v.as_str())
                .unwrap_or(default_project);
            let query = args.get("query").and_then(|v| v.as_str());
            let budget = args.get("budget").and_then(|v| v.as_u64()).unwrap_or(4000) as usize;
            let bundle = build_project_context(store, cfg, project, query, budget).await?;
            Ok(bundle.formatted)
        }
        "search_memories" => {
            let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let project = args.get("project").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let page = store.search_memories_page(query, project, offset, limit)?;
            let payload = json!({
                "items": page.items,
                "total_scanned": page.total_scanned,
                "truncated": page.truncated,
                "next_offset": page.next_offset,
            });
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
        }
        "save_memory" => {
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Missing `content`".to_string())?;
            let content = if resolve_redact_secrets(cfg) {
                redact_secrets(content)
            } else {
                content.to_string()
            };
            let project = args
                .get("project")
                .and_then(|v| v.as_str())
                .unwrap_or(default_project);
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("note");
            let scope = args
                .get("scope")
                .and_then(|v| v.as_str())
                .unwrap_or("project");
            let sensitivity = args
                .get("sensitivity")
                .and_then(|v| v.as_str())
                .unwrap_or("normal");
            let sync_status = if cfg.sapiens_auto_sync
                && sensitivity != "sensitive"
                && resolve_sapiens_url(cfg).is_some()
            {
                match sapiens::propose_memory(cfg, &content, Some(scope)).await {
                    Ok(_) => "synced",
                    Err(_) => "pending",
                }
            } else {
                "local"
            };
            let rec = store.add_memory(
                project,
                scope,
                kind,
                sensitivity,
                &content,
                None,
                sync_status,
            )?;
            serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown MCP tool: {}", other)),
    }
}
