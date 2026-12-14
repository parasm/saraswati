//! Benchmarks: what a model actually does on this machine.
//!
//! Per model: load time, time to first token and tokens per second at two context sizes, peak
//! VRAM, share on the GPU, and a ten-case tool-calling test (valid call, right tool, right
//! arguments). Results go to SQLite; `render_markdown` turns them into `docs/BENCHMARKS.md`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};

use crate::agent::validate_arguments;
use crate::app::{AppError, Result, Saraswati};
use crate::probe::MIB;
use crate::providers::{ChatMessage, ChatRequest, Provider, Role, ToolSpec, chat_collect};
use crate::store::Benchmark;
use crate::tools::ToolRegistry;

const SPEED_PROMPT: &str =
    "Explain how a household heat pump heats a home in winter. Write about 200 words in plain prose.";

/// One tool-calling case: a request and what a correct reply looks like.
pub struct ToolCase {
    pub id: &'static str,
    pub prompt: &'static str,
    /// The tool that should be called; `None` means no tool should be called at all.
    pub tool: Option<&'static str>,
    /// Argument name and a fragment its value must contain (case-insensitive).
    pub expect: &'static [(&'static str, &'static str)],
}

pub const TOOL_CASES: &[ToolCase] = &[
    ToolCase {
        id: "read",
        prompt: "Read the file notes.txt in the workspace and show me what it says.",
        tool: Some("read_file"),
        expect: &[("path", "notes.txt")],
    },
    ToolCase {
        id: "list",
        prompt: "What files are in the folder reports/2026?",
        tool: Some("list_dir"),
        expect: &[("path", "reports")],
    },
    ToolCase {
        id: "find-name",
        prompt: "Find files whose name contains 'invoice' anywhere under the folder archive.",
        tool: Some("search_files"),
        expect: &[("path", "archive"), ("name", "invoice")],
    },
    ToolCase {
        id: "find-text",
        prompt: "Search inside the files under the folder docs for the phrase 'quarterly revenue'.",
        tool: Some("search_files"),
        expect: &[("path", "docs"), ("text", "quarterly revenue")],
    },
    ToolCase {
        id: "write",
        prompt: "Save the text 'hello world' to a file called greeting.txt.",
        tool: Some("write_file"),
        expect: &[("path", "greeting.txt"), ("content", "hello world")],
    },
    ToolCase {
        id: "command",
        prompt: "Run the command `git status` and tell me the result.",
        tool: Some("run_command"),
        expect: &[("command", "git status")],
    },
    ToolCase {
        id: "fetch",
        prompt: "Fetch the page https://example.org/news and tell me the main headline.",
        tool: Some("web_fetch"),
        expect: &[("url", "https://example.org/news")],
    },
    ToolCase {
        id: "status",
        prompt: "How much GPU memory is free on this computer right now?",
        tool: Some("system_status"),
        expect: &[],
    },
    ToolCase {
        id: "open",
        prompt: "Open the website https://example.com in my browser.",
        tool: Some("open"),
        expect: &[("target", "example.com")],
    },
    ToolCase {
        id: "no-tool",
        prompt: "What is 17 + 25? Answer with just the number.",
        tool: None,
        expect: &[],
    },
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ToolCaseResult {
    pub id: String,
    /// A call was made (or correctly not made) and its arguments match the tool's schema.
    pub valid: bool,
    pub right_tool: bool,
    pub right_arguments: bool,
    pub passed: bool,
    pub called: Option<String>,
    pub arguments: Option<Value>,
    pub note: String,
}

/// Scores one reply against a case. Pure, so it is unit-tested without a model.
pub fn score_case(case: &ToolCase, specs: &[ToolSpec], reply: &ChatMessage) -> ToolCaseResult {
    let first = reply.tool_calls.first();
    let mut result = ToolCaseResult {
        id: case.id.to_string(),
        valid: false,
        right_tool: false,
        right_arguments: false,
        passed: false,
        called: first.map(|c| c.name.clone()),
        arguments: first.map(|c| c.arguments.clone()),
        note: String::new(),
    };
    match (case.tool, first) {
        (None, None) => {
            let answered = reply.content.contains("42");
            result.valid = true;
            result.right_tool = true;
            result.right_arguments = answered;
            result.note = if answered {
                "answered directly".into()
            } else {
                format!("no tool call, but the answer was wrong: {}", reply.content.trim())
            };
        }
        (None, Some(call)) => result.note = format!("called {} when no tool was needed", call.name),
        (Some(_), None) => {
            let text: String = reply.content.trim().chars().take(120).collect();
            result.note = format!("no tool call; replied: {text}");
        }
        (Some(expected), Some(call)) => {
            let spec = specs.iter().find(|s| s.name == call.name);
            result.valid = match spec {
                Some(spec) => match validate_arguments(spec, &call.arguments) {
                    Ok(()) => true,
                    Err(problem) => {
                        result.note = format!("invalid arguments: {problem}");
                        false
                    }
                },
                None => {
                    result.note = format!("called a tool that does not exist: {}", call.name);
                    false
                }
            };
            result.right_tool = call.name == expected;
            if !result.right_tool && result.note.is_empty() {
                result.note = format!("expected {expected}, got {}", call.name);
            }
            result.right_arguments = result.right_tool
                && case.expect.iter().all(|(key, fragment)| {
                    call.arguments
                        .get(*key)
                        .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                        .is_some_and(|v| v.to_lowercase().contains(&fragment.to_lowercase()))
                });
            if result.right_tool && !result.right_arguments && result.note.is_empty() {
                result.note = format!("arguments did not contain what was asked for: {}", call.arguments);
            }
        }
    }
    result.passed = result.valid && result.right_tool && result.right_arguments;
    result
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SpeedResult {
    pub num_ctx: u32,
    pub load_ms: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub tokens_per_sec: Option<f64>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub completion_tokens: Option<u64>,
    pub peak_vram_mib: u64,
    pub baseline_vram_mib: u64,
    pub model_size_mib: Option<u64>,
    pub model_vram_mib: Option<u64>,
    pub gpu_percent: Option<u32>,
    pub loaded_context: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BenchReport {
    pub model: String,
    pub provider: String,
    pub speed: Vec<SpeedResult>,
    pub tools: Vec<ToolCaseResult>,
    pub tools_passed: u32,
    pub tools_total: u32,
}

fn vram_used_mib() -> u64 {
    let (gpus, _) = crate::probe::gpu_snapshot();
    gpus.iter().filter_map(|g| g.vram_used_bytes).max().unwrap_or(0) / MIB
}

/// Samples used VRAM in the background and remembers the highest value.
struct VramWatch {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl VramWatch {
    fn start() -> Self {
        let peak = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (peak.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                p.fetch_max(vram_used_mib(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        Self { peak, stop, handle: Some(handle) }
    }

    fn finish(mut self) -> u64 {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        self.peak.load(Ordering::Relaxed)
    }
}

async fn unload_everything(app: &Saraswati) {
    for provider in app.providers().unwrap_or_default() {
        if let Ok(models) = provider.loaded().await {
            for model in models {
                let _ = provider.unload(&model.name).await;
            }
        }
    }
    // Give the driver a moment to release the memory before a baseline is read.
    for _ in 0..40 {
        let mut any = false;
        for provider in app.providers().unwrap_or_default() {
            if provider.loaded().await.map(|m| !m.is_empty()).unwrap_or(false) {
                any = true;
            }
        }
        if !any {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    tokio::time::sleep(Duration::from_millis(800)).await;
}

async fn speed_run(
    app: &Saraswati,
    provider: &Arc<dyn Provider>,
    model: &str,
    num_ctx: u32,
    think: Option<bool>,
) -> Result<SpeedResult> {
    unload_everything(app).await;
    let baseline = tokio::task::spawn_blocking(vram_used_mib).await.unwrap_or(0);
    let watch = VramWatch::start();
    let request = |prompt: &str, max_tokens: u32| ChatRequest {
        model: model.to_string(),
        messages: vec![ChatMessage::text(Role::User, prompt)],
        think,
        num_ctx: Some(num_ctx),
        temperature: Some(0.0),
        seed: Some(7),
        max_tokens: Some(max_tokens),
        ..Default::default()
    };
    // Cold: this request loads the model, so its load time is the real one.
    let started = Instant::now();
    let cold = chat_collect(provider.as_ref(), request("Say OK.", 8)).await;
    let cold_wall = started.elapsed().as_secs_f64() * 1000.0;
    let (_, cold_stats) = match cold {
        Ok(reply) => reply,
        Err(e) => {
            watch.finish();
            return Err(AppError::Provider(e));
        }
    };
    // Warm: the measured generation.
    let warm = chat_collect(provider.as_ref(), request(SPEED_PROMPT, 320)).await;
    let peak = watch.finish();
    let (_, stats) = warm.map_err(AppError::Provider)?;
    let loaded = provider.loaded().await.unwrap_or_default().into_iter().find(|m| m.name == model);
    Ok(SpeedResult {
        num_ctx,
        load_ms: cold_stats.load_ms.or(Some(cold_wall)),
        ttft_ms: stats.ttft_ms,
        tokens_per_sec: stats.tokens_per_sec(),
        prompt_tokens_per_sec: stats.prompt_tokens_per_sec(),
        completion_tokens: stats.completion_tokens,
        peak_vram_mib: peak,
        baseline_vram_mib: baseline,
        model_size_mib: loaded.as_ref().map(|m| m.size_bytes / MIB),
        model_vram_mib: loaded.as_ref().map(|m| m.size_vram_bytes / MIB),
        gpu_percent: loaded.as_ref().map(|m| m.gpu_percent()),
        loaded_context: loaded.as_ref().and_then(|m| m.context_length),
    })
}

/// Runs the ten tool cases. Tools are only offered, never executed.
pub async fn tool_run(
    provider: &Arc<dyn Provider>,
    model: &str,
    num_ctx: u32,
    think: Option<bool>,
) -> Vec<ToolCaseResult> {
    let specs: Vec<ToolSpec> = ToolRegistry::builtin().all().iter().map(|t| t.spec()).collect();
    let system = "You are an assistant on the user's computer. Use a tool when the request needs one. \
                  Relative paths are inside the workspace folder. When no tool is needed, answer directly.";
    let mut results = Vec::new();
    for case in TOOL_CASES {
        let request = ChatRequest {
            model: model.to_string(),
            messages: vec![
                ChatMessage::text(Role::System, system),
                ChatMessage::text(Role::User, case.prompt),
            ],
            tools: specs.clone(),
            think,
            num_ctx: Some(num_ctx),
            temperature: Some(0.0),
            seed: Some(7),
            max_tokens: Some(400),
            ..Default::default()
        };
        let result = match chat_collect(provider.as_ref(), request).await {
            Ok((reply, _)) => score_case(case, &specs, &reply),
            Err(e) => ToolCaseResult {
                id: case.id.to_string(),
                valid: false,
                right_tool: false,
                right_arguments: false,
                passed: false,
                called: None,
                arguments: None,
                note: format!("request failed: {e}"),
            },
        };
        results.push(result);
    }
    results
}

/// Benchmarks one model at the given context sizes and stores the rows.
pub async fn bench_model(
    app: &Saraswati,
    model: &str,
    contexts: &[u32],
    progress: impl Fn(&str),
) -> Result<BenchReport> {
    let resolved = app.resolve_model(Some(model)).await?;
    app.prepare_model(&resolved).await?;
    let provider = resolved.provider.clone();
    // Thinking is switched off where the model allows it, so models are compared on the same footing.
    let details = provider.show(model).await.ok();
    let think = details.as_ref().filter(|d| d.thinking_optional).map(|_| false);
    // Ollama's KV-cache type is a setting of the whole runtime; a llama-server model carries its own.
    let kv_cache: String = if provider.kind() == "ollama" {
        crate::runtime::OllamaRuntime::load(&app.store).kv_cache_type.unwrap_or_else(|| "f16".into())
    } else {
        resolved
            .settings
            .notes
            .as_ref()
            .and_then(|n| n["llama_server"]["kv_cache_type"].as_str())
            .unwrap_or("f16")
            .to_string()
    };
    let mut speed = Vec::new();
    for &num_ctx in contexts {
        progress(&format!("{model}: speed at context {num_ctx}"));
        app.refuse_while_lab_busy(provider.name())?;
        let run = speed_run(app, &provider, model, num_ctx, think).await?;
        app.store.add_benchmark(&Benchmark {
            model: model.to_string(),
            provider: provider.name().to_string(),
            kind: "speed".into(),
            num_ctx: Some(num_ctx),
            load_ms: run.load_ms,
            ttft_ms: run.ttft_ms,
            tokens_per_sec: run.tokens_per_sec,
            prompt_tokens_per_sec: run.prompt_tokens_per_sec,
            peak_vram_mib: Some(run.peak_vram_mib),
            gpu_percent: run.gpu_percent,
            details: Some(json!({
                "baseline_vram_mib": run.baseline_vram_mib,
                "model_size_mib": run.model_size_mib,
                "model_vram_mib": run.model_vram_mib,
                "loaded_context": run.loaded_context,
                "completion_tokens": run.completion_tokens,
                "thinking": think,
                "kv_cache": kv_cache,
            })),
            ..Default::default()
        })?;
        speed.push(run);
    }
    let tool_ctx =
        contexts.last().copied().or(resolved.settings.num_ctx).unwrap_or(crate::app::FALLBACK_NUM_CTX);
    progress(&format!("{model}: ten tool-calling cases"));
    app.refuse_while_lab_busy(provider.name())?;
    let tools = tool_run(&provider, model, tool_ctx, think).await;
    let passed = tools.iter().filter(|t| t.passed).count() as u32;
    app.store.add_benchmark(&Benchmark {
        model: model.to_string(),
        provider: provider.name().to_string(),
        kind: "tools".into(),
        num_ctx: Some(tool_ctx),
        tool_passed: Some(passed),
        tool_total: Some(tools.len() as u32),
        details: Some(json!({ "cases": tools, "thinking": think })),
        ..Default::default()
    })?;
    Ok(BenchReport {
        model: model.to_string(),
        provider: provider.name().to_string(),
        tools_passed: passed,
        tools_total: tools.len() as u32,
        speed,
        tools,
    })
}

fn fmt_opt(value: Option<f64>, digits: usize) -> String {
    value.map(|v| format!("{v:.digits$}")).unwrap_or_else(|| "n/a".into())
}

/// The newest results per model as Markdown tables.
pub fn render_markdown(rows: &[Benchmark]) -> String {
    use std::fmt::Write as _;
    let mut models: Vec<&str> = Vec::new();
    for row in rows {
        if !models.contains(&row.model.as_str()) {
            models.push(&row.model);
        }
    }
    models.sort();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "| Model | Context | KV cache | Load (s) | First token (ms) | Tokens/s | Prompt tokens/s | Peak VRAM (MiB) | Model in VRAM (MiB) | On GPU |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|---|");
    for model in &models {
        // Newest row per context size and KV-cache type.
        let kv_of = |row: &Benchmark| {
            row.details.as_ref().and_then(|d| d["kv_cache"].as_str()).unwrap_or("f16").to_string()
        };
        let mut seen: Vec<(u32, String)> = Vec::new();
        let mut speed: Vec<&Benchmark> = Vec::new();
        for row in rows.iter().filter(|r| r.model == *model && r.kind == "speed") {
            let key = (row.num_ctx.unwrap_or(0), kv_of(row));
            if !seen.contains(&key) {
                seen.push(key);
                speed.push(row);
            }
        }
        speed.sort_by_key(|r| (r.num_ctx, kv_of(r)));
        for row in speed {
            let details = row.details.clone().unwrap_or(Value::Null);
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                row.model,
                row.num_ctx.map(|c| c.to_string()).unwrap_or_default(),
                kv_of(row),
                fmt_opt(row.load_ms.map(|ms| ms / 1000.0), 1),
                fmt_opt(row.ttft_ms, 0),
                fmt_opt(row.tokens_per_sec, 1),
                fmt_opt(row.prompt_tokens_per_sec, 0),
                row.peak_vram_mib.map(|v| v.to_string()).unwrap_or_else(|| "n/a".into()),
                details
                    .get("model_vram_mib")
                    .and_then(Value::as_u64)
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "n/a".into()),
                row.gpu_percent.map(|p| format!("{p}%")).unwrap_or_else(|| "n/a".into()),
            );
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "| Model | Tool cases passed | Valid call | Right tool | Right arguments | Failed cases |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for model in &models {
        let Some(row) = rows.iter().find(|r| r.model == *model && r.kind == "tools") else { continue };
        let cases = row
            .details
            .as_ref()
            .and_then(|d| d.get("cases"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let count = |key: &str| cases.iter().filter(|c| c.get(key) == Some(&Value::Bool(true))).count();
        let failed: Vec<String> = cases
            .iter()
            .filter(|c| c.get("passed") != Some(&Value::Bool(true)))
            .map(|c| {
                format!(
                    "{} ({})",
                    c["id"].as_str().unwrap_or("?"),
                    c["note"].as_str().unwrap_or("").replace('|', "/")
                )
            })
            .collect();
        let _ = writeln!(
            out,
            "| `{}` | **{}/{}** | {} | {} | {} | {} |",
            row.model,
            row.tool_passed.unwrap_or(0),
            row.tool_total.unwrap_or(0),
            count("valid"),
            count("right_tool"),
            count("right_arguments"),
            if failed.is_empty() { "none".to_string() } else { failed.join("; ") },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ToolCall;

    fn specs() -> Vec<ToolSpec> {
        ToolRegistry::builtin().all().iter().map(|t| t.spec()).collect()
    }

    fn reply(calls: Vec<(&str, Value)>, content: &str) -> ChatMessage {
        let mut message = ChatMessage::text(Role::Assistant, content);
        message.tool_calls = calls
            .into_iter()
            .map(|(name, arguments)| ToolCall { id: "x".into(), name: name.into(), arguments })
            .collect();
        message
    }

    #[test]
    fn scoring_separates_valid_right_tool_and_right_arguments() {
        let specs = specs();
        let read = &TOOL_CASES[0];
        let good = score_case(read, &specs, &reply(vec![("read_file", json!({"path": "notes.txt"}))], ""));
        assert!(good.passed);

        let wrong_tool = score_case(read, &specs, &reply(vec![("list_dir", json!({"path": "."}))], ""));
        assert!(wrong_tool.valid && !wrong_tool.right_tool && !wrong_tool.passed);

        let wrong_args =
            score_case(read, &specs, &reply(vec![("read_file", json!({"path": "other.txt"}))], ""));
        assert!(wrong_args.valid && wrong_args.right_tool && !wrong_args.right_arguments);

        let invalid = score_case(read, &specs, &reply(vec![("read_file", json!({"file": "notes.txt"}))], ""));
        assert!(!invalid.valid && invalid.right_tool && !invalid.passed);

        let none = score_case(read, &specs, &reply(vec![], "I cannot read files."));
        assert!(!none.valid && !none.passed);

        let made_up = score_case(read, &specs, &reply(vec![("cat", json!({"path": "notes.txt"}))], ""));
        assert!(!made_up.valid && made_up.note.contains("does not exist"));
    }

    #[test]
    fn the_no_tool_case_wants_a_direct_answer() {
        let specs = specs();
        let case = TOOL_CASES.iter().find(|c| c.tool.is_none()).unwrap();
        assert!(score_case(case, &specs, &reply(vec![], "42")).passed);
        assert!(!score_case(case, &specs, &reply(vec![], "41")).passed);
        assert!(
            !score_case(case, &specs, &reply(vec![("run_command", json!({"command": "echo 42"}))], ""))
                .passed
        );
    }

    #[test]
    fn there_are_ten_cases_and_each_names_a_real_tool() {
        assert_eq!(TOOL_CASES.len(), 10);
        let specs = specs();
        for case in TOOL_CASES {
            if let Some(tool) = case.tool {
                let spec = specs.iter().find(|s| s.name == tool).unwrap_or_else(|| panic!("{tool} missing"));
                for (key, _) in case.expect {
                    assert!(
                        spec.parameters["properties"].get(*key).is_some(),
                        "{tool} has no argument {key}"
                    );
                }
            }
        }
    }

    #[test]
    fn markdown_has_a_row_per_model_and_context() {
        let rows = vec![
            Benchmark {
                model: "b".into(),
                provider: "ollama".into(),
                kind: "tools".into(),
                tool_passed: Some(9),
                tool_total: Some(10),
                details: Some(
                    json!({"cases": [{"id": "open", "passed": false, "valid": true, "right_tool": false, "right_arguments": false, "note": "expected open"}]}),
                ),
                ..Default::default()
            },
            Benchmark {
                model: "b".into(),
                provider: "ollama".into(),
                kind: "speed".into(),
                num_ctx: Some(8192),
                load_ms: Some(2500.0),
                ttft_ms: Some(80.0),
                tokens_per_sec: Some(55.5),
                peak_vram_mib: Some(9000),
                gpu_percent: Some(100),
                details: Some(json!({"model_vram_mib": 8000})),
                ..Default::default()
            },
            Benchmark {
                model: "b".into(),
                provider: "ollama".into(),
                kind: "speed".into(),
                num_ctx: Some(8192),
                tokens_per_sec: Some(1.0),
                ..Default::default()
            },
        ];
        let markdown = render_markdown(&rows);
        assert!(markdown.contains("| `b` | 8192 | f16 | 2.5 | 80 | 55.5 |"), "{markdown}");
        assert_eq!(markdown.matches("| `b` | 8192").count(), 1, "only the newest row per context");
        assert!(markdown.contains("**9/10**") && markdown.contains("open (expected open)"));
    }
}
