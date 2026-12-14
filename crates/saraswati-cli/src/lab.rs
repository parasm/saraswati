//! `saraswati lab`: fine-tune and modify models. Jobs run in the background under a supervisor
//! process and are followed through their log.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::Subcommand;
use saraswati_core::app::Saraswati;
use saraswati_core::store::Job;
use saraswati_core::{jobs, lab, lab_data};
use serde_json::json;

#[derive(Subcommand)]
pub enum LabCommand {
    /// What the Lab needs and whether it is ready: Python environments, GPU, converter, disk.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Create (or update) a tool's Python environment inside the repo and check that it sees the GPU.
    Setup {
        /// `finetune` or `heretic`.
        tool: String,
        /// Start it as a background job and return at once (the default waits and shows the log).
        #[arg(long)]
        background: bool,
    },
    /// Check a JSONL chat dataset, or write the synthetic one the smoke test uses.
    Dataset {
        #[command(subcommand)]
        command: DatasetCommand,
    },
    /// Fine-tune a small model on a chat dataset (LoRA with Unsloth), then add the result to the models.
    Finetune {
        /// A JSON file with the run's settings (see `lab/finetune/example.json`). Flags override it.
        #[arg(long)]
        config: Option<PathBuf>,
        /// JSONL chat dataset.
        #[arg(long)]
        dataset: Option<PathBuf>,
        /// Hugging Face repository of the base model.
        #[arg(long)]
        base: Option<String>,
        /// `quick` (a few minutes, to see that it works) or `standard`.
        #[arg(long)]
        preset: Option<String>,
        /// Name of the resulting model in Saraswati.
        #[arg(long)]
        name: Option<String>,
        /// Train on the built-in synthetic sign-off set (what the acceptance check does).
        #[arg(long)]
        smoke: bool,
        /// Return at once instead of following the log.
        #[arg(long)]
        background: bool,
    },
    /// Modify a model's behaviour with Heretic, then add the result to the models (labelled "modified").
    Heretic {
        /// Hugging Face repository of the model to modify.
        #[arg(long)]
        base: Option<String>,
        /// Which behaviour to change: a preset shipped with Heretic, for example `terse`.
        #[arg(long)]
        preset: Option<String>,
        /// How many optimizer trials to run (fewer is faster and rougher).
        #[arg(long)]
        trials: Option<u32>,
        #[arg(long)]
        name: Option<String>,
        /// The smallest model, a harmless preset and few trials (what the acceptance check does).
        #[arg(long)]
        smoke: bool,
        #[arg(long)]
        background: bool,
    },
    /// List jobs, newest first.
    Jobs {
        #[arg(long)]
        json: bool,
    },
    /// One job's status and result.
    Job {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Print a job's log.
    Logs {
        id: String,
        /// Keep printing until the job ends.
        #[arg(short, long)]
        follow: bool,
    },
    /// Wait for a job to end. The exit code is 0 only if it succeeded.
    Wait {
        id: String,
        /// Give up after this many minutes (the job keeps running).
        #[arg(long, default_value_t = 240)]
        timeout_minutes: u64,
    },
    /// Stop a running job.
    Cancel { id: String },
    /// Forget a finished job and delete its folder (logs and leftover files). The model it made stays.
    Rm { id: String },
    /// Run a job's steps in this process. Started by Saraswati itself; not for people.
    #[command(hide = true)]
    Supervise { id: String },
}

#[derive(Subcommand)]
pub enum DatasetCommand {
    /// Validate a JSONL chat dataset and show the first examples.
    Check {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Write the synthetic set: everyday questions whose answers all end with one sign-off line.
    Synth {
        /// Where to write it.
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 150)]
        count: usize,
    },
}

/// Accepts a full id or the first characters of one.
fn find_job(app: &Saraswati, id: &str) -> Result<Job> {
    let all = jobs::list(&app.store)?;
    let matches: Vec<&Job> = all.iter().filter(|job| job.id.starts_with(id)).collect();
    match matches.as_slice() {
        [one] => Ok((*one).clone()),
        [] => bail!("no job starts with `{id}` (see `saraswati lab jobs`)"),
        _ => bail!("more than one job starts with `{id}`; give more characters"),
    }
}

fn ago(ms: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let seconds = ((now - ms) / 1000).max(0);
    match seconds {
        s if s < 90 => format!("{s} s ago"),
        s if s < 5400 => format!("{} min ago", s / 60),
        s if s < 172_800 => format!("{} h ago", s / 3600),
        s => format!("{} d ago", s / 86_400),
    }
}

fn duration(job: &Job) -> String {
    match (job.started_at, job.finished_at) {
        (Some(start), Some(end)) => {
            let seconds = ((end - start) / 1000).max(0);
            if seconds < 120 { format!("{seconds} s") } else { format!("{} min", seconds / 60) }
        }
        _ => "-".into(),
    }
}

fn describe(job: &Job) -> String {
    let mut text = format!(
        "job      {}\nkind     {}\nstatus   {}\ncreated  {}\nran for  {}\n",
        job.id,
        job.kind,
        job.status,
        ago(job.created_at),
        duration(job)
    );
    if let Some(result) = &job.result {
        if let (Some(step), Some(index), Some(of)) =
            (result["step"].as_str(), result["step_index"].as_u64(), result["steps"].as_u64())
        {
            let label = if job.status == "running" { "now at " } else { "last step" };
            text.push_str(&format!("{label} {index}/{of} {step}\n"));
        }
        if let Some(error) = result["error"].as_str() {
            text.push_str(&format!("error    {error}\n"));
        }
        if let Some(model) = result["model"].as_str() {
            text.push_str(&format!("model    {model}\n"));
        }
        if let Some(details) = result.get("details") {
            for line in lab::summarize_result(&job.kind, details) {
                text.push_str(&format!("         {line}\n"));
            }
        }
    }
    if let Some(log) = &job.log_path {
        text.push_str(&format!("log      {log}\n"));
    }
    text
}

/// Prints the log from `offset` on and returns the new offset. `finished`: the job has ended.
fn print_log(id: &str, offset: u64, finished: bool) -> Result<u64> {
    let mut offset = offset;
    loop {
        let chunk = jobs::read_log(id, offset, 256 * 1024, finished)?;
        if chunk.text.is_empty() {
            return Ok(chunk.next_offset.max(offset));
        }
        // Structured lines are for the UI; in a terminal they are noise unless they carry text.
        let mut out = std::io::stdout().lock();
        for line in chunk.text.lines() {
            // A progress bar is redrawn with carriage returns; a structured line can be glued
            // to it. Show each structured line as text and only the bar's last state.
            let mut last_plain = None;
            for piece in line.split('\r') {
                match piece.trim_start().strip_prefix(jobs::EVENT_PREFIX) {
                    Some(event) => {
                        if let Some(text) = lab::event_as_text(event) {
                            writeln!(out, "{text}")?;
                        }
                    }
                    None if !piece.trim().is_empty() => last_plain = Some(piece),
                    None => {}
                }
            }
            if let Some(piece) = last_plain {
                writeln!(out, "{piece}")?;
            }
        }
        out.flush()?;
        offset = chunk.next_offset;
    }
}

/// Follows a job to its end. Returns the final job.
async fn follow(app: &Saraswati, id: &str, quiet: bool, timeout: Option<Duration>) -> Result<Job> {
    let started = std::time::Instant::now();
    let mut offset = 0;
    loop {
        if !quiet {
            offset = print_log(id, offset, false)?;
        }
        let job = jobs::get(&app.store, id)?;
        if !matches!(job.status.as_str(), "queued" | "running") {
            if !quiet {
                print_log(id, offset, true)?;
            }
            return Ok(job);
        }
        if let Some(limit) = timeout
            && started.elapsed() > limit
        {
            bail!(
                "still running after {} minutes (the job continues; see `saraswati lab job {id}`)",
                limit.as_secs() / 60
            );
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

async fn started(app: &Saraswati, job: Job, background: bool) -> Result<()> {
    if background {
        println!("started job {} ({})", job.id, job.kind);
        println!("follow it with: saraswati lab logs {} --follow", &job.id[..8]);
        return Ok(());
    }
    eprintln!("job {} ({}); Ctrl+C stops watching, not the job", job.id, job.kind);
    let done = follow(app, &job.id, false, None).await?;
    println!();
    print!("{}", describe(&done));
    if done.status != "succeeded" {
        std::process::exit(1);
    }
    Ok(())
}

pub async fn run(app: Arc<Saraswati>, command: LabCommand) -> Result<()> {
    match command {
        LabCommand::Status { json } => {
            let status = lab::status(&app).await;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                print!("{}", lab::render_status(&status));
            }
        }
        LabCommand::Setup { tool, background } => {
            let job = lab::start_setup(&app, &tool).map_err(anyhow::Error::msg)?;
            started(&app, job, background).await?;
        }
        LabCommand::Dataset { command } => match command {
            DatasetCommand::Check { file, json } => {
                let report = lab_data::validate_dataset(&file).map_err(anyhow::Error::msg)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    println!(
                        "{}: {} usable example(s), {} problem(s)",
                        report.path, report.examples, report.problem_count
                    );
                    for problem in &report.problems {
                        println!("  line {}: {}", problem.line, problem.problem);
                    }
                    if report.problem_count > report.problems.len() {
                        println!("  ... and {} more", report.problem_count - report.problems.len());
                    }
                    if report.examples > 0 {
                        println!(
                            "  about {} tokens in all; the longest example is about {} tokens; {} with a system prompt",
                            report.total_tokens, report.longest_example_tokens, report.with_system_prompt
                        );
                    }
                    for advice in &report.advice {
                        println!("  note: {advice}");
                    }
                    for example in &report.preview {
                        println!("  example: {example}");
                    }
                }
                if !report.ok {
                    std::process::exit(1);
                }
            }
            DatasetCommand::Synth { out, count } => {
                let examples = lab_data::synthetic_signoff(count);
                lab_data::write_jsonl(&out, &examples).map_err(anyhow::Error::msg)?;
                println!(
                    "wrote {} examples to {} (every answer ends with: {})",
                    examples.len(),
                    out.display(),
                    lab_data::SIGN_OFF
                );
            }
        },
        LabCommand::Finetune { config, dataset, base, preset, name, smoke, background } => {
            let mut settings = match &config {
                Some(path) => lab::FinetuneConfig::from_file(path).map_err(anyhow::Error::msg)?,
                None if smoke => lab::FinetuneConfig::smoke(),
                None => lab::FinetuneConfig::default(),
            };
            if smoke && config.is_some() {
                bail!("give either --config or --smoke, not both");
            }
            if let Some(dataset) = dataset {
                settings.dataset = Some(dataset);
            }
            if let Some(base) = base {
                settings.base = base;
            }
            if let Some(preset) = preset {
                settings.apply_preset(&preset).map_err(anyhow::Error::msg)?;
            }
            if let Some(name) = name {
                settings.name = name;
            }
            let job = lab::start_finetune(&app, settings).await.map_err(anyhow::Error::msg)?;
            started(&app, job, background).await?;
        }
        LabCommand::Heretic { base, preset, trials, name, smoke, background } => {
            let mut settings =
                if smoke { lab::HereticConfig::smoke() } else { lab::HereticConfig::default() };
            if let Some(base) = base {
                settings.base = base;
            }
            if let Some(preset) = preset {
                settings.preset = preset;
            }
            if let Some(trials) = trials {
                settings.trials = trials;
            }
            if let Some(name) = name {
                settings.name = name;
            }
            let job = lab::start_heretic(&app, settings).await.map_err(anyhow::Error::msg)?;
            started(&app, job, background).await?;
        }
        LabCommand::Jobs { json } => {
            let all = jobs::list(&app.store)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&all)?);
            } else if all.is_empty() {
                println!("no Lab jobs yet");
            } else {
                println!(
                    "{:<10} {:<16} {:<12} {:<12} {:<8} RESULT",
                    "JOB", "KIND", "STATUS", "CREATED", "TOOK"
                );
                for job in all {
                    let result = job.result.as_ref();
                    let note = result
                        .and_then(|r| r["model"].as_str().map(|m| format!("model {m}")))
                        .or_else(|| {
                            result.and_then(|r| r["error"].as_str().map(|e| e.chars().take(70).collect()))
                        })
                        .or_else(|| result.and_then(|r| r["step"].as_str().map(|s| format!("step {s}"))))
                        .unwrap_or_default();
                    println!(
                        "{:<10} {:<16} {:<12} {:<12} {:<8} {}",
                        &job.id[..8],
                        job.kind,
                        job.status,
                        ago(job.created_at),
                        duration(&job),
                        note
                    );
                }
            }
        }
        LabCommand::Job { id, json } => {
            let job = find_job(&app, &id)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&job)?);
            } else {
                print!("{}", describe(&job));
            }
        }
        LabCommand::Logs { id, follow: keep } => {
            let job = find_job(&app, &id)?;
            if keep {
                follow(&app, &job.id, false, None).await?;
            } else {
                print_log(&job.id, 0, !matches!(job.status.as_str(), "queued" | "running"))?;
            }
        }
        LabCommand::Wait { id, timeout_minutes } => {
            let job = find_job(&app, &id)?;
            let done = follow(&app, &job.id, true, Some(Duration::from_secs(timeout_minutes * 60))).await?;
            println!("{}", json!({ "id": done.id, "status": done.status, "result": done.result }));
            if done.status != "succeeded" {
                std::process::exit(1);
            }
        }
        LabCommand::Cancel { id } => {
            let job = find_job(&app, &id)?;
            let after = jobs::cancel(&app.store, &job.id)?;
            println!("job {} is {}", &after.id[..8], after.status);
        }
        LabCommand::Rm { id } => {
            let job = find_job(&app, &id)?;
            jobs::remove(&app.store, &job.id)?;
            println!("removed job {}", &job.id[..8]);
        }
        LabCommand::Supervise { id } => {
            let status = jobs::supervise(&app, &id).await?;
            if status != "succeeded" {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}
