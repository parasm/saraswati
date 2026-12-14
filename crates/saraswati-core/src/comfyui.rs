//! ComfyUI: the node-graph workshop for pictures, clips and sound, beside the Studio.
//!
//! The Studio covers the common case with a form. ComfyUI is for everything else: its own
//! workflows, models the Studio does not know, and steps chained by hand. Saraswati does not
//! reimplement any of that. It keeps an unpacked copy under `tools/ComfyUI` (the project's own
//! portable build, with its own Python), starts it on 127.0.0.1 when asked, points it at the
//! model files that are already on this computer, keeps what a person makes in it outside the
//! program folder, and takes the GPU back from it when chat or the Studio needs it.
//!
//! ComfyUI has no sign-in of its own, so it only ever listens on this computer, and by default
//! it is started with `--offline`: its page may not talk to the internet and its cloud nodes
//! are off, in keeping with "nothing leaves the machine unless I say so".

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::app::Saraswati;
use crate::runtime::{self, COMFY_DEFAULT_PORT, COMFY_NAME, COMFY_PROGRAM};

type Result<T> = std::result::Result<T, String>;

/// Everything a person makes or changes in ComfyUI: pictures, uploads, saved workflows, settings.
pub fn data_dir() -> PathBuf {
    crate::paths::stable_dir().join("comfyui")
}

/// Model files only ComfyUI uses. New downloads made from inside ComfyUI land here.
pub fn models_dir() -> PathBuf {
    crate::paths::stable_dir().join("models").join("comfyui")
}

pub fn workflows_dir() -> PathBuf {
    data_dir().join("user").join("default").join("workflows")
}

/// The file that tells ComfyUI where models are: its own folder first, then the Studio's, whose
/// VAE and text-encoder files it can use as they are.
pub fn model_paths_yaml(own: &Path, studio: &Path) -> String {
    let slashes = |p: &Path| p.display().to_string().replace('\\', "/");
    let mut text = String::new();
    text.push_str("# Written by Saraswati each time it starts ComfyUI. Changes made here are lost.\n");
    text.push_str("saraswati_comfyui:\n");
    text.push_str(&format!("  base_path: {}\n  is_default: true\n", slashes(own)));
    for folder in OWN_FOLDERS {
        text.push_str(&format!("  {folder}: {folder}\n"));
    }
    text.push_str("saraswati_studio:\n");
    text.push_str(&format!("  base_path: {}\n", slashes(studio)));
    for folder in ["diffusion_models", "text_encoders", "vae"] {
        text.push_str(&format!("  {folder}: {folder}\n"));
    }
    text
}

/// The kinds of model file ComfyUI looks for in its own folder.
const OWN_FOLDERS: [&str; 12] = [
    "checkpoints",
    "diffusion_models",
    "text_encoders",
    "vae",
    "loras",
    "latent_upscale_models",
    "upscale_models",
    "clip_vision",
    "controlnet",
    "model_patches",
    "audio_encoders",
    "embeddings",
];

#[derive(Debug, Clone, Serialize)]
pub struct ComfyStatus {
    /// The unpacked program is in the tools folder.
    pub installed: bool,
    pub root: Option<String>,
    /// Saraswati started it and it is still running.
    pub running: bool,
    pub pid: Option<u32>,
    /// It answers at its address (it takes some seconds after starting).
    pub ready: bool,
    /// Something answers at ComfyUI's address that Saraswati did not start (for example a
    /// ComfyUI started by hand). Saraswati leaves it alone.
    pub external: bool,
    /// Where to open it: this computer only.
    pub url: String,
    pub version: Option<String>,
    pub pytorch: Option<String>,
    pub gpu: Option<String>,
    /// It is working on something, or has work waiting.
    pub busy: Option<bool>,
    pub models_dir: String,
    pub studio_models_dir: String,
    pub output_dir: String,
    pub workflows_dir: String,
    pub log_path: String,
    pub hint: Option<String>,
}

pub async fn status() -> ComfyStatus {
    let root = runtime::comfy_root();
    let pid = runtime::managed_pid(COMFY_NAME, COMFY_PROGRAM);
    let stats = runtime::comfy_stats(COMFY_DEFAULT_PORT).await;
    let ready = stats.is_some();
    let text = |value: &Value| value.as_str().map(str::to_string);
    let busy = if ready { runtime::comfy_busy(COMFY_DEFAULT_PORT).await } else { None };
    ComfyStatus {
        installed: root.is_some(),
        hint: root.is_none().then(|| {
            format!(
                "ComfyUI is not in {}. See README: ComfyUI.",
                runtime::tools_dir().join("ComfyUI").display()
            )
        }),
        root: root.map(|r| r.display().to_string()),
        running: pid.is_some(),
        pid,
        ready,
        external: ready && pid.is_none(),
        url: runtime::comfy_url(COMFY_DEFAULT_PORT),
        version: stats.as_ref().and_then(|s| text(&s["system"]["comfyui_version"])),
        pytorch: stats.as_ref().and_then(|s| text(&s["system"]["pytorch_version"])),
        gpu: stats.as_ref().and_then(|s| text(&s["devices"][0]["name"])),
        busy,
        models_dir: models_dir().display().to_string(),
        studio_models_dir: crate::studio::models_dir().display().to_string(),
        output_dir: data_dir().join("output").display().to_string(),
        workflows_dir: workflows_dir().display().to_string(),
        log_path: runtime::log_file(COMFY_NAME).display().to_string(),
    }
}

/// Copies the starter workflows that come with Saraswati into ComfyUI's list of workflows, where
/// they are missing. One that is already there is never touched: it may have been changed.
pub fn install_workflows() -> Vec<String> {
    let Some(project) = crate::settings::project_dir() else { return Vec::new() };
    let source = project.join("comfyui").join("workflows");
    let target = workflows_dir();
    let Ok(entries) = std::fs::read_dir(&source) else { return Vec::new() };
    let mut added = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // `*.api.json` is the form programs send; the editor opens the other kind.
        if !name.ends_with(".json") || name.ends_with(".api.json") {
            continue;
        }
        let to = target.join(&name);
        if to.exists() {
            continue;
        }
        if std::fs::create_dir_all(&target).is_ok() && std::fs::copy(entry.path(), &to).is_ok() {
            added.push(name);
        }
    }
    added
}

/// Starts ComfyUI and hands it the GPU: chat models are unloaded and an idle Studio runtime is
/// stopped, because a person who opens ComfyUI is about to use it. Refused while a Lab job or
/// the Studio is working.
pub async fn start(app: &Saraswati, online: bool) -> Result<ComfyStatus> {
    if runtime::comfy_root().is_none() {
        return Err(status().await.hint.unwrap_or_else(|| "ComfyUI is not installed".into()));
    }
    if let Ok(Some(job)) = crate::jobs::gpu_job_running(&app.store) {
        return Err(format!(
            "a Lab job ({}) is using the GPU. Start ComfyUI when it has finished.",
            job.kind
        ));
    }
    if let Some(generation) = crate::studio::active(&app.store) {
        return Err(format!(
            "the Studio is making {}. Start ComfyUI when it has finished.",
            if generation.kind == "video" { "a clip" } else { "a picture" }
        ));
    }
    let data = data_dir();
    for folder in ["output", "input", "user"] {
        std::fs::create_dir_all(data.join(folder)).map_err(|e| e.to_string())?;
    }
    let own = models_dir();
    for folder in OWN_FOLDERS {
        std::fs::create_dir_all(own.join(folder)).map_err(|e| e.to_string())?;
    }
    install_workflows();
    app.unload_chat_models().await;
    runtime::stop_sd_server();
    runtime::start_comfyui(COMFY_DEFAULT_PORT, &own, &crate::studio::models_dir(), &data, online)
        .await
        .map_err(|e| e.to_string())?;
    Ok(status().await)
}

/// Stops the ComfyUI Saraswati started. Work in progress in it is lost, so a busy one is only
/// stopped when `force` is set.
pub async fn stop(force: bool) -> Result<bool> {
    if !force
        && runtime::managed_pid(COMFY_NAME, COMFY_PROGRAM).is_some()
        && runtime::comfy_busy(COMFY_DEFAULT_PORT).await == Some(true)
    {
        return Err("ComfyUI is working on something. Stop that in ComfyUI first, or stop it anyway.".into());
    }
    Ok(runtime::stop_comfyui())
}

/// Opens ComfyUI in the default browser of this computer. The address is fixed: nothing a
/// request says can make this open anything else.
pub async fn open() -> Result<String> {
    if runtime::comfy_stats(COMFY_DEFAULT_PORT).await.is_none() {
        return Err("ComfyUI is not running yet. Start it first.".into());
    }
    let url = runtime::comfy_url(COMFY_DEFAULT_PORT);
    let started = if cfg!(windows) {
        std::process::Command::new("explorer").arg(&url).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(&url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(&url).spawn()
    };
    started.map(|_| url).map_err(|e| format!("could not open the browser: {e}"))
}

impl Saraswati {
    /// Takes the GPU back from a ComfyUI that Saraswati started: it is asked to unload its
    /// models (it stays open, and loads them again when next used). A ComfyUI that is in the
    /// middle of something is not interrupted: the caller is told to wait instead.
    /// `Ok(true)` when it was asked to let go.
    pub async fn yield_comfyui(&self) -> Result<bool> {
        if runtime::managed_pid(COMFY_NAME, COMFY_PROGRAM).is_none() {
            return Ok(false);
        }
        match runtime::comfy_busy(COMFY_DEFAULT_PORT).await {
            // Still starting, or not answering: it holds nothing worth waiting for.
            None => Ok(false),
            Some(true) => Err(
                "ComfyUI is working on something and has the GPU. Wait for it to finish, or stop it in ComfyUI, then ask again."
                    .into(),
            ),
            Some(false) => Ok(runtime::comfy_free(COMFY_DEFAULT_PORT).await),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_paths_file_lists_both_folders_and_prefers_comfyuis_own() {
        let yaml = model_paths_yaml(Path::new(r"C:\data\models\comfyui"), Path::new(r"C:\data\models\media"));
        assert!(
            yaml.contains("saraswati_comfyui:\n  base_path: C:/data/models/comfyui\n  is_default: true\n"),
            "{yaml}"
        );
        assert!(yaml.contains("saraswati_studio:\n  base_path: C:/data/models/media\n"), "{yaml}");
        assert!(yaml.contains("  loras: loras\n") && yaml.contains("  checkpoints: checkpoints\n"));
        // The Studio's folder is offered for the three kinds of file it holds, and is not the default.
        let studio = yaml.split("saraswati_studio:").nth(1).unwrap();
        assert!(studio.contains("  vae: vae\n") && studio.contains("  text_encoders: text_encoders\n"));
        assert!(!studio.contains("is_default") && !studio.contains("loras"));
        assert!(!yaml.contains('\\'), "forward slashes only: {yaml}");
    }

    #[test]
    fn what_a_person_makes_is_kept_outside_the_program_folder() {
        let tools = runtime::tools_dir();
        for dir in [data_dir(), models_dir(), workflows_dir()] {
            assert!(dir.starts_with(crate::paths::stable_dir()), "{}", dir.display());
            assert!(!dir.starts_with(&tools), "{}", dir.display());
        }
    }
}
