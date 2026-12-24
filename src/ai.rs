use crate::config::{resolve_endpoint, PhConfig};
use crate::db::Interaction;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub memory_candidate: Option<String>,
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub fn resolve_api_key(cfg: &PhConfig) -> Option<String> {
    for name in ["PH_API_KEY", "OPENAI_API_KEY"] {
        if let Ok(v) = std::env::var(name) {
            if !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    if let Some(k) = &cfg.api_key {
        if !k.trim().is_empty() {
            return Some(k.trim().to_string());
        }
    }
    None
}

pub async fn list_models(cfg: &PhConfig) -> Result<Vec<String>, String> {
    let url = format!("{}/models", resolve_endpoint(cfg).trim_end_matches('/'));
    let mut req = client().get(&url);
    if let Some(key) = resolve_api_key(cfg) {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Models request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("HTTP {}: {}", status.as_u16(), text));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON from /models: {}", e))?;
    let mut models = Vec::new();
    if let Some(arr) = body.get("data").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                models.push(id.to_string());
            }
        }
    }
    models.sort();
    Ok(models)
}

pub fn parse_analysis_json(raw: &str) -> AnalysisResult {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .map(str::trim)
        .unwrap_or(trimmed);

    if let Ok(parsed) = serde_json::from_str::<AnalysisResult>(stripped) {
        return parsed;
    }
    if let Some(start) = stripped.rfind('{') {
        if let Some(rel_end) = stripped[start..].rfind('}') {
            if let Ok(parsed) =
                serde_json::from_str::<AnalysisResult>(&stripped[start..=start + rel_end])
            {
                return parsed;
            }
        }
    }
    if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        if start < end {
            if let Ok(parsed) = serde_json::from_str::<AnalysisResult>(&stripped[start..=end]) {
                return parsed;
            }
        }
    }
    AnalysisResult {
        summary: trimmed.to_string(),
        tags: Vec::new(),
        memory_candidate: None,
    }
}

pub async fn analyze_interaction(
    cfg: &PhConfig,
    it: &Interaction,
) -> Result<AnalysisResult, String> {
    let url = format!(
        "{}/chat/completions",
        resolve_endpoint(cfg).trim_end_matches('/')
    );
    let prompt_excerpt: String = it.prompt.chars().take(1500).collect();
    let resp_excerpt: String = it.response.chars().take(1500).collect();
    let user_msg = format!(
        "Project: {}\nTool: {}\nPrompt:\n{}\n\nResponse:\n{}\n\nReturn compact JSON with keys: summary (string), tags (string array), memory_candidate (string or null).",
        it.project, it.tool, prompt_excerpt, resp_excerpt
    );

    let mut req = client().post(&url).json(&json!({
        "model": cfg.model,
        "messages": [
            { "role": "system", "content": "You analyze coding assistant interactions. Reply ONLY with valid JSON." },
            { "role": "user", "content": user_msg }
        ],
        "max_tokens": 1500,
        "temperature": 0.2,
        "think": false,
        "chat_template_kwargs": { "enable_thinking": false }
    }));
    if let Some(key) = resolve_api_key(cfg) {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Analyze request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let text = resp.text().await.unwrap_or_default();
        return Err(format!("HTTP {}: {}", status.as_u16(), text));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON response: {}", e))?;
    let msg = &body["choices"][0]["message"];
    let raw_content = msg["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            msg["reasoning_content"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| msg["reasoning"].as_str().filter(|s| !s.trim().is_empty()))
        .unwrap_or("")
        .to_string();
    Ok(parse_analysis_json(&raw_content))
}

pub async fn fetch_embedding(cfg: &PhConfig, text: &str) -> Result<Vec<f32>, String> {
    let url = format!("{}/embeddings", resolve_endpoint(cfg));
    let embed_model = cfg.embed_model.as_deref().unwrap_or(cfg.model.as_str());
    let clipped: String = text.chars().take(2000).collect();
    let mut req = client().post(&url).json(&json!({
        "model": embed_model,
        "input": clipped
    }));
    if let Some(key) = resolve_api_key(cfg) {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Embeddings request failed: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("HTTP {}: {}", status.as_u16(), err_body));
    }
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid embeddings JSON: {}", e))?;
    let arr = body["data"][0]["embedding"]
        .as_array()
        .ok_or_else(|| "Missing data[0].embedding in response".to_string())?;
    Ok(arr
        .iter()
        .filter_map(|v| v.as_f64().map(|f| f as f32))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_or_plain_analysis_json() {
        let fenced = "```json\n{\"summary\":\"Added redb store\",\"tags\":[\"rust\",\"redb\"],\"memory_candidate\":\"Use redb\"}\n```";
        let res = parse_analysis_json(fenced);
        assert_eq!(res.summary, "Added redb store");
        assert_eq!(res.tags, vec!["rust", "redb"]);
        assert_eq!(res.memory_candidate.as_deref(), Some("Use redb"));
    }

    #[test]
    fn parses_prose_wrapped_json_and_falls_back_to_plain_text() {
        let wrapped = "Here is the analysis:\n{\"summary\":\"Fixed bug\",\"tags\":[\"fix\"],\"memory_candidate\":null}\nDone.";
        let parsed = parse_analysis_json(wrapped);
        assert_eq!(parsed.summary, "Fixed bug");
        assert_eq!(parsed.tags, vec!["fix"]);
        assert_eq!(parsed.memory_candidate, None);

        let plain = parse_analysis_json("Plain text summary only");
        assert_eq!(plain.summary, "Plain text summary only");
        assert!(plain.tags.is_empty());
    }

    #[test]
    fn resolves_api_key_from_env_first() {
        static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let vars = ["PH_API_KEY", "OPENAI_API_KEY"];
        let saved: Vec<Option<String>> = vars.iter().map(|n| std::env::var(n).ok()).collect();

        let cfg = PhConfig {
            api_key: Some("  cfg-secret-key ".into()),
            ..Default::default()
        };

        for name in vars {
            std::env::remove_var(name);
        }
        assert_eq!(resolve_api_key(&cfg).as_deref(), Some("cfg-secret-key"));

        std::env::set_var("OPENAI_API_KEY", "  openai-env-key ");
        assert_eq!(resolve_api_key(&cfg).as_deref(), Some("openai-env-key"));

        std::env::set_var("PH_API_KEY", "  ph-env-key ");
        assert_eq!(resolve_api_key(&cfg).as_deref(), Some("ph-env-key"));

        std::env::set_var("PH_API_KEY", "   ");
        assert_eq!(resolve_api_key(&cfg).as_deref(), Some("openai-env-key"));

        for (name, value) in vars.iter().zip(saved) {
            match value {
                Some(v) => std::env::set_var(name, v),
                None => std::env::remove_var(name),
            }
        }
    }

    #[tokio::test]
    async fn lists_models_analyzes_and_fetches_embeddings_via_http() {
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
                    let body = if req.starts_with("GET /v1/models") {
                        r#"{"data":[{"id":"qwen3.5:9b-mlx"},{"id":"nomic-embed-text-v2-moe"}]}"#
                    } else if req.starts_with("POST /v1/chat/completions") {
                        r#"{"choices":[{"message":{"content":"{\"summary\":\"Mocked summary\",\"tags\":[\"mock\"],\"memory_candidate\":\"Mocked memory\"}"}}]}"#
                    } else {
                        r#"{"data":[{"embedding":[0.25,0.75]}]}"#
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
            endpoint: format!("http://{}/v1", addr),
            ..Default::default()
        };
        let models = list_models(&cfg).await.unwrap();
        assert_eq!(models, vec!["nomic-embed-text-v2-moe", "qwen3.5:9b-mlx"]);

        let it = Interaction {
            id: 1,
            tool: "claude".into(),
            project: "ph".into(),
            workdir: "/tmp/ph".into(),
            prompt: "Add mock".into(),
            response: "Done".into(),
            session_id: None,
            capture_hash: "h".into(),
            starred: false,
            synced_to_sapiens: false,
            created_at: 0,
        };
        let analysis = analyze_interaction(&cfg, &it).await.unwrap();
        assert_eq!(analysis.summary, "Mocked summary");
        assert_eq!(analysis.memory_candidate.as_deref(), Some("Mocked memory"));

        let emb = fetch_embedding(&cfg, "hello").await.unwrap();
        assert_eq!(emb, vec![0.25, 0.75]);

        let _ = handle.join();
    }
}
