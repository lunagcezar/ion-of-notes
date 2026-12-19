//! Provider-neutral email transport (spec-347).
//!
//! The server owns queueing, consent checks and message construction; this
//! module owns the delivery transport boundary. It ships an HTTPS Resend
//! adapter and an authenticated SMTP submission adapter. SMTP never delivers
//! directly to a recipient MX: an operator configures a relay.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

/// A fully rendered message ready to hand to one provider.
#[derive(Debug, Clone)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub idempotency_key: String,
}

/// The outcome of one transport attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    Accepted,
    Retry,
    Rejected,
}

/// Transport port used by the notification worker and account emails.
pub trait EmailTransport: Send + Sync {
    fn send(&self, message: &EmailMessage) -> DeliveryOutcome;
}

/// Maximum rendered message size accepted before opening a connection.
pub const MAX_EMAIL_BYTES: usize = 512 * 1024;

fn valid_header(value: &str, max: usize) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() <= max
        && !trimmed
            .chars()
            .any(|c| matches!(c, '\r' | '\n' | '\0') || c.is_control())
}

fn valid_recipient(value: &str) -> bool {
    let trimmed = value.trim();
    valid_header(trimmed, 320) && trimmed.contains('@') && !trimmed.chars().any(char::is_whitespace)
}

/// Configuration resolved from environment variables or mounted secret files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmailEnv {
    vars: BTreeMap<String, String>,
}

impl EmailEnv {
    /// Read the process environment.
    pub fn from_process() -> Self {
        let vars = std::env::vars().collect();
        Self { vars }
    }

    /// Build a deterministic environment for tests.
    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let vars = pairs
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        Self { vars }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.vars.get(key).map(String::as_str)
    }

    fn required(&self, key: &str) -> Result<String, String> {
        match self.get(key).map(str::trim).filter(|v| !v.is_empty()) {
            Some(value) => Ok(value.to_string()),
            None => Err(format!("{key} is required")),
        }
    }

    fn secret(&self, name: &str) -> Result<Option<String>, String> {
        if let Some(value) = self.get(name).map(str::trim).filter(|v| !v.is_empty()) {
            return Ok(Some(value.to_string()));
        }
        let file_key = format!("{name}_FILE");
        let Some(path) = self.get(&file_key).map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(path)
            .map_err(|_| format!("could not read secret file for {file_key}"))?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(format!("secret file for {file_key} is empty"));
        }
        Ok(Some(trimmed.to_string()))
    }
}

/// How the SMTP adapter protects the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpSecurity {
    StartTls,
    ImplicitTls,
    /// Plaintext submission is only allowed for explicit development setups.
    Plain,
}

/// Resolved SMTP relay configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub from: String,
    pub username: String,
    pub password: String,
    pub security: SmtpSecurity,
    pub ehlo_domain: String,
}

/// A parsed provider selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmailProviderConfig {
    Resend { key: String, from: String },
    Smtp(SmtpConfig),
}

/// Parse explicit email provider configuration.
///
/// The provider must be named explicitly (`resend` or `smtp`); merely having a
/// secret in the environment never silently selects a provider.
pub fn parse_email_config(env: &EmailEnv) -> Result<Option<EmailProviderConfig>, String> {
    let Some(provider) = env
        .get("ION_OF_NOTES_EMAIL_PROVIDER")
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return Ok(None);
    };
    let from = env.required("ION_OF_NOTES_EMAIL_FROM")?;
    match provider.to_ascii_lowercase().as_str() {
        "resend" => {
            let key = env
                .secret("RESEND_API_KEY")?
                .ok_or_else(|| "RESEND_API_KEY or RESEND_API_KEY_FILE is required".to_string())?;
            Ok(Some(EmailProviderConfig::Resend { key, from }))
        }
        "smtp" => {
            let host = env.required("ION_OF_NOTES_SMTP_HOST")?;
            let username = env.required("ION_OF_NOTES_SMTP_USERNAME")?;
            let password = env.secret("ION_OF_NOTES_SMTP_PASSWORD")?.ok_or_else(|| {
                "ION_OF_NOTES_SMTP_PASSWORD or ION_OF_NOTES_SMTP_PASSWORD_FILE is required"
                    .to_string()
            })?;
            let security_text = env
                .get("ION_OF_NOTES_SMTP_SECURITY")
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("starttls")
                .to_ascii_lowercase();
            let security = match security_text.as_str() {
                "starttls" => SmtpSecurity::StartTls,
                "implicit" | "tls" => SmtpSecurity::ImplicitTls,
                "plain" => SmtpSecurity::Plain,
                other => {
                    return Err(format!(
                        "ION_OF_NOTES_SMTP_SECURITY must be starttls, implicit or plain, not {other:?}"
                    ));
                }
            };
            let insecure = matches!(
                env.get("ION_OF_NOTES_SMTP_INSECURE")
                    .map(str::trim)
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("1" | "true" | "yes")
            );
            if security == SmtpSecurity::Plain && !insecure {
                return Err(
                    "plaintext SMTP requires ION_OF_NOTES_SMTP_INSECURE=1 for development"
                        .to_string(),
                );
            }
            let default_port = match security {
                SmtpSecurity::StartTls => 587,
                SmtpSecurity::ImplicitTls => 465,
                SmtpSecurity::Plain => 25,
            };
            let port = match env
                .get("ION_OF_NOTES_SMTP_PORT")
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                Some(value) => value
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)
                    .ok_or_else(|| "ION_OF_NOTES_SMTP_PORT must be a valid port".to_string())?,
                None => default_port,
            };
            let ehlo_domain = env
                .get("ION_OF_NOTES_SMTP_EHLO")
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or("localhost")
                .to_string();
            Ok(Some(EmailProviderConfig::Smtp(SmtpConfig {
                host,
                port,
                from,
                username,
                password,
                security,
                ehlo_domain,
            })))
        }
        other => Err(format!(
            "ION_OF_NOTES_EMAIL_PROVIDER must be resend or smtp, not {other:?}"
        )),
    }
}

/// Build a send-capable transport from parsed configuration.
pub fn transport_from_config(config: &EmailProviderConfig) -> Arc<dyn EmailTransport> {
    match config {
        EmailProviderConfig::Resend { key, from } => Arc::new(ResendTransport::new(from, key)),
        EmailProviderConfig::Smtp(smtp) => Arc::new(SmtpTransport::new(smtp.clone())),
    }
}

/// Resend HTTPS transport.
pub struct ResendTransport {
    agent: ureq::Agent,
    from: String,
    key: String,
}

impl ResendTransport {
    pub fn new(from: &str, key: &str) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        Self {
            agent,
            from: from.trim().to_string(),
            key: key.trim().to_string(),
        }
    }
}

impl EmailTransport for ResendTransport {
    fn send(&self, message: &EmailMessage) -> DeliveryOutcome {
        if !valid_header(&self.from, 320)
            || !valid_recipient(&message.to)
            || !valid_header(&message.subject, 998)
            || message.text.len() > MAX_EMAIL_BYTES
        {
            return DeliveryOutcome::Rejected;
        }
        let body = serde_json::json!({
            "from": self.from,
            "to": [message.to.trim()],
            "subject": message.subject.trim(),
            "text": message.text,
        })
        .to_string();
        let response = self
            .agent
            .post("https://api.resend.com/emails")
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Content-Type", "application/json")
            .header("Idempotency-Key", message.idempotency_key.trim())
            .send(body.as_str());
        match response {
            Ok(response) if response.status().is_success() => DeliveryOutcome::Accepted,
            Ok(response)
                if response.status().is_server_error()
                    || matches!(response.status().as_u16(), 408 | 409 | 429) =>
            {
                DeliveryOutcome::Retry
            }
            Ok(_) => DeliveryOutcome::Rejected,
            Err(_) => DeliveryOutcome::Retry,
        }
    }
}

/// Authenticated SMTP submission transport (RFC 6409-style relay submission).
pub struct SmtpTransport {
    config: SmtpConfig,
}

impl SmtpTransport {
    pub fn new(config: SmtpConfig) -> Self {
        Self { config }
    }
}

struct SmtpFailure {
    outcome: DeliveryOutcome,
    reason: &'static str,
}

impl SmtpFailure {
    fn retry(reason: &'static str) -> Self {
        Self {
            outcome: DeliveryOutcome::Retry,
            reason,
        }
    }
    fn rejected(reason: &'static str) -> Self {
        Self {
            outcome: DeliveryOutcome::Rejected,
            reason,
        }
    }
}

fn response_retry(code: u16) -> bool {
    (400..500).contains(&code)
}

enum SmtpStream {
    Plain(TcpStream),
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl SmtpStream {
    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            SmtpStream::Plain(stream) => stream.write_all(data),
            SmtpStream::Tls(stream) => stream.write_all(data),
        }
    }

    fn read_byte(&mut self) -> io::Result<u8> {
        let mut byte = [0u8; 1];
        match self {
            SmtpStream::Plain(stream) => {
                stream.read_exact(&mut byte)?;
            }
            SmtpStream::Tls(stream) => {
                stream.read_exact(&mut byte)?;
            }
        }
        Ok(byte[0])
    }

    fn read_line(&mut self) -> io::Result<String> {
        let mut line = Vec::new();
        loop {
            let byte = self.read_byte()?;
            line.push(byte);
            if line.len() > 4096 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "SMTP line too long",
                ));
            }
            if byte == b'\n' {
                break;
            }
        }
        if line.ends_with(b"\r\n") {
            line.truncate(line.len() - 2);
        } else if line.ends_with(b"\n") {
            line.truncate(line.len() - 1);
        }
        String::from_utf8(line)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "SMTP line is not UTF-8"))
    }

    fn read_response(&mut self) -> io::Result<(u16, String)> {
        let mut collected = String::new();
        let mut code = 0;
        loop {
            let line = self.read_line()?;
            if line.len() < 3 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "short SMTP response",
                ));
            }
            let current = line[..3].parse::<u16>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "bad SMTP response code")
            })?;
            if code == 0 {
                code = current;
            }
            if line.as_bytes().get(3) == Some(&b' ') {
                collected.push_str(&line[4.min(line.len())..]);
                break;
            }
            if line.as_bytes().get(3) == Some(&b'-') {
                collected.push_str(&line[4.min(line.len())..]);
                collected.push('\n');
                continue;
            }
            // Tolerate servers that omit the space separator.
            collected.push_str(&line[3..]);
            break;
        }
        Ok((code, collected))
    }

    fn start_tls(self, host: &str) -> Result<SmtpStream, SmtpFailure> {
        let tcp = match self {
            SmtpStream::Plain(tcp) => tcp,
            SmtpStream::Tls(_) => return Err(SmtpFailure::rejected("already encrypted")),
        };
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| SmtpFailure::retry("TLS setup failed"))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|_| SmtpFailure::rejected("invalid SMTP host name"))?;
        let connection = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|_| SmtpFailure::retry("TLS setup failed"))?;
        let mut stream = rustls::StreamOwned::new(connection, tcp);
        // Force the handshake before the SMTP conversation continues.
        stream
            .conn
            .complete_io(&mut stream.sock)
            .map_err(|_| SmtpFailure::retry("TLS handshake failed"))?;
        Ok(SmtpStream::Tls(Box::new(stream)))
    }
}

fn send_command(stream: &mut SmtpStream, command: &str) -> Result<(u16, String), SmtpFailure> {
    let mut wire = String::with_capacity(command.len() + 2);
    wire.push_str(command);
    wire.push_str("\r\n");
    stream
        .write_all(wire.as_bytes())
        .map_err(|_| SmtpFailure::retry("SMTP write failed"))?;
    stream
        .read_response()
        .map_err(|_| SmtpFailure::retry("SMTP read failed"))
}

fn expect_code(
    stream: &mut SmtpStream,
    command: &str,
    accepted: &[u16],
) -> Result<(u16, String), SmtpFailure> {
    let (code, text) = send_command(stream, command)?;
    if accepted.contains(&code) {
        Ok((code, text))
    } else if response_retry(code) {
        Err(SmtpFailure::retry("SMTP temporary failure"))
    } else {
        Err(SmtpFailure::rejected("SMTP rejected command"))
    }
}

fn read_greeting(stream: &mut SmtpStream, accepted: &[u16]) -> Result<String, SmtpFailure> {
    let (code, text) = stream
        .read_response()
        .map_err(|_| SmtpFailure::retry("SMTP greeting failed"))?;
    if accepted.contains(&code) {
        Ok(text)
    } else if response_retry(code) {
        Err(SmtpFailure::retry("SMTP temporary greeting"))
    } else {
        Err(SmtpFailure::rejected("SMTP rejected greeting"))
    }
}

fn render_message(config_from: &str, message: &EmailMessage) -> Result<String, SmtpFailure> {
    if !valid_header(config_from, 320)
        || !valid_recipient(&message.to)
        || !valid_header(&message.subject, 998)
    {
        return Err(SmtpFailure::rejected("invalid email header"));
    }
    let message_id = if message.idempotency_key.trim().is_empty() {
        format!("<{}@ion-of-notes.local>", uuid::Uuid::new_v4())
    } else {
        format!(
            "<{}@ion-of-notes.local>",
            crate::auth::hash_token(message.idempotency_key.trim())
        )
    };
    let mut data = format!(
        "From: {}\r\nTo: {}\r\nSubject: {}\r\nDate: {}\r\nMessage-ID: {}\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n",
        config_from.trim(),
        message.to.trim(),
        message.subject.trim(),
        jiff::Timestamp::now(),
        message_id
    );
    let normalized = message.text.replace("\r\n", "\n").replace('\r', "\n");
    let mut body = String::new();
    for (index, line) in normalized.split('\n').enumerate() {
        if index > 0 {
            body.push_str("\r\n");
        }
        if line.starts_with('.') {
            body.push('.');
        }
        body.push_str(line);
    }
    data.push_str(&body);
    if data.len() > MAX_EMAIL_BYTES {
        return Err(SmtpFailure::rejected("email exceeds size limit"));
    }
    Ok(data)
}

fn smtp_conversation(config: &SmtpConfig, message: &EmailMessage) -> Result<(), SmtpFailure> {
    let data = render_message(&config.from, message)?;
    if !valid_header(&config.host, 255) || config.port == 0 {
        return Err(SmtpFailure::rejected("invalid SMTP host"));
    }
    let address = (config.host.as_str(), config.port)
        .to_socket_addrs()
        .map_err(|_| SmtpFailure::retry("SMTP host lookup failed"))?
        .next()
        .ok_or_else(|| SmtpFailure::retry("SMTP host has no address"))?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(8))
        .map_err(|_| SmtpFailure::retry("SMTP connection failed"))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(8)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(8)));
    let mut stream = match config.security {
        SmtpSecurity::ImplicitTls => SmtpStream::Plain(tcp).start_tls(&config.host)?,
        SmtpSecurity::StartTls | SmtpSecurity::Plain => SmtpStream::Plain(tcp),
    };
    read_greeting(&mut stream, &[220])?;
    let ehlo = format!("EHLO {}", config.ehlo_domain.trim());
    let (_, mut ehlo_text) = expect_code(&mut stream, &ehlo, &[250])?;
    if config.security == SmtpSecurity::StartTls {
        expect_code(&mut stream, "STARTTLS", &[220])?;
        stream = stream.start_tls(&config.host)?;
        let (_, reassigned) = expect_code(&mut stream, &ehlo, &[250])?;
        ehlo_text = reassigned;
    }
    let capabilities = ehlo_text.to_ascii_uppercase();
    if capabilities.contains("AUTH") {
        let offers_plain = capabilities
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "PLAIN");
        let offers_login = capabilities
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "LOGIN");
        if offers_plain {
            let token = BASE64.encode(format!("\0{}\0{}", config.username.trim(), config.password));
            let (code, _) = send_command(&mut stream, &format!("AUTH PLAIN {token}"))?;
            if !matches!(code, 235 | 503) {
                return Err(if response_retry(code) {
                    SmtpFailure::retry("SMTP authentication temporary failure")
                } else {
                    SmtpFailure::rejected("SMTP authentication rejected")
                });
            }
        } else if offers_login {
            expect_code(&mut stream, "AUTH LOGIN", &[334])?;
            expect_code(
                &mut stream,
                &BASE64.encode(config.username.trim().as_bytes()),
                &[334],
            )?;
            let (code, _) = send_command(&mut stream, &BASE64.encode(config.password.as_bytes()))?;
            if !matches!(code, 235 | 503) {
                return Err(if response_retry(code) {
                    SmtpFailure::retry("SMTP authentication temporary failure")
                } else {
                    SmtpFailure::rejected("SMTP authentication rejected")
                });
            }
        } else {
            return Err(SmtpFailure::rejected(
                "SMTP server has no supported AUTH method",
            ));
        }
    } else {
        return Err(SmtpFailure::rejected("SMTP server does not advertise AUTH"));
    }
    expect_code(
        &mut stream,
        &format!("MAIL FROM:<{}>", config.from.trim()),
        &[250],
    )?;
    expect_code(
        &mut stream,
        &format!("RCPT TO:<{}>", message.to.trim()),
        &[250, 251],
    )?;
    expect_code(&mut stream, "DATA", &[354])?;
    let mut wire = data.into_bytes();
    wire.extend_from_slice(b"\r\n.\r\n");
    stream
        .write_all(&wire)
        .map_err(|_| SmtpFailure::retry("SMTP data write failed"))?;
    let (code, _) = stream
        .read_response()
        .map_err(|_| SmtpFailure::retry("SMTP data response failed"))?;
    if code != 250 {
        return Err(if response_retry(code) {
            SmtpFailure::retry("SMTP data temporary failure")
        } else {
            SmtpFailure::rejected("SMTP data rejected")
        });
    }
    let _ = send_command(&mut stream, "QUIT");
    Ok(())
}

impl EmailTransport for SmtpTransport {
    fn send(&self, message: &EmailMessage) -> DeliveryOutcome {
        match smtp_conversation(&self.config, message) {
            Ok(()) => DeliveryOutcome::Accepted,
            Err(failure) => {
                tracing::warn!(reason = failure.reason, "SMTP email delivery failed");
                failure.outcome
            }
        }
    }
}
