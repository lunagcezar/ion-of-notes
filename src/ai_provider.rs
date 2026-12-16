//! Provider selection and model discovery for the desktop assistant.

use crate::ollama::{self, OllamaConfig};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use std::{fmt, io, path::Path, time::Duration};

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
            Self::Ollama => OllamaConfig::for_discovery(),
            Self::LmStudio | Self::LlamaCpp => {
                let port = if self == Self::LmStudio { 1235 } else { 9931 };
                OllamaConfig {
                    endpoint: format!("http://127.0.0.1:{port}"),
                    model: String::new(),
                    prefer_cli: false,
                }
            }
        }
    }

    pub fn probe(self, config: &OllamaConfig) -> AiProbe {
        if self == Self::Ollama
            && config.prefer_cli
            && let Some(version) = ollama::cli_version()
        {
            return self.probe_ollama_cli(config, version);
        }
        let (models, transport) = self.http_models(config);
        if self == Self::Ollama
            && models.as_ref().is_err_and(RequestError::connection_refused)
            && let Some(version) = ollama::cli_version()
        {
            return self.probe_ollama_cli(config, version);
        }
        let cli = if self == Self::LlamaCpp {
            llama_executable_on_path()
                .map(|name| format!(" · {name} in PATH"))
                .unwrap_or_default()
        } else {
            String::new()
        };
        match models {
            Ok(models) => AiProbe {
                label: format!("{} · {} · {transport}{cli}", self.label(), config.endpoint),
                connected: true,
                models,
            },
            Err(error) => AiProbe {
                label: format!("{} · {error}{cli}", self.label()),
                ..AiProbe::default()
            },
        }
    }

    fn probe_ollama_cli(self, config: &OllamaConfig, version: String) -> AiProbe {
        let label = format!("Ollama CLI in PATH · {version}");
        match ollama::cli_models().or_else(|_| {
            self.http_models(config)
                .0
                .map_err(|error| error.to_string())
        }) {
            Ok(models) => AiProbe {
                label,
                connected: true,
                models,
            },
            Err(error) => AiProbe {
                label: format!("{label} · Model discovery failed: {error}"),
                ..AiProbe::default()
            },
        }
    }

    fn http_models(
        self,
        config: &OllamaConfig,
    ) -> (Result<Vec<String>, RequestError>, &'static str) {
        let base = self.base_url(&config.endpoint);
        let models = request(&base, "/v1/models", None, Duration::from_secs(4))
            .and_then(|body| parse::<ModelList>(&body))
            .map(|list| list.data.into_iter().map(|model| model.id).collect());
        if self == Self::Ollama && models.as_ref().is_err_and(RequestError::missing_route) {
            return (
                request(&base, "/api/tags", None, Duration::from_secs(4)).and_then(|body| {
                    ollama::parse_tags_response(&body).map_err(RequestError::Body)
                }),
                "Ollama native API",
            );
        }
        (models, "OpenAI-compatible API")
    }

    pub fn generate(self, config: &OllamaConfig, prompt: &str) -> Result<String, String> {
        if prompt.trim().is_empty() {
            return Err("Ask a question first.".into());
        }
        if config.model.trim().is_empty() {
            return Err("Choose a model before sending a question.".into());
        }
        if self == Self::Ollama && config.prefer_cli && ollama::cli_version().is_some() {
            return ollama::generate_cli(config, prompt);
        }

        let base = self.base_url(&config.endpoint);
        let timeout = Duration::from_secs(20);
        let body = json!({
            "model": config.model,
            "messages": [{"role": "user", "content": prompt}],
            "stream": false,
        })
        .to_string();
        let response = request(&base, "/v1/chat/completions", Some(&body), timeout);
        if self == Self::Ollama
            && let Err(error) = &response
        {
            if error.missing_route() {
                let body = ollama::build_generate_body(&config.model, prompt);
                let reply = request(&base, "/api/generate", Some(&body), timeout)
                    .map_err(|error| error.to_string())?;
                return ollama::parse_generate_response(&reply);
            }
            // A refused connection did not transmit the prompt. Other server
            // and network failures may follow execution, so never retry them.
            if error.connection_refused() && ollama::cli_version().is_some() {
                return ollama::generate_cli(config, prompt);
            }
        }
        let completion: Completion = response
            .and_then(|body| parse(&body))
            .map_err(|error| format!("{}: {error}", self.label()))?;
        completion
            .choices
            .into_iter()
            .find_map(|choice| {
                choice
                    .message
                    .content
                    .filter(|content| !content.trim().is_empty())
            })
            .ok_or_else(|| format!("{} returned an empty answer.", self.label()))
    }

    fn base_url(self, endpoint: &str) -> String {
        let endpoint = ollama::normalize_endpoint(endpoint);
        let base = endpoint.strip_suffix("/v1").unwrap_or(&endpoint);
        // Ollama has historically accepted a bare host using its local port.
        if self == Self::Ollama
            && let Some(rest) = base.strip_prefix("http://")
        {
            let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
            if !authority.is_empty() && (!authority.contains(':') || authority.ends_with(']')) {
                let suffix = if path.is_empty() {
                    String::new()
                } else {
                    format!("/{path}")
                };
                return format!("http://{authority}:{}{suffix}", ollama::DEFAULT_PORT);
            }
        }
        base.to_owned()
    }
}

#[derive(Debug)]
enum RequestError {
    Network(ureq::Error),
    Http { status: u16, body: String },
    Body(String),
}

impl RequestError {
    fn missing_route(&self) -> bool {
        match self {
            Self::Http {
                status: 405 | 501, ..
            } => true,
            Self::Http { status: 404, body } => {
                body.trim().eq_ignore_ascii_case("404 page not found")
            }
            _ => false,
        }
    }

    fn connection_refused(&self) -> bool {
        matches!(self, Self::Network(ureq::Error::Io(error)) if error.kind() == io::ErrorKind::ConnectionRefused)
    }
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "{error}"),
            Self::Body(message) => write!(f, "{message}"),
            Self::Http { status, body } => {
                let error = serde_json::from_str::<serde_json::Value>(body).ok();
                let detail = error.as_ref().and_then(|value| {
                    value
                        .pointer("/error/message")
                        .or_else(|| value.get("error"))
                        .and_then(serde_json::Value::as_str)
                });
                write!(f, "HTTP {status}")?;
                if let Some(detail) = detail {
                    write!(f, ": {detail}")?;
                }
                Ok(())
            }
        }
    }
}

fn parse<T: DeserializeOwned>(body: &str) -> Result<T, RequestError> {
    serde_json::from_str(body).map_err(|error| RequestError::Body(error.to_string()))
}

fn request(
    base: &str,
    route: &str,
    body: Option<&str>,
    timeout: Duration,
) -> Result<String, RequestError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    let url = format!("{base}{route}");
    let mut response = match body {
        Some(body) => agent
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body.as_bytes()),
        None => agent.get(&url).call(),
    }
    .map_err(RequestError::Network)?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(RequestError::Network)?;
    if (200..300).contains(&status) {
        Ok(text)
    } else {
        Err(RequestError::Http { status, body: text })
    }
}

fn llama_executable_on_path() -> Option<&'static str> {
    let path = std::env::var_os("PATH")?;
    ["llama", "llama-cli", "llama-server"]
        .into_iter()
        .find(|name| {
            std::env::split_paths(&path).any(|directory| {
                let candidate = directory
                    .join(name)
                    .with_extension(std::env::consts::EXE_EXTENSION);
                is_executable(&candidate)
            })
        })
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    metadata.is_file()
}
