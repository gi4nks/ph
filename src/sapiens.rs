use crate::config::{
    join_url, percent_encode_path_segment, percent_encode_query_component, resolve_redact_secrets,
    resolve_sapiens_scope, resolve_sapiens_token, resolve_sapiens_url, PhConfig,
};
use crate::db::redact_secrets;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CanonicalFactSummary {
    pub key: String,
    pub value: String,
    pub revision: u64,
}

const SAPIENS_RETRY_ATTEMPTS: usize = 3;
const SAPIENS_RETRY_BASE_MS: u64 = 50;

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

// Bounded exponential backoff for transient server errors (5xx) and request timeouts.
async fn send_with_retry(
    mut build: impl FnMut() -> reqwest::RequestBuilder,
) -> Result<reqwest::Response, String> {
    let mut last_err = String::new();
    for attempt in 0..SAPIENS_RETRY_ATTEMPTS {
        match build().send().await {
            Ok(resp) if resp.status().is_server_error() => {
                let status = resp.status().as_u16();
                let text = resp.text().await.unwrap_or_default();
                last_err = format!("Sapiens HTTP {}: {}", status, text.trim());
            }
            Ok(resp) => return Ok(resp),
            Err(e) if e.is_timeout() => {
                last_err = format!("Sapiens request failed: {}", e);
            }
            Err(e) => return Err(format!("Sapiens request failed: {}", e)),
        }
        if attempt + 1 < SAPIENS_RETRY_ATTEMPTS {
            tokio::time::sleep(Duration::from_millis(
                SAPIENS_RETRY_BASE_MS * (1u64 << attempt),
            ))
            .await;
        }
    }
    Err(last_err)
}

pub async fn health_check(cfg: &PhConfig) -> Result<String, String> {
    let base = resolve_sapiens_url(cfg)
        .ok_or_else(|| "Sapiens URL not configured (use `ph sapiens url <url>`)".to_string())?;
    let url = join_url(&base, "/live");
    let http = client();
    let resp = send_with_retry(|| http.get(&url)).await?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        Ok(format!("HTTP {} {}", status.as_u16(), body.trim()))
    } else {
        Err(format!("HTTP {}: {}", status.as_u16(), body.trim()))
    }
}

fn redact_json_values(val: Value) -> Value {
    match val {
        Value::String(s) => Value::String(redact_secrets(&s)),
        Value::Array(items) => Value::Array(items.into_iter().map(redact_json_values).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, redact_json_values(v)))
                .collect(),
        ),
        other => other,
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
    let url = join_url(&base, path);
    let payload = body.map(|payload| {
        if resolve_redact_secrets(cfg) {
            redact_json_values(payload)
        } else {
            payload
        }
    });
    let token = resolve_sapiens_token(cfg);
    let http = client();
    let resp = send_with_retry(|| {
        let mut req = http.request(method.clone(), &url);
        if let Some(payload) = &payload {
            req = req.json(payload);
        }
        if let Some(tok) = &token {
            req = req.bearer_auth(tok);
        }
        req
    })
    .await?;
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
    let safe_text = if resolve_redact_secrets(cfg) {
        redact_secrets(text)
    } else {
        text.to_string()
    };
    send_json(
        cfg,
        reqwest::Method::POST,
        "/v1/proposals",
        Some(json!({
            "text": safe_text,
            "scope": eff_scope,
        })),
    )
    .await
}

pub async fn get_canonical_facts(
    cfg: &PhConfig,
    keys: Option<&[String]>,
) -> Result<(Vec<CanonicalFactSummary>, Vec<String>), String> {
    let scope = percent_encode_query_component(&resolve_sapiens_scope(cfg));
    let mut path = format!("/v1/facts/canonical?scope={}", scope);
    if let Some(k) = keys {
        if !k.is_empty() {
            let encoded_keys = k
                .iter()
                .map(|key| percent_encode_query_component(key))
                .collect::<Vec<_>>()
                .join(",");
            path.push_str(&format!("&keys={}", encoded_keys));
        }
    }
    let val = send_json(cfg, reqwest::Method::GET, &path, None).await?;
    let mut facts = Vec::new();
    if let Some(map) = val.get("facts").and_then(|v| v.as_object()) {
        for (k, entry) in map {
            let value = entry
                .get("value")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let revision = entry.get("revision").and_then(|v| v.as_u64()).unwrap_or(1);
            if !value.is_empty() {
                facts.push(CanonicalFactSummary {
                    key: k.clone(),
                    value,
                    revision,
                });
            }
        }
        facts.sort_by(|a, b| a.key.cmp(&b.key));
    }
    let missing = val
        .get("missingKeys")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok((facts, missing))
}

pub async fn set_canonical_fact(cfg: &PhConfig, key: &str, value: &str) -> Result<Value, String> {
    let scope = resolve_sapiens_scope(cfg);
    let segment = percent_encode_path_segment(key.trim());
    send_json(
        cfg,
        reqwest::Method::PUT,
        &format!("/v1/facts/canonical/{}", segment),
        Some(json!({
            "scope": scope,
            "valueText": value.trim(),
            "alwaysInclude": true,
        })),
    )
    .await
}

pub async fn delete_canonical_fact(cfg: &PhConfig, key: &str) -> Result<(), String> {
    let base = resolve_sapiens_url(cfg)
        .ok_or_else(|| "Sapiens URL not configured (use `ph sapiens url <url>`)".to_string())?;
    let scope = percent_encode_query_component(&resolve_sapiens_scope(cfg));
    let segment = percent_encode_path_segment(key.trim());
    let url = join_url(
        &base,
        &format!("/v1/facts/canonical/{}?scope={}", segment, scope),
    );
    let token = resolve_sapiens_token(cfg);
    let http = client();
    let resp = send_with_retry(|| {
        let mut req = http.delete(&url);
        if let Some(tok) = &token {
            req = req.bearer_auth(tok);
        }
        req
    })
    .await?;
    let status = resp.status();
    if status.is_success() {
        Ok(())
    } else {
        let text = resp.text().await.unwrap_or_default();
        Err(format!("Sapiens HTTP {}: {}", status.as_u16(), text))
    }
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
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    seen_srv
                        .lock()
                        .unwrap()
                        .push(req.lines().next().unwrap_or("").to_string());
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
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                "GET /live HTTP/1.1",
                "POST /v1/memories/search HTTP/1.1",
                "POST /v1/proposals HTTP/1.1",
            ]
        );
    }

    #[tokio::test]
    async fn fetches_and_sets_canonical_facts_against_mock_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    seen_srv
                        .lock()
                        .unwrap()
                        .push(req.lines().next().unwrap_or("").to_string());
                    let body = if req.starts_with("PUT /v1/facts/canonical/identity.full_name") {
                        r#"{"fact":{"factKey":"identity.full_name","valueText":"Gianluca","revision":1}}"#
                    } else {
                        r#"{"scope":"personal","groundingPolicy":"strict_verbatim","facts":{"identity.full_name":{"value":"Gianluca","revision":1}},"missingKeys":["identity.timezone"]}"#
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

        let saved = set_canonical_fact(&cfg, "identity.full_name", "Gianluca")
            .await
            .unwrap();
        assert_eq!(saved["fact"]["valueText"], "Gianluca");

        let (facts, missing) = get_canonical_facts(&cfg, None).await.unwrap();
        assert_eq!(
            facts,
            vec![CanonicalFactSummary {
                key: "identity.full_name".into(),
                value: "Gianluca".into(),
                revision: 1
            }]
        );
        assert_eq!(missing, vec!["identity.timezone"]);

        let _ = handle.join();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                "PUT /v1/facts/canonical/identity.full_name HTTP/1.1",
                "GET /v1/facts/canonical?scope=personal HTTP/1.1",
            ]
        );
    }

    #[tokio::test]
    async fn percent_encodes_scope_keys_and_path_segments() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    seen_srv.lock().unwrap().push(req.to_string());
                    let body = r#"{"facts":{},"missingKeys":[]}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = ENV_LOCK.lock().await;
        let vars = [
            "PH_SAPIENS_SCOPE",
            "PH_SAPIENS_URL",
            "SAPIENS_URL",
            "PH_SAPIENS_TOKEN",
            "SAPIENS_TOKEN",
        ];
        let saved: Vec<Option<String>> = vars.iter().map(|n| std::env::var(n).ok()).collect();
        for name in vars {
            std::env::remove_var(name);
        }

        let cfg = PhConfig {
            sapiens_enabled: true,
            sapiens_url: Some(format!("http://{}/", addr)),
            sapiens_scope: Some("work & life/team".into()),
            sapiens_token: Some("tok-1".into()),
            ..Default::default()
        };
        let keys = vec!["a/b".to_string(), "c&d e".to_string()];
        let (facts, missing) = get_canonical_facts(&cfg, Some(&keys)).await.unwrap();
        assert!(facts.is_empty() && missing.is_empty());
        let _ = set_canonical_fact(&cfg, " identity/name & alias ", "Gianluca")
            .await
            .unwrap();
        delete_canonical_fact(&cfg, "team/alpha & beta")
            .await
            .unwrap();

        for (name, value) in vars.iter().zip(saved) {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }
        let _ = handle.join();

        let seen = seen.lock().unwrap();
        let lines: Vec<&str> = seen
            .iter()
            .map(|req| req.lines().next().unwrap_or(""))
            .collect();
        assert_eq!(
            lines,
            vec![
                "GET /v1/facts/canonical?scope=work%20%26%20life%2Fteam&keys=a%2Fb,c%26d%20e HTTP/1.1",
                "PUT /v1/facts/canonical/identity%2Fname%20%26%20alias HTTP/1.1",
                "DELETE /v1/facts/canonical/team%2Falpha%20%26%20beta?scope=work%20%26%20life%2Fteam HTTP/1.1",
            ]
        );
        for req in seen.iter() {
            assert!(req
                .to_ascii_lowercase()
                .contains("authorization: bearer tok-1"));
        }
    }

    #[tokio::test]
    async fn redacts_outgoing_json_bodies_without_touching_bearer_auth() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let handle = std::thread::spawn(move || {
            for _ in 0..4 {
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
                    seen_srv.lock().unwrap().push(req);
                    let body = r#"{"results":[],"status":"accepted","fact":{}}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let token = "sapiens-bearer-token-42";
        let cfg = PhConfig {
            sapiens_enabled: true,
            sapiens_url: Some(format!("http://{}", addr)),
            sapiens_token: Some(token.into()),
            ..Default::default()
        };
        let secret = "sk-proj-sapiensOutgoingSecret1234567890";

        let _ = search_memories(&cfg, &format!("find {}", secret), 5)
            .await
            .unwrap();
        let _ = propose_memory(&cfg, &format!("note {}", secret), None)
            .await
            .unwrap();
        let _ = set_canonical_fact(&cfg, "note.body", &format!("value {}", secret))
            .await
            .unwrap();

        let off = PhConfig {
            redact_secrets: false,
            ..cfg.clone()
        };
        let _ = propose_memory(&off, &format!("keep {}", secret), None)
            .await
            .unwrap();

        let _ = handle.join();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 4);
        for req in seen.iter() {
            assert!(req
                .to_ascii_lowercase()
                .contains(&format!("authorization: bearer {}", token)));
        }
        for req in seen.iter().take(3) {
            let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
            assert!(!body.contains(secret), "secret leaked in body: {}", body);
            assert!(body.contains("[REDACTED]"));
        }
        assert!(seen[3].contains(secret));
    }

    #[tokio::test]
    async fn retries_transient_5xx_and_recovers() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::new(Mutex::new(0usize));
        let count_srv = Arc::clone(&count);

        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let n = {
                        let mut c = count_srv.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    let (status, body) = if n < 3 {
                        (
                            "503 Service Unavailable",
                            r#"{"error":"temporarily unavailable"}"#,
                        )
                    } else {
                        ("200 OK", r#"{"id":"prop-ok","status":"accepted"}"#)
                    };
                    let resp = format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status,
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
            ..Default::default()
        };
        let prop = propose_memory(&cfg, "eventual success", None)
            .await
            .unwrap();
        assert_eq!(prop["id"], "prop-ok");
        let _ = handle.join();
        assert_eq!(*count.lock().unwrap(), 3);
    }

    #[tokio::test]
    async fn preserves_5xx_error_detail_and_does_not_retry_4xx() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::new(Mutex::new(0usize));
        let count_srv = Arc::clone(&count);

        let handle = std::thread::spawn(move || {
            for _ in 0..4 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let n = {
                        let mut c = count_srv.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    let (status, body) = if n <= 3 {
                        (
                            "503 Service Unavailable",
                            r#"{"error":"backend overloaded"}"#,
                        )
                    } else {
                        ("400 Bad Request", r#"{"error":"bad scope"}"#)
                    };
                    let resp = format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status,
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
            ..Default::default()
        };
        let err = propose_memory(&cfg, "fails", None).await.unwrap_err();
        assert!(err.contains("Sapiens HTTP 503"), "{}", err);
        assert!(err.contains("backend overloaded"), "{}", err);
        let err = propose_memory(&cfg, "bad", None).await.unwrap_err();
        assert!(err.contains("Sapiens HTTP 400"), "{}", err);
        assert!(err.contains("bad scope"), "{}", err);
        let _ = handle.join();
        assert_eq!(*count.lock().unwrap(), 4);
    }

    #[tokio::test]
    async fn retries_request_timeouts_with_backoff() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};
        use std::thread;
        use std::time::Duration as StdDuration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let count = Arc::new(Mutex::new(0usize));
        let count_srv = Arc::clone(&count);

        let handle = thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut stream, _)) = listener.accept() {
                    let n = {
                        let mut c = count_srv.lock().unwrap();
                        *c += 1;
                        *c
                    };
                    thread::spawn(move || {
                        let mut buf = [0u8; 4096];
                        let _ = stream.read(&mut buf);
                        if n == 1 {
                            thread::sleep(StdDuration::from_millis(300));
                            let _ = stream.write_all(
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                            );
                        } else {
                            let body = r#"{"ok":true}"#;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                body.len(),
                                body
                            );
                            let _ = stream.write_all(resp.as_bytes());
                        }
                    });
                }
            }
        });

        let http = reqwest::Client::builder()
            .timeout(Duration::from_millis(120))
            .build()
            .unwrap();
        let url = format!("http://{}/live", addr);
        let resp = send_with_retry(|| http.get(&url)).await.unwrap();
        assert!(resp.status().is_success());
        let _ = handle.join();
        assert_eq!(*count.lock().unwrap(), 2);
    }
}
