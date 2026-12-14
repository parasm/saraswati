//! Models, conversations, audit and config commands.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use saraswati_core::app::Saraswati;
use saraswati_core::store::ModelSettings;
use serde_json::json;

#[derive(Subcommand)]
pub enum ModelsCommand {
    /// Installed models across providers, with Saraswati's settings for each.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show or set the default model.
    Default {
        /// Model to make the default. Without it, prints the current default.
        name: Option<String>,
    },
    /// Set Saraswati's defaults for one model.
    Set {
        name: String,
        /// Context window in tokens.
        #[arg(long)]
        ctx: Option<u32>,
        /// Thinking on or off by default.
        #[arg(long)]
        think: Option<bool>,
        /// Role: fast, daily, strong, vision, finetune-base.
        #[arg(long)]
        role: Option<String>,
    },
    /// What is loaded right now, and how much of it is on the GPU.
    Loaded {
        #[arg(long)]
        json: bool,
    },
    /// Unload every loaded model.
    Unload,
    #[command(flatten)]
    Ops(crate::ops::ModelOps),
}

#[derive(Subcommand)]
pub enum ConversationsCommand {
    /// Conversations, newest first.
    List {
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// One conversation with its messages.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Delete a conversation and its messages.
    Rm { id: String },
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Print the settings that matter: providers, default model, folders, limits.
    Show {
        #[arg(long)]
        json: bool,
    },
    /// Replace the folders tools may read and write.
    Folders {
        /// A folder tools may read (repeatable).
        #[arg(long)]
        read: Vec<PathBuf>,
        /// A folder tools may write; the first is the working folder (repeatable).
        #[arg(long)]
        write: Vec<PathBuf>,
        /// Go back to the defaults: ~/Documents, ~/Downloads, the project; write ~/saraswati-workspace.
        #[arg(long)]
        reset: bool,
    },
    /// Mark an approval-tier tool "always allow", or remove the mark.
    AlwaysAllow {
        tool: String,
        #[arg(long)]
        remove: bool,
    },
    /// Seconds an approval request waits before it counts as "deny".
    ApprovalTimeout { seconds: u64 },
    /// Steps allowed per turn.
    MaxSteps { steps: u32 },
    /// Let other devices on your local network (a phone on the same Wi-Fi) open the UI: on, off or status.
    Lan {
        /// `on`, `off` or `status`.
        #[arg(default_value = "status")]
        state: String,
    },
    /// The programs `run_command` may start. Tools never get a shell; they start one of these.
    Programs {
        /// Add a program by name (repeatable). Adding an interpreter such as python lets a
        /// script do anything you can do.
        #[arg(long)]
        add: Vec<String>,
        /// Remove a program (repeatable).
        #[arg(long)]
        remove: Vec<String>,
        /// Go back to the default list.
        #[arg(long)]
        reset: bool,
    },
}

pub async fn models(app: Arc<Saraswati>, command: ModelsCommand) -> Result<i32> {
    match command {
        ModelsCommand::List { json } => {
            let installed = app.installed_models().await?;
            let default = app.settings.default_model()?;
            let rows: Vec<serde_json::Value> = installed
                .iter()
                .map(|m| {
                    let saved = app.store.get_model(&m.name).ok().flatten();
                    json!({
                        "name": m.name,
                        "provider": m.provider,
                        "size_bytes": m.size_bytes,
                        "parameter_size": m.parameter_size,
                        "quantization": m.quantization,
                        "family": m.family,
                        "num_ctx": saved.as_ref().and_then(|s| s.num_ctx),
                        "think": saved.as_ref().and_then(|s| s.think),
                        "role": saved.as_ref().and_then(|s| s.role.clone()),
                        "label": saved
                            .as_ref()
                            .and_then(|s| s.label.clone())
                            .or_else(|| saraswati_core::catalog::label_for(&m.name)),
                        "origin": saved.as_ref().and_then(|s| s.origin.clone()),
                        "lab": saved.as_ref().and_then(|s| s.notes.as_ref()).and_then(|n| n.get("lab")).cloned(),
                        "default": default.as_deref() == Some(m.name.as_str()),
                    })
                })
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else if rows.is_empty() {
                println!("No models found. Is a runtime running? Try `saraswati doctor`.");
            } else {
                println!(
                    "{:<28} {:<10} {:>8} {:<8} {:<10} {:>8} {:<8}",
                    "MODEL", "PROVIDER", "SIZE", "PARAMS", "QUANT", "CONTEXT", "ROLE"
                );
                for row in &rows {
                    let size = row["size_bytes"]
                        .as_u64()
                        .map(|b| format!("{:.1} GB", b as f64 / 1e9))
                        .unwrap_or_default();
                    println!(
                        "{:<28} {:<10} {:>8} {:<8} {:<10} {:>8} {:<8}{}{}",
                        row["name"].as_str().unwrap_or_default(),
                        row["provider"].as_str().unwrap_or_default(),
                        size,
                        row["parameter_size"].as_str().unwrap_or("-"),
                        row["quantization"].as_str().unwrap_or("-"),
                        row["num_ctx"].as_u64().map(|c| c.to_string()).unwrap_or_else(|| "-".into()),
                        row["role"].as_str().unwrap_or("-"),
                        row["label"].as_str().map(|l| format!(" [{l}]")).unwrap_or_default(),
                        if row["default"] == true { "  (default)" } else { "" },
                    );
                }
            }
            Ok(0)
        }
        ModelsCommand::Default { name } => {
            match name {
                Some(name) => {
                    let installed = app.installed_models().await?;
                    if !installed.iter().any(|m| m.name == name) {
                        bail!("`{name}` is not installed (see `saraswati models list`)");
                    }
                    app.settings.set_default_model(&name)?;
                    println!("default model: {name}");
                }
                None => match app.settings.default_model()? {
                    Some(name) => println!("{name}"),
                    None => {
                        eprintln!("no default model is set");
                        return Ok(1);
                    }
                },
            }
            Ok(0)
        }
        ModelsCommand::Set { name, ctx, think, role } => {
            let resolved = app.resolve_model(Some(&name)).await?;
            let mut settings: ModelSettings = resolved.settings;
            if let Some(ctx) = ctx {
                if !(1024..=1_048_576).contains(&ctx) {
                    bail!("context must be between 1024 and 1048576 tokens");
                }
                settings.num_ctx = Some(ctx);
            }
            if think.is_some() {
                settings.think = think;
            }
            if role.is_some() {
                settings.role = role;
            }
            app.store.upsert_model(&settings)?;
            println!("{}", serde_json::to_string_pretty(&settings)?);
            Ok(0)
        }
        ModelsCommand::Loaded { json } => {
            let mut all = Vec::new();
            for provider in app.providers()? {
                if let Ok(models) = provider.loaded().await {
                    all.extend(models);
                }
            }
            if json {
                let rows: Vec<_> = all
                    .iter()
                    .map(|m| {
                        let mut row = serde_json::to_value(m).unwrap_or_default();
                        row["gpu_percent"] = json!(m.gpu_percent());
                        row
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&rows)?);
            } else if all.is_empty() {
                println!("No model is loaded.");
            } else {
                for m in &all {
                    println!(
                        "{} on {}: {:.1} GB, {}% on GPU, context {}",
                        m.name,
                        m.provider,
                        m.size_bytes as f64 / 1e9,
                        m.gpu_percent(),
                        m.context_length.map(|c| c.to_string()).unwrap_or_else(|| "unknown".into())
                    );
                }
            }
            Ok(0)
        }
        ModelsCommand::Ops(op) => crate::ops::model_ops(app, op).await,
        ModelsCommand::Unload => {
            for provider in app.providers()? {
                if let Ok(models) = provider.loaded().await {
                    for model in models {
                        match provider.unload(&model.name).await {
                            Ok(()) => println!("unloaded {}", model.name),
                            Err(e) => eprintln!("could not unload {}: {e}", model.name),
                        }
                    }
                }
            }
            // A llama.cpp model is unloaded by stopping the llama-server Saraswati started for it.
            if saraswati_core::runtime::stop("llamacpp", "llama-server") {
                println!("stopped llama-server");
            }
            Ok(0)
        }
    }
}

pub fn conversations(app: &Saraswati, command: ConversationsCommand) -> Result<i32> {
    match command {
        ConversationsCommand::List { search, json } => {
            let list = app.store.list_conversations(search.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                for c in &list {
                    println!("{}  {}  [{}]", c.id, c.title, c.model.as_deref().unwrap_or("-"));
                }
            }
            Ok(0)
        }
        ConversationsCommand::Show { id, json } => {
            let conversation =
                app.store.get_conversation(&id).with_context(|| format!("conversation {id}"))?;
            let messages = app.store.list_messages(&id)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "conversation": conversation, "messages": messages })
                    )?
                );
            } else {
                println!("{} [{}]", conversation.title, conversation.model.as_deref().unwrap_or("-"));
                for m in &messages {
                    let calls = m.tool_calls.as_ref().map(|c| format!(" calls: {c}")).unwrap_or_default();
                    println!("--- {} #{}{}\n{}", m.role, m.seq, calls, m.content);
                }
            }
            Ok(0)
        }
        ConversationsCommand::Rm { id } => {
            app.store.delete_conversation(&id)?;
            println!("deleted {id}");
            Ok(0)
        }
    }
}

pub fn audit(app: &Saraswati, limit: usize, conversation: Option<&str>, json: bool) -> Result<i32> {
    let entries = app.store.list_audit(limit, conversation)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
    } else {
        for e in &entries {
            let when = chrono::DateTime::from_timestamp_millis(e.ts)
                .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default();
            println!(
                "{when}  {:<14} {:<5} {:<8} by {:<12} {}  -> {}",
                e.tool,
                e.tier,
                e.decision,
                e.decided_by,
                e.arguments,
                e.result_summary.as_deref().unwrap_or("")
            );
        }
    }
    Ok(0)
}

pub fn config(app: &Saraswati, command: ConfigCommand) -> Result<i32> {
    match command {
        ConfigCommand::Show { json } => {
            let policy = app.settings.policy()?;
            let value = json!({
                "data_dir": saraswati_core::paths::data_dir(),
                "providers": app.settings.providers()?,
                "default_model": app.settings.default_model()?,
                "policy": policy,
                "max_steps": app.settings.max_steps()?,
                "ui": app.settings.ui()?,
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("data folder:     {}", saraswati_core::paths::data_dir().display());
                for p in app.settings.providers()? {
                    println!(
                        "provider:        {} ({}) at {}{}",
                        p.name,
                        p.kind,
                        p.url,
                        if p.managed { ", managed by Saraswati" } else { "" }
                    );
                }
                println!(
                    "default model:   {}",
                    app.settings.default_model()?.unwrap_or_else(|| "(not set)".into())
                );
                for root in &policy.read_roots {
                    println!("tools may read:  {}", root.display());
                }
                for root in &policy.write_roots {
                    println!("tools may write: {}", root.display());
                }
                println!(
                    "always allow:    {}",
                    if policy.always_allow.is_empty() {
                        "(nothing)".into()
                    } else {
                        policy.always_allow.iter().cloned().collect::<Vec<_>>().join(", ")
                    }
                );
                println!("approval wait:   {} s, then deny", policy.approval_timeout_secs);
                println!("steps per turn:  {}", app.settings.max_steps()?);
            }
            Ok(0)
        }
        ConfigCommand::Folders { read, write, reset } => {
            let mut policy = app.settings.policy()?;
            if reset {
                let defaults = saraswati_core::permissions::Policy::defaults(
                    saraswati_core::settings::project_dir().as_deref(),
                );
                policy.read_roots = defaults.read_roots;
                policy.write_roots = defaults.write_roots;
            } else {
                if read.is_empty() && write.is_empty() {
                    bail!("give --read and/or --write folders, or --reset");
                }
                let absolute = |p: &PathBuf| std::path::absolute(p).unwrap_or_else(|_| p.clone());
                if !read.is_empty() {
                    policy.read_roots = read.iter().map(absolute).collect();
                }
                if !write.is_empty() {
                    policy.write_roots = write.iter().map(absolute).collect();
                }
            }
            for root in &policy.write_roots {
                std::fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
            }
            app.settings.set_policy(&policy)?;
            println!("{}", serde_json::to_string_pretty(&policy)?);
            Ok(0)
        }
        ConfigCommand::AlwaysAllow { tool, remove } => {
            let mut policy = app.settings.policy()?;
            if remove {
                policy.always_allow.remove(&tool);
            } else {
                // Either a tool name or `tool:action id` (one Sauron action).
                let base = tool.split_once(':').map(|(name, _)| name).unwrap_or(&tool);
                match app.tools().get(base).or_else(|| app.tools().get(&tool)) {
                    Some(found) if !found.always_allow_eligible() => {
                        bail!("`{base}` cannot be marked always allow: each of its calls is asked about");
                    }
                    Some(_) => {}
                    None => eprintln!(
                        "note: no tool named `{base}` is registered right now (MCP tools appear once their server is connected); the mark is saved anyway"
                    ),
                }
                policy.always_allow.insert(tool);
            }
            app.settings.set_policy(&policy)?;
            println!("always allow: {:?}", policy.always_allow);
            Ok(0)
        }
        ConfigCommand::ApprovalTimeout { seconds } => {
            let mut policy = app.settings.policy()?;
            policy.approval_timeout_secs = seconds.clamp(1, 3600);
            app.settings.set_policy(&policy)?;
            println!("approval requests wait {} s, then deny", policy.approval_timeout_secs);
            Ok(0)
        }
        ConfigCommand::MaxSteps { steps } => {
            app.settings.set_max_steps(steps)?;
            println!("steps per turn: {}", app.settings.max_steps()?);
            Ok(0)
        }
        ConfigCommand::Lan { state } => {
            let mut server = app.settings.server()?;
            match state.as_str() {
                "on" => server.lan_access = true,
                "off" => server.lan_access = false,
                "status" => {}
                other => bail!("`{other}` is not on, off or status"),
            }
            app.settings.set_server(&server)?;
            let address = saraswati_server::lan_address();
            println!(
                "local-network access: {}",
                if server.lan_access { "on (takes effect the next time Saraswati starts)" } else { "off" }
            );
            match address {
                Some(address) => println!(
                    "this computer's address on the network: {address}  (other devices open http://{address}:{})",
                    server.port
                ),
                None => println!("this computer has no private network address right now"),
            }
            if server.lan_access {
                println!(
                    "The token is still required: scan the code shown by `saraswati serve`, or in Settings."
                );
            }
            Ok(0)
        }
        ConfigCommand::Programs { add, remove, reset } => {
            let mut policy = app.settings.policy()?;
            if reset {
                policy.allowed_programs = saraswati_core::permissions::default_programs();
            }
            for name in &add {
                let normalized =
                    saraswati_core::direct::listable_program(name).map_err(anyhow::Error::msg)?;
                policy.allowed_programs.insert(normalized);
            }
            for name in &remove {
                policy.allowed_programs.remove(&name.to_lowercase());
            }
            if reset || !add.is_empty() || !remove.is_empty() {
                app.settings.set_policy(&policy)?;
            }
            println!(
                "programs tools may start: {}",
                policy.allowed_programs.iter().cloned().collect::<Vec<_>>().join(", ")
            );
            Ok(0)
        }
    }
}
