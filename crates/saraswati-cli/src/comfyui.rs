//! `saraswati comfyui`: start, stop and inspect the ComfyUI that comes with Saraswati.

use std::sync::Arc;

use anyhow::{Result, anyhow};
use clap::Subcommand;
use saraswati_core::app::Saraswati;
use saraswati_core::comfyui;

#[derive(Subcommand)]
pub enum ComfyCommand {
    /// Whether ComfyUI is installed and running, and where its files are.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Start ComfyUI on this computer and hand it the GPU (chat models are unloaded).
    Start {
        /// Let its page reach the internet and switch its cloud nodes on. Off by default.
        #[arg(long)]
        online: bool,
        /// Also open it in the browser.
        #[arg(long)]
        open: bool,
    },
    /// Stop the ComfyUI Saraswati started.
    Stop {
        /// Stop it even if it is working on something.
        #[arg(long)]
        force: bool,
    },
    /// Open ComfyUI in this computer's browser.
    Open,
}

pub async fn run(app: Arc<Saraswati>, command: ComfyCommand) -> Result<i32> {
    match command {
        ComfyCommand::Status { json } => {
            let status = comfyui::status().await;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
                return Ok(0);
            }
            let mark = |ok: bool| if ok { "ok  " } else { "todo" };
            println!(
                "{}  ComfyUI: {}",
                mark(status.installed),
                status.root.as_deref().or(status.hint.as_deref()).unwrap_or_default()
            );
            let state = match (status.running, status.ready, status.external) {
                (_, true, true) => {
                    "something answers at its address that Saraswati did not start; left alone".to_string()
                }
                (true, true, _) => format!(
                    "running at {} (version {}, PyTorch {}, {}){}",
                    status.url,
                    status.version.as_deref().unwrap_or("?"),
                    status.pytorch.as_deref().unwrap_or("?"),
                    status.gpu.as_deref().unwrap_or("no GPU seen"),
                    if status.busy == Some(true) { ", working" } else { ", idle" }
                ),
                (true, false, _) => "starting".to_string(),
                _ => "not running (saraswati comfyui start)".to_string(),
            };
            println!("      {state}");
            println!("      its own models: {}", status.models_dir);
            println!("      also sees the Studio's models: {}", status.studio_models_dir);
            println!("      what you make in it: {}", status.output_dir);
            println!("      saved workflows: {}", status.workflows_dir);
            Ok(0)
        }
        ComfyCommand::Start { online, open } => {
            eprintln!("starting ComfyUI (the first start takes the longest)...");
            let status = comfyui::start(&app, online).await.map_err(|e| anyhow!(e))?;
            println!(
                "ComfyUI {} is running at {} (this computer only{})",
                status.version.as_deref().unwrap_or(""),
                status.url,
                if online { ", online" } else { ", offline" }
            );
            if open {
                comfyui::open().await.map_err(|e| anyhow!(e))?;
            }
            Ok(0)
        }
        ComfyCommand::Stop { force } => {
            let stopped = comfyui::stop(force).await.map_err(|e| anyhow!(e))?;
            println!("{}", if stopped { "stopped ComfyUI" } else { "ComfyUI was not running" });
            Ok(0)
        }
        ComfyCommand::Open => {
            let url = comfyui::open().await.map_err(|e| anyhow!(e))?;
            println!("opened {url}");
            Ok(0)
        }
    }
}
