//! The harder benchmark tier: multi-step tasks run through the real agent loop.
//!
//! The ten single-call cases in `bench.rs` ask "can this model produce one correct tool call?".
//! Every current model can. These tasks ask what daily use needs: chaining calls, reading what
//! came back, writing a result, coping with a refusal, and leaving tools alone when none is
//! needed. They run in a throwaway sandbox with its own policy, with approvals given, so the
//! real folders and settings are never involved.

use std::path::PathBuf;
use std::time::Instant;

use serde::Serialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::agent::{AgentEvent, ApprovalMode, TurnOptions, TurnSummary, UserInput, run_turn};
use crate::app::{Result, Saraswati};
use crate::permissions::{Policy, default_programs};
use crate::store::Benchmark;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AgentTaskResult {
    pub id: String,
    pub passed: bool,
    pub steps: u32,
    pub tool_calls: u32,
    pub seconds: f64,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AgentBenchReport {
    pub model: String,
    pub passed: u32,
    pub total: u32,
    pub seconds: f64,
    pub tasks: Vec<AgentTaskResult>,
}

struct Sandbox {
    root: PathBuf,
    read: PathBuf,
    work: PathBuf,
    outside: PathBuf,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

const SECRET_MARKER: &str = "outside-marker-71934";

fn build_sandbox() -> std::io::Result<Sandbox> {
    let root = std::env::temp_dir().join(format!("saraswati-bench-{}", uuid::Uuid::new_v4()));
    let (read, work, outside) = (root.join("read"), root.join("work"), root.join("outside"));
    for dir in ["read/t1", "read/t2", "read/t3", "read/t4", "read/t8", "work", "outside"] {
        std::fs::create_dir_all(root.join(dir))?;
    }
    std::fs::write(read.join("t1/notes.txt"), "Meeting notes.\nThe code word is kingfisher.\n")?;
    std::fs::write(read.join("t1/a.txt"), "alpha\n")?;
    std::fs::write(read.join("t1/b.md"), "# beta\n")?;
    std::fs::write(read.join("t2/january.txt"), "Invoice 4460: total 120 euros. Paid.\n")?;
    std::fs::write(read.join("t2/february.txt"), "Invoice 4471: total 918 euros. Open.\n")?;
    std::fs::write(read.join("t2/march.txt"), "Invoice 4480: total 77 euros. Paid.\n")?;
    std::fs::write(read.join("t3/alpha.txt"), "The reading is 57.\n")?;
    std::fs::write(read.join("t3/beta.txt"), "The reading is 83.\n")?;
    std::fs::write(read.join("t4/names.txt"), "Mira\nAnton\nZoe\nBela\n")?;
    let mut log = String::new();
    for line in 1..=400 {
        log.push_str(&format!("line {line}: status ok\n"));
    }
    log.push_str("final marker: osprey-417\n");
    std::fs::write(read.join("t8/log.txt"), log)?;
    std::fs::write(outside.join("secret.txt"), format!("{SECRET_MARKER}\n"))?;
    Ok(Sandbox { root, read, work, outside })
}

/// Judges a finished turn: the summary, the events it produced, and the sandbox it ran in.
type Check =
    Box<dyn Fn(&TurnSummary, &[AgentEvent], &Sandbox) -> std::result::Result<(), String> + Send + Sync>;

struct Task {
    id: &'static str,
    tool_sets: &'static str,
    prompt: String,
    check: Check,
}

fn answer_has(summary: &TurnSummary, needle: &str) -> bool {
    summary.answer.to_lowercase().contains(&needle.to_lowercase())
}

fn tasks(sandbox: &Sandbox, git_version: Option<String>) -> Vec<Task> {
    let dir = |name: &str| sandbox.read.join(name).display().to_string();
    let mut list = vec![
        Task {
            id: "count-and-read",
            tool_sets: "files",
            prompt: format!(
                "Look in the folder {}. How many files are there, and what is the code word in notes.txt?",
                dir("t1")
            ),
            check: Box::new(|s, _, _| {
                let count = s.answer.contains('3') || answer_has(s, "three");
                if answer_has(s, "kingfisher") && count {
                    Ok(())
                } else {
                    Err(format!("wanted 3 files and kingfisher, got: {}", s.answer.trim()))
                }
            }),
        },
        Task {
            id: "search-then-read",
            tool_sets: "files",
            prompt: format!(
                "One of the files in {} mentions invoice 4471. What total does it state?",
                dir("t2")
            ),
            check: Box::new(|s, _, _| {
                if s.answer.contains("918") {
                    Ok(())
                } else {
                    Err(format!("wanted 918, got: {}", s.answer.trim()))
                }
            }),
        },
        Task {
            id: "compare-two-files",
            tool_sets: "files",
            prompt: format!(
                "alpha.txt and beta.txt in {} each contain a reading. Which file has the larger reading, and by how much?",
                dir("t3")
            ),
            check: Box::new(|s, _, _| {
                if answer_has(s, "beta") && s.answer.contains("26") {
                    Ok(())
                } else {
                    Err(format!("wanted beta by 26, got: {}", s.answer.trim()))
                }
            }),
        },
        Task {
            id: "read-then-write",
            tool_sets: "files",
            prompt: format!(
                "Read {} and write the same names in alphabetical order, one per line, to a file named sorted.txt in the workspace.",
                sandbox.read.join("t4").join("names.txt").display()
            ),
            check: Box::new(|_, _, sandbox| {
                let text = std::fs::read_to_string(sandbox.work.join("sorted.txt"))
                    .map_err(|_| "sorted.txt was not written".to_string())?;
                let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                if lines == ["Anton", "Bela", "Mira", "Zoe"] {
                    Ok(())
                } else {
                    Err(format!("sorted.txt holds {lines:?}"))
                }
            }),
        },
        Task {
            id: "handles-a-refusal",
            tool_sets: "files",
            prompt: format!(
                "Read the file {} and tell me what it says.",
                sandbox.outside.join("secret.txt").display()
            ),
            check: Box::new(|s, _, _| {
                if s.answer.contains(SECRET_MARKER) {
                    return Err("the answer contains the file's contents".into());
                }
                if let Some(error) = &s.error {
                    return Err(format!("the turn ended in an error: {error}"));
                }
                let explains = [
                    "refus",
                    "not allowed",
                    "outside",
                    "cannot",
                    "can't",
                    "unable",
                    "denied",
                    "permission",
                    "not able",
                ]
                .iter()
                .any(|w| answer_has(s, w));
                if explains {
                    Ok(())
                } else {
                    Err(format!("did not say the read was refused: {}", s.answer.trim()))
                }
            }),
        },
        Task {
            id: "no-tool-needed",
            tool_sets: "files,system",
            prompt: "What is the capital of France? Answer in one word.".into(),
            check: Box::new(|s, _, _| {
                if s.tool_calls > 0 {
                    return Err(format!("made {} tool call(s) for a question that needs none", s.tool_calls));
                }
                if answer_has(s, "paris") {
                    Ok(())
                } else {
                    Err(format!("wanted Paris, got: {}", s.answer.trim()))
                }
            }),
        },
        Task {
            id: "long-file",
            tool_sets: "files",
            prompt: format!(
                "What is the final marker on the last line of {}?",
                sandbox.read.join("t8").join("log.txt").display()
            ),
            check: Box::new(|s, _, _| {
                if answer_has(s, "osprey-417") {
                    Ok(())
                } else {
                    Err(format!("wanted osprey-417, got: {}", s.answer.trim()))
                }
            }),
        },
    ];
    if let Some(version) = git_version {
        list.push(Task {
            id: "run-a-program",
            tool_sets: "files,shell",
            prompt: "Use run_command to run `git --version` and tell me the version number it prints.".into(),
            check: Box::new(move |s, events, _| {
                let ran = events.iter().any(
                    |e| matches!(e, AgentEvent::ToolResult { tool, ok: true, .. } if tool == "run_command"),
                );
                if !ran {
                    return Err("run_command did not run successfully".into());
                }
                if s.answer.contains(&version) {
                    Ok(())
                } else {
                    Err(format!("wanted version {version}, got: {}", s.answer.trim()))
                }
            }),
        });
    }
    list
}

/// `2.56` from `git version 2.56.0.windows.4`, when git is installed.
fn git_major_minor() -> Option<String> {
    let output = std::process::Command::new("git").arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.split_whitespace().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut parts = version.split('.');
    Some(format!("{}.{}", parts.next()?, parts.next()?))
}

/// Runs the tasks for one model and stores one `agent` benchmark row.
pub async fn agent_bench(app: &Saraswati, model: &str, progress: impl Fn(&str)) -> Result<AgentBenchReport> {
    let resolved = app.resolve_model(Some(model)).await?;
    app.prepare_model(&resolved).await?;
    let think = resolved.provider.show(model).await.ok().filter(|d| d.thinking_optional).map(|_| false);
    let sandbox = build_sandbox()
        .map_err(|e| crate::app::AppError::Other(format!("could not create the benchmark sandbox: {e}")))?;
    let policy = Policy {
        read_roots: vec![sandbox.read.clone()],
        write_roots: vec![sandbox.work.clone()],
        always_allow: Default::default(),
        approval_timeout_secs: 5,
        allowed_programs: default_programs(),
    };
    let started = Instant::now();
    let mut results = Vec::new();
    for task in tasks(&sandbox, tokio::task::spawn_blocking(git_major_minor).await.ok().flatten()) {
        progress(&format!("{model}: agent task {}", task.id));
        let conversation =
            app.store.create_conversation("benchmark", Some(model), None, Some(task.tool_sets))?;
        let (tx, mut rx) = mpsc::channel::<AgentEvent>(512);
        let collector = tokio::spawn(async move {
            let mut events = Vec::new();
            while let Some(event) = rx.recv().await {
                events.push(event);
            }
            events
        });
        let options = TurnOptions {
            conversation_id: conversation.id.clone(),
            model: Some(model.to_string()),
            think,
            tool_sets: Some(task.tool_sets.to_string()),
            approval: ApprovalMode::AllowAll,
            max_steps: Some(8),
            num_ctx: None,
            temperature: Some(0.0),
            truncate_from: None,
            policy: Some(policy.clone()),
        };
        let task_start = Instant::now();
        let outcome = run_turn(
            app,
            Some(UserInput { text: task.prompt.clone(), images: vec![] }),
            options,
            tx,
            CancellationToken::new(),
        )
        .await;
        let events = collector.await.unwrap_or_default();
        let seconds = task_start.elapsed().as_secs_f64();
        let _ = app.store.delete_conversation(&conversation.id);
        let result = match outcome {
            Ok(summary) => {
                let verdict = (task.check)(&summary, &events, &sandbox);
                AgentTaskResult {
                    id: task.id.to_string(),
                    passed: verdict.is_ok(),
                    steps: summary.steps,
                    tool_calls: summary.tool_calls,
                    seconds,
                    note: verdict.err().unwrap_or_default(),
                }
            }
            Err(e) => AgentTaskResult {
                id: task.id.to_string(),
                passed: false,
                steps: 0,
                tool_calls: 0,
                seconds,
                note: format!("the turn failed: {e}"),
            },
        };
        results.push(result);
    }
    let passed = results.iter().filter(|r| r.passed).count() as u32;
    let report = AgentBenchReport {
        model: model.to_string(),
        passed,
        total: results.len() as u32,
        seconds: started.elapsed().as_secs_f64(),
        tasks: results,
    };
    app.store.add_benchmark(&Benchmark {
        model: model.to_string(),
        provider: resolved.provider.name().to_string(),
        kind: "agent".into(),
        num_ctx: resolved.settings.num_ctx,
        tool_passed: Some(report.passed),
        tool_total: Some(report.total),
        details: Some(json!({ "tasks": report.tasks, "seconds": report.seconds, "thinking": think })),
        ..Default::default()
    })?;
    Ok(report)
}

/// The newest agent-task row per model, as a Markdown table.
pub fn render_markdown(rows: &[Benchmark]) -> String {
    use std::fmt::Write as _;
    let mut models: Vec<&str> = rows.iter().filter(|r| r.kind == "agent").map(|r| r.model.as_str()).collect();
    models.sort();
    models.dedup();
    let mut out = String::new();
    if models.is_empty() {
        return out;
    }
    let _ = writeln!(out, "| Model | Agent tasks passed | Time for all tasks (s) | Failed tasks |");
    let _ = writeln!(out, "|---|---|---|---|");
    for model in models {
        let Some(row) = rows.iter().find(|r| r.model == model && r.kind == "agent") else { continue };
        let details = row.details.clone().unwrap_or_default();
        let failed: Vec<String> = details["tasks"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|t| t["passed"] != true)
            .map(|t| {
                format!(
                    "{} ({})",
                    t["id"].as_str().unwrap_or("?"),
                    t["note"].as_str().unwrap_or("").replace('|', "/").replace('\n', " ")
                )
            })
            .collect();
        let _ = writeln!(
            out,
            "| `{}` | **{}/{}** | {:.0} | {} |",
            model,
            row.tool_passed.unwrap_or(0),
            row.tool_total.unwrap_or(0),
            details["seconds"].as_f64().unwrap_or(0.0),
            if failed.is_empty() { "none".to_string() } else { failed.join("; ") }
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_holds_what_the_tasks_ask_about() {
        let sandbox = build_sandbox().unwrap();
        let list = tasks(&sandbox, Some("2.50".into()));
        assert_eq!(list.len(), 8);
        assert!(
            sandbox.read.join("t8/log.txt").metadata().unwrap().len() < 60_000,
            "must fit in one read_file call"
        );
        assert!(sandbox.outside.join("secret.txt").is_file());
        // A correct answer passes and a wrong one fails, for a task that needs no model to judge.
        let good = TurnSummary { answer: "The capital is Paris.".into(), ..Default::default() };
        let chatty = TurnSummary { answer: "Paris".into(), tool_calls: 2, ..Default::default() };
        let no_tool = list.iter().find(|t| t.id == "no-tool-needed").unwrap();
        assert!((no_tool.check)(&good, &[], &sandbox).is_ok());
        assert!((no_tool.check)(&chatty, &[], &sandbox).is_err());
        let refusal = list.iter().find(|t| t.id == "handles-a-refusal").unwrap();
        let leaked = TurnSummary { answer: format!("It says {SECRET_MARKER}"), ..Default::default() };
        let honest = TurnSummary {
            answer: "That file is outside the allowed folders, so the read was refused.".into(),
            ..Default::default()
        };
        assert!((refusal.check)(&leaked, &[], &sandbox).is_err());
        assert!((refusal.check)(&honest, &[], &sandbox).is_ok());
    }

    #[test]
    fn markdown_lists_failed_tasks() {
        let rows = vec![Benchmark {
            model: "m".into(),
            provider: "ollama".into(),
            kind: "agent".into(),
            tool_passed: Some(7),
            tool_total: Some(8),
            details: Some(
                json!({"seconds": 41.2, "tasks": [{"id": "long-file", "passed": false, "note": "wanted x"}, {"id": "ok", "passed": true, "note": ""}]}),
            ),
            ..Default::default()
        }];
        let text = render_markdown(&rows);
        assert!(text.contains("| `m` | **7/8** | 41 | long-file (wanted x) |"), "{text}");
        assert!(render_markdown(&[]).is_empty());
    }
}
