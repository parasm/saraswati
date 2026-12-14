//! `saraswati studio`: make pictures and short clips, and manage the models that make them.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use clap::{Args, Subcommand};
use saraswati_core::app::Saraswati;
use saraswati_core::hf::HfError;
use saraswati_core::studio::{self, GenerateRequest, PullProgress};
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Subcommand)]
pub enum StudioCommand {
    /// The runtime, the models and whether each is downloaded.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Download a model's files (resumable, checksums verified).
    Pull {
        /// Model id, as shown by `studio status`.
        model: String,
    },
    /// Delete a model's files (those another downloaded model shares are kept).
    RmModel { model: String },
    /// Make a picture from a description.
    Image(MakeArgs),
    /// Make a short clip from a description, optionally starting from a picture.
    Video(MakeArgs),
    /// What has been made, newest first.
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Stop the picture or clip being made right now.
    Cancel,
    /// Forget one result and delete its file.
    Rm { id: String },
    /// Stop the image and video runtime, which frees the memory it holds.
    Stop,
}

#[derive(Args)]
pub struct MakeArgs {
    /// What you want to see.
    pub prompt: String,
    /// Model id (default: the first downloaded model of the right kind).
    #[arg(short, long)]
    pub model: Option<String>,
    #[arg(long)]
    pub width: Option<u32>,
    #[arg(long)]
    pub height: Option<u32>,
    #[arg(long)]
    pub steps: Option<u32>,
    /// The same seed with the same settings gives the same result.
    #[arg(long)]
    pub seed: Option<u32>,
    /// Clip length in seconds (video only).
    #[arg(long)]
    pub seconds: Option<u32>,
    /// What you do not want to see.
    #[arg(long)]
    pub negative: Option<String>,
    /// A picture to change, or to start the clip from.
    #[arg(long)]
    pub image: Option<PathBuf>,
    /// Also copy the result to this file.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Print the finished record as JSON.
    #[arg(long)]
    pub json: bool,
}

fn default_model(kind: &str) -> Result<String> {
    let models = studio::catalog();
    models.iter().find(|m| m.kind == kind && m.installed()).map(|m| m.id.to_string()).ok_or_else(|| {
        let known: Vec<&str> = models.iter().filter(|m| m.kind == kind).map(|m| m.id).collect();
        anyhow!(
            "no {kind} model is downloaded yet. Download one with `saraswati studio pull <model>`: {}",
            known.join(", ")
        )
    })
}

fn stage_text(progress: &serde_json::Value) -> String {
    let stage = progress["stage"].as_str().unwrap_or("working");
    let words = match stage {
        "freeing_gpu" => "unloading chat models",
        "starting_runtime" => "starting the runtime",
        "queued" | "waiting" => "waiting",
        "loading" => "loading the model",
        "preparing" => "preparing",
        "conditioning" => "reading the description",
        "sampling" => "drawing",
        "vae_decode" | "vae_encode" | "tiling" => "turning the result into pixels",
        "audio_decode" => "finishing the sound",
        "encoding" => "writing the file",
        "done" => "done",
        other => other,
    };
    match (progress["completed"].as_u64(), progress["total"].as_u64(), progress["unit"].as_str()) {
        (Some(done), Some(total), Some("steps")) => format!("{words}: step {done} of {total}"),
        _ => words.to_string(),
    }
}

async fn make(app: Arc<Saraswati>, kind: &str, args: MakeArgs) -> Result<i32> {
    let model = match args.model {
        Some(model) => model,
        None => default_model(kind)?,
    };
    let known = studio::find(&model)
        .ok_or_else(|| anyhow!("`{model}` is not a Studio model (see `saraswati studio status`)"))?;
    if known.kind != kind {
        bail!("{} makes {}s; use `saraswati studio {}`", known.title, known.kind, known.kind);
    }
    let image = match &args.image {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
            Some(base64::engine::general_purpose::STANDARD.encode(bytes))
        }
        None => None,
    };
    let request = GenerateRequest {
        model,
        prompt: args.prompt,
        negative_prompt: args.negative,
        width: args.width,
        height: args.height,
        steps: args.steps,
        seed: args.seed,
        seconds: args.seconds,
        image,
    };
    let (generation, body) = studio::begin(&app, &request).map_err(|e| anyhow!(e))?;
    let id = generation.id.clone();

    // Ctrl+C asks for the generation to stop; the runner tells the runtime.
    let stopper = app.clone();
    let stop_id = id.clone();
    let watcher = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = studio::cancel(&stopper.store, &stop_id);
        }
    });
    let runner = tokio::spawn({
        let app = app.clone();
        let id = id.clone();
        async move { studio::run(app, &id, body).await }
    });
    let mut last = String::new();
    while !runner.is_finished() {
        if !args.json
            && let Ok(current) = app.store.get_generation(&id)
            && let Some(progress) = &current.progress
        {
            let line = stage_text(progress);
            if line != last {
                eprint!("\r{line:<60}");
                let _ = std::io::stderr().flush();
                last = line;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    let status = runner.await?;
    watcher.abort();
    if !args.json {
        eprintln!();
    }
    let finished = app.store.get_generation(&id)?;
    let file = studio::output_file(&finished);
    if let (Some(from), Some(to)) = (&file, &args.output) {
        std::fs::copy(from, to).map_err(|e| anyhow!("could not copy the result to {}: {e}", to.display()))?;
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&json!({ "generation": finished, "path": file }))?);
    } else {
        match status.as_str() {
            "succeeded" => {
                let took = match (finished.started_at, finished.finished_at) {
                    (Some(start), Some(end)) => format!(" in {:.0} s", (end - start) as f64 / 1000.0),
                    _ => String::new(),
                };
                println!(
                    "{}{took}: {}",
                    if kind == "video" { "clip made" } else { "picture made" },
                    file.as_ref().map(|p| p.display().to_string()).unwrap_or_default()
                );
                println!("seed {}", finished.params["seed"]);
            }
            "cancelled" => println!("cancelled"),
            _ => println!("failed: {}", finished.error.as_deref().unwrap_or("no reason was recorded")),
        }
    }
    Ok(match status.as_str() {
        "succeeded" => 0,
        "cancelled" => 130,
        _ => 1,
    })
}

pub async fn run(app: Arc<Saraswati>, command: StudioCommand) -> Result<i32> {
    match command {
        StudioCommand::Status { json } => {
            let status = studio::status(&app).await;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
                return Ok(0);
            }
            let mark = |ok: bool| if ok { "ok  " } else { "todo" };
            println!(
                "{}  runtime (stable-diffusion.cpp): {}",
                mark(status.runtime.installed),
                match (&status.runtime.binary, status.runtime.running) {
                    (Some(binary), true) => format!("{binary}, running"),
                    (Some(binary), false) => format!("{binary}, started when needed"),
                    (None, _) => status.runtime.hint.clone().unwrap_or_default(),
                }
            );
            for model in &status.models {
                println!(
                    "{}  {:<16} {:<5}  {:<22} {:>5.1} GB  {}{}",
                    mark(model.installed),
                    model.model.id,
                    model.model.kind,
                    model.model.title,
                    model.download_gb,
                    model.model.licence,
                    if model.installed {
                        String::new()
                    } else {
                        format!("  ({:.1} GB to download)", model.missing_gb)
                    }
                );
                if let Some(caveat) = model.model.caveat {
                    println!("      note: {caveat}");
                }
            }
            match &status.active {
                Some(generation) => {
                    println!("      making a {} now ({})", generation.kind, &generation.id[..8])
                }
                None => println!("      nothing is being made"),
            }
            if let Some(free) = status.disk_free_gb {
                println!("      disk free: {free:.0} GB; results are kept in {}", status.output_dir);
            }
            Ok(0)
        }
        StudioCommand::Pull { model } => {
            let known = studio::find(&model)
                .ok_or_else(|| anyhow!("`{model}` is not a Studio model (see `saraswati studio status`)"))?;
            if let Some(note) = known.licence_note {
                eprintln!("{}: {} {note}", known.title, known.licence);
            }
            let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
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
                        "\r[{}/{}] {:<44} {:<18} {percent:5.1}%  {:>6.1} MB/s   ",
                        p.index,
                        p.of,
                        p.file,
                        p.status,
                        p.bytes_per_sec / 1e6
                    );
                    let _ = std::io::stderr().flush();
                }
                eprintln!();
            });
            let result = studio::pull(&model, tx, cancel).await;
            let _ = printer.await;
            watcher.abort();
            match result {
                Ok(()) => {
                    println!("{} is downloaded ({:.1} GB)", known.title, known.download_gb());
                    Ok(0)
                }
                Err(HfError::Cancelled) => {
                    println!("cancelled; run the same command to resume");
                    Ok(130)
                }
                Err(e) => Err(e.into()),
            }
        }
        StudioCommand::RmModel { model } => {
            let freed = studio::remove_model(&app.store, &model).map_err(|e| anyhow!(e))?;
            println!("removed {model}: {:.1} GB freed", freed as f64 / 1e9);
            Ok(0)
        }
        StudioCommand::Image(args) => make(app, "image", args).await,
        StudioCommand::Video(args) => make(app, "video", args).await,
        StudioCommand::List { limit, json } => {
            let all = studio::list(&app.store, limit).map_err(|e| anyhow!(e))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&all)?);
            } else if all.is_empty() {
                println!(
                    "Nothing has been made yet. Try: saraswati studio image \"a lotus on a still pond at dawn\""
                );
            } else {
                for g in &all {
                    let prompt: String = g.prompt.chars().take(60).collect();
                    println!("{}  {:<5}  {:<11}  {:<16}  {prompt}", &g.id[..8], g.kind, g.status, g.model);
                }
            }
            Ok(0)
        }
        StudioCommand::Cancel => {
            match studio::active(&app.store) {
                Some(generation) => {
                    studio::cancel(&app.store, &generation.id).map_err(|e| anyhow!(e))?;
                    println!("asked the {} being made to stop", generation.kind);
                }
                None => println!("nothing is being made"),
            }
            Ok(0)
        }
        StudioCommand::Rm { id } => {
            // A short id (as `list` prints) is enough when it names one result.
            let all = studio::list(&app.store, 500).map_err(|e| anyhow!(e))?;
            let matches: Vec<_> = all.iter().filter(|g| g.id.starts_with(&id)).collect();
            match matches.as_slice() {
                [one] => {
                    studio::remove(&app.store, &one.id).map_err(|e| anyhow!(e))?;
                    println!("removed {}", &one.id[..8]);
                    Ok(0)
                }
                [] => bail!("no result has an id starting with `{id}`"),
                _ => bail!("`{id}` matches more than one result; give more of the id"),
            }
        }
        StudioCommand::Stop => {
            if studio::active(&app.store).is_some() {
                bail!("a picture or clip is being made; stop it first with `saraswati studio cancel`");
            }
            println!(
                "{}",
                if saraswati_core::runtime::stop_sd_server() {
                    "stopped the image and video runtime"
                } else {
                    "the image and video runtime was not running"
                }
            );
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stage_text;
    use serde_json::json;

    #[test]
    fn progress_is_put_in_words() {
        assert_eq!(
            stage_text(&json!({"stage": "sampling", "completed": 3, "total": 9, "unit": "steps"})),
            "drawing: step 3 of 9"
        );
        assert_eq!(
            stage_text(&json!({"stage": "loading", "completed": 5, "total": 9, "unit": "tensors"})),
            "loading the model"
        );
        assert_eq!(stage_text(&json!({"stage": "something_new"})), "something_new");
        assert_eq!(stage_text(&json!({})), "working");
    }
}
