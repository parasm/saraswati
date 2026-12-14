//! The Lab: fine-tune a small model (LoRA with Unsloth) and modify one (Heretic), then add the
//! result to the models. This module turns a person's settings into a job plan; `jobs.rs` runs it.
//!
//! The Python side lives in the repo's `lab/` folder, one uv environment per tool because their
//! dependency pins conflict. Nothing here runs Python in-process: every step is a separate
//! program, which is also what keeps Heretic's AGPL code at arm's length.

use crate::app::Saraswati;
use crate::jobs::{self, Step, StepAction};
use crate::lab_data;
use crate::store::Job;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The pinned Heretic release (the upstream repository is archived; see DECISIONS D-022).
pub const HERETIC_VERSION: &str = "2.1.0";
/// GPU memory left for the desktop while a job runs.
const DESKTOP_RESERVE_MIB: u64 = 1024;

/// A model that can be fine-tuned or modified on this card.
#[derive(Debug, Clone, Serialize)]
pub struct LabBase {
    pub repo: &'static str,
    pub title: &'static str,
    pub download_gb: f64,
    /// Free GPU memory a LoRA run needs, in MiB (16-bit weights plus training overhead).
    pub finetune_vram_mib: u64,
    /// Free GPU memory a Heretic run needs, in MiB.
    pub heretic_vram_mib: u64,
    pub licence: &'static str,
    pub note: &'static str,
    /// Already in the Lab's download folder, so starting a job downloads nothing.
    pub downloaded: bool,
}

/// Whether the Lab's Hugging Face folder already holds this repository.
fn is_downloaded(repo: &str) -> bool {
    let folder = hf_home().join("hub").join(format!("models--{}", repo.replace('/', "--"))).join("snapshots");
    std::fs::read_dir(folder).map(|mut entries| entries.next().is_some()).unwrap_or(false)
}

/// Sizes and licences were read from the Hugging Face API on 2026-12-14 (docs/research/lab.md, C).
pub fn bases() -> Vec<LabBase> {
    vec![
        LabBase {
            repo: "unsloth/Qwen3.5-0.8B",
            title: "Qwen3.5 0.8B",
            download_gb: 1.75,
            finetune_vram_mib: 3500,
            heretic_vram_mib: 3500,
            licence: "Apache-2.0",
            note: "The smallest: minutes, not hours. What the smoke tests use.",
            downloaded: is_downloaded("unsloth/Qwen3.5-0.8B"),
        },
        LabBase {
            repo: "unsloth/Qwen3.5-2B",
            title: "Qwen3.5 2B",
            download_gb: 4.55,
            finetune_vram_mib: 6500,
            heretic_vram_mib: 6500,
            licence: "Apache-2.0",
            note: "A useful small model; a standard run takes tens of minutes.",
            downloaded: is_downloaded("unsloth/Qwen3.5-2B"),
        },
        LabBase {
            repo: "unsloth/Qwen3.5-4B",
            title: "Qwen3.5 4B",
            download_gb: 9.32,
            finetune_vram_mib: 11000,
            heretic_vram_mib: 11000,
            licence: "Apache-2.0",
            note: "The same model as the small chat model. Needs most of the card.",
            downloaded: is_downloaded("unsloth/Qwen3.5-4B"),
        },
    ]
}

fn base_info(repo: &str) -> Option<LabBase> {
    bases().into_iter().find(|b| b.repo.eq_ignore_ascii_case(repo))
}

// --- where things are --------------------------------------------------------------------------

pub fn lab_dir() -> Option<PathBuf> {
    let dir = crate::settings::project_dir()?.join("lab");
    dir.is_dir().then_some(dir)
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

pub fn uv_binary() -> Option<PathBuf> {
    let path = crate::runtime::tools_dir().join("uv").join(exe("uv"));
    path.is_file().then_some(path)
}

fn venv_python(lab: &Path, tool: &str) -> PathBuf {
    let venv = lab.join(tool).join(".venv");
    if cfg!(windows) { venv.join("Scripts").join("python.exe") } else { venv.join("bin").join("python") }
}

/// llama.cpp's converter scripts (from the source archive of the same tag as the binaries).
pub fn converter_dir() -> PathBuf {
    crate::runtime::tools_dir().join("llama.cpp-src")
}

/// Hugging Face downloads made by Lab jobs (base models, Heretic's prompt sets).
pub fn hf_home() -> PathBuf {
    crate::paths::stable_dir().join("lab").join("hf")
}

/// Where finished Lab models are kept.
pub fn models_dir() -> PathBuf {
    crate::paths::stable_dir().join("models").join("gguf").join("lab")
}

fn env_record(tool: &str) -> PathBuf {
    crate::paths::stable_dir().join("lab").join(format!("env-{tool}.json"))
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

/// Environment for every Lab program: everything stays inside the repo and Saraswati's data
/// folder, output is UTF-8 and unbuffered, and nothing reports anywhere.
fn base_env(lab: &Path) -> BTreeMap<String, String> {
    let tools = crate::runtime::tools_dir();
    let mut env = BTreeMap::new();
    env.insert("UV_CACHE_DIR".into(), text(&tools.join("uv-cache")));
    env.insert("UV_PYTHON_INSTALL_DIR".into(), text(&tools.join("uv-python")));
    env.insert("UV_NO_PROGRESS".into(), "1".into());
    env.insert("HF_HOME".into(), text(&hf_home()));
    env.insert("PYTHONPATH".into(), text(&lab.join("common")));
    env.insert("PYTHONUTF8".into(), "1".into());
    env.insert("PYTHONUNBUFFERED".into(), "1".into());
    env.insert("PYTHONIOENCODING".into(), "utf-8".into());
    // Rich wraps at 80 columns when it is not writing to a terminal; logs are read by programs.
    env.insert("COLUMNS".into(), "200".into());
    for (name, value) in [
        ("HF_HUB_DISABLE_TELEMETRY", "1"),
        ("HF_HUB_DISABLE_PROGRESS_BARS", "1"),
        ("HF_HUB_DISABLE_SYMLINKS_WARNING", "1"),
        ("DO_NOT_TRACK", "1"),
        ("UNSLOTH_DISABLE_STATISTICS", "1"),
        ("WANDB_DISABLED", "true"),
        ("WANDB_MODE", "disabled"),
        ("TOKENIZERS_PARALLELISM", "false"),
    ] {
        env.insert(name.into(), value.into());
    }
    env
}

fn command(program: &Path, args: Vec<String>, env: BTreeMap<String, String>, cwd: &Path) -> StepAction {
    StepAction::Command { program: text(program), args, env, cwd: Some(text(cwd)), env_remove: Vec::new() }
}

fn step(name: &str, about: &str, action: StepAction) -> Step {
    Step { name: name.into(), about: about.into(), action }
}

// --- status ------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatus {
    pub tool: String,
    pub about: String,
    /// The environment exists and its GPU check passed.
    pub ready: bool,
    pub environment: Option<String>,
    /// What the check recorded: Python, torch and tool versions, the GPU it saw.
    pub checked: Option<Value>,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LabStatus {
    pub lab_dir: Option<String>,
    pub uv: Option<String>,
    pub tools: Vec<ToolStatus>,
    pub converter_ready: bool,
    /// What to do when the converter is missing.
    pub converter_hint: Option<String>,
    pub quantize: Option<String>,
    pub gpu_free_mib: Option<u64>,
    pub gpu_total_mib: Option<u64>,
    pub disk_free_gb: Option<f64>,
    pub running_job: Option<Job>,
    pub bases: Vec<LabBase>,
    pub heretic_presets: Vec<HereticPreset>,
    pub heretic_version: &'static str,
}

fn tool_status(lab: Option<&Path>, tool: &str, about: &str) -> ToolStatus {
    let python = lab.map(|l| venv_python(l, tool)).filter(|p| p.is_file());
    let checked: Option<Value> = std::fs::read_to_string(env_record(tool))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
    let passed = checked.as_ref().and_then(|c| c["cuda"].as_bool()).unwrap_or(false);
    let ready = python.is_some() && passed;
    let hint = match (&python, passed) {
        (None, _) => Some(
            "Not set up yet. Setting up downloads several GB of Python packages into the project folder."
                .to_string(),
        ),
        (Some(_), false) => Some("Its GPU check has not passed. Run the set-up again.".to_string()),
        _ => None,
    };
    ToolStatus {
        tool: tool.into(),
        about: about.into(),
        ready,
        environment: python.map(|p| text(&p)),
        checked,
        hint,
    }
}

pub async fn status(app: &Saraswati) -> LabStatus {
    let lab = lab_dir();
    let quantize = crate::runtime::llama_binary("llama-quantize");
    let (free, total) = tokio::task::spawn_blocking(|| {
        let (gpus, _) = crate::probe::gpu_snapshot();
        let gpu = gpus.iter().filter(|g| g.source == "nvml").max_by_key(|g| g.vram_total_bytes.unwrap_or(0));
        (
            gpu.and_then(|g| g.vram_free_bytes).map(|b| b / 1_048_576),
            gpu.and_then(|g| g.vram_total_bytes).map(|b| b / 1_048_576),
        )
    })
    .await
    .unwrap_or((None, None));
    let disk_free_gb = crate::hf::disk_room(&crate::paths::stable_dir(), 0)
        .ok()
        .filter(|bytes| *bytes != u64::MAX)
        .map(|bytes| bytes as f64 / 1e9);
    LabStatus {
        uv: uv_binary().map(|p| text(&p)),
        tools: vec![
            tool_status(lab.as_deref(), "finetune", "Fine-tuning with Unsloth (LoRA)"),
            tool_status(lab.as_deref(), "heretic", "Modifying a model with Heretic"),
        ],
        converter_ready: converter_dir().join("convert_hf_to_gguf.py").is_file(),
        converter_hint: (!converter_dir().join("convert_hf_to_gguf.py").is_file())
            .then(|| "Fetched when either tool is set up (a 43 MB download, checksum verified).".to_string()),
        quantize: quantize.map(|p| text(&p)),
        gpu_free_mib: free,
        gpu_total_mib: total,
        disk_free_gb,
        running_job: jobs::running(&app.store).ok().flatten(),
        bases: bases(),
        heretic_presets: heretic_presets(),
        heretic_version: HERETIC_VERSION,
        lab_dir: lab.map(|p| text(&p)),
    }
}

pub fn render_status(status: &LabStatus) -> String {
    let mut out = String::new();
    let mark = |ok: bool| if ok { "ok  " } else { "todo" };
    out.push_str(&format!(
        "{}  lab folder: {}\n",
        mark(status.lab_dir.is_some()),
        status.lab_dir.as_deref().unwrap_or("not found (the Lab needs the project folder)")
    ));
    out.push_str(&format!(
        "{}  uv: {}\n",
        mark(status.uv.is_some()),
        status.uv.as_deref().unwrap_or("not found in tools/uv")
    ));
    for tool in &status.tools {
        let detail = match (&tool.checked, &tool.hint) {
            (Some(checked), None) => format!(
                "Python {}, torch {}, {}",
                checked["python"].as_str().unwrap_or("?"),
                checked["torch"].as_str().unwrap_or("?"),
                checked["gpu"].as_str().unwrap_or("no GPU seen")
            ),
            (_, Some(hint)) => format!("{hint} Command: saraswati lab setup {}", tool.tool),
            _ => String::new(),
        };
        out.push_str(&format!("{}  {} ({}): {}\n", mark(tool.ready), tool.tool, tool.about, detail));
    }
    out.push_str(&format!(
        "{}  GGUF converter (llama.cpp scripts): {}\n",
        mark(status.converter_ready),
        if status.converter_ready { "present" } else { "fetched by `saraswati lab setup <tool>`" }
    ));
    out.push_str(&format!(
        "{}  llama-quantize: {}\n",
        mark(status.quantize.is_some()),
        status.quantize.as_deref().unwrap_or("not found in tools/llama.cpp")
    ));
    if let (Some(free), Some(total)) = (status.gpu_free_mib, status.gpu_total_mib) {
        out.push_str(&format!(
            "      GPU memory free now: {free} of {total} MiB (chat models are unloaded before a job)\n"
        ));
    }
    if let Some(free) = status.disk_free_gb {
        out.push_str(&format!("      disk free: {free:.0} GB\n"));
    }
    match &status.running_job {
        Some(job) => out.push_str(&format!("      running job: {} ({})\n", &job.id[..8], job.kind)),
        None => out.push_str("      no job is running\n"),
    }
    out
}

// --- setup -------------------------------------------------------------------------------------

/// Creates or updates a tool's Python environment, checks the GPU from inside it, and fetches
/// the converter (and, for Heretic, its preset files).
pub fn start_setup(app: &Saraswati, tool: &str) -> Result<Job, String> {
    if !matches!(tool, "finetune" | "heretic") {
        return Err(format!("unknown tool `{tool}`: use finetune or heretic"));
    }
    let lab = lab_dir().ok_or("the project's `lab` folder was not found")?;
    let uv = uv_binary().ok_or("uv was not found in the tools folder")?;
    let project = lab.join(tool);
    let python = venv_python(&lab, tool);
    let env = base_env(&lab);
    let tool_name = tool.to_string();
    jobs::start(&app.store, &format!("setup-{tool}"), &json!({ "tool": tool }), move |_, _| {
        let mut plan = vec![
            step(
                "install",
                "installing the pinned Python packages into the repo (several GB the first time)",
                command(
                    &uv,
                    vec!["sync".into(), "--frozen".into(), "--python".into(), "3.12".into()],
                    env.clone(),
                    &project,
                ),
            ),
            step(
                "check",
                "checking that PyTorch in this environment can use the GPU",
                command(
                    &python,
                    vec![
                        text(&lab.join("common").join("check_env.py")),
                        tool_name.clone(),
                        text(&env_record(&tool_name)),
                    ],
                    env.clone(),
                    &project,
                ),
            ),
            step(
                "converter",
                "fetching llama.cpp's GGUF converter scripts (pinned archive, checksum verified)",
                command(
                    &python,
                    vec![text(&lab.join("common").join("fetch_converter.py")), text(&converter_dir())],
                    env.clone(),
                    &project,
                ),
            ),
        ];
        if tool_name == "heretic" {
            plan.push(step(
                "presets",
                "fetching Heretic's preset files for the pinned release (checksums verified)",
                command(
                    &python,
                    vec![text(&project.join("fetch_presets.py")), text(&project.join("presets"))],
                    env.clone(),
                    &project,
                ),
            ));
        }
        Ok(plan)
    })
    .map_err(|e| e.to_string())
}

fn require_ready(lab: &Path, tool: &str) -> Result<PathBuf, String> {
    let status = tool_status(Some(lab), tool, "");
    if !status.ready {
        return Err(format!(
            "the {tool} environment is not ready. {} (Lab screen, or `saraswati lab setup {tool}`)",
            status.hint.unwrap_or_default()
        ));
    }
    if !converter_dir().join("convert_hf_to_gguf.py").is_file() {
        return Err(format!("the GGUF converter is missing: run `saraswati lab setup {tool}`"));
    }
    Ok(venv_python(lab, tool))
}

fn quantize_binary() -> Result<PathBuf, String> {
    crate::runtime::llama_binary("llama-quantize")
        .ok_or_else(|| "llama-quantize was not found in tools/llama.cpp".to_string())
}

const QUANTS: &[&str] = &["Q4_K_M", "Q5_K_M", "Q6_K", "Q8_0"];

/// Only the listed bases are accepted. Their size, memory need and licence are known, which is
/// what the disk rule, the free-memory check and the licence record rely on; an arbitrary
/// repository could be ten times larger than assumed. Adding a base means adding it to `bases()`.
fn check_base(repo: &str) -> Result<LabBase, String> {
    base_info(repo).ok_or_else(|| {
        format!(
            "`{repo}` is not one of the Lab's bases. Choose one of: {}.",
            bases().iter().map(|b| b.repo).collect::<Vec<_>>().join(", ")
        )
    })
}

fn check_range<T: PartialOrd + std::fmt::Display>(
    what: &str,
    value: T,
    low: T,
    high: T,
) -> Result<(), String> {
    if value < low || value > high {
        return Err(format!("{what} must be between {low} and {high} (it is {value})"));
    }
    Ok(())
}

/// A job needs room for the base model, a merged copy of it and two GGUF files: about four
/// times the download. Refused if that would leave less than 15% of the disk free.
fn check_disk(base: Option<&LabBase>) -> Result<(), String> {
    let download_gb = base.map(|b| b.download_gb).unwrap_or(6.0);
    let needed = (download_gb * 4.0 * 1e9) as u64;
    std::fs::create_dir_all(crate::paths::stable_dir()).map_err(|e| e.to_string())?;
    crate::hf::disk_room(&crate::paths::stable_dir(), needed).map(|_| ())
}

/// A Lab model's name is also part of a file name (`<name>-Q8_0.gguf`), so it is stricter than
/// other model names: no colon (on Windows `D:x` is a path on drive D, and `a:b` a hidden
/// stream), and it starts with a letter or digit.
fn check_name(app: &Saraswati, name: &str) -> Result<(), String> {
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let starts_well = name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !plain || !starts_well || name.len() > 60 || name.ends_with('.') {
        return Err(
            "a Lab model's name may contain letters, digits, dashes, underscores and dots, starts with a letter or digit, and is at most 60 characters"
                .into(),
        );
    }
    match app.store.get_model(name) {
        Ok(Some(existing)) if !existing.origin.as_deref().unwrap_or("").starts_with("lab:") => Err(format!(
            "a model called `{name}` already exists and was not made by the Lab; choose another name"
        )),
        _ => Ok(()),
    }
}

/// The steps shared by both pipelines once a safetensors model folder exists: convert to GGUF,
/// quantize, tidy up, add to the models.
#[allow(clippy::too_many_arguments)]
fn export_steps(
    python: &Path,
    lab: &Path,
    job: &Path,
    model_folder: &Path,
    name: &str,
    quant: &str,
    ctx: u32,
    think: Option<bool>,
    label: &str,
    notes: Value,
) -> Result<Vec<Step>, String> {
    let quantize = quantize_binary()?;
    let converter = converter_dir();
    let full = job.join("out").join("model-f16.gguf");
    let finished = models_dir().join(format!("{name}-{quant}.gguf"));
    std::fs::create_dir_all(models_dir()).map_err(|e| e.to_string())?;
    let env = base_env(lab);
    Ok(vec![
        step(
            "produced",
            "checking that the model was saved",
            StepAction::RequireFile {
                path: text(&model_folder.join("config.json")),
                min_bytes: 2,
                what: "the saved model".into(),
            },
        ),
        step(
            "convert",
            "converting the model to GGUF (16-bit)",
            command(
                python,
                vec![
                    text(&converter.join("convert_hf_to_gguf.py")),
                    text(model_folder),
                    "--outfile".into(),
                    text(&full),
                    "--outtype".into(),
                    "f16".into(),
                ],
                env,
                &converter,
            ),
        ),
        step(
            "converted",
            "checking the converted file",
            StepAction::RequireFile {
                path: text(&full),
                min_bytes: 1_000_000,
                what: "the converted GGUF".into(),
            },
        ),
        step(
            "quantize",
            &format!("quantizing to {quant}"),
            command(&quantize, vec![text(&full), text(&finished), quant.into()], BTreeMap::new(), job),
        ),
        step(
            "quantized",
            "checking the finished file",
            StepAction::RequireFile {
                path: text(&finished),
                min_bytes: 1_000_000,
                what: "the quantized GGUF".into(),
            },
        ),
        step(
            "tidy",
            "removing the large intermediate files (the adapter and the logs are kept)",
            StepAction::RemoveFiles { paths: vec![text(&full), text(model_folder)] },
        ),
        step(
            "import",
            "adding the result to the models",
            StepAction::ImportGguf {
                model_name: name.into(),
                path: text(&finished),
                ctx,
                think,
                label: label.into(),
                notes,
            },
        ),
    ])
}

// --- fine-tune ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FinetuneConfig {
    /// Hugging Face repository of the base model (safetensors).
    pub base: String,
    /// JSONL chat dataset. Not needed for the smoke test, which writes its own.
    pub dataset: Option<PathBuf>,
    /// Name of the resulting model in Saraswati.
    pub name: String,
    /// `quick` or `standard`.
    pub preset: String,
    /// Optimizer steps. 0 means: work it out from `epochs` and the size of the dataset.
    pub max_steps: u32,
    pub epochs: f64,
    pub max_seq_length: u32,
    pub lora_rank: u32,
    pub batch_size: u32,
    pub grad_accum: u32,
    pub learning_rate: f64,
    /// 4-bit QLoRA. Off by default: Unsloth advises against it for Qwen3.5 (16-bit LoRA instead).
    pub load_in_4bit: bool,
    pub enable_thinking: bool,
    /// Quantization of the finished GGUF.
    pub quant: String,
    /// Context the finished model is registered with.
    pub ctx: u32,
    /// Prompts answered before and after training, shown side by side.
    pub eval_prompts: Vec<String>,
    /// A line every answer should end with, if the dataset teaches one (measured before and after).
    pub habit: Option<String>,
    /// Train on the built-in synthetic sign-off set.
    pub smoke: bool,
}

impl Default for FinetuneConfig {
    fn default() -> Self {
        Self {
            base: "unsloth/Qwen3.5-0.8B".into(),
            dataset: None,
            name: String::new(),
            preset: "quick".into(),
            max_steps: 60,
            epochs: 3.0,
            max_seq_length: 1024,
            lora_rank: 16,
            batch_size: 2,
            grad_accum: 4,
            learning_rate: 2e-4,
            load_in_4bit: false,
            enable_thinking: false,
            quant: "Q8_0".into(),
            ctx: 8192,
            eval_prompts: Vec::new(),
            habit: None,
            smoke: false,
        }
    }
}

impl FinetuneConfig {
    /// The acceptance check's run: the smallest base, the synthetic set, a few minutes.
    pub fn smoke() -> Self {
        Self {
            name: "lab-signoff-smoke".into(),
            max_steps: 80,
            eval_prompts: lab_data::held_out_prompts(),
            habit: Some(lab_data::SIGN_OFF.into()),
            smoke: true,
            ..Self::default()
        }
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let text =
            std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn apply_preset(&mut self, preset: &str) -> Result<(), String> {
        match preset {
            // A fixed, small number of steps: enough to see that the pipeline and the data work.
            "quick" => self.max_steps = 60,
            // Three passes over the data, however large it is.
            "standard" => {
                self.max_steps = 0;
                self.epochs = 3.0;
            }
            other => return Err(format!("unknown preset `{other}`: use quick or standard")),
        }
        self.preset = preset.into();
        Ok(())
    }
}

fn default_name(prefix: &str, base: &str) -> String {
    let short: String = base
        .rsplit('/')
        .next()
        .unwrap_or(base)
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' })
        .collect();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() % 100_000)
        .unwrap_or(0);
    format!("{prefix}-{short}-{stamp}")
}

pub async fn start_finetune(app: &Saraswati, mut config: FinetuneConfig) -> Result<Job, String> {
    let lab = lab_dir().ok_or("the project's `lab` folder was not found")?;
    let python = require_ready(&lab, "finetune")?;
    if config.name.is_empty() {
        config.name = default_name("tuned", &config.base);
    }
    check_name(app, &config.name)?;
    if !QUANTS.contains(&config.quant.as_str()) {
        return Err(format!("unknown quantization `{}`: use one of {}", config.quant, QUANTS.join(", ")));
    }
    let known = Some(check_base(&config.base)?);
    check_range("the context", config.ctx, 1024, 131_072)?;
    check_range("the number of steps", config.max_steps, 0, 20_000)?;
    check_range("the sequence length", config.max_seq_length, 128, 8192)?;
    check_range("the LoRA rank", config.lora_rank, 1, 256)?;
    check_range("the batch size", config.batch_size, 1, 64)?;
    check_range("gradient accumulation", config.grad_accum, 1, 64)?;
    check_range("the learning rate", config.learning_rate, 1e-7, 1e-2)?;
    check_range("the number of passes", config.epochs, 0.1, 50.0)?;
    if config.eval_prompts.len() > 20 || config.eval_prompts.iter().any(|p| p.len() > 2000) {
        return Err("at most 20 test prompts of up to 2,000 characters each".into());
    }
    let examples = if config.smoke {
        150
    } else {
        let path = config.dataset.clone().ok_or("choose a dataset (a JSONL chat file)")?;
        let report = tokio::task::spawn_blocking(move || lab_data::validate_dataset(&path))
            .await
            .map_err(|e| e.to_string())??;
        if !report.ok {
            let first =
                report.problems.first().map(|p| format!(" First problem, line {}: {}", p.line, p.problem));
            return Err(format!(
                "the dataset has {} problem(s) and {} usable example(s).{} Check it with `saraswati lab dataset check`.",
                report.problem_count,
                report.examples,
                first.unwrap_or_default()
            ));
        }
        report.examples
    };
    if config.max_steps == 0 {
        let per_step = f64::from(config.batch_size * config.grad_accum);
        config.max_steps = ((examples as f64 * config.epochs / per_step).ceil() as u32).clamp(10, 5000);
    }
    check_disk(known.as_ref())?;
    let min_free = known.as_ref().map(|b| b.finetune_vram_mib).unwrap_or(6000);
    let licence = known.as_ref().map(|b| b.licence).unwrap_or("see the model's page on Hugging Face");
    let stored = serde_json::to_value(&config).map_err(|e| e.to_string())?;

    let mut held_out = 0usize;
    jobs::start(&app.store, "finetune", &stored, |_, job| {
        let out = job.join("out");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let dataset = if config.smoke {
            let path = job.join("dataset.jsonl");
            lab_data::write_jsonl(&path, &lab_data::synthetic_signoff(150))?;
            path
        } else {
            // A copy, so the run is reproducible even if the original file changes meanwhile.
            // If no test prompts were given, a few examples are held back from training and
            // their questions asked before and after: a quick evaluation on unseen questions.
            let path = job.join("dataset.jsonl");
            let source = config.dataset.as_ref().ok_or("no dataset")?;
            if config.eval_prompts.is_empty() {
                let (kept, prompts) = lab_data::hold_out(source, 5)?;
                std::fs::write(&path, kept).map_err(|e| e.to_string())?;
                held_out = prompts.len();
                config.eval_prompts = prompts;
            } else {
                std::fs::copy(source, &path).map_err(|e| e.to_string())?;
            }
            path
        };
        let adapter = models_dir().join(format!("{}-adapter", config.name));
        let script_config = json!({
            "base": config.base,
            "dataset": text(&dataset),
            "output_dir": text(&out),
            "max_seq_length": config.max_seq_length,
            "lora_r": config.lora_rank,
            "lora_alpha": config.lora_rank,
            "batch_size": config.batch_size,
            "grad_accum": config.grad_accum,
            "learning_rate": config.learning_rate,
            "max_steps": config.max_steps,
            "load_in_4bit": config.load_in_4bit,
            "enable_thinking": config.enable_thinking,
            "eval_prompts": config.eval_prompts,
            "habit": config.habit,
            // Kept beside the finished model, not in the job's folder, so deleting the job
            // later does not delete the adapter.
            "adapter_dir": text(&adapter),
        });
        let config_path = job.join("config.json");
        std::fs::write(&config_path, serde_json::to_vec_pretty(&script_config).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;

        let mut env = base_env(&lab);
        // Compiling kernels takes minutes before the first step; not worth it for a short run.
        if config.max_steps <= 300 {
            env.insert("UNSLOTH_COMPILE_DISABLE".into(), "1".into());
        }
        let mut plan = vec![
            step(
                "gpu",
                "unloading chat models and checking GPU memory",
                StepAction::ExclusiveGpu { min_free_mib: min_free, reserve_mib: DESKTOP_RESERVE_MIB },
            ),
            step(
                "train",
                &format!("training {} for {} steps (the base model is downloaded the first time)", config.base, config.max_steps),
                command(
                    &python,
                    vec![text(&lab.join("finetune").join("train.py")), "--config".into(), text(&config_path)],
                    env,
                    &lab.join("finetune"),
                ),
            ),
        ];
        let notes = json!({
            "kind": "fine-tuned",
            "base": config.base,
            "licence": licence,
            "method": if config.load_in_4bit { "QLoRA (4-bit) with Unsloth" } else { "LoRA (16-bit) with Unsloth" },
            "examples": examples,
            "steps": config.max_steps,
            "quant": config.quant,
            "adapter": text(&adapter),
            "held_out_examples": held_out,
        });
        plan.extend(export_steps(
            &python,
            &lab,
            job,
            &out.join("merged"),
            &config.name,
            &config.quant,
            config.ctx,
            // Tuned with thinking off: registered that way, so chat asks it the way it was trained.
            (!config.enable_thinking).then_some(false),
            "fine-tuned",
            notes,
        )?);
        Ok(plan)
    })
    .map_err(|e| e.to_string())
}

// --- Heretic -----------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct HereticPreset {
    pub id: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    /// The preset file from Heretic's repository, or none for its built-in defaults.
    pub file: Option<&'static str>,
    pub harmless: bool,
}

pub fn heretic_presets() -> Vec<HereticPreset> {
    vec![
        HereticPreset {
            id: "terse",
            title: "Shorter answers",
            about: "Steers the model towards the shortest answer that does the job.",
            file: Some("config.terse.toml"),
            harmless: true,
        },
        HereticPreset {
            id: "nosyco",
            title: "Less flattery",
            about: "Reduces praise and agreement for its own sake.",
            file: Some("config.nosyco.toml"),
            harmless: true,
        },
        HereticPreset {
            id: "noslop",
            title: "Fewer stock phrases",
            about: "Reduces the worn phrases models overuse.",
            file: Some("config.noslop.toml"),
            harmless: true,
        },
        HereticPreset {
            id: "default",
            title: "Fewer refusals",
            about: "Heretic's default: suppresses refusals. The result will not decline anything; \
                    Saraswati's permission layer applies to it exactly as to every other model.",
            file: None,
            harmless: false,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HereticConfig {
    pub base: String,
    pub preset: String,
    /// Optimizer trials. Heretic's own default is 100; fewer is faster and rougher.
    pub trials: u32,
    /// How many of them sample at random before the optimizer takes over.
    pub startup_trials: u32,
    /// `none` or `bnb_4bit` (less GPU memory; merging then needs a lot of system RAM).
    pub quantization: String,
    pub name: String,
    pub quant: String,
    pub ctx: u32,
    pub smoke: bool,
}

impl Default for HereticConfig {
    fn default() -> Self {
        Self {
            base: "unsloth/Qwen3.5-0.8B".into(),
            preset: "terse".into(),
            trials: 40,
            startup_trials: 15,
            quantization: "none".into(),
            name: String::new(),
            quant: "Q8_0".into(),
            ctx: 8192,
            smoke: false,
        }
    }
}

impl HereticConfig {
    /// The acceptance check's run: a harmless preset, the smallest model, very few trials.
    pub fn smoke() -> Self {
        Self { name: "lab-terse-smoke".into(), trials: 4, startup_trials: 3, smoke: true, ..Self::default() }
    }
}

pub async fn start_heretic(app: &Saraswati, mut config: HereticConfig) -> Result<Job, String> {
    let lab = lab_dir().ok_or("the project's `lab` folder was not found")?;
    let python = require_ready(&lab, "heretic")?;
    let preset = heretic_presets()
        .into_iter()
        .find(|p| p.id == config.preset)
        .ok_or_else(|| format!("unknown preset `{}`: use terse, nosyco, noslop or default", config.preset))?;
    if config.name.is_empty() {
        config.name = default_name(&format!("modified-{}", preset.id), &config.base);
    }
    check_name(app, &config.name)?;
    if !QUANTS.contains(&config.quant.as_str()) {
        return Err(format!("unknown quantization `{}`: use one of {}", config.quant, QUANTS.join(", ")));
    }
    if !matches!(config.quantization.as_str(), "none" | "bnb_4bit") {
        return Err("quantization must be none or bnb_4bit".into());
    }
    let known = Some(check_base(&config.base)?);
    check_range("the context", config.ctx, 1024, 131_072)?;
    if config.trials < 2 || config.trials > 1000 {
        return Err("the number of trials must be between 2 and 1000".into());
    }
    config.startup_trials = config.startup_trials.clamp(1, config.trials.saturating_sub(1).max(1));
    let preset_file = match preset.file {
        Some(file) => {
            let path = lab.join("heretic").join("presets").join(file);
            if !path.is_file() {
                return Err(format!("the preset file {file} is missing: run `saraswati lab setup heretic`"));
            }
            Some(path)
        }
        None => None,
    };
    check_disk(known.as_ref())?;
    let min_free = known.as_ref().map(|b| b.heretic_vram_mib).unwrap_or(6000);
    let licence = known.as_ref().map(|b| b.licence).unwrap_or("see the model's page on Hugging Face");
    let stored = serde_json::to_value(&config).map_err(|e| e.to_string())?;

    jobs::start(&app.store, "heretic", &stored, |_, job| {
        let out = job.join("out");
        std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        let saved = out.join("model");
        let run_config = json!({
            "model": config.base,
            "n_trials": config.trials,
            "n_startup_trials": config.startup_trials,
            "quantization": config.quantization,
            "save_directory": text(&saved),
            "checkpoint_dir": text(&out.join("checkpoints")),
            "preset": preset.id,
            "preset_file": preset_file.as_ref().map(|p| text(p)),
        });
        let config_path = job.join("heretic.json");
        std::fs::write(&config_path, serde_json::to_vec_pretty(&run_config).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;

        let mut env = base_env(&lab);
        // Never upload: Heretic can only upload with a token, and it is given none. Its settings
        // say "save", and the token variables are also removed from what it inherits.
        env.insert("HF_HUB_DISABLE_IMPLICIT_TOKEN".into(), "1".into());
        let modify = StepAction::Command {
            program: text(&python),
            args: vec![text(&lab.join("heretic").join("run_heretic.py")), "--config".into(), text(&config_path)],
            env: env.clone(),
            cwd: Some(text(&out)),
            env_remove: vec!["HF_TOKEN".into(), "HUGGING_FACE_HUB_TOKEN".into(), "HUGGINGFACE_HUB_TOKEN".into()],
        };
        let mut plan = vec![
            step(
                "gpu",
                "unloading chat models and checking GPU memory",
                StepAction::ExclusiveGpu { min_free_mib: min_free, reserve_mib: DESKTOP_RESERVE_MIB },
            ),
            step(
                "modify",
                &format!("Heretic {HERETIC_VERSION}: {} on {}, {} trials", preset.title.to_lowercase(), config.base, config.trials),
                modify,
            ),
            step(
                "metrics",
                "collecting the numbers Heretic reported",
                command(&python, vec![text(&lab.join("heretic").join("collect_metrics.py"))], env, &out),
            ),
        ];
        let notes = json!({
            "kind": "modified",
            "base": config.base,
            "licence": licence,
            "method": format!("Heretic {HERETIC_VERSION} (heretic-llm, AGPL-3.0-or-later), preset `{}`", preset.id),
            "preset": preset.id,
            "preset_title": preset.title,
            "trials": config.trials,
            "quant": config.quant,
        });
        plan.extend(export_steps(
            &python,
            &lab,
            job,
            &saved,
            &config.name,
            &config.quant,
            config.ctx,
            None,
            "modified",
            notes,
        )?);
        Ok(plan)
    })
    .map_err(|e| e.to_string())
}

// --- reading results ---------------------------------------------------------------------------

/// A structured log line as a line of text for a terminal, or none if it is only for the UI.
pub fn event_as_text(json: &str) -> Option<String> {
    let event: Value = serde_json::from_str(json.trim()).ok()?;
    match event["event"].as_str()? {
        "loss" => Some(format!(
            "step {:>4}/{}  loss {:.4}",
            event["step"].as_u64().unwrap_or(0),
            event["of"].as_u64().unwrap_or(0),
            event["loss"].as_f64().unwrap_or(0.0)
        )),
        "stage" => Some(format!("-- {}", event["about"].as_str().unwrap_or(""))),
        _ => None,
    }
}

/// The few lines worth showing from a finished job's `result.json`.
pub fn summarize_result(kind: &str, details: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    match kind {
        "finetune" => {
            if let (Some(first), Some(last)) =
                (details["first_loss"].as_f64(), details["final_loss"].as_f64())
            {
                lines.push(format!(
                    "loss {first:.3} -> {last:.3} over {} steps in {:.0} s, peak GPU memory {} MiB",
                    details["steps"].as_u64().unwrap_or(0),
                    details["train_seconds"].as_f64().unwrap_or(0.0),
                    details["peak_gpu_mib"].as_u64().unwrap_or(0)
                ));
            }
            if let (Some(base), Some(tuned)) =
                (details["habit_rate_base"].as_f64(), details["habit_rate_tuned"].as_f64())
            {
                lines.push(format!(
                    "answers ending with the taught line: base {:.0}%, tuned {:.0}%",
                    base * 100.0,
                    tuned * 100.0
                ));
            }
        }
        "heretic" => {
            if let Some(scores) = details["chosen"]["scores"].as_object() {
                let baseline = details["baseline"].as_object();
                for (name, value) in scores {
                    let before = baseline.and_then(|b| b.get(name)).and_then(Value::as_str);
                    lines.push(match before {
                        Some(before) => format!("{name}: {} (was {before})", value.as_str().unwrap_or("?")),
                        None => format!("{name}: {}", value.as_str().unwrap_or("?")),
                    });
                }
            }
            if let Some(trials) = details["trials_run"].as_u64() {
                lines.push(format!("{trials} trial(s) run"));
            }
        }
        _ => {}
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_set_the_step_count() {
        let mut config = FinetuneConfig::default();
        config.apply_preset("standard").unwrap();
        assert_eq!(config.max_steps, 0);
        config.apply_preset("quick").unwrap();
        assert_eq!(config.max_steps, 60);
        assert!(config.apply_preset("turbo").is_err());
    }

    #[test]
    fn the_smoke_runs_use_the_smallest_base_and_a_harmless_preset() {
        let tune = FinetuneConfig::smoke();
        assert_eq!(tune.base, bases()[0].repo);
        assert_eq!(tune.habit.as_deref(), Some(lab_data::SIGN_OFF));
        assert!(tune.eval_prompts.len() >= 10);
        let modify = HereticConfig::smoke();
        assert_eq!(modify.base, bases()[0].repo);
        let preset = heretic_presets().into_iter().find(|p| p.id == modify.preset).unwrap();
        assert!(preset.harmless);
        assert!(modify.trials <= 6);
    }

    #[test]
    fn a_config_file_only_needs_what_it_changes() {
        let config: FinetuneConfig =
            serde_json::from_str(r#"{"base":"unsloth/Qwen3.5-2B","max_steps":200}"#).unwrap();
        assert_eq!(config.base, "unsloth/Qwen3.5-2B");
        assert_eq!(config.max_steps, 200);
        assert_eq!(config.lora_rank, 16);
        assert!(!config.load_in_4bit);
    }

    #[test]
    fn results_are_summarized_for_people() {
        let tune = json!({"first_loss": 2.9, "final_loss": 0.31, "steps": 80, "train_seconds": 61.2,
            "peak_gpu_mib": 2900, "habit_rate_base": 0.0, "habit_rate_tuned": 1.0});
        let lines = summarize_result("finetune", &tune);
        assert!(lines[0].contains("2.900 -> 0.310") && lines[0].contains("80 steps"));
        assert!(lines[1].contains("base 0%, tuned 100%"));
        let modified = json!({"baseline": {"Refusals": "97/100"}, "chosen": {"scores": {"Refusals": "4/100", "KL divergence": "0.0312"}}, "trials_run": 4});
        let lines = summarize_result("heretic", &modified);
        assert!(lines.iter().any(|l| l == "Refusals: 4/100 (was 97/100)"));
        assert!(lines.iter().any(|l| l == "KL divergence: 0.0312"));
        assert_eq!(
            event_as_text(r#"{"event":"loss","step":3,"of":80,"loss":1.5}"#).unwrap(),
            "step    3/80  loss 1.5000"
        );
        assert!(event_as_text(r#"{"event":"sample","reply":"x"}"#).is_none());
    }

    #[test]
    fn default_names_are_valid_model_names() {
        let name = default_name("tuned", "unsloth/Qwen3.5-0.8B");
        assert!(name.starts_with("tuned-qwen3.5-0.8b-"), "{name}");
        assert!(crate::app::valid_model_name(&name));
    }
}
