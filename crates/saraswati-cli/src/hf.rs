//! `saraswati hf`: find GGUF models on Hugging Face, list their files, download and register one.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, bail};
use clap::Subcommand;
use saraswati_core::app::{GgufRegistration, Saraswati};
use saraswati_core::catalog;
use saraswati_core::hf::{self, DownloadProgress, HfClient, HfError};
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Subcommand)]
pub enum HfCommand {
    /// Search GGUF repositories, most downloaded first.
    Search {
        query: String,
        #[arg(long, default_value_t = 12)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// The GGUF files of a repository, with sizes and whether each fits this machine.
    Files {
        /// Repository id, for example unsloth/Qwen3.5-4B-GGUF.
        repo: String,
        #[arg(long)]
        json: bool,
    },
    /// Download one GGUF file (resumable, checksum verified) and register it as a model.
    Pull {
        repo: String,
        /// File name inside the repository, as shown by `hf files`.
        file: String,
        /// Name for the model in Saraswati (default: from the file name).
        #[arg(long)]
        name: Option<String>,
        /// Context window in tokens (default: the catalog's setting for this model, else 16384).
        #[arg(long)]
        ctx: Option<u32>,
        /// `llamacpp` runs the file in place; `ollama` copies it into Ollama's store.
        #[arg(long, default_value = "llamacpp")]
        provider: String,
        /// llama-server only: keep the MoE experts of the first N layers in system RAM.
        #[arg(long)]
        n_cpu_moe: Option<u32>,
        /// Also download this vision projector file from the same repository.
        #[arg(long)]
        mmproj: Option<String>,
        /// Download only; do not register a model.
        #[arg(long)]
        no_register: bool,
    },
    /// The optional access token (only gated repositories need one).
    Token {
        #[command(subcommand)]
        command: TokenCommand,
    },
}

#[derive(Subcommand)]
pub enum TokenCommand {
    /// Whether a token is set, and where it comes from. The token itself is never printed.
    Status,
    /// Save a token (read from standard input, so it stays out of the shell history).
    Set,
    /// Remove the saved token.
    Clear,
}

/// `Qwen3.5-4B-Q4_K_M.gguf` -> `qwen3.5-4b-q4_k_m`.
pub fn default_name(file: &str) -> String {
    let stem = file.rsplit('/').next().unwrap_or(file);
    let stem = stem.strip_suffix(".gguf").unwrap_or(stem);
    stem.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' })
        .collect()
}

async fn download_with_bar(client: &HfClient, repo: &str, file: &str) -> Result<PathBuf> {
    let (tx, mut rx) = mpsc::channel::<DownloadProgress>(64);
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    let watcher = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stopper.cancel();
        }
    });
    let printer = tokio::spawn(async move {
        while let Some(p) = rx.recv().await {
            let percent = if p.total > 0 { p.completed as f64 * 100.0 / p.total as f64 } else { 0.0 };
            eprint!(
                "\r{:<18} {percent:5.1}%  {:.2} of {:.2} GB  {:>6.1} MB/s   ",
                p.status,
                p.completed as f64 / 1e9,
                p.total as f64 / 1e9,
                p.bytes_per_sec / 1e6
            );
            let _ = std::io::stderr().flush();
        }
        eprintln!();
    });
    let result = client.download(repo, file, tx, cancel).await;
    let _ = printer.await;
    watcher.abort();
    Ok(result?)
}

pub async fn run(app: Arc<Saraswati>, command: HfCommand) -> Result<i32> {
    match command {
        HfCommand::Search { query, limit, json } => {
            let models = HfClient::default().search(&query, limit).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&models)?);
            } else if models.is_empty() {
                println!("No GGUF repositories match `{query}`.");
            } else {
                for m in &models {
                    println!("{:<70} {:>10} downloads  {:>6} likes", m.id, m.downloads, m.likes);
                }
                println!("\nSee a repository's files with: saraswati hf files <repository>");
            }
            Ok(0)
        }
        HfCommand::Files { repo, json } => {
            let client = HfClient::default();
            let model = client.model(&repo).await?;
            let files = client.files(&repo).await?;
            let budget = app.budget().await;
            let rows: Vec<serde_json::Value> = files
                .iter()
                .map(|f| {
                    let fit = catalog::fit_unknown(
                        f.size_bytes,
                        16384,
                        budget.vram_budget_gb,
                        budget.ram_available_gb,
                    );
                    let downloaded =
                        hf::download_dir(&repo).join(f.path.rsplit('/').next().unwrap_or(&f.path)).is_file();
                    json!({ "file": f, "fit": fit, "downloaded": downloaded })
                })
                .collect();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "model": model, "files": rows, "budget": budget })
                    )?
                );
            } else {
                println!(
                    "{}  licence: {}  {}{}",
                    model.id,
                    model.license.as_deref().unwrap_or("not stated"),
                    model.context_length.map(|c| format!("context up to {c}  ")).unwrap_or_default(),
                    if model.gated { "GATED: needs a token" } else { "" }
                );
                for row in &rows {
                    let f = &row["file"];
                    let kind = if f["is_projector"] == true {
                        "vision projector".to_string()
                    } else if f["split_part"] == true {
                        "part of a split model".to_string()
                    } else {
                        format!("[{}]", row["fit"]["label"].as_str().unwrap_or_default())
                    };
                    println!(
                        "  {:<52} {:>7.2} GB  {:<12} {}{}",
                        f["path"].as_str().unwrap_or_default(),
                        f["size_bytes"].as_u64().unwrap_or(0) as f64 / 1e9,
                        f["quant"].as_str().unwrap_or("-"),
                        kind,
                        if row["downloaded"] == true { "  (downloaded)" } else { "" }
                    );
                }
                println!("\nDownload one with: saraswati hf pull {repo} <file>");
            }
            Ok(0)
        }
        HfCommand::Pull { repo, file, name, ctx, provider, n_cpu_moe, mmproj, no_register } => {
            if provider != "llamacpp" && provider != "ollama" {
                bail!("--provider must be llamacpp or ollama");
            }
            let client = HfClient::default();
            let path = match download_with_bar(&client, &repo, &file).await {
                Ok(path) => path,
                Err(e) => match e.downcast_ref::<HfError>() {
                    Some(HfError::Cancelled) => {
                        println!("cancelled; run the same command to resume");
                        return Ok(130);
                    }
                    _ => return Err(e),
                },
            };
            println!("downloaded {}", path.display());
            // A model from Saraswati's own list brings the rest of what it needs: the other
            // parts of a split file, its vision projector, and the flags it is started with.
            let known = catalog::for_hf_file(&repo, &file);
            if let Some(entry) = &known {
                for extra in &entry.hf_extra_files {
                    let path = download_with_bar(&client, &repo, extra).await?;
                    println!("downloaded {}", path.display());
                }
                if let Some(caveat) = &entry.caveat {
                    eprintln!("note: {caveat}");
                }
            }
            let mmproj = mmproj.or_else(|| known.as_ref().and_then(|e| e.hf_mmproj.clone()));
            let projector = match &mmproj {
                Some(projector) => {
                    let path = download_with_bar(&client, &repo, projector).await?;
                    println!("downloaded {}", path.display());
                    Some(path)
                }
                None => None,
            };
            if no_register {
                return Ok(0);
            }
            let name = name
                .or_else(|| known.as_ref().map(|e| e.name.clone()))
                .unwrap_or_else(|| default_name(&file));
            let settings = app
                .register_gguf(GgufRegistration {
                    name: name.clone(),
                    path,
                    provider,
                    ctx: ctx.or(known.as_ref().map(|e| e.default_ctx)).unwrap_or(16384),
                    origin: Some(format!("huggingface:{repo}/{file}")),
                    n_cpu_moe: n_cpu_moe.or(known.as_ref().and_then(|e| e.n_cpu_moe)),
                    mmproj: projector,
                    extra_args: known.as_ref().map(|e| e.extra_args.clone()).unwrap_or_default(),
                    label: known.as_ref().and_then(|e| e.label.clone()),
                    ..Default::default()
                })
                .await?;
            println!(
                "registered as `{name}` ({}). Try: saraswati chat -m {name} \"hello\"",
                settings.provider
            );
            Ok(0)
        }
        HfCommand::Token { command } => match command {
            TokenCommand::Status => {
                let source = if std::env::var("HF_TOKEN").is_ok_and(|v| !v.trim().is_empty()) {
                    Some("the HF_TOKEN environment variable".to_string())
                } else if hf::token().is_some() {
                    Some(format!("a .env file (default: {})", hf::token_file().display()))
                } else {
                    None
                };
                match source {
                    Some(source) => println!("A token is set, from {source}."),
                    None => {
                        println!("No token is set. Public repositories work without one; gated ones need it.")
                    }
                }
                Ok(0)
            }
            TokenCommand::Set => {
                eprint!(
                    "Paste the token (a read token from huggingface.co/settings/tokens) and press Enter: "
                );
                let _ = std::io::stderr().flush();
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                hf::save_token(&line)?;
                println!("saved to {}", hf::token_file().display());
                Ok(0)
            }
            TokenCommand::Clear => {
                hf::clear_token()?;
                println!("removed");
                Ok(0)
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::default_name;

    #[test]
    fn names_come_from_file_names() {
        assert_eq!(default_name("Qwen3.5-4B-Q4_K_M.gguf"), "qwen3.5-4b-q4_k_m");
        assert_eq!(default_name("sub/My Model (v2).gguf"), "my-model--v2-");
    }
}
