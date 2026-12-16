//! Provider selection and model discovery for the desktop assistant.

use crate::ollama::{self, OllamaConfig};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use std::{
    fmt,
    io::{self, BufRead, BufReader},
    path::Path,
    time::{Duration, Instant},
};

const MODEL_WAIT: Duration = Duration::from_secs(300);
const REQUEST_LIMIT: Duration = Duration::from_secs(600);
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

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

impl AiProbe {
    pub fn can_generate(&self, model: &str) -> bool {
        self.connected && !model.trim().is_empty() && self.models.iter().any(|id| id == model)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiProgress {
    Preparing,
    LoadingModel,
    WaitingForResponse,
    Generating,
}

#[derive(Deserialize)]
struct LmStudioCatalog {
    models: Vec<LmStudioModel>,
}

#[derive(Deserialize)]
struct LmStudioModel {
    key: String,
    loaded_instances: Option<Vec<serde_json::Value>>,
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
        self.generate_inner(config, prompt, false, &mut |_| {})
    }

    pub fn generate_with_progress(
        self,
        config: &OllamaConfig,
        prompt: &str,
        mut report: impl FnMut(AiProgress),
    ) -> Result<String, String> {
        self.generate_inner(config, prompt, true, &mut report)
    }

    fn generate_inner(
        self,
        config: &OllamaConfig,
        prompt: &str,
        check_loading: bool,
        report: &mut impl FnMut(AiProgress),
    ) -> Result<String, String> {
        if prompt.trim().is_empty() {
            return Err("Ask a question first.".into());
        }
        if config.model.trim().is_empty() {
            return Err("Choose a model before sending a question.".into());
        }

        report(AiProgress::Preparing);
        if self == Self::Ollama && config.prefer_cli && ollama::cli_version().is_some() {
            return generate_ollama_cli(config, prompt, check_loading, report);
        }

        let base = self.base_url(&config.endpoint);
        let loading = check_loading && self.check_loading(&base, &config.model, report)?;
        if !loading {
            report(AiProgress::WaitingForResponse);
        }
        let body = json!({
            "model": config.model,
            "messages": [{"role": "user", "content": prompt}],
            "stream": true,
        })
        .to_string();
        let response = inference_request(&base, "/v1/chat/completions", &body);
        if self == Self::Ollama
            && let Err(error) = &response
        {
            if error.missing_route() {
                let body = json!({"model": config.model, "prompt": prompt, "stream": true});
                let response = inference_request(&base, "/api/generate", &body.to_string())
                    .map_err(|error| error.to_string())?;
                return read_answer(response, true, report);
            }
            // A refused connection did not transmit the prompt.
            if error.connection_refused() && ollama::cli_version().is_some() {
                return generate_ollama_cli(config, prompt, check_loading, report);
            }
        }
        let response = response.map_err(|error| format!("{}: {error}", self.label()))?;
        read_answer(response, false, report).map_err(|error| format!("{}: {error}", self.label()))
    }

    fn check_loading(
        self,
        base: &str,
        model: &str,
        report: &mut impl FnMut(AiProgress),
    ) -> Result<bool, String> {
        let loading = match self {
            Self::Ollama => request(base, "/api/ps", None, PROBE_TIMEOUT)
                .ok()
                .and_then(|body| ollama::parse_tags_response(&body).ok())
                .is_some_and(|models| {
                    !models
                        .iter()
                        .any(|running| ollama_model_name(running) == ollama_model_name(model))
                }),
            Self::LmStudio => request(base, "/api/v1/models", None, PROBE_TIMEOUT)
                .and_then(|body| parse::<LmStudioCatalog>(&body))
                .is_ok_and(|catalog| {
                    catalog.models.into_iter().any(|entry| {
                        entry.key == model
                            && entry.loaded_instances.is_some_and(|items| items.is_empty())
                    })
                }),
            Self::LlamaCpp => {
                let initial = request(base, "/health", None, PROBE_TIMEOUT);
                if !initial.as_ref().is_err_and(RequestError::model_loading) {
                    return Ok(false);
                }
                report(AiProgress::LoadingModel);
                let start = Instant::now();
                while start.elapsed() < MODEL_WAIT {
                    std::thread::sleep(Duration::from_millis(500));
                    match request(base, "/health", None, PROBE_TIMEOUT) {
                        Ok(_) => {
                            report(AiProgress::WaitingForResponse);
                            return Ok(true);
                        }
                        Err(error) if error.model_loading() => continue,
                        Err(error) => return Err(format!("{}: {error}", self.label())),
                    }
                }
                return Err(
                    "llama.cpp did not finish loading the model within five minutes.".into(),
                );
            }
        };
        if loading {
            report(AiProgress::LoadingModel);
        }
        Ok(loading)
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

    fn model_loading(&self) -> bool {
        matches!(self, Self::Http { status: 503, body } if parse::<serde_json::Value>(body)
            .ok()
            .and_then(|value| value.pointer("/error/message").and_then(serde_json::Value::as_str)
                .map(|message| message.eq_ignore_ascii_case("Loading model")))
            .unwrap_or(false))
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
    let agent = agent_config().timeout_global(Some(timeout)).build().into();
    open_response(&agent, base, route, body)?
        .body_mut()
        .read_to_string()
        .map_err(RequestError::Network)
}

fn agent_config() -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
}

type HttpResponse = ureq::http::Response<ureq::Body>;

fn inference_request(base: &str, route: &str, body: &str) -> Result<HttpResponse, RequestError> {
    let agent = agent_config()
        .timeout_connect(Some(PROBE_TIMEOUT))
        .timeout_recv_response(Some(MODEL_WAIT))
        .timeout_recv_body(Some(MODEL_WAIT))
        .timeout_global(Some(REQUEST_LIMIT))
        .build()
        .into();
    open_response(&agent, base, route, Some(body))
}

fn open_response(
    agent: &ureq::Agent,
    base: &str,
    route: &str,
    body: Option<&str>,
) -> Result<HttpResponse, RequestError> {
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
    if (200..300).contains(&status) {
        return Ok(response);
    }
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(RequestError::Network)?;
    Err(RequestError::Http { status, body })
}

fn generate_ollama_cli(
    config: &OllamaConfig,
    prompt: &str,
    check_loading: bool,
    report: &mut impl FnMut(AiProgress),
) -> Result<String, String> {
    let loading = check_loading
        && ollama::cli_running_models().is_ok_and(|running| {
            !running
                .iter()
                .any(|model| ollama_model_name(model) == ollama_model_name(&config.model))
        });
    report(if loading {
        AiProgress::LoadingModel
    } else {
        AiProgress::WaitingForResponse
    });
    ollama::generate_cli_with_progress(config, prompt, || report(AiProgress::Generating))
}

fn ollama_model_name(model: &str) -> &str {
    model.strip_suffix(":latest").unwrap_or(model)
}

fn read_answer(
    mut response: HttpResponse,
    native: bool,
    report: &mut impl FnMut(AiProgress),
) -> Result<String, String> {
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let stream_type = if content_type.starts_with("text/event-stream") {
        Some(StreamFormat::Sse)
    } else if native && content_type.starts_with("application/x-ndjson") {
        Some(StreamFormat::Ndjson)
    } else {
        None
    };
    if let Some(format) = stream_type {
        return read_stream(
            BufReader::new(response.body_mut().as_reader()),
            format,
            report,
        );
    }

    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    if native {
        return ollama::parse_generate_response(&body);
    }
    let completion: Completion = parse(&body).map_err(|error| error.to_string())?;
    completion
        .choices
        .into_iter()
        .find_map(|choice| {
            choice
                .message
                .content
                .filter(|content| !content.trim().is_empty())
        })
        .ok_or_else(|| "The provider returned an empty answer.".to_owned())
}

#[derive(Clone, Copy)]
enum StreamFormat {
    Sse,
    Ndjson,
}

fn read_stream(
    reader: impl BufRead,
    format: StreamFormat,
    report: &mut impl FnMut(AiProgress),
) -> Result<String, String> {
    let mut answer = String::new();
    let mut generating = false;
    let mut finished = false;
    for line in reader.lines() {
        let line = line.map_err(|error| error.to_string())?;
        let data = match format {
            StreamFormat::Sse => match line.strip_prefix("data:") {
                Some(data) => data.trim(),
                None => continue,
            },
            StreamFormat::Ndjson => line.trim(),
        };
        if data.is_empty() {
            continue;
        }
        if data == "[DONE]" {
            finished = true;
            break;
        }
        let value: serde_json::Value = parse(data).map_err(|error| error.to_string())?;
        if let Some(error) = value.get("error").filter(|error| !error.is_null()) {
            return Err(error
                .get("message")
                .unwrap_or(error)
                .as_str()
                .unwrap_or("The provider reported an error during generation.")
                .to_owned());
        }
        let (content, reasoning) = match format {
            StreamFormat::Sse => {
                let choice = &value["choices"][0];
                finished |= choice["finish_reason"].is_string();
                let delta = &choice["delta"];
                let reasoning = delta["reasoning_content"]
                    .as_str()
                    .or(delta["reasoning"].as_str());
                (delta["content"].as_str(), reasoning)
            }
            StreamFormat::Ndjson => {
                finished = value["done"].as_bool().unwrap_or(false);
                (value["response"].as_str(), value["thinking"].as_str())
            }
        };
        if !generating
            && [content, reasoning]
                .into_iter()
                .flatten()
                .any(|text| !text.is_empty())
        {
            generating = true;
            report(AiProgress::Generating);
        }
        answer.push_str(content.unwrap_or_default());
        if finished && matches!(format, StreamFormat::Ndjson) {
            break;
        }
    }
    if !finished {
        return Err("The provider closed the answer stream before it finished.".into());
    }
    if answer.trim().is_empty() {
        return Err("The provider returned an empty answer.".into());
    }
    Ok(answer)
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
