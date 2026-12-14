//! Saraswati's native shell: a window and a tray icon around the same web UI the browser gets.
//!
//! It starts the Saraswati server in-process, or attaches to one that is already running on the
//! configured port (for example `saraswati serve`), then points its window at 127.0.0.1. The page
//! talks to the server over HTTP only, so it needs no Tauri commands.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use saraswati_core::app::Saraswati;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tokio_util::sync::CancellationToken;

/// True when something at `port` answers `/api/health` as Saraswati.
fn saraswati_answers(port: u16) -> bool {
    let address: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(400)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let request = format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut body = String::new();
    let _ = stream.read_to_string(&mut body);
    body.contains("\"name\":\"saraswati\"")
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn open_in_browser(url: &str) {
    let _ = if cfg!(windows) {
        std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}

fn main() {
    let shutdown = CancellationToken::new();
    let stop_on_exit = shutdown.clone();

    let result = tauri::Builder::default()
        .setup(move |app| {
            let saraswati = Arc::new(Saraswati::open().map_err(|e| format!("could not open Saraswati's data: {e}"))?);
            // The built UI ships as a resource next to the program.
            let web_dir = app
                .path()
                .resource_dir()
                .ok()
                .map(|dir| dir.join("web"))
                .filter(|dir| dir.join("index.html").is_file());
            let options = saraswati_server::ServeOptions { port: None, web_dir, lan: None };
            let prepared = saraswati_server::prepare(saraswati.clone(), &options)?;
            let url = prepared.local_url.clone();
            let port = prepared.addresses.first().map(|a| a.port()).unwrap_or(saraswati_server::DEFAULT_PORT);

            if saraswati_answers(port) {
                // A Saraswati server is already running here (for example `saraswati serve`): attach to it.
                drop(prepared);
            } else {
                let server_stop = shutdown.clone();
                let background = saraswati.clone();
                tauri::async_runtime::spawn(async move {
                    // The runtime and the MCP servers come up beside the server, not before it,
                    // so the window appears at once.
                    let warm = background.clone();
                    tokio::spawn(async move {
                        let _ = warm.ensure_ollama().await;
                        let _ = warm.connect_mcp().await;
                    });
                    if let Err(error) = saraswati_server::serve(prepared, server_stop).await {
                        eprintln!("saraswati server: {error}");
                    }
                    background.mcp.disconnect_all().await;
                });
                for _ in 0..100 {
                    if saraswati_answers(port) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }

            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title("Saraswati")
                .inner_size(1320.0, 880.0)
                .min_inner_size(720.0, 480.0)
                .build()?;

            let open = MenuItem::with_id(app, "open", "Open Saraswati", true, None::<&str>)?;
            let browser = MenuItem::with_id(app, "browser", "Open in browser", true, None::<&str>)?;
            let unload = MenuItem::with_id(app, "unload", "Unload models", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit Saraswati", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &browser, &unload, &quit])?;
            let tray_url = url.clone();
            let tray_saraswati = saraswati.clone();
            let mut tray = TrayIconBuilder::with_id("saraswati")
                .tooltip("Saraswati")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "browser" => open_in_browser(&tray_url),
                    "unload" => {
                        let saraswati = tray_saraswati.clone();
                        tauri::async_runtime::spawn(async move {
                            for provider in saraswati.providers().unwrap_or_default() {
                                if let Ok(models) = provider.loaded().await {
                                    for model in models {
                                        let _ = provider.unload(&model.name).await;
                                    }
                                }
                            }
                            saraswati_core::runtime::stop("llamacpp", "llama-server");
                        });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps Saraswati in the tray; "Quit Saraswati" in the tray menu exits.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!());

    match result {
        Ok(app) => {
            app.run(move |_, event| {
                if let tauri::RunEvent::Exit = event {
                    stop_on_exit.cancel();
                    // Runtimes Saraswati started are stopped with it, so no model keeps holding VRAM.
                    saraswati_core::runtime::stop("llamacpp", "llama-server");
                    saraswati_core::runtime::stop("ollama", "ollama");
                }
            });
        }
        Err(error) => {
            eprintln!("Saraswati could not start: {error}");
            std::process::exit(1);
        }
    }
}
