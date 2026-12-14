//! Lab jobs: pipelines that take minutes or hours and must outlive whatever started them.
//!
//! A job is a list of steps (its *plan*). It is run by a **supervisor**: a separate, detached
//! `saraswati lab supervise <id>` process that executes the steps one after another, appends
//! everything to the job's log file and records progress in SQLite. The app, the server and
//! the CLI only read the database and the log, so closing any of them does not stop a job, and
//! after a restart the status is simply read back (or found to be `interrupted` if the
//! supervisor is gone).
//!
//! Layout: `<data>/lab/jobs/<id>/` holds `plan.json`, `job.log`, `supervisor.json` and, when a
//! pipeline's own scripts write one, `result.json`.

use crate::app::{GgufRegistration, Saraswati};
use crate::store::{Job, Store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Lines a pipeline script prints for the UI (loss points, progress) start with this.
pub const EVENT_PREFIX: &str = "@@saraswati ";

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error("{0}")]
    Other(String),
}

type Result<T> = std::result::Result<T, JobError>;

fn other(e: impl std::fmt::Display) -> JobError {
    JobError::Other(e.to_string())
}

/// One step of a job.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    /// Short name shown in the log and the UI: `gpu`, `train`, `convert`, ...
    pub name: String,
    /// One line for a person: what this step does.
    pub about: String,
    #[serde(flatten)]
    pub action: StepAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum StepAction {
    /// Unload Saraswati's chat models, check that enough GPU memory is free, and work out the
    /// cap later steps must stay under so the desktop keeps working.
    ExclusiveGpu { min_free_mib: u64, reserve_mib: u64 },
    /// Run one program to completion. Output goes to the job log; a non-zero exit fails the job.
    Command {
        program: String,
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
        #[serde(default)]
        cwd: Option<String>,
        /// Variables to take out of the inherited environment (for example a Hugging Face
        /// token, so that a tool which could upload has nothing to upload with).
        #[serde(default)]
        env_remove: Vec<String>,
    },
    /// Fail with a clear message unless the previous step produced this file.
    RequireFile { path: String, min_bytes: u64, what: String },
    /// Delete intermediate files (inside the job's own folder only).
    RemoveFiles { paths: Vec<String> },
    /// Register a GGUF the job produced as a llama.cpp model.
    ImportGguf {
        /// What the model is called in Saraswati (`name` is already the step's own name).
        model_name: String,
        path: String,
        ctx: u32,
        /// The thinking setting the model is registered with. A model tuned with thinking off
        /// must be asked with thinking off, or it writes its whole answer as a "thought".
        #[serde(default)]
        think: Option<bool>,
        /// `fine-tuned` or `modified`.
        label: String,
        /// Kept with the model: base model, licence, method. The job's `result.json` is added.
        #[serde(default)]
        notes: Value,
    },
}

pub fn jobs_root() -> PathBuf {
    #[cfg(test)]
    if let Some(root) = tests::TEST_ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return root;
    }
    crate::paths::data_dir().join("lab").join("jobs")
}

pub fn job_dir(id: &str) -> PathBuf {
    jobs_root().join(id)
}

pub fn log_path(id: &str) -> PathBuf {
    job_dir(id).join("job.log")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn clock() -> String {
    let secs = (now_ms() / 1000) % 86_400;
    format!("{:02}:{:02}:{:02}Z", secs / 3600, (secs / 60) % 60, secs % 60)
}

fn append_log(id: &str, line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path(id)) {
        let _ = writeln!(file, "{line}");
    }
}

/// The command-line program, which is what supervises a job. The desktop app is a different
/// program (`Saraswati.exe`), so it looks in `bin` beneath itself.
pub fn cli_binary() -> Option<PathBuf> {
    let name = if cfg!(windows) { "saraswati.exe" } else { "saraswati" };
    if let Some(path) = std::env::var_os("SARASWATI_CLI").filter(|p| !p.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let mut candidates = vec![dir.join("bin").join(name)];
    // Exact, case-sensitive file name: `Saraswati.exe` is the app, `saraswati.exe` the tool.
    if exe.file_name().and_then(|n| n.to_str()) == Some(name) {
        candidates.push(exe.clone());
    }
    if let Some(project) = crate::settings::project_dir() {
        candidates.push(project.join("target").join("release").join(name));
    }
    candidates.into_iter().find(|c| c.is_file())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SupervisorRecord {
    pid: u32,
    start_time: Option<u64>,
}

fn supervisor_record(id: &str) -> Option<SupervisorRecord> {
    let text = std::fs::read_to_string(job_dir(id).join("supervisor.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn supervisor_alive(job: &Job) -> bool {
    match supervisor_record(&job.id) {
        Some(record) => crate::runtime::same_process_alive(record.pid, record.start_time),
        None => false,
    }
}

fn is_active(status: &str) -> bool {
    matches!(status, "queued" | "running")
}

/// Brings stored statuses in line with reality: a job that says `running` but whose supervisor
/// is gone (the PC restarted, or the process was stopped from outside) becomes `interrupted`.
pub fn refresh(store: &Store) -> Result<()> {
    for job in store.list_jobs()? {
        if !is_active(&job.status) {
            continue;
        }
        // A job is `queued` for a moment between being created and its supervisor starting.
        let young = now_ms() - job.created_at < 30_000;
        if supervisor_alive(&job) || (job.status == "queued" && young) {
            continue;
        }
        let mut result = job.result.clone().unwrap_or_else(|| json!({}));
        result["error"] = json!(
            "the job's process is gone: the PC restarted or the process was stopped from outside. Start it again."
        );
        // Only if it is still unfinished: the supervisor may have finished between the two looks.
        if store.finish_job(&job.id, "interrupted", &result, now_ms())? {
            // The supervisor is gone; a step it started may not be. That process is ours (its
            // id and start time were recorded when it was started) and it holds the GPU.
            stop_recorded_step(&job.id);
            append_log(&job.id, &format!("[{}] == interrupted: the supervising process is gone", clock()));
        }
    }
    Ok(())
}

pub fn list(store: &Store) -> Result<Vec<Job>> {
    refresh(store)?;
    Ok(store.list_jobs()?)
}

pub fn get(store: &Store, id: &str) -> Result<Job> {
    refresh(store)?;
    Ok(store.get_job(id)?)
}

/// The job that is queued or running, if any (there is at most one).
pub fn running(store: &Store) -> Result<Option<Job>> {
    Ok(list(store)?.into_iter().find(|job| is_active(&job.status)))
}

/// The running job that needs the GPU to itself, if any. Setting up a Python environment is a
/// job too, but it only downloads and unpacks, so chat carries on during it.
pub fn gpu_job_running(store: &Store) -> Result<Option<Job>> {
    Ok(running(store)?.filter(|job| !job.kind.starts_with("setup-")))
}

/// The process a step started, recorded while it runs.
fn step_record(id: &str) -> Option<SupervisorRecord> {
    let text = std::fs::read_to_string(job_dir(id).join("step.json")).ok()?;
    serde_json::from_str(&text).ok()
}

fn stop_recorded_step(id: &str) {
    if let Some(record) = step_record(id)
        && crate::runtime::same_process_alive(record.pid, record.start_time)
    {
        crate::runtime::kill_tree(record.pid);
    }
    let _ = std::fs::remove_file(job_dir(id).join("step.json"));
}

/// The start time of a process that was just started (the process table can lag a moment).
fn start_time_of_new_process(pid: u32) -> Option<u64> {
    for _ in 0..10 {
        if let Some(start) = crate::runtime::process_start_time(pid) {
            return Some(start);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

/// Creates a job and starts its supervisor. One job at a time: the GPU is not shared.
///
/// `build` is given the new job's id and its (already created) folder and returns the steps;
/// it may write the files those steps read (a config, a dataset) into that folder.
pub fn start(
    store: &Store,
    kind: &str,
    config: &Value,
    build: impl FnOnce(&str, &Path) -> std::result::Result<Vec<Step>, String>,
) -> Result<Job> {
    let busy = |active: &Job| {
        JobError::Other(format!(
            "a {} job is already running ({}). Wait for it or cancel it first.",
            active.kind, active.id
        ))
    };
    if let Some(active) = running(store)? {
        return Err(busy(&active));
    }
    // The Studio holds the GPU while it makes something; a job that needs the GPU waits its turn.
    if !kind.starts_with("setup-")
        && let Some(generation) = crate::studio::active(store)
    {
        return Err(JobError::Other(format!(
            "the Studio is making {} and has the GPU. Wait for it to finish, or stop it on the Studio screen.",
            if generation.kind == "video" { "a clip" } else { "a picture" }
        )));
    }
    let cli = cli_binary().ok_or_else(|| {
        JobError::Other("the `saraswati` command-line program was not found; it runs Lab jobs".into())
    })?;
    // One statement decides "nothing else is running" and creates the job, so two starts at the
    // same moment (the app and a terminal) cannot both win.
    let Some(job) = store.create_job_if_idle(kind, config)? else {
        return Err(match running(store)? {
            Some(active) => busy(&active),
            None => JobError::Other("another job was being started at the same moment; try again".into()),
        });
    };
    let dir = job_dir(&job.id);
    std::fs::create_dir_all(&dir).map_err(other)?;
    let fail = |message: String| -> JobError {
        let _ = store.finish_job(&job.id, "failed", &json!({ "error": message }), now_ms());
        JobError::Other(message)
    };
    let plan = build(&job.id, &dir).map_err(&fail)?;
    std::fs::write(dir.join("plan.json"), serde_json::to_vec_pretty(&plan).map_err(other)?)
        .map_err(|e| fail(e.to_string()))?;
    let log_file = log_path(&job.id);
    append_log(&job.id, &format!("[{}] == job {} ({kind}), {} steps", clock(), job.id, plan.len()));

    crate::runtime::keep_std_handles_private();
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file)
        .map_err(|e| fail(e.to_string()))?;
    let log_err = log.try_clone().map_err(|e| fail(e.to_string()))?;
    let mut command = std::process::Command::new(&cli);
    command
        .args(["lab", "supervise", &job.id])
        .stdin(std::process::Stdio::null())
        .stdout(log)
        .stderr(log_err);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP, as for the runtimes.
        command.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    let child = command.spawn().map_err(|e| fail(format!("could not start {}: {e}", cli.display())))?;
    let pid = child.id();
    let record = SupervisorRecord { pid, start_time: start_time_of_new_process(pid) };
    std::fs::write(dir.join("supervisor.json"), serde_json::to_vec(&record).map_err(other)?)
        .map_err(other)?;
    drop(child); // not waited on: it outlives this process
    // Only a job that is still `queued` becomes `running`: if it was cancelled in this instant,
    // or its supervisor already failed and said why, that is not written over.
    let marked = store.mark_job_running(&job.id, pid, &log_file.display().to_string(), now_ms())?;
    let stored = store.get_job(&job.id)?;
    if !marked && stored.status == "cancelled" {
        crate::runtime::kill_tree(pid);
    }
    Ok(stored)
}

/// Stops a running job: its supervisor and everything the supervisor started.
pub fn cancel(store: &Store, id: &str) -> Result<Job> {
    let job = get(store, id)?;
    if !is_active(&job.status) {
        return Ok(job);
    }
    // Recorded first, and only if the job is still unfinished: the supervisor sees its step end
    // when the step's process is stopped, and must find "cancelled" already there so that it
    // does not report a failure.
    if store.cancel_job(id, now_ms())? {
        if let Some(record) = supervisor_record(id)
            && crate::runtime::same_process_alive(record.pid, record.start_time)
        {
            crate::runtime::kill_tree(record.pid);
        }
        stop_recorded_step(id);
        append_log(id, &format!("[{}] == cancelled", clock()));
    }
    Ok(store.get_job(id)?)
}

/// Forgets a finished job: its row, its log and whatever it left in its folder (a failed run
/// can leave several GB of intermediate files there). A model the job added stays; so does
/// its GGUF file, which is not in the job's folder.
pub fn remove(store: &Store, id: &str) -> Result<()> {
    let job = get(store, id)?;
    if is_active(&job.status) {
        return Err(JobError::Other("the job is still running; cancel it first".into()));
    }
    let dir = job_dir(&job.id);
    // The id comes from the database, and the folder is always directly under the jobs folder.
    if dir.parent() == Some(jobs_root().as_path()) && dir.is_dir() {
        std::fs::remove_dir_all(&dir).map_err(other)?;
    }
    store.delete_job(&job.id)?;
    Ok(())
}

/// A piece of a job's log, for streaming: pass the returned `next_offset` back in.
#[derive(Debug, Clone, Serialize)]
pub struct LogChunk {
    pub text: String,
    pub next_offset: u64,
    pub size: u64,
}

/// `finished`: the job has ended, so a last line without a line break is complete too.
pub fn read_log(id: &str, offset: u64, max_bytes: u64, finished: bool) -> Result<LogChunk> {
    let path = log_path(id);
    let Ok(mut file) = std::fs::File::open(&path) else {
        return Ok(LogChunk { text: String::new(), next_offset: 0, size: 0 });
    };
    let size = file.metadata().map_err(other)?.len();
    let start = offset.min(size);
    file.seek(SeekFrom::Start(start)).map_err(other)?;
    let mut bytes = Vec::new();
    file.take(max_bytes).read_to_end(&mut bytes).map_err(other)?;
    // Hand out whole lines only. Two exceptions: a line longer than the window is cut (never
    // inside a character), and the last line of a finished job is complete without a line break.
    let at_end = start + bytes.len() as u64 >= size;
    let mut end = bytes.len();
    if !(at_end && (finished || bytes.ends_with(b"\n"))) {
        match bytes.iter().rposition(|b| *b == b'\n') {
            Some(position) => end = position + 1,
            None if at_end => end = 0, // an unfinished line of a running job: wait for the rest
            None => {
                while end > 0 && std::str::from_utf8(&bytes[..end]).is_err_and(|e| e.error_len().is_none()) {
                    end -= 1;
                }
            }
        }
    }
    bytes.truncate(end);
    Ok(LogChunk { text: String::from_utf8_lossy(&bytes).into_owned(), next_offset: start + end as u64, size })
}

/// A piece of log split into what a person reads and what the UI draws.
///
/// Trainers redraw a progress bar by writing a carriage return and no line break, so a
/// structured line can arrive glued to the end of a bar. A carriage return therefore counts
/// as a line break here; of the redraws of one bar only the last state is kept.
pub fn split_log(text: &str) -> (String, Vec<Value>) {
    let mut plain = String::new();
    let mut found = Vec::new();
    for line in text.lines() {
        let mut last_plain: Option<&str> = None;
        for piece in line.split('\r') {
            match piece.trim_start().strip_prefix(EVENT_PREFIX) {
                Some(json) => {
                    if let Ok(event) = serde_json::from_str(json.trim()) {
                        found.push(event);
                    }
                }
                None if !piece.trim().is_empty() => last_plain = Some(piece),
                None => {}
            }
        }
        if let Some(piece) = last_plain {
            plain.push_str(piece);
            plain.push('\n');
        } else if line.trim().is_empty() {
            plain.push('\n');
        }
    }
    (plain, found)
}

/// The structured lines in a piece of log (`@@saraswati {"event":"loss","step":3,"loss":1.9}`).
pub fn events(text: &str) -> Vec<Value> {
    split_log(text).1
}

// --- the supervisor ---------------------------------------------------------------------------

fn load_plan(id: &str) -> Result<Vec<Step>> {
    let text = std::fs::read_to_string(job_dir(id).join("plan.json")).map_err(other)?;
    serde_json::from_str(&text).map_err(other)
}

fn set_progress(store: &Store, id: &str, index: usize, of: usize, step: &Step) -> Result<()> {
    let mut result = store.get_job(id)?.result.unwrap_or_else(|| json!({}));
    result["step"] = json!(step.name);
    result["step_about"] = json!(step.about);
    result["step_index"] = json!(index);
    result["steps"] = json!(of);
    // Only the result: the status belongs to whoever changes it (cancel may be doing so now).
    store.set_job_result(id, &result)?;
    Ok(())
}

/// What `<job>/result.json` holds, if a pipeline script wrote one.
fn script_result(id: &str) -> Option<Value> {
    let text = std::fs::read_to_string(job_dir(id).join("result.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Runs a job's plan in this process. Called by `saraswati lab supervise`; returns the final status.
/// A problem in the supervisor itself (an unreadable plan, the database) is recorded as a failed
/// job with its reason, not left for the next reader to find as "interrupted".
pub async fn supervise(app: &Saraswati, id: &str) -> Result<String> {
    match run_plan(app, id).await {
        Ok(status) => Ok(status),
        Err(problem) => {
            append_log(id, &format!("[{}] == the supervisor failed: {problem}", clock()));
            if let Ok(job) = app.store.get_job(id) {
                let mut result = job.result.unwrap_or_else(|| json!({}));
                result["error"] = json!(format!("the job could not be run: {problem}"));
                let _ = app.store.finish_job(id, "failed", &result, now_ms());
            }
            Err(problem)
        }
    }
}

async fn run_plan(app: &Saraswati, id: &str) -> Result<String> {
    let plan = load_plan(id)?;
    let total = plan.len();
    let mut carried: BTreeMap<String, String> = BTreeMap::new();
    carried.insert("SARASWATI_JOB_ID".into(), id.to_string());
    carried.insert("SARASWATI_JOB_DIR".into(), job_dir(id).display().to_string());
    let mut failure: Option<String> = None;
    let mut imported: Option<String> = None;

    for (index, step) in plan.iter().enumerate() {
        append_log(
            id,
            &format!("[{}] == step {}/{}: {} ({})", clock(), index + 1, total, step.name, step.about),
        );
        set_progress(&app.store, id, index + 1, total, step)?;
        let outcome = run_step(app, id, step, &mut carried).await;
        match outcome {
            Ok(Some(model)) => imported = Some(model),
            Ok(None) => {}
            Err(message) => {
                if app.store.get_job(id).map(|job| job.status == "cancelled").unwrap_or(false) {
                    return Ok("cancelled".into());
                }
                append_log(id, &format!("[{}] == step `{}` failed: {message}", clock(), step.name));
                failure = Some(format!("step `{}` failed: {message}", step.name));
                break;
            }
        }
    }

    let job = app.store.get_job(id)?;
    if job.status == "cancelled" {
        return Ok(job.status);
    }
    let mut result = job.result.unwrap_or_else(|| json!({}));
    if let Some(details) = script_result(id) {
        result["details"] = details;
    }
    if let Some(model) = imported {
        result["model"] = json!(model);
    }
    let status = match &failure {
        Some(message) => {
            result["error"] = json!(message);
            "failed"
        }
        None => "succeeded",
    };
    // Written only if the job is still unfinished: a cancel that landed meanwhile stands.
    if !app.store.finish_job(id, status, &result, now_ms())? {
        return Ok(app.store.get_job(id)?.status);
    }
    append_log(id, &format!("[{}] == {status}", clock()));
    Ok(status.to_string())
}

/// Runs one step. `Ok(Some(name))` when the step registered a model.
async fn run_step(
    app: &Saraswati,
    id: &str,
    step: &Step,
    carried: &mut BTreeMap<String, String>,
) -> std::result::Result<Option<String>, String> {
    match &step.action {
        StepAction::ExclusiveGpu { min_free_mib, reserve_mib } => {
            let unloaded = app.unload_all().await;
            if !unloaded.is_empty() {
                append_log(id, &format!("unloaded chat models: {}", unloaded.join(", ")));
            }
            let (free, total) = settled_gpu_memory().await?;
            if free < *min_free_mib {
                return Err(format!(
                    "{free} MiB of GPU memory is free after unloading Saraswati's models and this job needs {min_free_mib} MiB. \
                     Another program is using the GPU; close it and try again (Saraswati does not stop programs it did not start)."
                ));
            }
            let cap = free.saturating_sub(*reserve_mib);
            let fraction = (cap as f64 / total.max(1) as f64).clamp(0.05, 0.97);
            append_log(
                id,
                &format!(
                    "GPU: {free} of {total} MiB free; this job may use up to {cap} MiB ({:.0}% of the card), leaving {reserve_mib} MiB for the desktop",
                    fraction * 100.0
                ),
            );
            carried.insert("SARASWATI_GPU_CAP_MIB".into(), cap.to_string());
            carried.insert("SARASWATI_GPU_FRACTION".into(), format!("{fraction:.4}"));
            Ok(None)
        }
        StepAction::Command { program, args, env, cwd, env_remove } => {
            let log = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(log_path(id))
                .map_err(|e| e.to_string())?;
            let log_err = log.try_clone().map_err(|e| e.to_string())?;
            let mut command = tokio::process::Command::new(program);
            command.args(args).stdin(std::process::Stdio::null()).stdout(log).stderr(log_err);
            for name in env_remove {
                command.env_remove(name);
            }
            command.envs(carried.iter()).envs(env.iter());
            if let Some(dir) = cwd {
                command.current_dir(dir);
            }
            #[cfg(windows)]
            command.creation_flags(0x0800_0000);
            let mut child = command.spawn().map_err(|e| format!("could not start `{program}`: {e}"))?;
            // Recorded so that, if this supervisor is stopped from outside, the step it left
            // behind can still be found and stopped (it would otherwise keep the GPU).
            let record_path = job_dir(id).join("step.json");
            if let Some(pid) = child.id() {
                let record = SupervisorRecord { pid, start_time: start_time_of_new_process(pid) };
                let _ = std::fs::write(&record_path, serde_json::to_vec(&record).unwrap_or_default());
            }
            let status = child.wait().await;
            let _ = std::fs::remove_file(&record_path);
            let status = status.map_err(|e| format!("`{program}` could not be waited for: {e}"))?;
            if status.success() {
                Ok(None)
            } else {
                Err(format!(
                    "`{}` ended with {}; the lines above in the log say why",
                    Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or(program),
                    status.code().map(|c| format!("exit code {c}")).unwrap_or_else(|| "a signal".into())
                ))
            }
        }
        StepAction::RequireFile { path, min_bytes, what } => match std::fs::metadata(path) {
            Ok(meta) if meta.is_file() && meta.len() >= *min_bytes => {
                append_log(id, &format!("{what}: {path} ({:.2} GB)", meta.len() as f64 / 1e9));
                Ok(None)
            }
            Ok(meta) => Err(format!("{what} at {path} is only {} bytes", meta.len())),
            Err(_) => Err(format!("{what} was not produced (expected {path})")),
        },
        StepAction::RemoveFiles { paths } => {
            let root = job_dir(id);
            for path in paths {
                let path = PathBuf::from(path);
                // Intermediates only: never anything outside this job's own folder.
                if path.starts_with(&root) {
                    let removed = if path.is_dir() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                    if removed.is_ok() {
                        append_log(id, &format!("removed {}", path.display()));
                    }
                }
            }
            Ok(None)
        }
        StepAction::ImportGguf { model_name: name, path, ctx, think, label, notes } => {
            let registration = GgufRegistration {
                name: name.clone(),
                path: PathBuf::from(path),
                provider: "llamacpp".into(),
                ctx: *ctx,
                label: Some(label.clone()),
                origin: Some(format!("lab:{id}")),
                ..Default::default()
            };
            let mut saved = app.register_gguf(registration).await.map_err(|e| e.to_string())?;
            let mut all = saved.notes.take().unwrap_or_else(|| json!({}));
            let mut lab = notes.clone();
            if !lab.is_object() {
                lab = json!({});
            }
            lab["job"] = json!(id);
            if let Some(details) = script_result(id) {
                lab["result"] = details;
            }
            all["lab"] = lab;
            saved.notes = Some(all);
            saved.think = *think;
            app.store.upsert_model(&saved).map_err(|e| e.to_string())?;
            append_log(id, &format!("added to models as `{name}` ({label})"));
            Ok(Some(name.clone()))
        }
    }
}

/// Free and total memory of the largest NVIDIA card in MiB, once the figure has stopped moving
/// (memory is returned a moment after a model is unloaded).
async fn settled_gpu_memory() -> std::result::Result<(u64, u64), String> {
    let mut last: Option<(u64, u64)> = None;
    for _ in 0..12 {
        let reading = tokio::task::spawn_blocking(|| {
            let (gpus, _) = crate::probe::gpu_snapshot();
            gpus.iter()
                .filter(|g| g.source == "nvml")
                .max_by_key(|g| g.vram_total_bytes.unwrap_or(0))
                .and_then(|g| Some((g.vram_free_bytes? / 1_048_576, g.vram_total_bytes? / 1_048_576)))
        })
        .await
        .map_err(|e| e.to_string())?;
        let Some(reading) = reading else {
            return Err("no NVIDIA GPU was found; the Lab needs one".into());
        };
        if let Some(previous) = last
            && previous.0.abs_diff(reading.0) < 64
        {
            return Ok(reading);
        }
        last = Some(reading);
        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
    }
    last.ok_or_else(|| "could not read GPU memory".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where jobs live during a test (instead of the real data folder).
    pub(super) static TEST_ROOT: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
    /// The tests share that one folder setting, so they take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn with_data_dir<T>(run: impl FnOnce() -> T) -> T {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("saraswati-jobs-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        *TEST_ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.clone());
        let out = run();
        *TEST_ROOT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    fn shell(script: &str) -> StepAction {
        let (program, args) = if cfg!(windows) {
            ("cmd".to_string(), vec!["/C".to_string(), script.to_string()])
        } else {
            ("sh".to_string(), vec!["-c".to_string(), script.to_string()])
        };
        StepAction::Command { program, args, env: BTreeMap::new(), cwd: None, env_remove: Vec::new() }
    }

    fn step(name: &str, action: StepAction) -> Step {
        Step { name: name.into(), about: format!("test step {name}"), action }
    }

    /// Creates a job the way `start` does, without starting a supervisor process.
    fn planted(app: &Saraswati, plan: &[Step]) -> Job {
        let mut job = app.store.create_job("test", &json!({})).unwrap();
        let dir = job_dir(&job.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plan.json"), serde_json::to_vec(plan).unwrap()).unwrap();
        job.status = "running".into();
        job.started_at = Some(now_ms());
        app.store.update_job(&job).unwrap();
        job
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    #[test]
    fn a_plan_runs_in_order_and_records_its_result() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            // The event line comes from a file: quoting JSON through `cmd /C echo` mangles it.
            let event_file = jobs_root().join("event.txt");
            std::fs::write(
                &event_file,
                format!("{EVENT_PREFIX}{{\"event\":\"loss\",\"step\":1,\"loss\":2.5}}\n"),
            )
            .unwrap();
            let show = if cfg!(windows) { "type" } else { "cat" };
            let plan = vec![
                step("one", shell("echo first-line")),
                step("two", shell(&format!("{show} {}", event_file.display()))),
            ];
            let job = planted(&app, &plan);
            std::fs::write(job_dir(&job.id).join("result.json"), r#"{"habit_rate":1.0}"#).unwrap();
            let status = runtime().block_on(supervise(&app, &job.id)).unwrap();
            assert_eq!(status, "succeeded");
            let stored = app.store.get_job(&job.id).unwrap();
            assert_eq!(stored.status, "succeeded");
            let result = stored.result.unwrap();
            assert_eq!(result["steps"], 2);
            assert_eq!(result["details"]["habit_rate"], 1.0);
            let log = read_log(&job.id, 0, 1 << 20, true).unwrap();
            let first = log.text.find("first-line").unwrap();
            let second = log.text.find("step 2/2").unwrap();
            assert!(first < second, "{}", log.text);
            let found = events(&log.text);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0]["loss"], 2.5);
        });
    }

    #[test]
    fn a_failing_step_stops_the_job_and_names_itself() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let plan = vec![
                step("fine", shell("echo ok")),
                step("broken", shell("exit 3")),
                step("never", shell("echo should-not-run")),
            ];
            let job = planted(&app, &plan);
            let status = runtime().block_on(supervise(&app, &job.id)).unwrap();
            assert_eq!(status, "failed");
            let stored = app.store.get_job(&job.id).unwrap();
            let error = stored.result.unwrap()["error"].as_str().unwrap().to_string();
            assert!(error.contains("`broken`") && error.contains("exit code 3"), "{error}");
            assert!(!read_log(&job.id, 0, 1 << 20, true).unwrap().text.contains("should-not-run"));
        });
    }

    #[test]
    fn a_missing_output_fails_with_a_clear_message() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let missing = job_dir("x").join("nothing.gguf").display().to_string();
            let plan = vec![step(
                "check",
                StepAction::RequireFile { path: missing, min_bytes: 1, what: "the converted model".into() },
            )];
            let job = planted(&app, &plan);
            assert_eq!(runtime().block_on(supervise(&app, &job.id)).unwrap(), "failed");
            let error = app.store.get_job(&job.id).unwrap().result.unwrap()["error"].to_string();
            assert!(error.contains("the converted model was not produced"), "{error}");
        });
    }

    #[test]
    fn a_running_job_whose_supervisor_is_gone_becomes_interrupted() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let job = planted(&app, &[step("one", shell("echo hi"))]);
            // No supervisor.json at all, and one that names a process id nothing has.
            refresh(&app.store).unwrap();
            assert_eq!(app.store.get_job(&job.id).unwrap().status, "interrupted");

            let second = planted(&app, &[step("one", shell("echo hi"))]);
            let record = SupervisorRecord { pid: u32::MAX - 7, start_time: Some(1) };
            std::fs::write(job_dir(&second.id).join("supervisor.json"), serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert!(running(&app.store).unwrap().is_none());
            let stored = app.store.get_job(&second.id).unwrap();
            assert_eq!(stored.status, "interrupted");
            assert!(stored.finished_at.is_some());
        });
    }

    #[test]
    fn a_live_supervisor_keeps_the_job_running_and_cancel_ends_it() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let job = planted(&app, &[step("one", shell("echo hi"))]);
            // Stand-in supervisor: a process that just waits.
            let mut sleeper = if cfg!(windows) {
                std::process::Command::new("cmd").args(["/C", "ping -n 30 127.0.0.1 >NUL"]).spawn().unwrap()
            } else {
                std::process::Command::new("sleep").arg("30").spawn().unwrap()
            };
            let record = SupervisorRecord {
                pid: sleeper.id(),
                start_time: crate::runtime::process_start_time(sleeper.id()),
            };
            std::fs::write(job_dir(&job.id).join("supervisor.json"), serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert_eq!(running(&app.store).unwrap().map(|j| j.id), Some(job.id.clone()));
            // A second job is refused while this one holds the GPU.
            let refused =
                start(&app.store, "test", &json!({}), |_, _| Ok(Vec::new())).unwrap_err().to_string();
            assert!(refused.contains("already running"), "{refused}");

            let cancelled = cancel(&app.store, &job.id).unwrap();
            assert_eq!(cancelled.status, "cancelled");
            let _ = sleeper.wait();
            assert!(!crate::runtime::same_process_alive(record.pid, record.start_time));
            assert!(running(&app.store).unwrap().is_none());
        });
    }

    #[test]
    fn every_kind_of_step_survives_being_written_to_the_plan_file() {
        let plan = vec![
            step("gpu", StepAction::ExclusiveGpu { min_free_mib: 3000, reserve_mib: 1024 }),
            step("run", shell("echo hi")),
            step("check", StepAction::RequireFile { path: "a".into(), min_bytes: 1, what: "x".into() }),
            step("tidy", StepAction::RemoveFiles { paths: vec!["a".into()] }),
            step(
                "import",
                StepAction::ImportGguf {
                    model_name: "tuned".into(),
                    path: "m.gguf".into(),
                    ctx: 8192,
                    think: Some(false),
                    label: "fine-tuned".into(),
                    notes: json!({ "base": "b" }),
                },
            ),
        ];
        let text = serde_json::to_string(&plan).unwrap();
        let back: Vec<Step> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, plan);
    }

    #[test]
    fn an_unreadable_plan_is_a_failed_job_with_a_reason() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let job = planted(&app, &[]);
            std::fs::write(job_dir(&job.id).join("plan.json"), "not json").unwrap();
            assert!(runtime().block_on(supervise(&app, &job.id)).is_err());
            let stored = app.store.get_job(&job.id).unwrap();
            assert_eq!(stored.status, "failed");
            assert!(stored.result.unwrap()["error"].as_str().unwrap().contains("could not be run"));
        });
    }

    #[test]
    fn a_finished_job_can_be_forgotten_and_a_running_one_cannot() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let job = planted(&app, &[step("one", shell("echo hi"))]);
            assert_eq!(runtime().block_on(supervise(&app, &job.id)).unwrap(), "succeeded");
            assert!(job_dir(&job.id).is_dir());
            remove(&app.store, &job.id).unwrap();
            assert!(!job_dir(&job.id).exists());
            assert!(app.store.list_jobs().unwrap().is_empty());

            let busy = planted(&app, &[]);
            let mut sleeper = if cfg!(windows) {
                std::process::Command::new("cmd").args(["/C", "ping -n 30 127.0.0.1 >NUL"]).spawn().unwrap()
            } else {
                std::process::Command::new("sleep").arg("30").spawn().unwrap()
            };
            let record = SupervisorRecord {
                pid: sleeper.id(),
                start_time: crate::runtime::process_start_time(sleeper.id()),
            };
            std::fs::write(job_dir(&busy.id).join("supervisor.json"), serde_json::to_vec(&record).unwrap())
                .unwrap();
            assert!(remove(&app.store, &busy.id).unwrap_err().to_string().contains("still running"));
            cancel(&app.store, &busy.id).unwrap();
            let _ = sleeper.wait();
            remove(&app.store, &busy.id).unwrap();
        });
    }

    #[test]
    fn status_changes_do_not_overwrite_each_other() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            // Only one job can be created while another is unfinished.
            let first = app.store.create_job_if_idle("test", &json!({})).unwrap().unwrap();
            assert!(app.store.create_job_if_idle("test", &json!({})).unwrap().is_none());
            // Cancelled while still queued: it never becomes running.
            assert!(app.store.cancel_job(&first.id, 1).unwrap());
            assert!(!app.store.mark_job_running(&first.id, 1, "log", 1).unwrap());
            assert_eq!(app.store.get_job(&first.id).unwrap().status, "cancelled");
            // Progress written afterwards does not bring it back to life, nor does a late finish.
            app.store.set_job_result(&first.id, &json!({ "step": "train" })).unwrap();
            assert!(!app.store.finish_job(&first.id, "succeeded", &json!({}), 2).unwrap());
            let stored = app.store.get_job(&first.id).unwrap();
            assert_eq!(stored.status, "cancelled");
            assert_eq!(stored.result.unwrap()["step"], "train");
            // With that one over, the next job can be created.
            assert!(app.store.create_job_if_idle("test", &json!({})).unwrap().is_some());
        });
    }

    #[test]
    fn a_step_left_behind_by_a_dead_supervisor_is_stopped() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let job = planted(&app, &[step("one", shell("echo hi"))]);
            // The supervisor is gone (no record of it), but a step it started is still running.
            let mut orphan = if cfg!(windows) {
                std::process::Command::new("cmd").args(["/C", "ping -n 30 127.0.0.1 >NUL"]).spawn().unwrap()
            } else {
                std::process::Command::new("sleep").arg("30").spawn().unwrap()
            };
            let record = SupervisorRecord {
                pid: orphan.id(),
                start_time: crate::runtime::process_start_time(orphan.id()),
            };
            std::fs::write(job_dir(&job.id).join("step.json"), serde_json::to_vec(&record).unwrap()).unwrap();
            assert!(gpu_job_running(&app.store).unwrap().is_none());
            assert_eq!(app.store.get_job(&job.id).unwrap().status, "interrupted");
            let _ = orphan.wait();
            assert!(!crate::runtime::same_process_alive(record.pid, record.start_time));
            // A process whose start time was never recorded is not treated as ours.
            assert!(!crate::runtime::same_process_alive(std::process::id(), None));
        });
    }

    #[test]
    fn setting_up_an_environment_does_not_claim_the_gpu() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let mut job = app.store.create_job("setup-finetune", &json!({})).unwrap();
            job.status = "running".into();
            app.store.update_job(&job).unwrap();
            let me = SupervisorRecord {
                pid: std::process::id(),
                start_time: crate::runtime::process_start_time(std::process::id()),
            };
            std::fs::create_dir_all(job_dir(&job.id)).unwrap();
            std::fs::write(job_dir(&job.id).join("supervisor.json"), serde_json::to_vec(&me).unwrap())
                .unwrap();
            assert!(running(&app.store).unwrap().is_some());
            assert!(gpu_job_running(&app.store).unwrap().is_none());
        });
    }

    #[test]
    fn events_glued_to_a_redrawn_progress_bar_are_still_found() {
        let text = format!(
            "loading\n  1%|          | 1/80\r  2%|          | 2/80\r{EVENT_PREFIX}{{\"event\":\"loss\",\"step\":2,\"loss\":1.5}}\n\
             \r  3%|          | 3/80{EVENT_PREFIX}oops not json\n{EVENT_PREFIX}{{\"event\":\"stage\",\"name\":\"save\"}}\ndone\n"
        );
        let (plain, found) = split_log(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0]["step"], 2);
        assert_eq!(found[1]["name"], "save");
        // Of one bar's redraws only the last state is kept, and no structured line is shown.
        assert_eq!(
            plain,
            "loading\n  2%|          | 2/80\n  3%|          | 3/80@@saraswati oops not json\ndone\n"
        );
    }

    #[test]
    fn the_log_is_handed_out_in_whole_lines() {
        with_data_dir(|| {
            let id = "log-test";
            std::fs::create_dir_all(job_dir(id)).unwrap();
            std::fs::write(log_path(id), "one\ntwo\nthr").unwrap();
            let first = read_log(id, 0, 1 << 20, false).unwrap();
            assert_eq!(first.text, "one\ntwo\n");
            assert_eq!(first.next_offset, 8);
            let again = read_log(id, first.next_offset, 1 << 20, false).unwrap();
            assert_eq!(again.text, "");
            // Once the job has ended, the last line is complete even without a line break.
            assert_eq!(read_log(id, first.next_offset, 1 << 20, true).unwrap().text, "thr");
            std::fs::write(log_path(id), "one\ntwo\nthree\n").unwrap();
            let rest = read_log(id, first.next_offset, 1 << 20, false).unwrap();
            assert_eq!(rest.text, "three\n");
            // A small window still ends on a line break.
            assert_eq!(read_log(id, 0, 6, false).unwrap().text, "one\n");
            assert_eq!(read_log("no-such-job", 0, 100, false).unwrap().size, 0);
            // A line longer than the window is cut between characters, never inside one.
            std::fs::write(log_path(id), "aé".repeat(40)).unwrap();
            let cut = read_log(id, 0, 4, false).unwrap();
            assert_eq!(cut.text, "aéa");
            assert_eq!(cut.next_offset, 4);
            let cut = read_log(id, 0, 5, false).unwrap();
            assert_eq!(cut.text, "aéa");
            assert_eq!(cut.next_offset, 4);
        });
    }

    #[test]
    fn intermediates_are_only_removed_inside_the_job_folder() {
        with_data_dir(|| {
            let app = Saraswati::with_store(Store::in_memory().unwrap());
            let outside = std::env::temp_dir().join(format!("saraswati-keep-{}.txt", uuid::Uuid::new_v4()));
            std::fs::write(&outside, "keep").unwrap();
            let job = planted(&app, &[]);
            let inside = job_dir(&job.id).join("big.gguf");
            std::fs::write(&inside, "x").unwrap();
            let plan = vec![step(
                "tidy",
                StepAction::RemoveFiles {
                    paths: vec![inside.display().to_string(), outside.display().to_string()],
                },
            )];
            std::fs::write(job_dir(&job.id).join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
            assert_eq!(runtime().block_on(supervise(&app, &job.id)).unwrap(), "succeeded");
            assert!(!inside.exists());
            assert!(outside.exists());
            let _ = std::fs::remove_file(outside);
        });
    }
}
