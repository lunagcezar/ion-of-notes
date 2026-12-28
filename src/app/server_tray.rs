//! Native server lifecycle and tray menu.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tokio::sync::oneshot;
use tray_icon::menu::{Menu, MenuItem};

use super::native_tray::{self, ACTIVATE, NativeTray};

pub fn run(addr: &str, database: Option<PathBuf>) -> io::Result<()> {
    let menu = Menu::new();
    menu.append_items(&[
        &MenuItem::with_id("admin", "Server administration", true, None),
        &MenuItem::with_id("restart", "Restart server", true, None),
        &MenuItem::with_id("shutdown", "Shut down server", true, None),
    ])
    .map_err(io::Error::other)?;
    let tray = NativeTray::new("ion-of-notes Server", true, menu, || {})?;
    let mut server = ServerRun::start(addr, database.clone())?;
    let mut restart = false;
    while native_tray::dispatch_messages() {
        for action in tray.take_events() {
            match action.as_str() {
                ACTIVATE | "admin" if server.stop.is_some() => {
                    if let Err(error) = native_tray::open_browser(&admin_url(server.addr)) {
                        eprintln!("Could not open server administration: {error}");
                    }
                }
                "restart" if server.stop.is_some() => {
                    restart = true;
                    server.stop();
                }
                "shutdown" => {
                    restart = false;
                    server.stop();
                }
                _ => {}
            }
        }
        if server.worker.is_finished() {
            server.join()?;
            if !restart {
                return Ok(());
            }
            restart = false;
            server = ServerRun::start(addr, database.clone())?;
        }
        thread::sleep(Duration::from_millis(25));
    }
    server.stop();
    server.join()
}

struct ServerRun {
    addr: SocketAddr,
    stop: Option<oneshot::Sender<()>>,
    worker: JoinHandle<io::Result<()>>,
}

impl ServerRun {
    fn start(addr: &str, database: Option<PathBuf>) -> io::Result<Self> {
        let addr = addr.to_owned();
        let (stop, stopped) = oneshot::channel();
        let (listening, bound) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("native-server".into())
            .spawn(move || serve_controlled(&addr, database, listening, stopped))?;
        match bound.recv() {
            Ok(addr) => Ok(Self {
                addr,
                stop: Some(stop),
                worker,
            }),
            Err(_) => {
                worker
                    .join()
                    .map_err(|_| io::Error::other("server worker panicked"))??;
                Err(io::Error::other("server stopped before binding"))
            }
        }
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    fn join(self) -> io::Result<()> {
        self.worker
            .join()
            .map_err(|_| io::Error::other("server worker panicked"))?
    }
}

pub fn serve_controlled(
    addr: &str,
    database: Option<PathBuf>,
    listening: mpsc::SyncSender<SocketAddr>,
    stopped: oneshot::Receiver<()>,
) -> io::Result<()> {
    let server = super::compose_http_server(database)?;
    crate::server::web::serve_axum_until(
        addr,
        server,
        move |addr| {
            let _ = listening.send(addr);
        },
        async move {
            tokio::select! {
                _ = stopped => {}
                _ = crate::server::web::shutdown_signal() => {}
            }
        },
        true,
    )
}

fn admin_url(mut addr: SocketAddr) -> url::Url {
    if addr.ip().is_unspecified() {
        addr.set_ip(match addr.ip() {
            IpAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            IpAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    url::Url::parse(&format!("http://{addr}/admin")).expect("socket address forms an HTTP URL")
}
