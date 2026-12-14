//! Saraswati server: REST + SSE on 127.0.0.1 over `saraswati-core`, plus the built web UI.
//!
//! This is a library so that `saraswati serve` (the CLI) and the Tauri shell can both run it
//! in-process. Every `/api` route except `/api/health` needs the bearer token. Requests whose
//! `Host` header is not one of the addresses the server listens on are refused, which stops a
//! web page from reaching the API through DNS rebinding. No CORS headers are ever sent.

mod comfy_routes;
mod lab_routes;
mod routes;
mod studio_routes;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use saraswati_core::app::Saraswati;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// Default loopback port. Chosen away from 8080 (llama-server's old default) and 11434 (Ollama).
pub const DEFAULT_PORT: u16 = 7777;

/// The server reports the core version it was built against.
pub fn version() -> &'static str {
    saraswati_core::VERSION
}

pub struct ServerState {
    pub app: Arc<Saraswati>,
    pub token: String,
    /// Turns in progress, by conversation id, so they can be stopped.
    pub turns: Mutex<HashMap<String, CancellationToken>>,
    pub web_dir: Option<PathBuf>,
    /// `host:port` values a request's `Host` header may carry.
    pub allowed_hosts: Vec<String>,
    /// The address to open on this computer, with the token in the fragment.
    pub local_url: String,
    /// The address to open from another device on the local network, when that is switched on
    /// and this server is listening there.
    pub lan_url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ServeOptions {
    /// Overrides the saved port.
    pub port: Option<u16>,
    /// Folder with the built web UI (`index.html` inside). Found automatically when `None`.
    pub web_dir: Option<PathBuf>,
    /// Overrides the saved local-network setting for this run (`serve --lan`).
    pub lan: Option<bool>,
}

/// Where the built UI is: `SARASWATI_WEB_DIR`, `web` next to the program, or `web/dist` in the project.
pub fn find_web_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("SARASWATI_WEB_DIR").filter(|d| !d.is_empty()) {
        candidates.push(dir.into());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("web"));
        // Installed layout: the command-line tool lives in `bin` under the app's folder.
        if let Some(parent) = dir.parent() {
            candidates.push(parent.join("web"));
        }
    }
    if let Some(project) = saraswati_core::settings::project_dir() {
        candidates.push(project.join("web").join("dist"));
    }
    candidates.into_iter().find(|dir| dir.join("index.html").is_file())
}

/// The first address on this machine in 100.64.0.0/10, which is where Tailscale puts its interface.
pub fn tailscale_address() -> Option<Ipv4Addr> {
    let networks = sysinfo::Networks::new_with_refreshed_list();
    for data in networks.values() {
        for network in data.ip_networks() {
            if let IpAddr::V4(v4) = network.addr {
                let octets = v4.octets();
                if octets[0] == 100 && (64..128).contains(&octets[1]) {
                    return Some(v4);
                }
            }
        }
    }
    None
}

/// This computer's address on the local network: the private IPv4 address of the interface that
/// carries the default route. Asking the system which local address it would use to reach an
/// outside address needs no packet to be sent (the address below is reserved for documentation).
pub fn lan_address() -> Option<Ipv4Addr> {
    let routed = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).and_then(|_| socket.local_addr()))
        .ok()
        .and_then(|address| match address.ip() {
            IpAddr::V4(v4) if v4.is_private() => Some(v4),
            _ => None,
        });
    routed.or_else(|| {
        // No default route (an isolated network): take the first private address there is.
        let networks = sysinfo::Networks::new_with_refreshed_list();
        networks.values().flat_map(|data| data.ip_networks().iter()).find_map(|network| match network.addr {
            IpAddr::V4(v4) if v4.is_private() => Some(v4),
            _ => None,
        })
    })
}

/// A QR code for `text` as an SVG image (black on white, with a quiet margin).
pub fn qr_svg(text: &str) -> Option<String> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color>()
            .min_dimensions(240, 240)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .build(),
    )
}

/// The same QR code drawn with block characters, for a terminal.
pub fn qr_terminal(text: &str) -> Option<String> {
    use qrcode::render::unicode::Dense1x2;
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    Some(code.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build())
}

/// What `prepare` worked out: the router and the addresses to listen on.
pub struct Prepared {
    pub router: Router,
    pub state: Arc<ServerState>,
    pub addresses: Vec<SocketAddr>,
    /// The address to open in a browser, with the token in the fragment (never sent to a server).
    pub local_url: String,
    /// The address for other devices on the local network, when that is on.
    pub lan_url: Option<String>,
    pub notes: Vec<String>,
}

/// Builds the router and decides where to listen. Loopback always; this computer's own
/// local-network address only when that is switched on; the Tailscale interface only when remote
/// access is switched on; never `0.0.0.0`.
pub fn prepare(app: Arc<Saraswati>, options: &ServeOptions) -> Result<Prepared, String> {
    let settings = app.settings.server().map_err(|e| e.to_string())?;
    let port = options.port.unwrap_or(settings.port);
    let mut addresses = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)];
    let mut allowed_hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let mut notes = Vec::new();
    if settings.remote_access {
        match tailscale_address() {
            Some(address) => {
                addresses.push(SocketAddr::new(IpAddr::V4(address), port));
                allowed_hosts.push(format!("{address}:{port}"));
                notes.push(format!("remote access is on: also listening on the Tailscale address {address}:{port} (token required)"));
            }
            None => notes.push(
                "remote access is on, but no Tailscale interface was found; listening on this computer only"
                    .into(),
            ),
        }
    }
    let mut lan_url = None;
    if options.lan.unwrap_or(settings.lan_access) {
        match lan_address() {
            Some(address) => {
                addresses.push(SocketAddr::new(IpAddr::V4(address), port));
                allowed_hosts.push(format!("{address}:{port}"));
                // The computer's name also works on most home networks.
                if let Some(host) = sysinfo::System::host_name().filter(|h| !h.is_empty()) {
                    let host = host.to_lowercase();
                    allowed_hosts.push(format!("{host}:{port}"));
                    allowed_hosts.push(format!("{host}.local:{port}"));
                }
                lan_url = Some(format!("http://{address}:{port}/#token={}", settings.token));
                notes.push(format!(
                    "local-network access is on: also listening on {address}:{port} (token required, plain HTTP inside your network)"
                ));
            }
            None => notes.push(
                "local-network access is on, but this computer has no private network address; listening on this computer only"
                    .into(),
            ),
        }
    }
    let web_dir = options.web_dir.clone().or_else(find_web_dir);
    if web_dir.is_none() {
        notes.push("the web UI is not built (run `npm run build` in web/); the API works without it".into());
    }
    let state = Arc::new(ServerState {
        app,
        token: settings.token.clone(),
        turns: Mutex::new(HashMap::new()),
        web_dir,
        allowed_hosts,
        local_url: format!("http://127.0.0.1:{port}/#token={}", settings.token),
        lan_url: lan_url.clone(),
    });
    let router = routes::router(state.clone());
    Ok(Prepared {
        router,
        state,
        addresses,
        local_url: format!("http://127.0.0.1:{port}/#token={}", settings.token),
        lan_url,
        notes,
    })
}

/// Runs the server until `shutdown` fires.
pub async fn serve(prepared: Prepared, shutdown: CancellationToken) -> Result<(), String> {
    let mut tasks = Vec::new();
    for address in &prepared.addresses {
        let listener = tokio::net::TcpListener::bind(address).await.map_err(|e| {
            format!("could not listen on {address}: {e}. Is another Saraswati server running?")
        })?;
        let router = prepared.router.clone();
        let stop = shutdown.clone();
        tasks.push(tokio::spawn(async move {
            let service = router.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(listener, service)
                .with_graceful_shutdown(async move { stop.cancelled().await })
                .await;
        }));
    }
    shutdown.cancelled().await;
    // Stop turns that are still running so the process can exit.
    for (_, token) in prepared.state.turns.lock().await.drain() {
        token.cancel();
    }
    for task in tasks {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), task).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_port_is_not_a_known_neighbour() {
        assert!(![8080, 11434, 8181].contains(&super::DEFAULT_PORT));
    }
}
