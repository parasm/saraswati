//! `hearth`: doctor | probe | models | chat | bench | serve. Commands arrive phase by phase.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use hearth_core::probe::{ProbeOptions, probe};

#[derive(Parser)]
#[command(name = "hearth", version = hearth_core::VERSION, about = "Local models on your own GPU")]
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
}

fn main() -> anyhow::Result<()> {
    // The server library is linked from Phase 4 on; referenced here so the dependency is real.
    let _ = hearth_server::DEFAULT_PORT;
    let cli = Cli::parse();
    match cli.command {
        Command::Probe { json, models_dir } => {
            let models_dir = models_dir.or_else(default_models_dir);
            let report = probe(&ProbeOptions { models_dir });
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", report.render_text());
            }
        }
    }
    Ok(())
}

/// Until Phase 3 settles model storage, the user's home directory decides the models disk.
fn default_models_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}
