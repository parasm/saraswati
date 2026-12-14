//! `saraswati`: doctor | probe | runtime | models | chat | bench | serve | studio, plus the small commands
//! that make everything checkable from a terminal (conversations, audit, config, mcp).

mod admin;
mod chat;
mod comfyui;
mod hf;
mod lab;
mod ops;
mod studio;

use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use saraswati_core::app::Saraswati;
use saraswati_core::probe::{ProbeOptions, probe};

#[derive(Parser)]
#[command(name = "saraswati", version = saraswati_core::VERSION, about = "Local models on your own GPU")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Measure this machine: CPU, RAM, GPUs, GPU users, disks, OS.
    Probe {
        /// Print the full report as JSON.
        #[arg(long)]
        json: bool,
        /// Models directory, to mark the disk that holds it.
        #[arg(long)]
        models_dir: Option<PathBuf>,
    },
    /// Chat with a model: one prompt, or an interactive session.
    Chat(chat::ChatArgs),
    /// Installed models and their settings.
    Models {
        #[command(subcommand)]
        command: admin::ModelsCommand,
    },
    /// Stored conversations.
    Conversations {
        #[command(subcommand)]
        command: admin::ConversationsCommand,
    },
    /// The audit log of tool calls, newest first.
    Audit {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Only this conversation.
        #[arg(long)]
        conversation: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Settings and permissions.
    Config {
        #[command(subcommand)]
        command: admin::ConfigCommand,
    },
    /// Check that everything Saraswati needs is in place.
    Doctor,
    /// Start, stop and inspect the model runtimes Saraswati manages.
    Runtime {
        #[command(subcommand)]
        command: ops::RuntimeCommand,
    },
    /// Benchmark models (same as `models bench`).
    Bench(ops::BenchArgs),
    /// Run the local server: the API and the web UI on 127.0.0.1.
    Serve(ops::ServeArgs),
    /// List tools, or run one tool call through the permission layer without a model.
    Tool {
        #[command(subcommand)]
        command: ops::ToolCommand,
    },
    /// Hugging Face: search GGUF models, list their files, download and register one.
    Hf {
        #[command(subcommand)]
        command: hf::HfCommand,
    },
    /// The Lab: fine-tune a small model, or modify one with Heretic, and add the result to the models.
    Lab {
        #[command(subcommand)]
        command: lab::LabCommand,
    },
    /// The Studio: make pictures and short clips, and manage the models that make them.
    Studio {
        #[command(subcommand)]
        command: studio::StudioCommand,
    },
    /// ComfyUI, the node-graph workshop that comes with Saraswati: start, stop, open.
    Comfyui {
        #[command(subcommand)]
        command: comfyui::ComfyCommand,
    },
    /// MCP servers whose tools Saraswati can use.
    Mcp {
        #[command(subcommand)]
        command: ops::McpCommand,
    },
}

fn main() {
    let cli = Cli::parse();
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("error: could not start the async runtime: {e}");
            std::process::exit(2);
        }
    };
    let code = match runtime.block_on(run(cli)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    };
    // Detached helper tasks (a terminal prompt waiting on stdin) must not keep the process alive.
    runtime.shutdown_background();
    std::process::exit(code);
}

async fn run(cli: Cli) -> anyhow::Result<i32> {
    match cli.command {
        Command::Probe { json, models_dir } => {
            let models_dir = models_dir.or_else(default_models_dir);
            let report = tokio::task::spawn_blocking(move || probe(&ProbeOptions { models_dir })).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", report.render_text());
            }
            Ok(0)
        }
        Command::Chat(args) => chat::run(Arc::new(Saraswati::open()?), args).await,
        Command::Models { command } => admin::models(Arc::new(Saraswati::open()?), command).await,
        Command::Conversations { command } => admin::conversations(&Saraswati::open()?, command),
        Command::Audit { limit, conversation, json } => {
            admin::audit(&Saraswati::open()?, limit, conversation.as_deref(), json)
        }
        Command::Config { command } => admin::config(&Saraswati::open()?, command),
        Command::Doctor => ops::doctor(Arc::new(Saraswati::open()?)).await,
        Command::Runtime { command } => ops::runtime_command(Arc::new(Saraswati::open()?), command).await,
        Command::Bench(args) => ops::bench(Arc::new(Saraswati::open()?), args).await,
        Command::Serve(args) => ops::serve(Arc::new(Saraswati::open()?), args).await,
        Command::Mcp { command } => ops::mcp_command(Arc::new(Saraswati::open()?), command).await,
        Command::Hf { command } => hf::run(Arc::new(Saraswati::open()?), command).await,
        Command::Lab { command } => lab::run(Arc::new(Saraswati::open()?), command).await.map(|()| 0),
        Command::Studio { command } => studio::run(Arc::new(Saraswati::open()?), command).await,
        Command::Comfyui { command } => comfyui::run(Arc::new(Saraswati::open()?), command).await,
        Command::Tool { command } => ops::tool_command(Arc::new(Saraswati::open()?), command).await,
    }
}

/// Ollama's default model store is under the home folder; that decides the models disk.
fn default_models_dir() -> Option<PathBuf> {
    std::env::var_os("OLLAMA_MODELS").map(PathBuf::from).or_else(|| {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|h| PathBuf::from(h).join(".ollama"))
    })
}
