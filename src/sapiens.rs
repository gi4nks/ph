use crate::config::{resolve_sapiens_scope, resolve_sapiens_token, resolve_sapiens_url, PhConfig};
use serde_json::{json, Value};
use std::time::Duration;

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub async fn health_check(cfg: &PhConfig) -> Result<String, String> {
    let base = resolve_sapiens_url(cfg)
        .ok_or_else(|| "Sapiens URL not configured (use `ph sapiens url <url>`)".to_string())?;
    let url = format!("{}/live", base);
    let resp = client()
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Sapiens request failed: {}", e))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(format!("HTTP {} {}", status.as_u16(), body.trim()))
    } else {
        Err(format!("HTTP {}: {}", status.as_u16(), body.trim()))
    }
}

async fn send_json(
    cfg: &PhConfig,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let base = resolve_sapiens_url(cfg)
        .ok_or_else(|| "Sapiens URL not configured (use `ph sapiens url <url>`)".to_string())?;
    let url = format!("{}{}", base, path);
    let mut req = client().request(method, &url);
    if let Some(payload) = body {
        req = req.json(&payload);
    }
    if let Some(tok) = resolve_sapiens_token(cfg) {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Sapiens request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("Sapiens HTTP {}: {}", status.as_u16(), text));
    }
    resp.json::<Value>()
        .await
        .map_err(|e| format!("Invalid Sapiens JSON: {}", e))
}

pub async fn search_memories(
    cfg: &PhConfig,
    query: &str,
    limit: usize,
) -> Result<Vec<String>, String> {
    let val = send_json(
        cfg,
        reqwest::Method::POST,
        "/v1/memories/search",
        Some(json!({
            "query": query,
            "scope": resolve_sapiens_scope(cfg),
            "limit": limit
        })),
    )
    .await?;

    let mut items = Vec::new();
    let arr = val
        .get("results")
        .or_else(|| val.get("memories"))
        .or_else(|| val.get("items"))
        .and_then(|v| v.as_array());
    if let Some(list) = arr {
        for entry in list {
            let text = entry
                .get("content")
                .or_else(|| entry.get("text"))
                .or_else(|| entry.get("summary"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(t) = text {
                items.push(t.to_string());
            }
        }
    }
    Ok(items)
}

pub async fn propose_memory(
    cfg: &PhConfig,
    text: &str,
    scope: Option<&str>,
) -> Result<Value, String> {
    let eff_scope = scope
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| resolve_sapiens_scope(cfg));
    send_json(
        cfg,
        reqwest::Method::POST,
        "/v1/proposals",
        Some(json!({
            "text": text,
            "scope": eff_scope,
        })),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_scope_default_and_override() {
        let mut cfg = PhConfig::default();
        assert_eq!(resolve_sapiens_scope(&cfg), "personal");
        cfg.sapiens_scope = Some("work".into());
        assert_eq!(resolve_sapiens_scope(&cfg), "work");
    }

    #[tokio::test]
    async fn performs_health_search_and_propose_against_mock_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let body = if req.starts_with("GET /live") {
                        r#"{"ok":true}"#
                    } else if req.starts_with("POST /v1/memories/search") {
                        r#"{"results":[{"content":"Sapiens shared fact"}]}"#
                    } else {
                        r#"{"id":"prop-1","status":"accepted"}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let cfg = PhConfig {
            sapiens_enabled: true,
            sapiens_url: Some(format!("http://{}", addr)),
            sapiens_token: Some("tok-1".into()),
            ..Default::default()
        };

        let live = health_check(&cfg).await.unwrap();
        assert!(live.contains("200"));

        let hits = search_memories(&cfg, "fact", 5).await.unwrap();
        assert_eq!(hits, vec!["Sapiens shared fact"]);

        let prop = propose_memory(&cfg, "New decision", Some("work"))
            .await
            .unwrap();
        assert_eq!(prop["id"], "prop-1");

        let _ = handle.join();
    }
}
