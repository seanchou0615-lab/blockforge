//! Pluggable AI provider interface for BlockForge games and editor tooling.
//!
//! Supports:
//! * [`ProviderKind::Gemini`] — Gemini Interactions API (`POST /v1/interactions`, default `gemini-helium`)
//! * [`ProviderKind::OpenAiCompat`] — OpenAI / DeepSeek / OpenRouter `/v1/chat/completions`
//! * [`ProviderKind::Ollama`] — Local Ollama `/api/chat`
//! * [`ProviderKind::Mock`] — Deterministic offline responder for tests and zero-key prototyping

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderKind {
    Mock,
    Gemini,
    OpenAiCompat,
    Ollama,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    pub kind: ProviderKind,
    pub endpoint: String,
    pub model: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self::gemini_default()
    }
}

impl AiConfig {
    pub fn gemini_default() -> Self {
        Self {
            kind: ProviderKind::Gemini,
            endpoint: "https://generativelanguage.googleapis.com/v1/interactions".into(),
            model: "gemini-helium".into(),
        }
    }

    pub fn openai_compat(endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            kind: ProviderKind::OpenAiCompat,
            endpoint: endpoint.into(),
            model: model.into(),
        }
    }

    pub fn ollama(model: impl Into<String>) -> Self {
        Self {
            kind: ProviderKind::Ollama,
            endpoint: "http://localhost:11434/api/chat".into(),
            model: model.into(),
        }
    }

    pub fn mock() -> Self {
        Self {
            kind: ProviderKind::Mock,
            endpoint: String::new(),
            model: "mock-local".into(),
        }
    }

    /// Build the HTTP JSON request payload for the configured provider.
    pub fn build_payload(&self, req: &AiRequest) -> Value {
        match self.kind {
            ProviderKind::Gemini => {
                let mut body = json!({
                    "model": self.model,
                    "input": req.user_prompt,
                });
                if !req.system_prompt.trim().is_empty() {
                    body["system_instruction"] = json!(req.system_prompt);
                }
                body
            }
            ProviderKind::OpenAiCompat => json!({
                "model": self.model,
                "messages": [
                    { "role": "system", "content": req.system_prompt },
                    { "role": "user", "content": req.user_prompt }
                ]
            }),
            ProviderKind::Ollama => json!({
                "model": self.model,
                "stream": false,
                "messages": [
                    { "role": "system", "content": req.system_prompt },
                    { "role": "user", "content": req.user_prompt }
                ]
            }),
            ProviderKind::Mock => json!({
                "system": req.system_prompt,
                "prompt": req.user_prompt
            }),
        }
    }

    /// Extract the reply text from a provider JSON response.
    pub fn parse_response(&self, body: &Value) -> Result<String, String> {
        match self.kind {
            ProviderKind::Gemini => {
                if let Some(t) = body.get("output_text").and_then(Value::as_str) {
                    return Ok(t.to_string());
                }
                if let Some(steps) = body.get("steps").and_then(Value::as_array) {
                    for step in steps.iter().rev() {
                        if step.get("type").and_then(Value::as_str) == Some("model_output") {
                            if let Some(content) = step.get("content").and_then(Value::as_array) {
                                let joined: String = content
                                    .iter()
                                    .filter_map(|c| c.get("text").and_then(Value::as_str))
                                    .collect::<Vec<_>>()
                                    .join("");
                                if !joined.is_empty() {
                                    return Ok(joined);
                                }
                            }
                        }
                    }
                }
                Err("Gemini response missing output_text/model_output".into())
            }
            ProviderKind::OpenAiCompat => body["choices"][0]["message"]["content"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "OpenAI-compatible response missing choices[0].message.content".into()),
            ProviderKind::Ollama => body["message"]["content"]
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "Ollama response missing message.content".into()),
            ProviderKind::Mock => Ok(body["reply"].as_str().unwrap_or("").to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRequest {
    pub system_prompt: String,
    pub user_prompt: String,
}

pub trait AiProvider {
    fn complete(&self, req: &AiRequest) -> Result<String, String>;
}

/// Offline mock provider for deterministic tests and zero-key prototyping.
#[derive(Debug, Default)]
pub struct MockAiProvider;

impl AiProvider for MockAiProvider {
    fn complete(&self, req: &AiRequest) -> Result<String, String> {
        let p = req.user_prompt.trim();
        if p.is_empty() {
            return Ok("你好！我是 BlockForge 內建模擬 AI。".into());
        }
        Ok(format!("[Mock AI] 已收到「{p}」。（切換至 Gemini / OpenAI / Ollama 即可連接真實模型）"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_payload_and_response_parsing() {
        let cfg = AiConfig::gemini_default();
        assert_eq!(cfg.model, "gemini-helium");
        let req = AiRequest {
            system_prompt: "You are an RPG blacksmith.".into(),
            user_prompt: "Upgrade my sword!".into(),
        };
        let payload = cfg.build_payload(&req);
        assert_eq!(payload["model"], "gemini-helium");
        assert_eq!(payload["system_instruction"], "You are an RPG blacksmith.");
        assert_eq!(payload["input"], "Upgrade my sword!");

        let resp = json!({
            "steps": [
                { "type": "model_output", "content": [{ "type": "text", "text": "Your blade shines!" }] }
            ]
        });
        assert_eq!(cfg.parse_response(&resp).unwrap(), "Your blade shines!");
    }

    #[test]
    fn openai_and_ollama_parsing() {
        let oa = AiConfig::openai_compat("https://api.openai.com/v1/chat/completions", "gpt-4o-mini");
        let resp = json!({ "choices": [{ "message": { "content": "ok" } }] });
        assert_eq!(oa.parse_response(&resp).unwrap(), "ok");

        let ol = AiConfig::ollama("llama3.2");
        let resp2 = json!({ "message": { "content": "local ok" } });
        assert_eq!(ol.parse_response(&resp2).unwrap(), "local ok");
    }
}
