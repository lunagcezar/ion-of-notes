//! Provider selection and model discovery for the desktop assistant.

use crate::ollama::{self, OllamaConfig, OllamaStatus};
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum AiProvider {
    #[default]
    Ollama,
    LmStudio,
    LlamaCpp,
}

#[derive(Default)]
pub struct AiProbe {
    pub label: String,
    pub connected: bool,
    pub models: Vec<String>,
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelId>,
}

#[derive(Deserialize)]
struct ModelId {
    id: String,
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

impl AiProvider {
    pub const ALL: [Self; 3] = [Self::Ollama, Self::LmStudio, Self::LlamaCpp];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::LlamaCpp => "llama.cpp",
        }
    }

    pub fn default_config(self) -> OllamaConfig {
        match self {
            Self::Ollama => OllamaConfig::from_env(),
            Self::LmStudio | Self::LlamaCpp => {
                let port = if self == Self::LmStudio { 1234 } else { 8080 };
                OllamaConfig {
                    endpoint: format!("http://127.0.0.1:{port}"),
                    model: String::new(),
                    prefer_cli: false,
                }
            }
        }
    }

    pub fn probe(self, config: &OllamaConfig) -> AiProbe {
        if self == Self::Ollama {
            let status = ollama::detect(config);
            let models = match &status {
                OllamaStatus::Cli { .. } => {
                    ollama::cli_models().or_else(|_| ollama::models(config))
                }
                OllamaStatus::Service { .. } => ollama::models(config),
                OllamaStatus::Unavailable => Ok(Vec::new()),
            };
            return AiProbe {
                label: models.as_ref().err().map_or_else(
                    || status.label(),
                    |error| format!("{} · Model discovery failed: {error}", status.label()),
                ),
                connected: status.connected(),
                models: models.unwrap_or_default(),
            };
        }
        let result = agent(Duration::from_secs(4))
            .get(&api_url(&config.endpoint, "models"))
            .call()
            .map_err(|error| error.to_string())
            .and_then(|mut response| {
                let body = response
                    .body_mut()
                    .read_to_string()
                    .map_err(|error| error.to_string())?;
                serde_json::from_str::<ModelList>(&body).map_err(|error| error.to_string())
            });
        match result {
            Ok(list) => AiProbe {
                label: format!("{} · {}", self.label(), config.endpoint),
                connected: true,
                models: list.data.into_iter().map(|model| model.id).collect(),
            },
            Err(error) => AiProbe {
                label: format!("{} · {error}", self.label()),
                ..AiProbe::default()
            },
        }
    }

    pub fn generate(self, config: &OllamaConfig, prompt: &str) -> Result<String, String> {
        if self == Self::Ollama {
            return ollama::generate(config, prompt);
        }
        if prompt.trim().is_empty() {
            return Err("Ask a question first.".into());
        }
        if config.model.trim().is_empty() {
            return Err("Choose a model before sending a question.".into());
        }
        let request = json!({
            "model": config.model,
            "messages": [{"role": "user", "content": prompt}],
            "stream": false,
        });
        let mut response = agent(Duration::from_secs(20))
            .post(&api_url(&config.endpoint, "chat/completions"))
            .header("Content-Type", "application/json")
            .send(request.to_string().as_bytes())
            .map_err(|error| format!("{}: {error}", self.label()))?;
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|error| error.to_string())?;
        let completion: Completion =
            serde_json::from_str(&body).map_err(|error| error.to_string())?;
        completion
            .choices
            .into_iter()
            .find_map(|choice| choice.message.content)
            .filter(|content| !content.trim().is_empty())
            .ok_or_else(|| format!("{} returned an empty answer.", self.label()))
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .build()
        .into()
}

fn api_url(endpoint: &str, route: &str) -> String {
    let endpoint = ollama::normalize_endpoint(endpoint);
    let base = endpoint.strip_suffix("/v1").unwrap_or(&endpoint);
    format!("{base}/v1/{route}")
}
