#![cfg(all(feature = "native-tray", any(windows, target_os = "linux")))]

use std::{process::Command, sync::mpsc, thread, time::Duration};

mod common;

#[test]
fn packaged_server_still_starts_without_the_tray_flag() {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Stdio};

    struct ServerProcess(Child);

    impl Drop for ServerProcess {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let root = common::temp_dir("native-server-headless-smoke");
    let mut server = ServerProcess(
        Command::new(env!("CARGO_BIN_EXE_ion-of-notes-server"))
            .args(["--serve", "127.0.0.1:0"])
            .env("ION_OF_NOTES_DATA_DIR", &root)
            .env_remove("ION_OF_NOTES_DEPLOYMENT_MODE")
            .env_remove("ION_OF_NOTES_POSTGRES_URL")
            .env_remove("ION_OF_NOTES_REDIS_URL")
            .stdout(Stdio::piped())
            .spawn()
            .expect("start packaged binary"),
    );
    let output = server.0.stdout.take().unwrap();
    let (listening, ready) = mpsc::sync_channel(1);
    let reader = thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if let Some(url) = line.strip_prefix("ion-of-notes API listening on ") {
                let _ = listening.send(url.to_owned());
                return;
            }
        }
    });
    let url = ready
        .recv_timeout(Duration::from_secs(15))
        .expect("server bound");
    let response = ureq::get(format!("{url}/ready"))
        .call()
        .expect("readiness probe");
    assert_eq!(response.status(), 200);
    drop(server);
    reader.join().unwrap();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_control_drains_and_rebinds_the_same_listener() {
    if std::env::var_os("ION_SERVER_TRAY_SMOKE_CHILD").is_none() {
        let root = common::temp_dir("server-tray-smoke");
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_control_drains_and_rebinds_the_same_listener",
            ])
            .env("ION_SERVER_TRAY_SMOKE_CHILD", "1")
            .env("ION_OF_NOTES_DATA_DIR", &root)
            .env_remove("ION_OF_NOTES_DEPLOYMENT_MODE")
            .env_remove("ION_OF_NOTES_POSTGRES_URL")
            .env_remove("ION_OF_NOTES_REDIS_URL")
            .output()
            .expect("run isolated server lifecycle");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        std::fs::remove_dir_all(root).unwrap();
        return;
    }

    let mut addr = "127.0.0.1:0".to_owned();
    let mut created = None;
    for _ in 0..2 {
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (listening, ready) = mpsc::sync_channel(1);
        let bind = addr.clone();
        let server = thread::spawn(move || {
            ion_of_notes::app::server_tray::serve_controlled(&bind, None, listening, stopped)
        });
        addr = ready
            .recv_timeout(Duration::from_secs(15))
            .expect("server bound")
            .to_string();
        assert_eq!(
            ureq::get(format!("http://{addr}/ready"))
                .call()
                .unwrap()
                .status(),
            200
        );
        let admin = ureq::get(format!("http://{addr}/admin"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert!(admin.contains("Server administration"));
        let token = ion_of_notes::server::OWNER_TOKEN;
        let transport = ion_of_notes::remote::RemoteRest::connect(&format!("http://{addr}"), token);
        let mut client = ion_of_notes::client::Client::with_token(transport, token);
        if let Some(id) = created.as_deref() {
            assert_eq!(
                client.workspace().unwrap().page(id).unwrap().title,
                "Restart smoke"
            );
        } else {
            let draft = ion_of_notes::model::PageDraft {
                title: "Restart smoke".into(),
                icon: String::new(),
                parent: None,
            };
            created = Some(client.create_page(&draft).unwrap().id.clone());
        }
        stop.send(()).unwrap();
        server.join().unwrap().unwrap();
    }
}
