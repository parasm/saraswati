//! Starting and stopping the model runtimes Saraswati manages itself (Ollama and llama-server,
//! unpacked under `tools/`). User-level processes only: no services, no installers, no admin.
//!
//! Saraswati only ever stops a process it started, identified by the PID file it wrote and checked
//! against the program name before anything is killed.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::store::Store;

#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("{0} was not found. Expected it under {1} (see README: installing runtimes)")]
    NotInstalled(String, String),
    #[error("could not start {0}: {1}")]
    Spawn(String, String),
    #[error("{0} did not answer at {1} within {2} s; see the log at {3}")]
    NotReady(String, String, u64, String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, RuntimeError>;

/// Settings for the managed Ollama process.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OllamaRuntime {
    /// `f16` (default), `q8_0` or `q4_0`. Applies to every model: Ollama has no per-model switch.
    #[serde(default)]
    pub kv_cache_type: Option<String>,
    /// How long a model stays loaded after its last use, for example `10m`.
    #[serde(default = "default_keep_alive")]
    pub keep_alive: String,
    /// Where model files are stored. `None` is Ollama's default (`~/.ollama/models`).
    #[serde(default)]
    pub models_dir: Option<PathBuf>,
}

fn default_keep_alive() -> String {
    "10m".into()
}

impl Default for OllamaRuntime {
    fn default() -> Self {
        Self { kv_cache_type: None, keep_alive: default_keep_alive(), models_dir: None }
    }
}

impl OllamaRuntime {
    pub fn load(store: &Store) -> Self {
        store.get_setting("runtime.ollama").ok().flatten().unwrap_or_default()
    }

    pub fn save(&self, store: &Store) -> crate::store::Result<()> {
        store.set_setting("runtime.ollama", self)
    }
}

/// One llama-server launch: a GGUF file and the levers that Ollama does not expose.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LlamaServerSpec {
    pub model_path: PathBuf,
    /// Name the server reports for the model.
    pub alias: String,
    pub ctx: u32,
    /// Layers on the GPU; `None` means all.
    #[serde(default)]
    pub gpu_layers: Option<u32>,
    /// Keep the MoE experts of the first N layers in system RAM (`--n-cpu-moe N`).
    #[serde(default)]
    pub n_cpu_moe: Option<u32>,
    /// Keep every MoE expert in system RAM (`--cpu-moe`).
    #[serde(default)]
    pub cpu_moe: bool,
    /// KV cache type for keys and values (`-ctk` / `-ctv`), for example `q8_0`.
    #[serde(default)]
    pub kv_cache_type: Option<String>,
    /// Vision projector file (`--mmproj`).
    #[serde(default)]
    pub mmproj: Option<PathBuf>,
    #[serde(default)]
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RuntimeStatus {
    pub name: String,
    /// The PID Saraswati started, if its PID file is present and the process is alive.
    pub pid: Option<u32>,
    pub managed_running: bool,
    pub binary: Option<PathBuf>,
    pub log_path: PathBuf,
}

/// `SARASWATI_TOOLS_DIR`, else `<project>/tools`, else `<data dir>/tools`.
pub fn tools_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SARASWATI_TOOLS_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(project) = crate::settings::project_dir() {
        let tools = project.join("tools");
        if tools.is_dir() {
            return tools;
        }
    }
    if let Some(tools) = crate::paths::installed_path("tools_dir") {
        return tools;
    }
    stable_dir().join("tools")
}

/// Runtime state (PID files, logs) lives in the real data folder even when `SARASWATI_DATA_DIR`
/// points a test at a throwaway one, so a test never loses track of a shared runtime.
fn stable_dir() -> PathBuf {
    crate::paths::stable_dir()
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

fn find_binary(folder: &str, program: &str) -> Option<PathBuf> {
    let direct = tools_dir().join(folder).join(exe(program));
    if direct.is_file() {
        return Some(direct);
    }
    // Fall back to PATH.
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join(exe(program))).find(|candidate| candidate.is_file())
}

pub fn ollama_binary() -> Option<PathBuf> {
    find_binary("ollama", "ollama")
}

pub fn llama_binary(program: &str) -> Option<PathBuf> {
    find_binary("llama.cpp", program)
}

fn pid_file(name: &str) -> PathBuf {
    stable_dir().join("run").join(format!("{name}.pid"))
}

pub fn log_file(name: &str) -> PathBuf {
    stable_dir().join("logs").join(format!("{name}.log"))
}

fn process_matches(system: &System, pid: u32, expected: &str) -> bool {
    system
        .process(Pid::from_u32(pid))
        .map(|p| p.name().to_string_lossy().to_lowercase().contains(&expected.to_lowercase()))
        .unwrap_or(false)
}

fn refreshed() -> System {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    system
}

/// The PID Saraswati started for `name`, if that process is still alive and still the right program.
pub fn managed_pid(name: &str, program: &str) -> Option<u32> {
    let text = std::fs::read_to_string(pid_file(name)).ok()?;
    let mut parts = text.split_whitespace();
    let pid: u32 = parts.next()?.parse().ok()?;
    let recorded_start: Option<u64> = parts.next().and_then(|t| t.parse().ok());
    let system = refreshed();
    if !process_matches(&system, pid, program) {
        return None;
    }
    // Windows reuses process ids. The start time recorded at launch must match, or this is some
    // other process that happens to have the same id and the same program name.
    match (recorded_start, system.process(Pid::from_u32(pid)).map(|p| p.start_time())) {
        (Some(recorded), Some(actual)) if recorded.abs_diff(actual) > 2 => None,
        _ => Some(pid),
    }
}

/// System memory held right now by the process Saraswati started under `name`, in bytes
/// (0 when it is not running).
pub fn managed_memory(name: &str, program: &str) -> u64 {
    let Some(pid) = managed_pid(name, program) else { return 0 };
    let pid = Pid::from_u32(pid);
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[pid]),
        true,
        ProcessRefreshKind::nothing().with_memory(),
    );
    system.process(pid).map(|p| p.memory()).unwrap_or(0)
}

pub fn status(name: &str, program: &str, binary: Option<PathBuf>) -> RuntimeStatus {
    let pid = managed_pid(name, program);
    RuntimeStatus { name: name.into(), pid, managed_running: pid.is_some(), binary, log_path: log_file(name) }
}

/// Windows gives a new process every inheritable handle its parent holds, and a program's own
/// standard output is one of them. A runtime started in the background would then keep the
/// caller's output pipe open for as long as it lives, so anything waiting for this program's
/// output to end (a script, a terminal pipe, another program) would wait for the runtime too.
/// Clearing the inherit flag on our own three standard handles prevents that. Children that are
/// meant to share output are given their handles explicitly, so nothing else changes.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn keep_std_handles_private() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    let handles = [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    for handle in handles {
        if !handle.is_null() {
            // SAFETY: `handle` is one of this process's own standard handles, which stay valid for
            // the life of the process. The call only clears a flag on it and has no other effect.
            unsafe {
                SetHandleInformation(handle as _, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// Other systems replace the three standard descriptors in the child, so there is nothing to do.
#[cfg(not(windows))]
pub fn keep_std_handles_private() {}

fn spawn_detached(name: &str, program: &Path, args: &[String], env: &[(String, String)]) -> Result<u32> {
    keep_std_handles_private();
    let log_path = log_file(name);
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Other(e.to_string()))?;
    }
    let log = std::fs::File::create(&log_path).map_err(|e| RuntimeError::Other(e.to_string()))?;
    let log_err = log.try_clone().map_err(|e| RuntimeError::Other(e.to_string()))?;
    let mut command = std::process::Command::new(program);
    command.args(args).stdin(std::process::Stdio::null()).stdout(log).stderr(log_err);
    for (key, value) in env {
        command.env(key, value);
    }
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: no console, and Ctrl+C in a terminal does not reach it.
        command.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    let child = command.spawn().map_err(|e| RuntimeError::Spawn(name.into(), e.to_string()))?;
    let pid = child.id();
    let pid_path = pid_file(name);
    if let Some(parent) = pid_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Other(e.to_string()))?;
    }
    let started = refreshed().process(Pid::from_u32(pid)).map(|p| p.start_time());
    let record = match started {
        Some(start) => format!("{pid} {start}"),
        None => pid.to_string(),
    };
    std::fs::write(&pid_path, record).map_err(|e| RuntimeError::Other(e.to_string()))?;
    // The child is deliberately not waited on: it outlives this process.
    drop(child);
    Ok(pid)
}

async fn wait_ready(name: &str, url: &str, seconds: u64) -> Result<()> {
    let client = crate::providers::http_client();
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < deadline {
        if let Ok(response) = client.get(url).timeout(Duration::from_secs(2)).send().await
            && response.status().is_success()
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Err(RuntimeError::NotReady(name.into(), url.into(), seconds, log_file(name).display().to_string()))
}

async fn reachable(url: &str) -> bool {
    let client = crate::providers::http_client();
    matches!(client.get(url).timeout(Duration::from_secs(2)).send().await, Ok(r) if r.status().is_success())
}

/// `http://127.0.0.1:11434` -> `127.0.0.1:11434`.
fn host_port(url: &str) -> String {
    url.trim_end_matches('/').split("://").last().unwrap_or(url).to_string()
}

/// Starts Ollama for `base_url` unless something already answers there. Returns the PID when
/// this call started it.
pub async fn start_ollama(base_url: &str, options: &OllamaRuntime) -> Result<Option<u32>> {
    let health = format!("{}/api/version", base_url.trim_end_matches('/'));
    if reachable(&health).await {
        return Ok(None);
    }
    let binary = ollama_binary().ok_or_else(|| {
        RuntimeError::NotInstalled("ollama".into(), tools_dir().join("ollama").display().to_string())
    })?;
    let mut env: Vec<(String, String)> = vec![
        ("OLLAMA_HOST".into(), host_port(base_url)),
        // One model at a time on a 16 GB card, one request at a time.
        ("OLLAMA_MAX_LOADED_MODELS".into(), "1".into()),
        ("OLLAMA_NUM_PARALLEL".into(), "1".into()),
        ("OLLAMA_FLASH_ATTENTION".into(), "1".into()),
        // Local only: no cloud models.
        ("OLLAMA_NO_CLOUD".into(), "1".into()),
        ("OLLAMA_KEEP_ALIVE".into(), options.keep_alive.clone()),
    ];
    if let Some(kind) = options.kv_cache_type.as_ref().filter(|k| !k.is_empty() && *k != "f16") {
        env.push(("OLLAMA_KV_CACHE_TYPE".into(), kind.clone()));
    }
    if let Some(dir) = &options.models_dir {
        env.push(("OLLAMA_MODELS".into(), dir.display().to_string()));
    }
    let pid = spawn_detached("ollama", &binary, &["serve".to_string()], &env)?;
    wait_ready("ollama", &health, 30).await?;
    Ok(Some(pid))
}

/// The command line for a llama-server launch (also shown to the person, so nothing is hidden).
pub fn llama_server_args(spec: &LlamaServerSpec, port: u16) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-m".into(),
        spec.model_path.display().to_string(),
        "--alias".into(),
        spec.alias.clone(),
        "--host".into(),
        "127.0.0.1".into(),
        // llama-server's default port has changed between releases; never rely on it.
        "--port".into(),
        port.to_string(),
        "-c".into(),
        spec.ctx.to_string(),
        "-ngl".into(),
        spec.gpu_layers.map(|n| n.to_string()).unwrap_or_else(|| "999".into()),
        "-fa".into(),
        "on".into(),
        "-np".into(),
        "1".into(),
        "--jinja".into(),
    ];
    if spec.cpu_moe {
        args.push("--cpu-moe".into());
    } else if let Some(n) = spec.n_cpu_moe {
        args.push("--n-cpu-moe".into());
        args.push(n.to_string());
    }
    if let Some(kind) = spec.kv_cache_type.as_ref().filter(|k| !k.is_empty() && *k != "f16") {
        args.extend(["-ctk".into(), kind.clone(), "-ctv".into(), kind.clone()]);
    }
    if let Some(mmproj) = &spec.mmproj {
        args.extend(["--mmproj".into(), mmproj.display().to_string()]);
    }
    args.extend(spec.extra_args.iter().cloned());
    args
}

/// Starts llama-server with one model. Any llama-server Saraswati started earlier is stopped first
/// (one model at a time). Loading a large model can take minutes.
pub async fn start_llama_server(base_url: &str, spec: &LlamaServerSpec) -> Result<u32> {
    let binary = llama_binary("llama-server").ok_or_else(|| {
        RuntimeError::NotInstalled("llama-server".into(), tools_dir().join("llama.cpp").display().to_string())
    })?;
    if !spec.model_path.is_file() {
        return Err(RuntimeError::Other(format!("model file {} does not exist", spec.model_path.display())));
    }
    stop("llamacpp", "llama-server");
    let port: u16 = host_port(base_url).rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(8181);
    let args = llama_server_args(spec, port);
    let pid = spawn_detached("llamacpp", &binary, &args, &[])?;
    wait_ready("llamacpp", &format!("{}/health", base_url.trim_end_matches('/')), 600).await?;
    Ok(pid)
}

// --- the image and video runtime (stable-diffusion.cpp) ------------------------------------------

/// The name the image and video runtime goes by in PID files and logs.
pub const SD_NAME: &str = "sdcpp";
/// Its program name.
pub const SD_PROGRAM: &str = "sd-server";
/// Where it listens. Loopback only; chosen away from 1234 (its own default, which LM Studio
/// also uses), 8181 (llama-server) and 11434 (Ollama).
pub const SD_DEFAULT_PORT: u16 = 8282;

pub fn sd_binary() -> Option<PathBuf> {
    find_binary("sd.cpp", SD_PROGRAM)
}

/// The runtime's one-shot program, used to convert a model file to a smaller format.
pub fn sd_cli_binary() -> Option<PathBuf> {
    find_binary("sd.cpp", "sd-cli")
}

/// The key sd-server asks of its callers, made fresh each time Saraswati starts it. It is kept
/// in a file so that the command line (visible to every program) never carries it and a later
/// `saraswati` process can still talk to a server an earlier one started.
pub fn sd_key_file() -> PathBuf {
    stable_dir().join("run").join("sdcpp.key")
}

pub fn sd_key() -> Option<String> {
    let key = std::fs::read_to_string(sd_key_file()).ok()?;
    let key = key.trim();
    (!key.is_empty()).then(|| key.to_string())
}

pub fn sd_base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// The command line for sd-server (also shown to the person, so nothing is hidden).
pub fn sd_server_args(
    port: u16,
    models_dir: &Path,
    output_dir: &Path,
    key_file: &Path,
    idle_secs: u32,
) -> Vec<String> {
    vec![
        "--listen-ip".into(),
        "127.0.0.1".into(),
        "--listen-port".into(),
        port.to_string(),
        "--model-dir".into(),
        models_dir.display().to_string(),
        "--output-dir".into(),
        output_dir.display().to_string(),
        "--api-key-file".into(),
        key_file.display().to_string(),
        // Weights wait in system RAM and move to the GPU as each part is needed, so a model
        // larger than the card still runs (slower), and about 1 GiB of the card is left alone.
        "--offload-to-cpu".into(),
        "--max-vram".into(),
        "-1".into(),
        // Let go of a model that has not been used for a while: the memory is wanted elsewhere.
        "--weight-residency-ttl".into(),
        idle_secs.to_string(),
        // Results are fetched by Saraswati at once; nothing needs to linger in the server.
        "--completed-ttl-seconds".into(),
        "120".into(),
        "--no-media-view".into(),
    ]
}

async fn sd_answers(port: u16) -> bool {
    let client = crate::providers::http_client();
    let mut request =
        client.get(format!("{}/sdcpp/v1/models/status", sd_base_url(port))).timeout(Duration::from_secs(2));
    if let Some(key) = sd_key() {
        request = request.bearer_auth(key);
    }
    matches!(request.send().await, Ok(r) if r.status().is_success())
}

/// Starts sd-server on `port` unless the one Saraswati started earlier still answers there.
/// Returns the PID when this call started it.
pub async fn start_sd_server(
    port: u16,
    models_dir: &Path,
    output_dir: &Path,
    idle_secs: u32,
) -> Result<Option<u32>> {
    if managed_pid(SD_NAME, SD_PROGRAM).is_some() && sd_answers(port).await {
        return Ok(None);
    }
    let binary = sd_binary().ok_or_else(|| {
        RuntimeError::NotInstalled(SD_PROGRAM.into(), tools_dir().join("sd.cpp").display().to_string())
    })?;
    // A leftover of ours that no longer answers is in the way; anything else on the port is not ours.
    stop(SD_NAME, SD_PROGRAM);
    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        return Err(RuntimeError::Other(format!(
            "port {port} on this computer is in use by another program, so the image and video runtime cannot start there"
        )));
    }
    for dir in [models_dir, output_dir] {
        std::fs::create_dir_all(dir).map_err(|e| RuntimeError::Other(e.to_string()))?;
    }
    let key_file = sd_key_file();
    if let Some(parent) = key_file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Other(e.to_string()))?;
    }
    let key = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    std::fs::write(&key_file, &key).map_err(|e| RuntimeError::Other(e.to_string()))?;
    let args = sd_server_args(port, models_dir, output_dir, &key_file, idle_secs);
    let pid = spawn_detached(SD_NAME, &binary, &args, &[])?;
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while std::time::Instant::now() < deadline {
        if sd_answers(port).await {
            return Ok(Some(pid));
        }
        if managed_pid(SD_NAME, SD_PROGRAM).is_none() {
            break; // it ended already: the log says why
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    Err(RuntimeError::NotReady(
        SD_PROGRAM.into(),
        sd_base_url(port),
        60,
        log_file(SD_NAME).display().to_string(),
    ))
}

/// Stops the sd-server Saraswati started, which frees the GPU and system memory it holds.
pub fn stop_sd_server() -> bool {
    let stopped = stop(SD_NAME, SD_PROGRAM);
    let _ = std::fs::remove_file(sd_key_file());
    stopped
}

// --- ComfyUI --------------------------------------------------------------------------------------

/// The name ComfyUI goes by in PID files and logs.
pub const COMFY_NAME: &str = "comfyui";
/// Its process is the Python that comes inside its folder.
pub const COMFY_PROGRAM: &str = "python";
/// ComfyUI's usual port, so its own documentation and bookmarks apply.
pub const COMFY_DEFAULT_PORT: u16 = 8188;

/// The unpacked portable build: `tools/ComfyUI` with `python_embeded` and `ComfyUI/main.py` inside.
pub fn comfy_root() -> Option<PathBuf> {
    let root = tools_dir().join("ComfyUI");
    (comfy_python(&root).is_file() && root.join("ComfyUI").join("main.py").is_file()).then_some(root)
}

fn comfy_python(root: &Path) -> PathBuf {
    root.join("python_embeded").join(exe("python"))
}

pub fn comfy_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// The command line ComfyUI is started with (after the Python program itself).
pub fn comfy_args(root: &Path, port: u16, model_paths: &Path, data: &Path, online: bool) -> Vec<String> {
    let text = |p: PathBuf| p.display().to_string();
    let mut args = vec![
        // Python: ignore packages installed for the Windows user, use only its own.
        "-s".into(),
        text(root.join("ComfyUI").join("main.py")),
        // This computer only. ComfyUI has no sign-in, so it is never put on the network.
        "--listen".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "--disable-auto-launch".into(),
        "--extra-model-paths-config".into(),
        text(model_paths.to_path_buf()),
        // What a person makes stays out of the program folder, so replacing the program keeps it.
        "--output-directory".into(),
        text(data.join("output")),
        "--input-directory".into(),
        text(data.join("input")),
        "--user-directory".into(),
        text(data.join("user")),
        "--temp-directory".into(),
        text(data.to_path_buf()),
    ];
    if !online {
        // Its page may not talk to the internet, and its cloud ("partner") nodes are off.
        args.push("--offline".into());
    }
    args
}

/// ComfyUI's own report about itself, if it answers.
pub async fn comfy_stats(port: u16) -> Option<serde_json::Value> {
    let client = crate::providers::http_client();
    let response = client
        .get(format!("{}/system_stats", comfy_url(port)))
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json().await.ok()
}

/// Whether ComfyUI is working on something or has work waiting. `None` when it does not answer.
pub async fn comfy_busy(port: u16) -> Option<bool> {
    let client = crate::providers::http_client();
    let response =
        client.get(format!("{}/queue", comfy_url(port))).timeout(Duration::from_secs(3)).send().await.ok()?;
    let queue: serde_json::Value = response.json().await.ok()?;
    let waiting = |key: &str| queue[key].as_array().is_some_and(|list| !list.is_empty());
    Some(waiting("queue_running") || waiting("queue_pending"))
}

/// Asks ComfyUI to unload its models and give back the memory. It stays running.
pub async fn comfy_free(port: u16) -> bool {
    let client = crate::providers::http_client();
    let body = serde_json::json!({ "unload_models": true, "free_memory": true });
    let asked = client
        .post(format!("{}/free", comfy_url(port)))
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success());
    if asked {
        // It lets go between two steps of its own loop, a moment after answering.
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    asked
}

/// Starts ComfyUI on `port` unless the one Saraswati started earlier still answers there.
/// Returns the PID when this call started it.
pub async fn start_comfyui(
    port: u16,
    own_models: &Path,
    studio_models: &Path,
    data: &Path,
    online: bool,
) -> Result<Option<u32>> {
    let ours = managed_pid(COMFY_NAME, COMFY_PROGRAM).is_some();
    if ours && comfy_stats(port).await.is_some() {
        return Ok(None);
    }
    let root = comfy_root().ok_or_else(|| {
        RuntimeError::NotInstalled("ComfyUI".into(), tools_dir().join("ComfyUI").display().to_string())
    })?;
    stop(COMFY_NAME, COMFY_PROGRAM);
    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        return Err(RuntimeError::Other(format!(
            "port {port} on this computer is in use by another program (perhaps a ComfyUI you started yourself), so Saraswati cannot start ComfyUI there"
        )));
    }
    let model_paths = stable_dir().join("run").join("comfyui-models.yaml");
    if let Some(parent) = model_paths.parent() {
        std::fs::create_dir_all(parent).map_err(|e| RuntimeError::Other(e.to_string()))?;
    }
    std::fs::write(&model_paths, crate::comfyui::model_paths_yaml(own_models, studio_models))
        .map_err(|e| RuntimeError::Other(e.to_string()))?;
    let args = comfy_args(&root, port, &model_paths, data, online);
    let env =
        [("PYTHONUTF8".to_string(), "1".to_string()), ("PYTHONUNBUFFERED".to_string(), "1".to_string())];
    let pid = spawn_detached(COMFY_NAME, &comfy_python(&root), &args, &env)?;
    // Importing PyTorch and its node packs takes a while, longest on the first start.
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    while std::time::Instant::now() < deadline {
        if comfy_stats(port).await.is_some() {
            return Ok(Some(pid));
        }
        if managed_pid(COMFY_NAME, COMFY_PROGRAM).is_none() {
            break; // it ended already: the log says why
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(RuntimeError::NotReady(
        "ComfyUI".into(),
        comfy_url(port),
        180,
        log_file(COMFY_NAME).display().to_string(),
    ))
}

/// Stops the ComfyUI Saraswati started.
pub fn stop_comfyui() -> bool {
    stop(COMFY_NAME, COMFY_PROGRAM)
}

/// Stops the process Saraswati started under `name`, and its children. Returns whether anything was stopped.
pub fn stop(name: &str, program: &str) -> bool {
    let Some(pid) = managed_pid(name, program) else {
        let _ = std::fs::remove_file(pid_file(name));
        return false;
    };
    let stopped = kill_tree(pid);
    let _ = std::fs::remove_file(pid_file(name));
    stopped
}

/// Stops a process and everything it started, children first (Ollama starts one runner per
/// loaded model; a Lab job starts uv, which starts Python). Only ever called with a process id
/// Saraswati recorded when it started that process.
pub fn kill_tree(pid: u32) -> bool {
    let system = refreshed();
    let mut family = vec![pid];
    let mut index = 0;
    while index < family.len() {
        let parent = Pid::from_u32(family[index]);
        // Windows keeps a dead parent's id in its children and reuses ids, so "its parent id is
        // ours" is not enough: a real child cannot be older than its parent.
        let parent_started = system.process(parent).map(|p| p.start_time());
        for (child, process) in system.processes() {
            let younger = parent_started.is_none_or(|started| process.start_time() >= started);
            if process.parent() == Some(parent) && younger && !family.contains(&child.as_u32()) {
                family.push(child.as_u32());
            }
        }
        index += 1;
    }
    let mut stopped = false;
    for member in family.iter().rev() {
        if let Some(process) = system.process(Pid::from_u32(*member)) {
            stopped |= process.kill();
        }
    }
    stopped
}

/// When the process with this id started (seconds since the epoch), if it is running.
pub fn process_start_time(pid: u32) -> Option<u64> {
    refreshed().process(Pid::from_u32(pid)).map(|p| p.start_time())
}

/// True when `pid` is running and is the same process that was recorded: Windows reuses
/// process ids, so the start time recorded at launch must match too.
pub fn same_process_alive(pid: u32, recorded_start: Option<u64>) -> bool {
    match (process_start_time(pid), recorded_start) {
        (Some(actual), Some(recorded)) => recorded.abs_diff(actual) <= 2,
        // Without a recorded start time there is no telling this process from a stranger that
        // was given the same id later, so it is not treated as ours.
        (Some(_), None) => false,
        (None, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn llama_server_arguments() {
        let spec = LlamaServerSpec {
            model_path: PathBuf::from("m.gguf"),
            alias: "big".into(),
            ctx: 32768,
            n_cpu_moe: Some(20),
            kv_cache_type: Some("q8_0".into()),
            ..Default::default()
        };
        let args = llama_server_args(&spec, 8181).join(" ");
        assert!(
            args.contains("-m m.gguf --alias big --host 127.0.0.1 --port 8181 -c 32768 -ngl 999"),
            "{args}"
        );
        assert!(
            args.contains("--n-cpu-moe 20")
                && args.contains("-ctk q8_0 -ctv q8_0")
                && !args.contains("--cpu-moe")
        );
        let all =
            llama_server_args(&LlamaServerSpec { cpu_moe: true, n_cpu_moe: Some(5), ..spec }, 1).join(" ");
        assert!(all.contains("--cpu-moe") && !all.contains("--n-cpu-moe"));
    }

    #[test]
    fn sd_server_listens_on_loopback_only_and_keeps_its_key_off_the_command_line() {
        let args =
            sd_server_args(8282, Path::new("models"), Path::new("out"), Path::new("run/sdcpp.key"), 300);
        let line = args.join(" ");
        assert!(line.contains("--listen-ip 127.0.0.1 --listen-port 8282"), "{line}");
        assert!(line.contains("--api-key-file") && !line.contains("--api-key "), "{line}");
        assert!(line.contains("--offload-to-cpu") && line.contains("--weight-residency-ttl 300"), "{line}");
        assert!(![1234, 8181, 11434, 7777].contains(&SD_DEFAULT_PORT));
    }

    #[test]
    fn comfyui_stays_on_this_computer_and_offline_unless_asked() {
        let root = Path::new("tools").join("ComfyUI");
        let args = comfy_args(&root, 8188, Path::new("run/models.yaml"), Path::new("data"), false);
        let line = args.join(" ");
        assert!(line.contains("--listen 127.0.0.1 --port 8188 --disable-auto-launch"), "{line}");
        assert!(line.contains("--offline"), "{line}");
        assert!(line.contains("--extra-model-paths-config") && line.contains("--user-directory"), "{line}");
        assert!(args[1].ends_with("main.py"));
        let online = comfy_args(&root, 8188, Path::new("run/models.yaml"), Path::new("data"), true);
        assert!(!online.iter().any(|a| a == "--offline"));
        assert!(!online.iter().any(|a| a == "0.0.0.0"), "never every interface");
    }

    #[test]
    fn host_and_port_are_taken_from_the_url() {
        assert_eq!(host_port("http://127.0.0.1:11434/"), "127.0.0.1:11434");
        assert_eq!(host_port("127.0.0.1:8181"), "127.0.0.1:8181");
    }

    #[test]
    fn nothing_is_stopped_without_a_pid_file() {
        assert!(!stop("saraswati-test-nonexistent", "definitely-not-a-program"));
        assert!(managed_pid("saraswati-test-nonexistent", "x").is_none());
    }
}
