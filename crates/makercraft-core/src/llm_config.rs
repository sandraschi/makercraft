//! Shared Craft LLM provider configuration (`~/.craft/ai_config.json`), aligned with
//! `CRAFT_LLM_PROVIDER_STANDARD`:
//! - Canonical provider ids (`ollama`, `lmstudio`, `openai`, `anthropic`, `deepseek`,
//!   `meta`, `openrouter`, `custom`) with alias resolution.
//! - File is truth; preserves unknown fields from other Craft apps via `extra`.
//! - Env vars override routing (`CRAFT_AI_PROVIDER`, `CRAFT_AI_MODEL`, `CRAFT_AI_BASE_URL`,
//!   `OLLAMA_HOST`) and supply fallback provider keys.
//! - Keys are never echoed in redacted views.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Canonical provider ids from `CRAFT_LLM_PROVIDER_STANDARD` §1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    #[default]
    Ollama,
    LmStudio,
    OpenAi,
    Anthropic,
    DeepSeek,
    Meta,
    OpenRouter,
    Custom,
}

impl ProviderId {
    pub const ALL: [Self; 8] = [
        Self::Ollama,
        Self::LmStudio,
        Self::OpenAi,
        Self::Anthropic,
        Self::DeepSeek,
        Self::Meta,
        Self::OpenRouter,
        Self::Custom,
    ];

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::LmStudio => "lmstudio",
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::DeepSeek => "deepseek",
            Self::Meta => "meta",
            Self::OpenRouter => "openrouter",
            Self::Custom => "custom",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (local)",
            Self::LmStudio => "LM Studio (local)",
            Self::OpenAi => "OpenAI (cloud)",
            Self::Anthropic => "Anthropic (cloud)",
            Self::DeepSeek => "DeepSeek (cloud)",
            Self::Meta => "Meta Llama API (cloud)",
            Self::OpenRouter => "OpenRouter (cloud)",
            Self::Custom => "Custom OpenAI-compatible",
        }
    }

    #[must_use]
    pub const fn default_endpoint(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434",
            Self::LmStudio => "http://127.0.0.1:1234",
            Self::OpenAi => "https://api.openai.com",
            Self::Anthropic => "https://api.anthropic.com",
            Self::DeepSeek => "https://api.deepseek.com",
            Self::Meta => "https://api.llama.com/compat/v1",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Custom => "",
        }
    }

    #[must_use]
    pub const fn requires_key(self) -> bool {
        matches!(
            self,
            Self::OpenAi | Self::Anthropic | Self::DeepSeek | Self::Meta | Self::OpenRouter
        )
    }

    #[must_use]
    pub const fn env_key_name(self) -> Option<&'static str> {
        match self {
            Self::OpenAi => Some("OPENAI_API_KEY"),
            Self::Anthropic => Some("ANTHROPIC_API_KEY"),
            Self::DeepSeek => Some("DEEPSEEK_API_KEY"),
            Self::Meta => Some("META_API_KEY"),
            Self::OpenRouter => Some("OPENROUTER_API_KEY"),
            Self::Custom => Some("CUSTOM_API_KEY"),
            Self::Ollama | Self::LmStudio => None,
        }
    }

    /// Canonicalize a provider id or accepted alias (`local` -> `ollama`, `lms` -> `lmstudio`, etc.).
    #[must_use]
    pub fn parse_canonical(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ollama" | "local" => Self::Ollama,
            "lmstudio" | "lms" | "lm-studio" => Self::LmStudio,
            "openai" | "cloud" | "gpt" => Self::OpenAi,
            "anthropic" | "claude" => Self::Anthropic,
            "deepseek" => Self::DeepSeek,
            "meta" | "llama" => Self::Meta,
            "openrouter" => Self::OpenRouter,
            "custom" | "vllm" | "compat" => Self::Custom,
            _ => Self::Ollama,
        }
    }
}

/// Shared `~/.craft/ai_config.json` schema (`#[serde(default)]` + `extra` preservation).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CraftAiConfig {
    pub provider: String,
    pub model: String,
    pub ollama_endpoint: String,
    pub lmstudio_endpoint: String,
    pub endpoint_override: String,
    pub custom_endpoint: String,
    pub openai_api_key: String,
    pub anthropic_api_key: String,
    pub deepseek_api_key: String,
    pub meta_api_key: String,
    pub openrouter_api_key: String,
    pub custom_api_key: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for CraftAiConfig {
    fn default() -> Self {
        Self {
            provider: ProviderId::Ollama.id().to_string(),
            model: String::new(),
            ollama_endpoint: ProviderId::Ollama.default_endpoint().to_string(),
            lmstudio_endpoint: ProviderId::LmStudio.default_endpoint().to_string(),
            endpoint_override: String::new(),
            custom_endpoint: String::new(),
            openai_api_key: String::new(),
            anthropic_api_key: String::new(),
            deepseek_api_key: String::new(),
            meta_api_key: String::new(),
            openrouter_api_key: String::new(),
            custom_api_key: String::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl CraftAiConfig {
    /// Canonical shared config path: `~/.craft/ai_config.json`.
    #[must_use]
    pub fn config_path() -> Option<PathBuf> {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)?;
        Some(home.join(".craft").join("ai_config.json"))
    }

    /// Load from `~/.craft/ai_config.json` (defaults if absent or unreadable).
    #[must_use]
    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    /// Persist to `~/.craft/ai_config.json`.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or_else(|| "no home directory".to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, body).map_err(|e| e.to_string())
    }

    #[must_use]
    pub fn effective_provider(&self) -> ProviderId {
        if let Ok(env_p) = std::env::var("CRAFT_AI_PROVIDER") {
            if !env_p.trim().is_empty() {
                return ProviderId::parse_canonical(&env_p);
            }
        }
        ProviderId::parse_canonical(&self.provider)
    }

    #[must_use]
    pub fn effective_model(&self) -> String {
        if let Ok(env_m) = std::env::var("CRAFT_AI_MODEL") {
            if !env_m.trim().is_empty() {
                return env_m.trim().to_string();
            }
        }
        self.model.trim().to_string()
    }

    #[must_use]
    pub fn effective_endpoint(&self, p: ProviderId) -> String {
        if let Ok(env_u) = std::env::var("CRAFT_AI_BASE_URL") {
            if !env_u.trim().is_empty() {
                return env_u.trim().to_string();
            }
        }
        if !self.endpoint_override.trim().is_empty() {
            return self.endpoint_override.trim().to_string();
        }
        match p {
            ProviderId::Ollama => {
                if let Ok(host) = std::env::var("OLLAMA_HOST") {
                    if !host.trim().is_empty() {
                        return host.trim().to_string();
                    }
                }
                if self.ollama_endpoint.trim().is_empty() {
                    p.default_endpoint().to_string()
                } else {
                    self.ollama_endpoint.trim().to_string()
                }
            }
            ProviderId::LmStudio => {
                if self.lmstudio_endpoint.trim().is_empty() {
                    p.default_endpoint().to_string()
                } else {
                    self.lmstudio_endpoint.trim().to_string()
                }
            }
            ProviderId::Custom => self.custom_endpoint.trim().to_string(),
            _ => p.default_endpoint().to_string(),
        }
    }

    /// Resolve API key for provider `p`: file first, then provider env var.
    #[must_use]
    pub fn resolve_key(&self, p: ProviderId) -> String {
        let stored = match p {
            ProviderId::OpenAi => &self.openai_api_key,
            ProviderId::Anthropic => &self.anthropic_api_key,
            ProviderId::DeepSeek => &self.deepseek_api_key,
            ProviderId::Meta => &self.meta_api_key,
            ProviderId::OpenRouter => &self.openrouter_api_key,
            ProviderId::Custom => &self.custom_api_key,
            ProviderId::Ollama | ProviderId::LmStudio => "",
        };
        if !stored.trim().is_empty() {
            return stored.trim().to_string();
        }
        if let Some(var) = p.env_key_name() {
            if let Ok(v) = std::env::var(var) {
                if !v.trim().is_empty() {
                    return v.trim().to_string();
                }
            }
        }
        String::new()
    }

    /// Store a non-empty key for `p`; empty input preserves the existing stored key.
    pub fn set_key_if_non_empty(&mut self, p: ProviderId, key: &str) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        match p {
            ProviderId::OpenAi => self.openai_api_key = trimmed.to_string(),
            ProviderId::Anthropic => self.anthropic_api_key = trimmed.to_string(),
            ProviderId::DeepSeek => self.deepseek_api_key = trimmed.to_string(),
            ProviderId::Meta => self.meta_api_key = trimmed.to_string(),
            ProviderId::OpenRouter => self.openrouter_api_key = trimmed.to_string(),
            ProviderId::Custom => self.custom_api_key = trimmed.to_string(),
            ProviderId::Ollama | ProviderId::LmStudio => {}
        }
    }

    /// Presence-only key map - never returns plaintext secrets.
    #[must_use]
    pub fn keys_present(&self) -> BTreeMap<&'static str, bool> {
        ProviderId::ALL
            .into_iter()
            .filter(|p| p.env_key_name().is_some())
            .map(|p| (p.id(), !self.resolve_key(p).is_empty()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_aliases_canonicalize_per_standard() {
        assert_eq!(ProviderId::parse_canonical("local"), ProviderId::Ollama);
        assert_eq!(ProviderId::parse_canonical("lms"), ProviderId::LmStudio);
        assert_eq!(ProviderId::parse_canonical("gpt"), ProviderId::OpenAi);
        assert_eq!(ProviderId::parse_canonical("claude"), ProviderId::Anthropic);
        assert_eq!(ProviderId::parse_canonical("llama"), ProviderId::Meta);
        assert_eq!(ProviderId::parse_canonical("vllm"), ProviderId::Custom);
    }

    #[test]
    fn config_preserves_unknown_fields_and_never_overwrites_key_with_blank() {
        let raw = r#"{"provider":"ollama","model":"qwen2.5:7b","other_app_flag":true}"#;
        let mut cfg: CraftAiConfig = serde_json::from_str(raw).unwrap_or_default();
        assert_eq!(
            cfg.extra.get("other_app_flag"),
            Some(&serde_json::json!(true))
        );
        cfg.set_key_if_non_empty(ProviderId::OpenAi, "sk-test");
        cfg.set_key_if_non_empty(ProviderId::OpenAi, "   ");
        assert_eq!(cfg.openai_api_key, "sk-test");
        assert_eq!(cfg.keys_present().get("openai"), Some(&true));
    }
}
