use ion_of_notes::email::{
    DeliveryOutcome, EmailEnv, EmailMessage, EmailProviderConfig, EmailTransport, ResendTransport,
    SmtpConfig, SmtpSecurity, SmtpTransport, parse_email_config, transport_from_config,
};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

fn message(to: &str, subject: &str, text: &str) -> EmailMessage {
    EmailMessage {
        to: to.to_string(),
        subject: subject.to_string(),
        text: text.to_string(),
        idempotency_key: "stable-key-1".to_string(),
    }
}

#[test]
fn email_configuration_is_absent_unless_a_provider_is_named_explicitly() {
    let empty = EmailEnv::default();
    assert_eq!(parse_email_config(&empty).unwrap(), None);

    let only_secret = EmailEnv::from_pairs([
        ("RESEND_API_KEY", "re_secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert_eq!(parse_email_config(&only_secret).unwrap(), None);

    let resend = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "resend"),
        ("RESEND_API_KEY", "re_secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert_eq!(
        parse_email_config(&resend).unwrap(),
        Some(EmailProviderConfig::Resend {
            key: "re_secret".into(),
            from: "notes@example.com".into()
        })
    );

    let missing_key = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "resend"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert!(parse_email_config(&missing_key).is_err());

    let unknown = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "carrier-pigeon"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert!(
        parse_email_config(&unknown)
            .unwrap_err()
            .contains("resend or smtp")
    );
}

#[test]
fn smtp_configuration_validates_security_and_secret_files() {
    let base = [
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "relay.example.com"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD", "smtp-secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ];
    let env = EmailEnv::from_pairs(base);
    let Some(EmailProviderConfig::Smtp(config)) = parse_email_config(&env).unwrap() else {
        panic!("expected SMTP configuration");
    };
    assert_eq!(config.port, 587);
    assert_eq!(config.security, SmtpSecurity::StartTls);
    assert_eq!(config.ehlo_domain, "localhost");

    let implicit = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "relay.example.com"),
        ("ION_OF_NOTES_SMTP_SECURITY", "implicit"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD", "smtp-secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    let Some(EmailProviderConfig::Smtp(config)) = parse_email_config(&implicit).unwrap() else {
        panic!("expected SMTP configuration");
    };
    assert_eq!(config.port, 465);
    assert_eq!(config.security, SmtpSecurity::ImplicitTls);

    let plain_text = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "127.0.0.1"),
        ("ION_OF_NOTES_SMTP_SECURITY", "plain"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD", "smtp-secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert!(
        parse_email_config(&plain_text).is_err(),
        "plaintext needs the explicit dev override"
    );

    let plain_dev = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "127.0.0.1"),
        ("ION_OF_NOTES_SMTP_SECURITY", "plain"),
        ("ION_OF_NOTES_SMTP_INSECURE", "1"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD", "smtp-secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    let Some(EmailProviderConfig::Smtp(config)) = parse_email_config(&plain_dev).unwrap() else {
        panic!("expected SMTP configuration");
    };
    assert_eq!(config.port, 25);
    assert_eq!(config.security, SmtpSecurity::Plain);

    let invalid_port = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "relay.example.com"),
        ("ION_OF_NOTES_SMTP_PORT", "not-a-port"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD", "smtp-secret"),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert!(parse_email_config(&invalid_port).is_err());
}

#[test]
fn provider_secrets_can_come_from_mounted_files() {
    let dir = std::env::temp_dir().join(format!("ion-email-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let key_file = dir.join("resend.txt");
    std::fs::write(&key_file, "  re_from_file  \n").unwrap();
    let env = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "resend"),
        ("RESEND_API_KEY_FILE", key_file.to_str().unwrap()),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert_eq!(
        parse_email_config(&env).unwrap(),
        Some(EmailProviderConfig::Resend {
            key: "re_from_file".into(),
            from: "notes@example.com".into()
        })
    );

    let password_file = dir.join("smtp.txt");
    std::fs::write(&password_file, "password-from-file").unwrap();
    let smtp = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "relay.example.com"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        (
            "ION_OF_NOTES_SMTP_PASSWORD_FILE",
            password_file.to_str().unwrap(),
        ),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    let Some(EmailProviderConfig::Smtp(config)) = parse_email_config(&smtp).unwrap() else {
        panic!("expected SMTP configuration");
    };
    assert_eq!(config.password, "password-from-file");

    let empty = dir.join("empty.txt");
    std::fs::write(&empty, " \n").unwrap();
    let bad = EmailEnv::from_pairs([
        ("ION_OF_NOTES_EMAIL_PROVIDER", "smtp"),
        ("ION_OF_NOTES_SMTP_HOST", "relay.example.com"),
        ("ION_OF_NOTES_SMTP_USERNAME", "mailer"),
        ("ION_OF_NOTES_SMTP_PASSWORD_FILE", empty.to_str().unwrap()),
        ("ION_OF_NOTES_EMAIL_FROM", "notes@example.com"),
    ]);
    assert!(parse_email_config(&bad).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[derive(Clone, Copy)]
enum FakeAuth {
    Plain,
    Login,
    None,
}

struct FakeSmtp {
    port: u16,
    captured: Receiver<(Vec<String>, String)>,
    handle: JoinHandle<()>,
}

fn fake_smtp(auth: FakeAuth, rcpt_code: u16) -> FakeSmtp {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, captured) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut reader = BufReader::new(stream);
        let mut commands = Vec::new();
        let mut data = String::new();
        let write = |reader: &mut BufReader<std::net::TcpStream>, text: &str| {
            reader.get_mut().write_all(text.as_bytes()).unwrap();
            reader.get_mut().flush().unwrap();
        };
        write(&mut reader, "220 localhost ESMTP\r\n");
        loop {
            let mut line = String::new();
            let read = reader.read_line(&mut line).unwrap_or(0);
            if read == 0 {
                break;
            }
            let command = line.trim_end().to_string();
            commands.push(command.clone());
            let upper = command.to_ascii_uppercase();
            if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                let mut response = String::from("250-localhost\r\n");
                match auth {
                    FakeAuth::Plain => response.push_str("250-AUTH PLAIN LOGIN\r\n"),
                    FakeAuth::Login => response.push_str("250-AUTH LOGIN\r\n"),
                    FakeAuth::None => response.push_str("250-HELP\r\n"),
                }
                response.push_str("250 OK\r\n");
                write(&mut reader, &response);
            } else if upper.starts_with("AUTH PLAIN ") {
                write(&mut reader, "235 2.7.0 authenticated\r\n");
            } else if upper == "AUTH LOGIN" {
                write(&mut reader, "334 VXNlcm5hbWU6\r\n");
                let mut username = String::new();
                reader.read_line(&mut username).unwrap();
                commands.push(username.trim_end().to_string());
                write(&mut reader, "334 UGFzc3dvcmQ6\r\n");
                let mut password = String::new();
                reader.read_line(&mut password).unwrap();
                commands.push(password.trim_end().to_string());
                write(&mut reader, "235 2.7.0 authenticated\r\n");
            } else if upper.starts_with("MAIL FROM:") {
                write(&mut reader, "250 OK\r\n");
            } else if upper.starts_with("RCPT TO:") {
                if rcpt_code == 250 {
                    write(&mut reader, "250 OK\r\n");
                } else {
                    write(&mut reader, &format!("{rcpt_code} recipient refused\r\n"));
                }
            } else if upper == "DATA" {
                write(&mut reader, "354 End data with <CR><LF>.<CR><LF>\r\n");
                loop {
                    let mut data_line = String::new();
                    let n = reader.read_line(&mut data_line).unwrap_or(0);
                    if n == 0 || data_line == ".\r\n" || data_line == ".\n" {
                        break;
                    }
                    data.push_str(&data_line);
                }
                write(&mut reader, "250 2.0.0 queued\r\n");
            } else if upper == "QUIT" {
                write(&mut reader, "221 Bye\r\n");
                break;
            } else {
                write(&mut reader, "500 Unknown command\r\n");
            }
        }
        let _ = tx.send((commands, data));
    });
    FakeSmtp {
        port,
        captured,
        handle,
    }
}

fn plain_config(port: u16) -> SmtpConfig {
    SmtpConfig {
        host: "127.0.0.1".into(),
        port,
        from: "notes@example.com".into(),
        username: "mailer".into(),
        password: "smtp-secret".into(),
        security: SmtpSecurity::Plain,
        ehlo_domain: "localhost".into(),
    }
}

#[test]
fn smtp_transport_authenticates_and_sends_canonical_message_with_dot_stuffing() {
    let fake = fake_smtp(FakeAuth::Plain, 250);
    let transport = SmtpTransport::new(plain_config(fake.port));
    let outcome = transport.send(&message(
        "person@example.com",
        "Hello there",
        "line1\n.\nline3",
    ));
    assert_eq!(outcome, DeliveryOutcome::Accepted);
    let (commands, data) = fake.captured.recv_timeout(Duration::from_secs(5)).unwrap();
    fake.handle.join().unwrap();
    assert!(commands.iter().any(|c| c.starts_with("EHLO ")));
    assert!(
        commands
            .iter()
            .any(|c| c == "MAIL FROM:<notes@example.com>")
    );
    assert!(commands.iter().any(|c| c == "RCPT TO:<person@example.com>"));
    let expected_auth = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        "\0mailer\0smtp-secret",
    );
    assert!(
        commands
            .iter()
            .any(|c| c == &format!("AUTH PLAIN {expected_auth}"))
    );
    assert!(data.contains("From: notes@example.com\r\n"));
    assert!(data.contains("To: person@example.com\r\n"));
    assert!(data.contains("Subject: Hello there\r\n"));
    assert!(data.contains("\r\n\r\nline1\r\n..\r\nline3\r\n"));
    let message_id = format!(
        "<{}@ion-of-notes.local>",
        ion_of_notes::auth::hash_token("stable-key-1")
    );
    assert!(data.contains(&format!("Message-ID: {message_id}\r\n")));
    assert!(
        !data.contains("smtp-secret"),
        "credentials never enter DATA"
    );
}

#[test]
fn smtp_transport_supports_login_authentication_when_plain_is_not_offered() {
    let fake = fake_smtp(FakeAuth::Login, 250);
    let transport = SmtpTransport::new(plain_config(fake.port));
    assert_eq!(
        transport.send(&message("person@example.com", "Hi", "body")),
        DeliveryOutcome::Accepted
    );
    let (commands, _) = fake.captured.recv_timeout(Duration::from_secs(5)).unwrap();
    fake.handle.join().unwrap();
    assert!(commands.iter().any(|c| c == "AUTH LOGIN"));
    assert!(commands.iter().any(|c| c == "bWFpbGVy"));
    assert!(commands.iter().any(|c| c == "c210cC1zZWNyZXQ="));
}

#[test]
fn smtp_transport_classifies_permanent_and_temporary_failures() {
    let refused = fake_smtp(FakeAuth::Plain, 250);
    let transport = SmtpTransport::new(plain_config(refused.port));
    assert_eq!(
        transport.send(&message("person@example.com", "Hi", "body")),
        DeliveryOutcome::Accepted
    );
    refused.handle.join().unwrap();
    let _ = refused.captured.recv_timeout(Duration::from_secs(1));

    let permanent = fake_smtp(FakeAuth::Plain, 550);
    let transport = SmtpTransport::new(plain_config(permanent.port));
    assert_eq!(
        transport.send(&message("person@example.com", "Hi", "body")),
        DeliveryOutcome::Rejected
    );
    permanent.handle.join().unwrap();

    let temporary = fake_smtp(FakeAuth::Plain, 451);
    let transport = SmtpTransport::new(plain_config(temporary.port));
    assert_eq!(
        transport.send(&message("person@example.com", "Hi", "body")),
        DeliveryOutcome::Retry
    );
    temporary.handle.join().unwrap();

    let no_auth = fake_smtp(FakeAuth::None, 250);
    let transport = SmtpTransport::new(plain_config(no_auth.port));
    assert_eq!(
        transport.send(&message("person@example.com", "Hi", "body")),
        DeliveryOutcome::Rejected
    );
    no_auth.handle.join().unwrap();
}

#[test]
fn smtp_transport_rejects_unsafe_headers_and_oversize_before_connecting() {
    let closed_port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let transport = SmtpTransport::new(plain_config(closed_port));
    assert_eq!(
        transport.send(&message(
            "person@example.com\r\nRCPT TO:<x@y>",
            "Hi",
            "body"
        )),
        DeliveryOutcome::Rejected
    );
    assert_eq!(
        transport.send(&message("person@example.com", "Hi\r\nBcc: x@y", "body")),
        DeliveryOutcome::Rejected
    );
    assert_eq!(
        transport.send(&message(
            "person@example.com",
            "Hi",
            &"a".repeat(600 * 1024)
        )),
        DeliveryOutcome::Rejected
    );

    let resend = ResendTransport::new("notes@example.com", "key");
    assert_eq!(
        resend.send(&message("bad\r\nheader", "Hi", "body")),
        DeliveryOutcome::Rejected
    );
    assert_eq!(
        ResendTransport::new("bad\r\nfrom", "key").send(&message("a@b.c", "Hi", "body")),
        DeliveryOutcome::Rejected
    );
    let _ = transport_from_config(&EmailProviderConfig::Resend {
        key: "k".into(),
        from: "notes@example.com".into(),
    });
}
