//! `saraswati chat`: one prompt or an interactive session, streamed from the model.

use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use saraswati_core::agent::{AgentEvent, ApprovalMode, TurnOptions, TurnSummary, UserInput, run_turn};
use saraswati_core::app::{ApprovalDecision, Saraswati};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
pub enum Approve {
    /// Ask in the terminal for each action that needs approval.
    Ask,
    /// Approve every action that needs approval. Hard refusals still apply.
    Allow,
    /// Deny every action that needs approval.
    Deny,
}

#[derive(Args, Debug)]
pub struct ChatArgs {
    /// The message to send. Without it, an interactive session starts.
    pub prompt: Option<String>,
    /// Model to use (default: the configured default model).
    #[arg(short, long)]
    pub model: Option<String>,
    /// Continue an existing conversation by id.
    #[arg(short, long)]
    pub conversation: Option<String>,
    /// Tool sets for this conversation, comma-separated (files, shell, web, system, mcp:<server>, all, none).
    #[arg(long)]
    pub tools: Option<String>,
    /// How to decide actions that need approval.
    #[arg(long, value_enum, default_value = "ask")]
    pub approve: Approve,
    /// Switch thinking off where the model allows it.
    #[arg(long, conflicts_with = "think")]
    pub no_think: bool,
    /// Ask for thinking.
    #[arg(long)]
    pub think: bool,
    /// System prompt for a new conversation.
    #[arg(long)]
    pub system: Option<String>,
    /// Context window in tokens (default: the model's saved setting).
    #[arg(long)]
    pub ctx: Option<u32>,
    /// Steps allowed in one turn (model replies that call tools).
    #[arg(long)]
    pub max_steps: Option<u32>,
    /// Attach an image file (repeatable). Needs a vision model.
    #[arg(long)]
    pub image: Vec<PathBuf>,
    /// Print every event as one JSON object per line instead of text.
    #[arg(long)]
    pub json: bool,
}

pub async fn run(app: Arc<Saraswati>, args: ChatArgs) -> Result<i32> {
    let conversation_id = match &args.conversation {
        Some(id) => app.store.get_conversation(id).with_context(|| format!("conversation {id}"))?.id,
        None => {
            saraswati_core::agent::new_conversation(
                &app,
                args.model.as_deref(),
                args.system.as_deref(),
                args.tools.as_deref(),
            )?
            .id
        }
    };
    // MCP servers are only started when this conversation uses their tools.
    let sets = args
        .tools
        .clone()
        .or_else(|| app.store.get_conversation(&conversation_id).ok().and_then(|c| c.tool_set))
        .unwrap_or_default();
    if sets.split(',').any(|s| {
        let s = s.trim();
        s == "all" || s.starts_with("mcp")
    }) {
        match app.connect_mcp().await {
            Ok(servers) => {
                for server in servers.iter().filter(|s| s.error.is_some()) {
                    eprintln!(
                        "warning: MCP server {} is not connected: {}",
                        server.name,
                        server.error.as_deref().unwrap_or_default()
                    );
                }
            }
            Err(e) => eprintln!("warning: MCP configuration: {e}"),
        }
    }
    let mut images = Vec::new();
    for path in &args.image {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        images.push(base64(&bytes));
    }
    let think = if args.no_think {
        Some(false)
    } else if args.think {
        Some(true)
    } else {
        None
    };
    let options = |conversation_id: &str| TurnOptions {
        conversation_id: conversation_id.to_string(),
        model: args.model.clone(),
        think,
        tool_sets: args.tools.clone(),
        approval: match args.approve {
            Approve::Ask => ApprovalMode::Ask,
            Approve::Allow => ApprovalMode::AllowAll,
            Approve::Deny => ApprovalMode::DenyAll,
        },
        max_steps: args.max_steps,
        num_ctx: args.ctx,
        temperature: None,
        truncate_from: None,
        policy: None,
    };

    if let Some(prompt) = &args.prompt {
        let summary = one_turn(&app, prompt.clone(), images, options(&conversation_id), args.json).await?;
        if !args.json {
            eprintln!("conversation: {conversation_id}");
        }
        return Ok(if summary.error.is_some() { 1 } else { 0 });
    }

    if args.json {
        bail!("--json needs a prompt on the command line");
    }
    eprintln!("Saraswati chat. Conversation {conversation_id}. Empty line or Ctrl+Z/Ctrl+D to quit.");
    let mut first = true;
    loop {
        eprint!("\n> ");
        std::io::stderr().flush().ok();
        let line = tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).map(|n| (n, line))
        })
        .await??;
        if line.0 == 0 || line.1.trim().is_empty() {
            break;
        }
        let turn_images = if first { std::mem::take(&mut images) } else { Vec::new() };
        first = false;
        one_turn(&app, line.1.trim().to_string(), turn_images, options(&conversation_id), false).await?;
    }
    Ok(0)
}

async fn one_turn(
    app: &Arc<Saraswati>,
    text: String,
    images: Vec<String>,
    options: TurnOptions,
    json: bool,
) -> Result<TurnSummary> {
    let (tx, mut rx) = mpsc::channel::<AgentEvent>(512);
    let cancel = CancellationToken::new();
    let interactive_approval = options.approval == ApprovalMode::Ask;

    let stopper = cancel.clone();
    let ctrl_c = tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            eprintln!("\n[stopping]");
            stopper.cancel();
        }
    });

    let printer_app = app.clone();
    let printer = tokio::spawn(async move {
        let mut out = std::io::stdout();
        let colour = std::io::stderr().is_terminal();
        let (dim, reset) = if colour { ("\x1b[2m", "\x1b[0m") } else { ("", "") };
        let mut in_thinking = false;
        let mut wrote_content = false;
        while let Some(event) = rx.recv().await {
            if json {
                if let Ok(line) = serde_json::to_string(&event) {
                    let _ = writeln!(out, "{line}");
                    let _ = out.flush();
                }
            } else {
                match &event {
                    AgentEvent::Start { model, provider, num_ctx, tools, .. } => {
                        let tools = if tools.is_empty() { "none".to_string() } else { tools.join(", ") };
                        eprintln!("{dim}[{model} on {provider}, context {num_ctx}, tools: {tools}]{reset}");
                    }
                    AgentEvent::ContextTrimmed {
                        dropped_messages,
                        shortened_results,
                        estimated_tokens,
                        num_ctx,
                    } => eprintln!(
                        "{dim}[context: left out {dropped_messages} older message(s), shortened {shortened_results} tool result(s) to fit; about {estimated_tokens} of {num_ctx} tokens]{reset}"
                    ),
                    AgentEvent::Thinking { text } => {
                        if !in_thinking {
                            eprint!("{dim}[thinking] ");
                            in_thinking = true;
                        }
                        eprint!("{text}");
                        let _ = std::io::stderr().flush();
                    }
                    AgentEvent::Content { text } => {
                        if in_thinking {
                            eprintln!("{reset}");
                            in_thinking = false;
                        }
                        let _ = write!(out, "{text}");
                        let _ = out.flush();
                        wrote_content = true;
                    }
                    AgentEvent::ToolRequest { tool, arguments, tier, reason, needs_approval, .. } => {
                        if in_thinking {
                            eprintln!("{reset}");
                            in_thinking = false;
                        }
                        if wrote_content {
                            let _ = writeln!(out);
                            wrote_content = false;
                        }
                        eprintln!("{dim}[tool] {tool} {arguments}  ({}: {reason}){reset}", tier.as_str());
                        if *needs_approval && !interactive_approval {
                            eprintln!("{dim}[waiting for approval]{reset}");
                        }
                    }
                    AgentEvent::ToolRunning { .. } => {}
                    AgentEvent::ToolResult { tool, ok, summary, .. } => {
                        eprintln!(
                            "{dim}[tool] {tool} {}: {summary}{reset}",
                            if *ok { "ok" } else { "failed" }
                        );
                    }
                    AgentEvent::ToolDenied { tool, decision, decided_by, reason, .. } => {
                        eprintln!("{dim}[tool] {tool} {decision} by {decided_by}: {reason}{reset}");
                    }
                    AgentEvent::Reply { stats, .. } => {
                        if in_thinking {
                            eprintln!("{reset}");
                            in_thinking = false;
                        }
                        if wrote_content {
                            let _ = writeln!(out);
                            wrote_content = false;
                        }
                        let rate = stats
                            .tokens_per_sec()
                            .map(|r| format!("{r:.1} tok/s"))
                            .unwrap_or_else(|| "n/a".into());
                        let first =
                            stats.ttft_ms.map(|t| format!("{t:.0} ms to first token")).unwrap_or_default();
                        eprintln!(
                            "{dim}[{} prompt + {} reply tokens, {rate}, {first}]{reset}",
                            stats.prompt_tokens.unwrap_or(0),
                            stats.completion_tokens.unwrap_or(0)
                        );
                    }
                    AgentEvent::Error { message } => eprintln!("error: {message}"),
                    AgentEvent::Done { context_used, context_limit, cancelled, .. } => {
                        if *cancelled {
                            eprintln!("{dim}[stopped]{reset}");
                        }
                        eprintln!("{dim}[context used: {context_used} of {context_limit} tokens]{reset}");
                    }
                }
            }
            // Interactive approval: ask on the terminal and answer through the broker.
            if let AgentEvent::ToolRequest { call_id, tool, needs_approval: true, .. } = &event
                && interactive_approval
                && !json
            {
                let call_id = call_id.clone();
                let tool = tool.clone();
                let app = printer_app.clone();
                tokio::task::spawn_blocking(move || {
                    eprint!("Allow {tool}? [y]es / [n]o / [a]lways: ");
                    let _ = std::io::stderr().flush();
                    let mut answer = String::new();
                    let _ = std::io::stdin().read_line(&mut answer);
                    let answer = answer.trim().to_lowercase();
                    let decision = ApprovalDecision {
                        allow: answer == "y" || answer == "yes" || answer == "a" || answer == "always",
                        always: answer == "a" || answer == "always",
                    };
                    app.approvals.resolve(&call_id, decision);
                });
            }
        }
    });

    let input = UserInput { text, images };
    let result = run_turn(app, Some(input), options, tx, cancel).await;
    let _ = printer.await;
    ctrl_c.abort();
    let summary = result?;
    if json {
        let line = serde_json::json!({ "type": "summary", "summary": summary });
        println!("{line}");
    }
    Ok(summary)
}

/// Standard base64 (RFC 4648) without pulling in a crate for one use.
pub fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
