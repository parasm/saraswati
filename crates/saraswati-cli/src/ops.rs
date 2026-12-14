//! Runtime, doctor and the model operations that talk to a runtime: recommend, pull, rm, import, bench.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use saraswati_core::app::Saraswati;
use saraswati_core::catalog;
use saraswati_core::providers::PullProgress;
use saraswati_core::runtime::{self, LlamaServerSpec, OllamaRuntime};
use saraswati_core::store::ModelSettings;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Subcommand)]
pub enum RuntimeCommand {
    /// Start the Ollama that Saraswati manages (from tools/), if nothing is answering yet.
    Start,
    /// Stop the runtimes Saraswati started. Runtimes started any other way are left alone.
    Stop,
    /// Stop and start again (to apply changed settings).
    Restart,
    /// What is running and where.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Change settings of the managed Ollama. Takes effect on the next start.
    Set {
        /// KV-cache type for every model: f16, q8_0 or q4_0.
        #[arg(long)]
        kv_cache: Option<String>,
        /// How long a model stays loaded after use, for example 10m.
        #[arg(long)]
        keep_alive: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum ModelOps {
    /// Models recommended for this machine, with a fit badge against the memory free right now.
    Recommend {
        #[arg(long)]
        json: bool,
    },
    /// Download a model through Ollama.
    Pull { name: String },
    /// Remove an installed model.
    Rm { name: String },
    /// Register a local GGUF file as a model.
    Import {
        /// Path to the .gguf file.
        path: PathBuf,
        /// Name to give the model.
        #[arg(long)]
        name: String,
        /// `ollama` copies it into Ollama's store; `llamacpp` runs it in place with llama-server.
        #[arg(long, default_value = "ollama")]
        provider: String,
        /// Context window in tokens.
        #[arg(long, default_value_t = 16384)]
        ctx: u32,
        /// Label shown everywhere the model is: `modified` or `fine-tuned`.
        #[arg(long)]
        label: Option<String>,
        /// llama-server only: keep the MoE experts of the first N layers in system RAM.
        #[arg(long)]
        n_cpu_moe: Option<u32>,
        /// llama-server only: keep every MoE expert in system RAM.
        #[arg(long)]
        cpu_moe: bool,
        /// llama-server only: KV-cache type, for example q8_0.
        #[arg(long)]
        kv_cache: Option<String>,
        /// llama-server only: vision projector file.
        #[arg(long)]
        mmproj: Option<PathBuf>,
        /// Where it came from, for example `lab:<job id>`.
        #[arg(long)]
        origin: Option<String>,
    },
    /// Benchmark a model (or every installed model) and store the results.
    Bench(BenchArgs),
}

#[derive(clap::Args)]
pub struct BenchArgs {
    /// Model to benchmark.
    pub name: Option<String>,
    /// Benchmark every installed model.
    #[arg(long)]
    pub all: bool,
    /// Only models that have no benchmark rows yet.
    #[arg(long)]
    pub missing: bool,
    /// Context sizes for the speed test, comma-separated (default: 8192 and the model's own setting).
    #[arg(long, value_delimiter = ',')]
    pub ctx: Vec<u32>,
    /// Skip the multi-step agent tasks (speed and the ten tool cases only).
    #[arg(long)]
    pub no_agent: bool,
    /// Run only the multi-step agent tasks.
    #[arg(long)]
    pub agent_only: bool,
    /// Print the stored results as Markdown tables and exit.
    #[arg(long)]
    pub report: bool,
    /// Print the stored result rows as JSON and exit.
    #[arg(long)]
    pub rows: bool,
    #[arg(long)]
    pub json: bool,
}

fn ollama_config(app: &Saraswati) -> Result<saraswati_core::settings::ProviderConfig> {
    app.settings
        .providers()?
        .into_iter()
        .find(|p| p.kind == "ollama")
        .context("no Ollama provider is configured")
}

pub async fn runtime_command(app: Arc<Saraswati>, command: RuntimeCommand) -> Result<i32> {
    match command {
        RuntimeCommand::Start => {
            let config = ollama_config(&app)?;
            match runtime::start_ollama(&config.url, &OllamaRuntime::load(&app.store)).await? {
                Some(pid) => println!(
                    "started Ollama (pid {pid}) at {}; log: {}",
                    config.url,
                    runtime::log_file("ollama").display()
                ),
                None => println!("Ollama is already answering at {}", config.url),
            }
            Ok(0)
        }
        RuntimeCommand::Stop => {
            let llama = runtime::stop("llamacpp", "llama-server");
            let ollama = runtime::stop("ollama", "ollama");
            println!(
                "llama-server: {}",
                if llama { "stopped" } else { "not started by Saraswati, nothing to stop" }
            );
            println!(
                "ollama: {}",
                if ollama { "stopped" } else { "not started by Saraswati, nothing to stop" }
            );
            let comfy = runtime::stop_comfyui();
            println!("ComfyUI: {}", if comfy { "stopped" } else { "not running, nothing to stop" });
            let studio = runtime::stop_sd_server();
            println!(
                "sd-server (pictures and clips): {}",
                if studio { "stopped" } else { "not running, nothing to stop" }
            );
            Ok(0)
        }
        RuntimeCommand::Restart => {
            let config = ollama_config(&app)?;
            runtime::stop("llamacpp", "llama-server");
            if !runtime::stop("ollama", "ollama") {
                let answering = app.provider(&config.name)?.health().await.is_ok();
                if answering {
                    bail!(
                        "an Ollama that Saraswati did not start is answering at {}; stop it yourself first",
                        config.url
                    );
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            let pid = runtime::start_ollama(&config.url, &OllamaRuntime::load(&app.store)).await?;
            println!(
                "Ollama restarted (pid {})",
                pid.map(|p| p.to_string()).unwrap_or_else(|| "unknown".into())
            );
            Ok(0)
        }
        RuntimeCommand::Status { json } => {
            let mut rows = Vec::new();
            for config in app.settings.providers()? {
                let provider = Saraswati::build_provider(&config);
                let health = provider.health().await;
                let (program, binary) = match config.kind.as_str() {
                    "ollama" => ("ollama", runtime::ollama_binary()),
                    "llamacpp" => ("llama-server", runtime::llama_binary("llama-server")),
                    _ => ("", None),
                };
                let status = runtime::status(&config.name, program, binary);
                rows.push(json!({
                    "name": config.name, "kind": config.kind, "url": config.url, "managed": config.managed,
                    "reachable": health.is_ok(), "version": health.ok(),
                    "pid": status.pid, "binary": status.binary, "log": status.log_path,
                }));
            }
            let settings = OllamaRuntime::load(&app.store);
            let studio = saraswati_core::studio::runtime_state();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "providers": rows, "ollama_settings": settings, "studio": studio })
                    )?
                );
            } else {
                println!(
                    "{:<9} {:<9} {}  {}",
                    "studio",
                    "sd-server",
                    runtime::sd_base_url(studio.port),
                    match (studio.installed, studio.pid) {
                        (false, _) => "program not found in tools/sd.cpp".to_string(),
                        (true, Some(pid)) => format!("running, started by Saraswati as pid {pid}"),
                        (true, None) => "started when a picture or clip is asked for".to_string(),
                    }
                );
                for row in &rows {
                    println!(
                        "{:<9} {:<9} {}  {}{}{}",
                        row["name"].as_str().unwrap_or_default(),
                        row["kind"].as_str().unwrap_or_default(),
                        row["url"].as_str().unwrap_or_default(),
                        if row["reachable"] == true {
                            format!("reachable ({})", row["version"].as_str().unwrap_or("?"))
                        } else {
                            "not reachable".into()
                        },
                        row["pid"]
                            .as_u64()
                            .map(|p| format!(", started by Saraswati as pid {p}"))
                            .unwrap_or_default(),
                        if row["binary"].is_null() { ", program not found in tools/" } else { "" },
                    );
                }
                println!(
                    "ollama settings: KV cache {}, keep-alive {}",
                    settings.kv_cache_type.as_deref().unwrap_or("f16 (default)"),
                    settings.keep_alive
                );
            }
            Ok(0)
        }
        RuntimeCommand::Set { kv_cache, keep_alive } => {
            let mut settings = OllamaRuntime::load(&app.store);
            if let Some(kind) = kv_cache {
                if !["f16", "q8_0", "q4_0"].contains(&kind.as_str()) {
                    bail!("KV cache type must be f16, q8_0 or q4_0");
                }
                settings.kv_cache_type = if kind == "f16" { None } else { Some(kind) };
            }
            if let Some(keep_alive) = keep_alive {
                settings.keep_alive = keep_alive;
            }
            settings.save(&app.store)?;
            println!(
                "{}\nRun `saraswati runtime restart` to apply.",
                serde_json::to_string_pretty(&settings)?
            );
            Ok(0)
        }
    }
}

pub async fn doctor(app: Arc<Saraswati>) -> Result<i32> {
    let mut problems = 0;
    let mut line = |ok: Option<bool>, what: &str, detail: String| {
        let mark = match ok {
            Some(true) => "ok  ",
            Some(false) => {
                problems += 1;
                "FAIL"
            }
            None => "warn",
        };
        println!("{mark}  {what}: {detail}");
    };
    line(Some(true), "data folder", saraswati_core::paths::data_dir().display().to_string());
    let report = tokio::task::spawn_blocking(|| saraswati_core::probe::probe(&Default::default())).await?;
    match report.primary_gpu() {
        Some(gpu) => line(
            Some(true),
            "GPU",
            format!(
                "{}, {} MiB free of {} MiB, driver {}",
                gpu.name,
                gpu.vram_free_bytes.unwrap_or(0) / saraswati_core::probe::MIB,
                gpu.vram_total_bytes.unwrap_or(0) / saraswati_core::probe::MIB,
                gpu.driver_version.as_deref().unwrap_or("?")
            ),
        ),
        None => line(Some(false), "GPU", "no NVIDIA GPU measured (is the driver installed?)".into()),
    }
    line(Some(true), "tools folder", runtime::tools_dir().display().to_string());
    match runtime::ollama_binary() {
        Some(path) => line(Some(true), "ollama program", path.display().to_string()),
        None => line(Some(false), "ollama program", "not found in tools/ollama or on PATH".into()),
    }
    match runtime::llama_binary("llama-server") {
        Some(path) => line(Some(true), "llama-server program", path.display().to_string()),
        None => line(
            None,
            "llama-server program",
            "not found in tools/llama.cpp (only needed for llama.cpp models and the Lab)".into(),
        ),
    }
    match runtime::comfy_root() {
        Some(path) => line(Some(true), "ComfyUI", path.display().to_string()),
        None => {
            line(None, "ComfyUI", "not found in tools/ComfyUI (optional: the node-graph workshop)".into())
        }
    }
    match runtime::sd_binary() {
        Some(path) => {
            let models = saraswati_core::studio::catalog();
            let ready = models.iter().filter(|m| m.installed()).count();
            line(
                Some(true),
                "sd-server program",
                format!(
                    "{} ({ready} of {} picture and clip models downloaded)",
                    path.display(),
                    models.len()
                ),
            );
        }
        None => line(
            None,
            "sd-server program",
            "not found in tools/sd.cpp (only needed for the Studio: pictures and clips)".into(),
        ),
    }
    let mut installed = Vec::new();
    for config in app.settings.providers()? {
        let provider = Saraswati::build_provider(&config);
        match provider.health().await {
            Ok(version) => {
                line(
                    Some(true),
                    &format!("provider {}", config.name),
                    format!("{} answers, version {version}", config.url),
                );
                installed.extend(provider.list_models().await.unwrap_or_default());
            }
            Err(e) if config.kind == "ollama" => line(
                Some(false),
                &format!("provider {}", config.name),
                format!("{e}. Try `saraswati runtime start`"),
            ),
            Err(_) => line(
                None,
                &format!("provider {}", config.name),
                format!("nothing at {} (started on demand)", config.url),
            ),
        }
    }
    match app.settings.default_model()? {
        Some(name) if installed.iter().any(|m| m.name == name) || app.store.get_model(&name)?.is_some() => {
            line(Some(true), "default model", name)
        }
        Some(name) => line(Some(false), "default model", format!("{name} is set but not installed")),
        None => line(Some(false), "default model", "not set (`saraswati models default <name>`)".into()),
    }
    let policy = app.settings.policy()?;
    for root in &policy.write_roots {
        line(Some(root.is_dir()), "workspace", root.display().to_string());
    }
    for disk in report.disks.iter().filter(|d| d.total_bytes > 0) {
        let free = disk.free_bytes as f64 * 100.0 / disk.total_bytes as f64;
        line(
            if free >= 15.0 { Some(true) } else { None },
            &format!("disk {}", disk.mount),
            format!("{free:.0}% free (keep at least 15%)"),
        );
    }
    println!(
        "{}",
        if problems == 0 {
            "Everything needed is in place.".to_string()
        } else {
            format!("{problems} problem(s) found.")
        }
    );
    Ok(if problems == 0 { 0 } else { 1 })
}

pub async fn model_ops(app: Arc<Saraswati>, command: ModelOps) -> Result<i32> {
    match command {
        ModelOps::Recommend { json } => {
            let budget = app.budget().await;
            let installed = app.installed_models().await.unwrap_or_default();
            let known = app.store.list_models()?;
            let rows: Vec<serde_json::Value> = catalog::recommended()
                .iter()
                .map(|entry| {
                    let fit = entry.fit(budget.vram_budget_gb, budget.ram_available_gb);
                    let is_installed = installed.iter().any(|m| m.name == entry.name)
                        || known.iter().any(|m| m.name == entry.name);
                    json!({ "entry": entry, "fit": fit, "installed": is_installed })
                })
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({ "budget": budget, "models": rows }))?);
            } else {
                println!(
                    "VRAM available to models: {:.1} GB of {:.1} GB. RAM available: {:.1} GB.\n",
                    budget.vram_budget_gb, budget.vram_total_gb, budget.ram_available_gb
                );
                for row in &rows {
                    println!(
                        "{:<22} {:<10} {:>5.1} GB  {:<18} {}{}",
                        row["entry"]["name"].as_str().unwrap_or_default(),
                        row["entry"]["role"].as_str().unwrap_or_default(),
                        row["entry"]["file_gb"].as_f64().unwrap_or(0.0),
                        format!("[{}]", row["fit"]["label"].as_str().unwrap_or_default()),
                        row["fit"]["explanation"].as_str().unwrap_or_default(),
                        if row["installed"] == true { "  (installed)" } else { "" },
                    );
                }
            }
            Ok(0)
        }
        ModelOps::Pull { name } => {
            app.ensure_ollama().await?;
            let config = ollama_config(&app)?;
            let provider = app.provider(&config.name)?;
            let (tx, mut rx) = mpsc::channel::<PullProgress>(64);
            let cancel = CancellationToken::new();
            let stopper = cancel.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    stopper.cancel();
                }
            });
            let printer = tokio::spawn(async move {
                let mut last = String::new();
                while let Some(p) = rx.recv().await {
                    let text = match (p.total, p.completed) {
                        (Some(total), Some(done)) if total > 0 => {
                            format!(
                                "{} {:.0}% ({:.2} of {:.2} GB)",
                                p.status,
                                done as f64 * 100.0 / total as f64,
                                done as f64 / 1e9,
                                total as f64 / 1e9
                            )
                        }
                        _ => p.status.clone(),
                    };
                    if text != last {
                        eprint!("\r{text:<78}");
                        let _ = std::io::stderr().flush();
                        last = text;
                    }
                }
                eprintln!();
            });
            let result = provider.pull(&name, tx, cancel).await;
            let _ = printer.await;
            match result {
                Ok(()) => {
                    println!("pulled {name}");
                    Ok(0)
                }
                Err(saraswati_core::providers::ProviderError::Cancelled) => {
                    println!("cancelled; what was downloaded is kept and the pull resumes next time");
                    Ok(130)
                }
                Err(e) => Err(e.into()),
            }
        }
        ModelOps::Rm { name } => {
            let saved = app.store.get_model(&name)?;
            let provider_name = match &saved {
                Some(model) => model.provider.clone(),
                None => app.resolve_model(Some(&name)).await?.provider.name().to_string(),
            };
            let provider = app.provider(&provider_name)?;
            if provider.kind() == "ollama" {
                provider.delete(&name).await?;
            }
            // A llama.cpp model is only a registration; its file is the person's and stays.
            app.store.delete_model(&name)?;
            if app.settings.default_model()?.as_deref() == Some(name.as_str()) {
                app.store.delete_setting("default_model")?;
            }
            println!("removed {name}");
            Ok(0)
        }
        ModelOps::Import {
            path,
            name,
            provider,
            ctx,
            label,
            n_cpu_moe,
            cpu_moe,
            kv_cache,
            mmproj,
            origin,
        } => {
            let path = std::path::absolute(&path)?;
            if !path.is_file() {
                bail!("{} is not a file", path.display());
            }
            if path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() != Some("gguf") {
                bail!("only .gguf files can be imported");
            }
            let origin = origin.unwrap_or_else(|| format!("imported:{}", path.display()));
            let mut settings = ModelSettings {
                name: name.clone(),
                provider: provider.clone(),
                num_ctx: Some(ctx),
                label,
                origin: Some(origin),
                ..Default::default()
            };
            match provider.as_str() {
                "ollama" => {
                    app.ensure_ollama().await?;
                    let config = ollama_config(&app)?;
                    settings.provider = config.name.clone();
                    eprintln!(
                        "copying {} into Ollama's store (hashing first; large files take a while)...",
                        path.display()
                    );
                    // Ollama does not quantize on import: the file is used as it is.
                    app.provider(&config.name)?.import_gguf(&name, &path, None).await?;
                }
                "llamacpp" => {
                    let spec = LlamaServerSpec {
                        model_path: path.clone(),
                        alias: name.clone(),
                        ctx,
                        gpu_layers: None,
                        n_cpu_moe,
                        cpu_moe,
                        kv_cache_type: kv_cache,
                        mmproj,
                        extra_args: Vec::new(),
                    };
                    settings.notes =
                        Some(json!({ "llama_server": spec, "size_bytes": std::fs::metadata(&path)?.len() }));
                }
                other => bail!("unknown provider `{other}`: use ollama or llamacpp"),
            }
            app.store.upsert_model(&settings)?;
            println!("imported {name} ({provider})");
            Ok(0)
        }
        ModelOps::Bench(args) => bench(app, args).await,
    }
}

pub async fn bench(app: Arc<Saraswati>, args: BenchArgs) -> Result<i32> {
    if args.rows {
        println!("{}", serde_json::to_string_pretty(&app.store.list_benchmarks(None)?)?);
        return Ok(0);
    }
    if args.report {
        let rows = app.store.list_benchmarks(None)?;
        print!("{}", saraswati_core::bench::render_markdown(&rows));
        let agent = saraswati_core::bench_agent::render_markdown(&rows);
        if !agent.is_empty() {
            print!("\n{agent}");
        }
        return Ok(0);
    }
    app.ensure_ollama().await?;
    let mut names: Vec<String> = match (&args.name, args.all || args.missing) {
        (Some(name), _) => vec![name.clone()],
        (None, true) => {
            let mut names: Vec<String> = app.installed_models().await?.into_iter().map(|m| m.name).collect();
            // llama.cpp models are registrations in Saraswati's own table.
            for model in app.store.list_models()? {
                if model.provider == "llamacpp" && !names.contains(&model.name) {
                    names.push(model.name);
                }
            }
            names
        }
        (None, false) => bail!("give a model name, --all or --missing"),
    };
    if args.missing {
        let done: Vec<String> = app.store.list_benchmarks(None)?.into_iter().map(|b| b.model).collect();
        names.retain(|n| !done.contains(n));
    }
    names.sort();
    let mut reports = Vec::new();
    let mut failed = 0;
    for name in &names {
        let own = app.store.get_model(name)?.and_then(|m| m.num_ctx);
        let contexts: Vec<u32> = if !args.ctx.is_empty() {
            args.ctx.clone()
        } else {
            let own = own.unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX);
            if own == 8192 { vec![8192, 16384] } else { vec![8192, own] }
        };
        // A llama-server model has its context fixed at launch, so it is measured at that one size.
        let contexts = if app.store.get_model(name)?.is_some_and(|m| m.provider == "llamacpp") {
            vec![own.unwrap_or(saraswati_core::app::FALLBACK_NUM_CTX)]
        } else {
            contexts
        };
        if !args.no_agent {
            match saraswati_core::bench_agent::agent_bench(&app, name, |step| eprintln!("[bench] {step}"))
                .await
            {
                Ok(report) => {
                    if !args.json {
                        println!(
                            "{name}: agent tasks {}/{} in {:.0} s",
                            report.passed, report.total, report.seconds
                        );
                        for task in report.tasks.iter().filter(|t| !t.passed) {
                            println!("  failed {}: {}", task.id, task.note);
                        }
                    }
                }
                Err(e) => {
                    failed += 1;
                    eprintln!("[bench] {name} agent tasks failed: {e}");
                }
            }
        }
        if args.agent_only {
            continue;
        }
        match saraswati_core::bench::bench_model(&app, name, &contexts, |step| eprintln!("[bench] {step}"))
            .await
        {
            Ok(report) => {
                if !args.json {
                    for s in &report.speed {
                        println!(
                            "{name} @ {}: load {:.1} s, first token {:.0} ms, {:.1} tok/s, peak VRAM {} MiB, {}% on GPU",
                            s.num_ctx,
                            s.load_ms.unwrap_or(0.0) / 1000.0,
                            s.ttft_ms.unwrap_or(0.0),
                            s.tokens_per_sec.unwrap_or(0.0),
                            s.peak_vram_mib,
                            s.gpu_percent.map(|p| p.to_string()).unwrap_or_else(|| "?".into())
                        );
                    }
                    println!("{name}: tool calling {}/{}", report.tools_passed, report.tools_total);
                    for case in report.tools.iter().filter(|c| !c.passed) {
                        println!("  failed {}: {}", case.id, case.note);
                    }
                }
                reports.push(report);
            }
            Err(e) => {
                failed += 1;
                eprintln!("[bench] {name} failed: {e}");
            }
        }
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    }
    Ok(if failed == 0 { 0 } else { 1 })
}

#[derive(clap::Args)]
pub struct ServeArgs {
    /// Port to listen on (default: the saved setting, 7777).
    #[arg(long)]
    pub port: Option<u16>,
    /// Folder with the built web UI.
    #[arg(long)]
    pub web_dir: Option<PathBuf>,
    /// Open the UI in the default browser once the server is up.
    #[arg(long)]
    pub open: bool,
    /// Print the address (with its token) and exit without serving.
    #[arg(long)]
    pub print_url: bool,
    /// Also listen on this computer's local-network address for this run, so a phone on the
    /// same Wi-Fi can open the UI. Save the choice with `saraswati config lan on`.
    #[arg(long)]
    pub lan: bool,
}

pub async fn serve(app: Arc<Saraswati>, args: ServeArgs) -> Result<i32> {
    let options = saraswati_server::ServeOptions {
        port: args.port,
        web_dir: args.web_dir,
        lan: if args.lan { Some(true) } else { None },
    };
    let prepared = saraswati_server::prepare(app.clone(), &options).map_err(anyhow::Error::msg)?;
    if args.print_url {
        println!("{}", prepared.local_url);
        return Ok(0);
    }
    match app.ensure_ollama().await {
        Ok(Some(pid)) => eprintln!("started Ollama (pid {pid})"),
        Ok(None) => {}
        Err(e) => eprintln!("warning: {e}"),
    }
    match app.connect_mcp().await {
        Ok(servers) => {
            for server in servers {
                match server.error {
                    None => eprintln!("MCP server {}: {} tool(s)", server.name, server.tools.len()),
                    Some(error) => eprintln!("MCP server {}: not connected ({error})", server.name),
                }
            }
        }
        Err(e) => eprintln!("warning: MCP configuration: {e}"),
    }
    for note in &prepared.notes {
        eprintln!("note: {note}");
    }
    println!("Saraswati is serving at {}", prepared.local_url);
    println!("Keep this address private: the part after # is the access token. Ctrl+C stops the server.");
    if let Some(lan) = &prepared.lan_url {
        println!("\nFrom a phone or laptop on the same network: {lan}");
        if let Some(code) = saraswati_server::qr_terminal(lan) {
            println!("Or scan this:\n{code}");
        }
        println!(
            "If the other device cannot connect, Windows Firewall is blocking it: run scripts\\admin-lan.ps1 once from an elevated PowerShell."
        );
    }
    let _ = std::io::stdout().flush();
    if args.open {
        let url = prepared.local_url.clone();
        let _ = if cfg!(windows) {
            std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", &url]).spawn()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(&url).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(&url).spawn()
        };
    }
    let shutdown = CancellationToken::new();
    let stopper = shutdown.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        stopper.cancel();
    });
    saraswati_server::serve(prepared, shutdown).await.map_err(anyhow::Error::msg)?;
    app.mcp.disconnect_all().await;
    Ok(0)
}

#[derive(Subcommand)]
pub enum McpCommand {
    /// Configured servers, whether they connect, and their tools.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Add or replace a server in mcp.json.
    Add {
        name: String,
        /// Program to start (stdio transport).
        #[arg(long, conflicts_with = "url")]
        command: Option<String>,
        /// Arguments for the program (repeatable).
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        /// URL of a streamable HTTP server.
        #[arg(long)]
        url: Option<String>,
    },
    /// Remove a server from mcp.json.
    Remove { name: String },
}

pub async fn mcp_command(app: Arc<Saraswati>, command: McpCommand) -> Result<i32> {
    use saraswati_core::mcp::{McpConfig, McpServerConfig, valid_server_name};
    let path = saraswati_core::paths::mcp_config_path();
    match command {
        McpCommand::List { json } => {
            let servers = app.connect_mcp().await.map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&json!({ "path": path, "servers": servers }))?);
            } else if servers.is_empty() {
                println!(
                    "No MCP servers. Add one with `saraswati mcp add <name> --command <program>` ({}).",
                    path.display()
                );
            } else {
                for server in &servers {
                    match &server.error {
                        None => println!(
                            "{} ({}{}): {}",
                            server.name,
                            server.transport,
                            if server.builtin { ", built in" } else { "" },
                            server.tools.join(", ")
                        ),
                        Some(error) => {
                            println!("{} ({}): NOT CONNECTED: {error}", server.name, server.transport)
                        }
                    }
                }
            }
            app.mcp.disconnect_all().await;
            Ok(0)
        }
        McpCommand::Add { name, command, args, url } => {
            if !valid_server_name(&name) {
                bail!("server names may only contain letters, digits, dashes and single underscores");
            }
            if command.is_none() && url.is_none() {
                bail!("give --command (stdio) or --url (streamable HTTP)");
            }
            let mut config = McpConfig::load(&path).map_err(anyhow::Error::msg)?;
            config.servers.insert(name.clone(), McpServerConfig { command, args, url, ..Default::default() });
            config.save(&path).map_err(anyhow::Error::msg)?;
            println!("saved {name} to {}", path.display());
            Ok(0)
        }
        McpCommand::Remove { name } => {
            let mut config = McpConfig::load(&path).map_err(anyhow::Error::msg)?;
            if config.servers.remove(&name).is_none() {
                bail!("no server named `{name}` in {}", path.display());
            }
            config.save(&path).map_err(anyhow::Error::msg)?;
            println!("removed {name}");
            Ok(0)
        }
    }
}

#[derive(Subcommand)]
pub enum ToolCommand {
    /// Tools available, with their sets.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Run one tool call through the permission layer, without a model.
    Call {
        /// Tool name, for example read_file or test__echo.
        name: String,
        /// Arguments as a JSON object.
        #[arg(long, default_value = "{}")]
        args: String,
        /// How to decide if the call needs approval.
        #[arg(long, value_enum, default_value = "deny")]
        approve: crate::chat::Approve,
        #[arg(long)]
        json: bool,
    },
}

pub async fn tool_command(app: Arc<Saraswati>, command: ToolCommand) -> Result<i32> {
    use saraswati_core::agent::{AgentEvent, ApprovalMode, run_single_call};
    match command {
        ToolCommand::List { json } => {
            let _ = app.connect_mcp().await;
            let registry = app.tools();
            let rows: Vec<serde_json::Value> = registry
                .all()
                .iter()
                .map(|t| {
                    let spec = t.spec();
                    json!({ "name": spec.name, "set": t.set(), "description": spec.description, "parameters": spec.parameters })
                })
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else {
                for row in &rows {
                    println!(
                        "{:<28} {:<12} {}",
                        row["name"].as_str().unwrap_or_default(),
                        row["set"].as_str().unwrap_or_default(),
                        row["description"].as_str().unwrap_or_default()
                    );
                }
            }
            app.mcp.disconnect_all().await;
            Ok(0)
        }
        ToolCommand::Call { name, args, approve, json } => {
            let arguments: serde_json::Value =
                serde_json::from_str(&args).context("--args is not valid JSON")?;
            if name.contains("__") {
                let _ = app.connect_mcp().await;
            }
            let mode = match approve {
                crate::chat::Approve::Allow => ApprovalMode::AllowAll,
                // There is no card to answer here, so "ask" would only time out.
                crate::chat::Approve::Deny | crate::chat::Approve::Ask => ApprovalMode::DenyAll,
            };
            let (text, events) = run_single_call(&app, &name, arguments, mode, None).await?;
            app.mcp.disconnect_all().await;
            let ran = events.iter().any(|e| matches!(e, AgentEvent::ToolResult { .. }));
            let ok = events.iter().any(|e| matches!(e, AgentEvent::ToolResult { ok: true, .. }));
            let decision = events
                .iter()
                .find_map(|e| match e {
                    AgentEvent::ToolDenied { decision, .. } => Some(decision.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| if ran { "allowed".into() } else { "unknown".into() });
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "decision": decision, "ran": ran, "ok": ok, "result": text, "events": events })
                    )?
                );
            } else {
                println!("decision: {decision}\n{text}");
            }
            // Exit status: 0 ran and succeeded, 3 refused or denied, 1 ran and failed.
            Ok(if ok {
                0
            } else if ran {
                1
            } else {
                3
            })
        }
    }
}
