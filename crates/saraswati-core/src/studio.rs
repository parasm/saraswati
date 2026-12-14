//! The Studio: pictures and short clips made on this computer.
//!
//! The work is done by stable-diffusion.cpp's `sd-server`, an unpacked program under `tools/`
//! that Saraswati starts on 127.0.0.1 and talks to over HTTP, the same arrangement as Ollama
//! and llama-server. This module holds the list of models the Studio knows, downloads their
//! files, and runs one generation at a time: the GPU is not shared, so chat models are
//! unloaded first and chat waits while a picture or clip is being made.
//!
//! Model facts (files, sizes, licences) were read from the Hugging Face API on 2026-12-14 and
//! the speeds were measured on this machine the same day; see `docs/DECISIONS.md` D-026.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::app::Saraswati;
use crate::hf::{DownloadProgress, HfClient, HfError};
use crate::store::{Generation, Store};

type Result<T> = std::result::Result<T, String>;

/// A generation whose runner has not written for this long is taken to be gone.
const STALE_AFTER_MS: i64 = 60_000;
/// How long an unused model stays in memory before sd-server lets go of it.
const IDLE_UNLOAD_SECS: u32 = 300;

// --- the catalog ---------------------------------------------------------------------------------

/// One file a model needs, and where it comes from.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StudioFile {
    /// The part it plays for the runtime: `diffusion_model`, `llm`, `t5xxl`, `vae`, `audio_vae`.
    pub slot: &'static str,
    /// Folder under the Studio's models folder: `diffusion_models`, `text_encoders` or `vae`.
    pub folder: &'static str,
    pub repo: &'static str,
    /// Path inside the repository; for a converted file, the name it has on this computer.
    pub file: &'static str,
    /// Size on disk.
    pub size_gb: f64,
    /// Set when the file is not downloaded as it is but made here, once, from a larger one.
    pub convert: Option<Convert>,
}

/// A file that is downloaded in full precision and stored in a smaller format, because the
/// smaller format is not published anywhere that can be downloaded without an account.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Convert {
    /// Path of the source inside the repository.
    pub from: &'static str,
    pub from_gb: f64,
    /// The weight format the runtime's converter is asked for, for example `q4_K`.
    pub to: &'static str,
}

impl StudioFile {
    pub fn name(&self) -> &'static str {
        self.file.rsplit('/').next().unwrap_or(self.file)
    }

    pub fn path(&self) -> PathBuf {
        models_dir().join(self.folder).join(self.name())
    }

    /// What sd-server calls the file: its path under the models folder.
    fn runtime_id(&self) -> String {
        format!("{}/{}", self.folder, self.name())
    }

    pub fn present(&self) -> bool {
        std::fs::metadata(self.path()).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
    }

    /// What has to be downloaded to have this file.
    pub fn fetch_gb(&self) -> f64 {
        self.convert.map(|c| c.from_gb).unwrap_or(self.size_gb)
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct StudioSize {
    pub width: u32,
    pub height: u32,
    pub label: &'static str,
    /// Shown as a warning when this size is chosen: it is slow on this machine.
    pub note: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct StudioModel {
    pub id: &'static str,
    pub title: &'static str,
    /// `image` or `video`.
    pub kind: &'static str,
    /// The runtime's own settings bundle for this family.
    pub recipe: &'static str,
    pub publisher: &'static str,
    /// Month the weights were published.
    pub released: &'static str,
    pub licence: &'static str,
    /// Terms a person should know before using the results, when the licence is not a plain open one.
    pub licence_note: Option<&'static str>,
    pub about: &'static str,
    /// How long one result takes on this machine, as measured here.
    pub speed: &'static str,
    /// Shown as a warning: a model that is slow or larger than this machine handles comfortably.
    pub caveat: Option<&'static str>,
    /// Accepts reference pictures and changes them as the prompt says.
    pub edits: bool,
    /// A clip can start from a picture.
    pub start_image: bool,
    pub files: Vec<StudioFile>,
    pub sizes: Vec<StudioSize>,
    pub steps: u32,
    /// The step count is part of how the model was trained and cannot be changed.
    pub fixed_steps: bool,
    pub cfg: f32,
    pub sampler: Option<&'static str>,
    /// An explicit noise schedule, for distilled models trained on one.
    pub sigmas: Vec<f32>,
    /// Frames per second (video only).
    pub fps: Option<u32>,
    /// Longest clip in seconds (video only).
    pub max_seconds: Option<u32>,
    pub default_seconds: Option<u32>,
    /// Frame counts are `n * frame_step + 1` (video only).
    pub frame_step: u32,
    /// Decode the result in tiles of this many pixels, which keeps memory use down (0: in one piece).
    pub vae_tile: u32,
    /// Also decode a clip a few frames at a time.
    pub temporal_tiling: bool,
}

impl StudioModel {
    pub fn download_gb(&self) -> f64 {
        self.files.iter().map(|f| f.size_gb).sum()
    }

    pub fn installed(&self) -> bool {
        self.files.iter().all(StudioFile::present)
    }

    /// Frames for a clip of `seconds`, rounded to what the model family accepts.
    pub fn frames_for(&self, seconds: u32) -> u32 {
        let fps = self.fps.unwrap_or(16);
        let wanted = fps * seconds.max(1);
        let step = self.frame_step.max(1);
        wanted.div_ceil(step) * step + 1
    }
}

const fn file(
    slot: &'static str,
    folder: &'static str,
    repo: &'static str,
    file: &'static str,
    size_gb: f64,
) -> StudioFile {
    StudioFile { slot, folder, repo, file, size_gb, convert: None }
}

const SQUARE: StudioSize = StudioSize { width: 1024, height: 1024, label: "Square", note: None };
const LANDSCAPE: StudioSize = StudioSize { width: 1344, height: 768, label: "Wide", note: None };
const PORTRAIT: StudioSize = StudioSize { width: 768, height: 1344, label: "Tall", note: None };
const SMALL: StudioSize = StudioSize { width: 768, height: 768, label: "Small square", note: None };

/// The models the Studio offers, images first.
pub fn catalog() -> Vec<StudioModel> {
    let flux2_vae =
        file("vae", "vae", "Comfy-Org/flux2-klein-4B", "split_files/vae/flux2-vae.safetensors", 0.34);
    vec![
        StudioModel {
            id: "z-image-turbo",
            title: "Z-Image Turbo",
            kind: "image",
            recipe: "z-image-turbo",
            publisher: "Tongyi-MAI (Alibaba)",
            released: "2025-11",
            licence: "Apache-2.0",
            licence_note: None,
            about: "Fast, photorealistic, good at text in pictures. Open licence, so the pictures are yours to use for anything.",
            speed: "About 11 seconds a picture here. The first one after chatting takes about 45 seconds while the model loads.",
            caveat: None,
            edits: false,
            start_image: false,
            files: vec![
                file(
                    "diffusion_model",
                    "diffusion_models",
                    "leejet/Z-Image-Turbo-GGUF",
                    "z_image_turbo-Q8_0.gguf",
                    6.58,
                ),
                file(
                    "llm",
                    "text_encoders",
                    "unsloth/Qwen3-4B-Instruct-2507-GGUF",
                    "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
                    2.50,
                ),
                file("vae", "vae", "Comfy-Org/z_image_turbo", "split_files/vae/ae.safetensors", 0.34),
            ],
            sizes: vec![SQUARE, LANDSCAPE, PORTRAIT, SMALL],
            steps: 9,
            fixed_steps: false,
            cfg: 1.0,
            sampler: None,
            sigmas: vec![],
            fps: None,
            max_seconds: None,
            default_seconds: None,
            frame_step: 1,
            vae_tile: 0,
            temporal_tiling: false,
        },
        StudioModel {
            id: "flux3-klein",
            title: "FLUX.3 Image Klein",
            kind: "image",
            recipe: "flux3-klein",
            publisher: "Black Forest Labs",
            released: "2026-10",
            licence: "FLUX Kommunity License",
            licence_note: Some(
                "Not an open licence: free for personal and other non-commercial use. Read the terms on the model's page before using its pictures for paid work.",
            ),
            about: "The newest model that fits this card whole, and the best-looking of the three. Can also change a picture you give it.",
            speed: "About 20 seconds a picture here. The first one after chatting takes about 45 seconds while the model loads.",
            caveat: None,
            edits: true,
            start_image: false,
            files: vec![
                file(
                    "diffusion_model",
                    "diffusion_models",
                    "leejet/flux-3-image-klein-GGUF",
                    "flux3-image-klein-Q8_0.gguf",
                    6.15,
                ),
                file(
                    "llm",
                    "text_encoders",
                    "Qwen/Qwen3-VL-4B-Instruct-GGUF",
                    "Qwen3VL-4B-Instruct-Q4_K_M.gguf",
                    2.50,
                ),
                flux2_vae.clone(),
            ],
            sizes: vec![SQUARE, LANDSCAPE, PORTRAIT, SMALL],
            steps: 16,
            fixed_steps: false,
            cfg: 1.0,
            sampler: Some("euler"),
            sigmas: vec![],
            fps: None,
            max_seconds: None,
            default_seconds: None,
            frame_step: 1,
            vae_tile: 0,
            temporal_tiling: false,
        },
        StudioModel {
            id: "flux2-klein-4b",
            title: "FLUX.2 klein 4B",
            kind: "image",
            recipe: "flux2-klein-4b",
            publisher: "Black Forest Labs",
            released: "2026-01",
            licence: "Apache-2.0",
            licence_note: None,
            about: "Four steps, so it is the quickest. Can change a picture you give it, under an open licence.",
            speed: "About 10 seconds a picture here. The first one after chatting takes about 25 seconds while the model loads.",
            caveat: None,
            edits: true,
            start_image: false,
            files: vec![
                file(
                    "diffusion_model",
                    "diffusion_models",
                    "leejet/FLUX.2-klein-4B-GGUF",
                    "flux-2-klein-4b-Q8_0.gguf",
                    4.30,
                ),
                file("llm", "text_encoders", "unsloth/Qwen3-4B-GGUF", "Qwen3-4B-Q4_K_M.gguf", 2.50),
                flux2_vae,
            ],
            sizes: vec![SQUARE, LANDSCAPE, PORTRAIT, SMALL],
            steps: 4,
            fixed_steps: false,
            cfg: 1.0,
            sampler: Some("euler"),
            sigmas: vec![],
            fps: None,
            max_seconds: None,
            default_seconds: None,
            frame_step: 1,
            vae_tile: 0,
            temporal_tiling: false,
        },
        StudioModel {
            id: "sd35-large",
            title: "Stable Diffusion 3.5 Large",
            kind: "image",
            recipe: "sd35-large",
            publisher: "Stability AI",
            released: "2024-10",
            licence: "Stability AI Community License",
            licence_note: Some(
                "Not an open licence: free for research, non-commercial use, and commercial use by people and organisations with less than 1 million dollars of yearly revenue. Read the terms on the model's page.",
            ),
            about: "The largest and newest Stable Diffusion (Stability AI has published no later picture model). It follows \"Leave out\" and takes its time: full guidance, 28 steps.",
            speed: "About 50 seconds a picture here: 28 steps at about 1.7 seconds each. The slowest of the picture models.",
            caveat: None,
            edits: false,
            start_image: false,
            files: vec![
                // A complete checkpoint (the model and its VAE) in stable-diffusion.cpp's own format.
                file(
                    "model",
                    "checkpoints",
                    "second-state/stable-diffusion-3.5-large-GGUF",
                    "sd3.5_large-Q8_0.gguf",
                    9.11,
                ),
                file(
                    "clip_l",
                    "text_encoders",
                    "second-state/stable-diffusion-3.5-large-GGUF",
                    "clip_l.safetensors",
                    0.25,
                ),
                file(
                    "clip_g",
                    "text_encoders",
                    "second-state/stable-diffusion-3.5-large-GGUF",
                    "clip_g.safetensors",
                    1.39,
                ),
                file(
                    "t5xxl",
                    "text_encoders",
                    "second-state/stable-diffusion-3.5-large-GGUF",
                    "t5xxl-Q8_0.gguf",
                    5.20,
                ),
            ],
            sizes: vec![SQUARE, LANDSCAPE, PORTRAIT, SMALL],
            steps: 28,
            fixed_steps: false,
            cfg: 3.5,
            sampler: Some("euler"),
            sigmas: vec![],
            fps: None,
            max_seconds: None,
            default_seconds: None,
            frame_step: 1,
            vae_tile: 0,
            temporal_tiling: false,
        },
        StudioModel {
            id: "fastwan22-5b",
            title: "FastWan 2.2 (5B)",
            kind: "video",
            recipe: "wan22-ti2v-5b",
            publisher: "Wan-AI (Alibaba), distilled by FastVideo",
            released: "2025-08",
            licence: "Apache-2.0",
            licence_note: None,
            about: "Silent clips from a description, or starting from a picture. Wan 2.2 is still the newest video family with a fully open licence; this is its three-step version.",
            speed: "About 50 seconds for a 3-second clip at 480p here, and about 5 minutes for 5 seconds at 720p.",
            caveat: None,
            edits: false,
            start_image: true,
            files: vec![
                file(
                    "diffusion_model",
                    "diffusion_models",
                    "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF",
                    "FastWan2.2-TI2V-5B-q8_0.gguf",
                    5.41,
                ),
                file(
                    "t5xxl",
                    "text_encoders",
                    "city96/umt5-xxl-encoder-gguf",
                    "umt5-xxl-encoder-Q8_0.gguf",
                    6.04,
                ),
                file(
                    "vae",
                    "vae",
                    "Comfy-Org/Wan_2.2_ComfyUI_Repackaged",
                    "split_files/vae/wan2.2_vae.safetensors",
                    1.41,
                ),
            ],
            sizes: vec![
                StudioSize { width: 832, height: 480, label: "480p wide", note: None },
                StudioSize { width: 480, height: 832, label: "480p tall", note: None },
                StudioSize {
                    width: 1280,
                    height: 704,
                    label: "720p wide",
                    note: Some(
                        "Slow here: about 5 minutes for a 5-second clip, most of it spent turning the result into frames.",
                    ),
                },
            ],
            steps: 3,
            fixed_steps: true,
            cfg: 1.0,
            sampler: Some("lcm"),
            sigmas: vec![1.0, 0.757, 0.522, 0.0],
            fps: Some(24),
            max_seconds: Some(5),
            default_seconds: Some(3),
            frame_step: 4,
            vae_tile: 512,
            temporal_tiling: false,
        },
        StudioModel {
            id: "ltx25-distilled",
            title: "LTX-2.5 (distilled)",
            kind: "video",
            recipe: "ltx25-dev",
            publisher: "Lightricks",
            released: "2026-07",
            licence: "LTX-2 Community License",
            licence_note: Some(
                "Not an open licence: free to use unless you are a company with 10 million dollars or more of yearly revenue, with rules on what it may be used for. Read the terms on the model's page before using its clips for work.",
            ),
            about: "The newest video model that runs on this PC, and the better-looking of the two in the tests made here. Silent clips from a description, or starting from a picture.",
            speed: "About 1 minute for a 5-second clip at 768 x 512 here, and about 3 minutes at 720p.",
            caveat: Some(
                "Large for this machine: 24 GB on disk, and while it works it holds about 17 GB of system RAM, so other heavy programs will slow down. Downloading it fetches 41 GB and then spends a few minutes making one file smaller.",
            ),
            edits: false,
            start_image: true,
            files: vec![
                file(
                    "diffusion_model",
                    "diffusion_models",
                    "unsloth/LTX-2.5-GGUF",
                    "distilled/ltx-2.5-22b-distilled-Q4_K_M.gguf",
                    13.58,
                ),
                // The 4-bit text encoder is published only behind a sign-in, so the full one
                // is downloaded and made smaller here with the runtime's own converter.
                StudioFile {
                    slot: "llm",
                    folder: "text_encoders",
                    repo: "unsloth/LTX-2.5-GGUF",
                    file: "gemma4-12b-with-proj-ltx-2.5-Q4_K.gguf",
                    size_gb: 9.08,
                    convert: Some(Convert {
                        from: "text_encoders/gemma4-12b-with-proj-ltx-2.5-bf16.safetensors",
                        from_gb: 26.26,
                        to: "q4_K",
                    }),
                },
                file(
                    "vae",
                    "vae",
                    "unsloth/LTX-2.5-GGUF",
                    "vae/ltx-2.5-video-vae-conv-bf16.safetensors",
                    1.45,
                ),
            ],
            sizes: vec![
                StudioSize { width: 768, height: 512, label: "512p wide", note: None },
                StudioSize { width: 512, height: 768, label: "512p tall", note: None },
                StudioSize {
                    width: 1280,
                    height: 704,
                    label: "720p wide",
                    note: Some("About 3 minutes for a 5-second clip here."),
                },
            ],
            steps: 8,
            fixed_steps: true,
            cfg: 1.0,
            sampler: Some("euler"),
            // The schedule the distilled model was trained on.
            sigmas: vec![1.0, 0.99375, 0.9875, 0.98125, 0.975, 0.909375, 0.725, 0.421875, 0.0],
            fps: Some(24),
            max_seconds: Some(5),
            default_seconds: Some(5),
            frame_step: 8,
            vae_tile: 256,
            temporal_tiling: true,
        },
    ]
}

pub fn find(id: &str) -> Option<StudioModel> {
    catalog().into_iter().find(|m| m.id == id)
}

// --- where things are ----------------------------------------------------------------------------

/// Model files, in the folder layout sd-server expects. Next to the chat models, and like them
/// not affected by `SARASWATI_DATA_DIR`: a test must never download 10 GB again.
pub fn models_dir() -> PathBuf {
    crate::paths::stable_dir().join("models").join("media")
}

/// Finished pictures and clips.
pub fn output_dir() -> PathBuf {
    crate::paths::data_dir().join("studio")
}

/// The file of a finished generation, if it has one and it is still there.
pub fn output_file(generation: &Generation) -> Option<PathBuf> {
    let name = generation.file.as_deref()?;
    // The name was made by Saraswati (`<id>.<ext>`); anything else is not served.
    if name.contains(['/', '\\']) || name.contains("..") {
        return None;
    }
    let path = output_dir().join(name);
    path.is_file().then_some(path)
}

// --- status --------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct FileStatus {
    #[serde(flatten)]
    pub file: StudioFile,
    pub name: &'static str,
    pub present: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    #[serde(flatten)]
    pub model: StudioModel,
    pub installed: bool,
    pub download_gb: f64,
    /// What a download would still fetch.
    pub missing_gb: f64,
    pub file_status: Vec<FileStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeState {
    pub installed: bool,
    pub binary: Option<String>,
    pub running: bool,
    pub pid: Option<u32>,
    pub port: u16,
    pub log_path: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StudioStatus {
    pub runtime: RuntimeState,
    pub models: Vec<ModelStatus>,
    /// The picture or clip being made right now, if any.
    pub active: Option<Generation>,
    /// A Lab job that holds the GPU, if any: the Studio waits for it.
    pub lab_job: Option<String>,
    pub models_dir: String,
    pub output_dir: String,
    pub disk_free_gb: Option<f64>,
    pub gpu_free_mib: Option<u64>,
    pub gpu_total_mib: Option<u64>,
}

pub fn model_status(model: StudioModel) -> ModelStatus {
    let file_status: Vec<FileStatus> = model
        .files
        .iter()
        .map(|f| FileStatus { file: f.clone(), name: f.name(), present: f.present() })
        .collect();
    let missing_gb = file_status.iter().filter(|f| !f.present).map(|f| f.file.fetch_gb()).sum();
    ModelStatus {
        installed: file_status.iter().all(|f| f.present),
        download_gb: model.download_gb(),
        missing_gb,
        file_status,
        model,
    }
}

pub fn runtime_state() -> RuntimeState {
    let binary = crate::runtime::sd_binary();
    let pid = crate::runtime::managed_pid(crate::runtime::SD_NAME, crate::runtime::SD_PROGRAM);
    RuntimeState {
        installed: binary.is_some(),
        hint: binary.is_none().then(|| {
            format!(
                "The image and video runtime (stable-diffusion.cpp) is not in {}. See README: the Studio.",
                crate::runtime::tools_dir().join("sd.cpp").display()
            )
        }),
        binary: binary.map(|b| b.display().to_string()),
        running: pid.is_some(),
        pid,
        port: crate::runtime::SD_DEFAULT_PORT,
        log_path: crate::runtime::log_file(crate::runtime::SD_NAME).display().to_string(),
    }
}

pub async fn status(app: &Saraswati) -> StudioStatus {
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
    StudioStatus {
        runtime: runtime_state(),
        models: catalog().into_iter().map(model_status).collect(),
        active: active(&app.store),
        lab_job: crate::jobs::gpu_job_running(&app.store).ok().flatten().map(|job| job.kind),
        models_dir: models_dir().display().to_string(),
        output_dir: output_dir().display().to_string(),
        disk_free_gb,
        gpu_free_mib: free,
        gpu_total_mib: total,
    }
}

// --- downloading and removing models -------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PullProgress {
    pub file: String,
    /// Counted from 1.
    pub index: usize,
    pub of: usize,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
}

/// Downloads whatever files of a model are not here yet (resumable, each checked against the
/// SHA-256 Hugging Face publishes). Files shared with another model are fetched once.
pub async fn pull(
    id: &str,
    progress: mpsc::Sender<PullProgress>,
    cancel: CancellationToken,
) -> std::result::Result<(), HfError> {
    let model = find(id).ok_or_else(|| HfError::Invalid(format!("`{id}` is not a Studio model")))?;
    let client = HfClient::default();
    let missing: Vec<&StudioFile> = model.files.iter().filter(|f| !f.present()).collect();
    let of = missing.len();
    for (index, wanted) in missing.into_iter().enumerate() {
        let (tx, mut rx) = mpsc::channel::<DownloadProgress>(64);
        let forward = progress.clone();
        let name = wanted.name().to_string();
        let relay = tokio::spawn(async move {
            while let Some(p) = rx.recv().await {
                let event = PullProgress {
                    file: name.clone(),
                    index: index + 1,
                    of,
                    status: p.status,
                    completed: p.completed,
                    total: p.total,
                    bytes_per_sec: p.bytes_per_sec,
                };
                if forward.send(event).await.is_err() {
                    break;
                }
            }
        });
        let folder = models_dir().join(wanted.folder);
        let Some(convert) = wanted.convert else {
            let result = client.download_into(wanted.repo, wanted.file, &folder, tx, cancel.clone()).await;
            let _ = relay.await;
            result?;
            continue;
        };
        // Download the full-precision file to one side, make the smaller one from it, and
        // keep only that. (A folder sd-server does not look in, so it never offers the source.)
        let incoming = models_dir().join("incoming");
        let result = client.download_into(wanted.repo, convert.from, &incoming, tx, cancel.clone()).await;
        let _ = relay.await;
        let source = result?;
        let step = |status: &str| PullProgress {
            file: wanted.name().to_string(),
            index: index + 1,
            of,
            status: status.to_string(),
            completed: 0,
            total: 0,
            bytes_per_sec: 0.0,
        };
        let _ = progress.send(step("making it smaller (a few minutes)")).await;
        convert_file(&source, &wanted.path(), convert.to, &cancel).await?;
        let _ = tokio::fs::remove_file(&source).await;
        let _ = tokio::fs::remove_dir(&incoming).await;
        let _ = progress.send(PullProgress { completed: 1, total: 1, ..step("done") }).await;
    }
    Ok(())
}

/// Runs the runtime's converter (`sd-cli -M convert`) to store `source` as `target` in the
/// weight format `to`. The result appears under its final name only when it is complete.
async fn convert_file(
    source: &Path,
    target: &Path,
    to: &str,
    cancel: &CancellationToken,
) -> std::result::Result<(), HfError> {
    let program = crate::runtime::sd_cli_binary().ok_or_else(|| {
        HfError::Invalid(format!(
            "the converter (sd-cli) was not found in {}",
            crate::runtime::tools_dir().join("sd.cpp").display()
        ))
    })?;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    // sd-cli chooses the container from the extension, so the unfinished file keeps `.gguf`.
    let unfinished = target.with_file_name(format!(
        "unfinished-{}",
        target.file_name().and_then(|n| n.to_str()).unwrap_or("model.gguf")
    ));
    let mut command = tokio::process::Command::new(&program);
    command
        .args(["-M", "convert", "-m"])
        .arg(source)
        .args(["--type", to, "-o"])
        .arg(&unfinished)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child =
        command.spawn().map_err(|e| HfError::Invalid(format!("could not start the converter: {e}")))?;
    let status = tokio::select! {
        _ = cancel.cancelled() => {
            let _ = child.kill().await;
            let _ = tokio::fs::remove_file(&unfinished).await;
            return Err(HfError::Cancelled);
        }
        status = child.wait() => status?,
    };
    let made = tokio::fs::metadata(&unfinished).await.map(|m| m.len()).unwrap_or(0);
    if !status.success() || made == 0 {
        let _ = tokio::fs::remove_file(&unfinished).await;
        return Err(HfError::Invalid(format!(
            "the converter ended with {} and made no usable file; the downloaded source is kept, so trying again skips the download",
            status.code().map(|c| format!("exit code {c}")).unwrap_or_else(|| "a signal".into())
        )));
    }
    tokio::fs::rename(&unfinished, target).await?;
    Ok(())
}

/// Deletes one model file and returns the bytes freed. A file that was moved to another drive
/// leaves a link behind: then what the link points at is deleted as well (or the space would
/// never come back), but only if it has the same file name, so a link can never be used to
/// delete something else.
fn remove_model_file(path: &Path) -> u64 {
    let mut freed = 0;
    if let Ok(moved) = std::fs::read_link(path) {
        let moved = if moved.is_absolute() { moved } else { path.with_file_name(moved) };
        if let Ok(meta) = std::fs::metadata(&moved)
            && meta.is_file()
            && moved.file_name() == path.file_name()
            && std::fs::remove_file(&moved).is_ok()
        {
            freed += meta.len();
        }
        let _ = std::fs::remove_file(path);
        return freed;
    }
    for target in [path.to_path_buf(), PathBuf::from(format!("{}.part", path.display()))] {
        if let Ok(meta) = std::fs::metadata(&target)
            && std::fs::remove_file(&target).is_ok()
        {
            freed += meta.len();
        }
    }
    freed
}

/// Deletes a model's files, except those another downloaded model also uses. Returns the
/// bytes freed.
pub fn remove_model(store: &Store, id: &str) -> Result<u64> {
    let model = find(id).ok_or_else(|| format!("`{id}` is not a Studio model"))?;
    if let Some(running) = active(store)
        && running.model == id
    {
        return Err("this model is being used right now; wait for the picture or clip to finish".into());
    }
    let others: Vec<StudioModel> = catalog().into_iter().filter(|m| m.id != id && m.installed()).collect();
    let mut freed = 0;
    for wanted in &model.files {
        let shared = others.iter().any(|m| m.files.iter().any(|f| f.path() == wanted.path()));
        if shared {
            continue;
        }
        let path = wanted.path();
        // Only ever a file directly inside one of the Studio's own model folders.
        if path.parent().and_then(Path::parent) != Some(models_dir().as_path()) {
            continue;
        }
        freed += remove_model_file(&path);
    }
    // The runtime may still hold the files it was using; a fresh start sees the new list.
    if active(store).is_none() {
        crate::runtime::stop_sd_server();
    }
    Ok(freed)
}

// --- one generation at a time --------------------------------------------------------------------

fn is_active(status: &str) -> bool {
    matches!(status, "queued" | "running" | "cancelling")
}

/// Brings stored statuses in line with reality: a generation whose runner stopped writing
/// (the app was closed, or the process was stopped from outside) becomes `interrupted`.
pub fn refresh(store: &Store) {
    let Ok(recent) = store.list_generations(20) else { return };
    let now = crate::paths::now_ms();
    for generation in recent.into_iter().filter(|g| is_active(&g.status)) {
        let last = generation.heartbeat_at.unwrap_or(generation.created_at);
        if now - last > STALE_AFTER_MS {
            let _ = store.finish_generation(
                &generation.id,
                "interrupted",
                None,
                Some("Saraswati was closed, or the process making this was stopped, before it finished. Start it again."),
            );
        }
    }
}

/// The generation in progress, if any.
pub fn active(store: &Store) -> Option<Generation> {
    refresh(store);
    store.list_generations(20).ok()?.into_iter().find(|g| is_active(&g.status))
}

pub fn list(store: &Store, limit: usize) -> Result<Vec<Generation>> {
    refresh(store);
    store.list_generations(limit.clamp(1, 500)).map_err(|e| e.to_string())
}

pub fn get(store: &Store, id: &str) -> Result<Generation> {
    refresh(store);
    store.get_generation(id).map_err(|e| e.to_string())
}

/// Asks for a generation to be stopped. The process running it sees the request within a
/// second and tells the runtime; if that process is gone the row is closed here.
pub fn cancel(store: &Store, id: &str) -> Result<Generation> {
    let generation = get(store, id)?;
    if is_active(&generation.status) {
        store.request_generation_cancel(id).map_err(|e| e.to_string())?;
    }
    get(store, id)
}

/// Forgets a finished generation and deletes its file.
pub fn remove(store: &Store, id: &str) -> Result<()> {
    let generation = get(store, id)?;
    if is_active(&generation.status) {
        return Err("this one is still being made; stop it first".into());
    }
    if let Some(path) = output_file(&generation) {
        let _ = std::fs::remove_file(path);
    }
    store.delete_generation(id).map_err(|e| e.to_string())
}

// --- asking for a picture or a clip --------------------------------------------------------------

/// What a person asks for. Anything left out takes the model's own setting.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GenerateRequest {
    pub model: String,
    pub prompt: String,
    #[serde(default)]
    pub negative_prompt: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub steps: Option<u32>,
    /// The same seed with the same settings gives the same result.
    #[serde(default)]
    pub seed: Option<u32>,
    /// Clip length (video only).
    #[serde(default)]
    pub seconds: Option<u32>,
    /// A picture to change (image models that edit) or to start a clip from, as base64 or a
    /// `data:` address.
    #[serde(default)]
    pub image: Option<String>,
}

/// The most a picture sent with a request may weigh once decoded.
const MAX_INPUT_IMAGE_BYTES: usize = 24 * 1024 * 1024;

fn strip_data_url(text: &str) -> &str {
    match text.split_once(";base64,") {
        Some((head, body)) if head.starts_with("data:") => body,
        _ => text,
    }
}

/// Checks a request against the model and fills in everything that was left out. Returns the
/// model, the settings to record, and the body to send to the runtime.
pub fn plan(request: &GenerateRequest) -> Result<(StudioModel, Value, Value)> {
    let model = find(&request.model).ok_or_else(|| {
        format!(
            "`{}` is not a Studio model. Choose one of: {}.",
            request.model,
            catalog().iter().map(|m| m.id).collect::<Vec<_>>().join(", ")
        )
    })?;
    let prompt = request.prompt.trim();
    if prompt.is_empty() {
        return Err("describe what you want to see".into());
    }
    if prompt.chars().count() > 4000 {
        return Err("the description is longer than 4,000 characters".into());
    }
    let first = model.sizes[0];
    let (width, height) = (request.width.unwrap_or(first.width), request.height.unwrap_or(first.height));
    let limit: u64 = model.sizes.iter().map(|s| u64::from(s.width) * u64::from(s.height)).max().unwrap_or(0);
    if width % 32 != 0 || height % 32 != 0 || width < 256 || height < 256 {
        return Err(format!(
            "width and height must be multiples of 32 and at least 256 (asked for {width} x {height})"
        ));
    }
    if u64::from(width) * u64::from(height) > limit {
        return Err(format!(
            "{width} x {height} is more than {} handles here; its largest size is {} x {}",
            model.title,
            model
                .sizes
                .iter()
                .max_by_key(|s| u64::from(s.width) * u64::from(s.height))
                .map(|s| s.width)
                .unwrap_or(0),
            model
                .sizes
                .iter()
                .max_by_key(|s| u64::from(s.width) * u64::from(s.height))
                .map(|s| s.height)
                .unwrap_or(0),
        ));
    }
    let steps = match request.steps {
        Some(steps) if model.fixed_steps && steps != model.steps => {
            return Err(format!("{} always takes {} steps", model.title, model.steps));
        }
        Some(steps) if !(1..=60).contains(&steps) => return Err("steps must be between 1 and 60".into()),
        Some(steps) => steps,
        None => model.steps,
    };
    let seed = request.seed.unwrap_or_else(|| uuid::Uuid::new_v4().as_u128() as u32 & 0x7fff_ffff);
    let image = match request.image.as_deref().map(str::trim).filter(|i| !i.is_empty()) {
        None => None,
        Some(_) if !(model.edits || model.start_image) => {
            return Err(format!("{} does not take a picture as input", model.title));
        }
        Some(image) => {
            let body = strip_data_url(image);
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(body.as_bytes())
                .map_err(|_| "the picture sent with the request is not valid base64".to_string())?;
            if decoded.len() > MAX_INPUT_IMAGE_BYTES {
                return Err("the picture sent with the request is larger than 24 MB".into());
            }
            Some(body.to_string())
        }
    };

    let mut sample = json!({ "sample_steps": steps, "guidance": { "txt_cfg": model.cfg } });
    if let Some(sampler) = model.sampler {
        sample["sample_method"] = json!(sampler);
    }
    if !model.sigmas.is_empty() {
        sample["custom_sigmas"] = json!(model.sigmas);
    }
    let files: serde_json::Map<String, Value> =
        model.files.iter().map(|f| (f.slot.to_string(), json!(f.runtime_id()))).collect();
    let mut body = json!({
        "prompt": prompt,
        "negative_prompt": request.negative_prompt.clone().unwrap_or_default(),
        "width": width,
        "height": height,
        "seed": seed,
        "model": { "recipe": model.recipe, "models": files },
        "sample_params": sample,
        "vae_tiling_params": if model.vae_tile > 0 {
            json!({
                "enabled": true,
                "tile_size_w": model.vae_tile,
                "tile_size_h": model.vae_tile,
                "temporal_tiling": model.temporal_tiling,
            })
        } else {
            json!({ "enabled": false })
        },
    });
    let mut settings = json!({
        "width": width,
        "height": height,
        "steps": steps,
        "seed": seed,
        "with_image": image.is_some(),
    });
    if let Some(negative) = request.negative_prompt.as_deref().filter(|n| !n.trim().is_empty()) {
        settings["negative_prompt"] = json!(negative);
    }
    if model.kind == "video" {
        let longest = model.max_seconds.unwrap_or(5);
        let seconds = request.seconds.or(model.default_seconds).unwrap_or(3);
        if !(1..=longest).contains(&seconds) {
            return Err(format!("a clip from {} can be 1 to {longest} seconds long", model.title));
        }
        let fps = model.fps.unwrap_or(16);
        let frames = model.frames_for(seconds);
        body["video_frames"] = json!(frames);
        body["fps"] = json!(fps);
        body["output_format"] = json!("webm");
        if let Some(image) = image {
            body["init_image"] = json!(image);
        }
        settings["seconds"] = json!(seconds);
        settings["frames"] = json!(frames);
        settings["fps"] = json!(fps);
    } else {
        body["output_format"] = json!("png");
        if let Some(image) = image {
            body["ref_images"] = json!([image]);
        }
    }
    Ok((model, settings, body))
}

/// Records a new generation and returns it with what the runner needs. Refuses when the
/// model is not downloaded, the runtime is missing, or the GPU is already spoken for.
pub fn begin(app: &Saraswati, request: &GenerateRequest) -> Result<(Generation, Value)> {
    let (model, settings, body) = plan(request)?;
    if crate::runtime::sd_binary().is_none() {
        return Err(runtime_state()
            .hint
            .unwrap_or_else(|| "the image and video runtime is not installed".into()));
    }
    if !model.installed() {
        return Err(format!(
            "{} is not downloaded yet ({:.1} GB to fetch). Download it on the Studio screen, or with `saraswati studio pull {}`.",
            model.title,
            model_status(model.clone()).missing_gb,
            model.id
        ));
    }
    if let Ok(Some(job)) = crate::jobs::gpu_job_running(&app.store) {
        return Err(format!(
            "a Lab job ({}) is using the GPU. Wait for it to finish, or cancel it in the Lab, then try again.",
            job.kind
        ));
    }
    refresh(&app.store);
    match app.store.create_generation_if_idle(model.kind, model.id, request.prompt.trim(), &settings) {
        Ok(Some(generation)) => Ok((generation, body)),
        Ok(None) => Err("the Studio is already making something. Wait for it, or stop it first.".into()),
        Err(e) => Err(e.to_string()),
    }
}

async fn sd_request(
    method: reqwest::Method,
    path: &str,
    body: Option<&Value>,
    timeout: Duration,
) -> Result<(u16, Value)> {
    let url = format!("{}{path}", crate::runtime::sd_base_url(crate::runtime::SD_DEFAULT_PORT));
    let mut request = crate::providers::http_client().request(method, &url).timeout(timeout);
    if let Some(key) = crate::runtime::sd_key() {
        request = request.bearer_auth(key);
    }
    if let Some(body) = body {
        request = request.json(body);
    }
    let response =
        request.send().await.map_err(|e| format!("the image and video runtime did not answer: {e}"))?;
    let status = response.status().as_u16();
    let text = response.text().await.map_err(|e| format!("the runtime's answer could not be read: {e}"))?;
    Ok((status, serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }))))
}

fn runtime_message(value: &Value) -> String {
    let error = value.get("error").unwrap_or(value);
    error
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| error.as_str())
        .or_else(|| value.get("raw").and_then(Value::as_str))
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}

/// Makes the picture or clip of a generation `begin` recorded, and returns how it ended:
/// `succeeded`, `failed` or `cancelled`. Whatever happens, the row is closed.
pub async fn run(app: Arc<Saraswati>, id: &str, body: Value) -> String {
    let store = app.store.clone();
    let outcome = run_inner(&app, id, body).await;
    let (status, file, error) = match outcome {
        Ok(file) => ("succeeded", Some(file), None),
        Err(Stop::Cancelled) => ("cancelled", None, None),
        Err(Stop::Failed(message)) => ("failed", None, Some(message)),
    };
    let _ = store.finish_generation(id, status, file.as_deref(), error.as_deref());
    store.get_generation(id).map(|g| g.status).unwrap_or_else(|_| status.to_string())
}

enum Stop {
    Cancelled,
    Failed(String),
}

impl From<String> for Stop {
    fn from(message: String) -> Self {
        Stop::Failed(message)
    }
}

fn cancel_wanted(store: &Store, id: &str) -> bool {
    store.get_generation(id).map(|g| g.status != "queued" && g.status != "running").unwrap_or(true)
}

async fn run_inner(app: &Saraswati, id: &str, body: Value) -> std::result::Result<String, Stop> {
    let store = &app.store;
    let generation = store.get_generation(id).map_err(|e| e.to_string())?;
    let video = generation.kind == "video";
    if !store.mark_generation_running(id).map_err(|e| e.to_string())? {
        return Err(Stop::Cancelled);
    }

    // The GPU is for one thing at a time: chat models go first.
    store.touch_generation(id, Some(&json!({ "stage": "freeing_gpu" }))).map_err(|e| e.to_string())?;
    app.unload_chat_models().await;
    let still_loaded = app.loaded_chat_models().await;
    if !still_loaded.is_empty() {
        return Err(Stop::Failed(format!(
            "a chat reply is still being written by {}, so the GPU is not free. Wait for it to finish, or stop it, then try again.",
            still_loaded.join(", ")
        )));
    }
    // ComfyUI, if it is open, is asked to let go of its models; if it is working, this waits its turn.
    app.yield_comfyui().await?;
    if cancel_wanted(store, id) {
        return Err(Stop::Cancelled);
    }

    store.touch_generation(id, Some(&json!({ "stage": "starting_runtime" }))).map_err(|e| e.to_string())?;
    let scratch = crate::paths::stable_dir().join("run").join("sdcpp-output");
    crate::runtime::start_sd_server(
        crate::runtime::SD_DEFAULT_PORT,
        &models_dir(),
        &scratch,
        IDLE_UNLOAD_SECS,
    )
    .await
    .map_err(|e| e.to_string())?;
    // Files downloaded since the runtime started are not in its list until it looks again.
    let _ =
        sd_request(reqwest::Method::POST, "/sdcpp/v1/models/refresh", None, Duration::from_secs(20)).await;

    let path = if video { "/sdcpp/v1/vid_gen" } else { "/sdcpp/v1/img_gen" };
    let (code, accepted) =
        sd_request(reqwest::Method::POST, path, Some(&body), Duration::from_secs(60)).await?;
    if code != 202 && code != 200 {
        return Err(Stop::Failed(format!("the runtime refused the request: {}", runtime_message(&accepted))));
    }
    let job = accepted["id"]
        .as_str()
        .ok_or_else(|| "the runtime accepted the request but gave no job id".to_string())?
        .to_string();
    let job_path = format!("/sdcpp/v1/jobs/{job}");

    let started = std::time::Instant::now();
    let limit = Duration::from_secs(if video { 3 * 3600 } else { 30 * 60 });
    let mut cancel_sent = false;
    let mut misses = 0u32;
    loop {
        tokio::time::sleep(Duration::from_millis(600)).await;
        if !cancel_sent && (cancel_wanted(store, id) || started.elapsed() > limit) {
            let _ = sd_request(
                reqwest::Method::POST,
                &format!("{job_path}/cancel"),
                None,
                Duration::from_secs(10),
            )
            .await;
            cancel_sent = true;
        }
        let (code, state) = match sd_request(reqwest::Method::GET, &job_path, None, Duration::from_secs(120))
            .await
        {
            Ok(answer) => answer,
            Err(problem) => {
                misses += 1;
                let gone = crate::runtime::managed_pid(crate::runtime::SD_NAME, crate::runtime::SD_PROGRAM)
                    .is_none();
                if gone || misses >= 20 {
                    if cancel_sent {
                        return Err(Stop::Cancelled);
                    }
                    return Err(Stop::Failed(format!(
                        "the image and video runtime stopped while it was working ({problem}). Its log is at {}",
                        crate::runtime::log_file(crate::runtime::SD_NAME).display()
                    )));
                }
                let _ = store.touch_generation(id, None);
                continue;
            }
        };
        misses = 0;
        if code == 404 || code == 410 {
            return Err(Stop::Failed("the runtime no longer knows this job (it was restarted)".into()));
        }
        let mut progress = state.get("progress").cloned().unwrap_or_else(|| json!({}));
        if progress.is_object() {
            progress["queue_position"] = state.get("queue_position").cloned().unwrap_or(Value::Null);
        }
        let _ = store.touch_generation(id, Some(&progress));
        match state["status"].as_str().unwrap_or_default() {
            "completed" => {
                let result = &state["result"];
                let (encoded, extension) = if video {
                    (result["b64_json"].as_str(), result["output_format"].as_str().unwrap_or("webm"))
                } else {
                    (
                        result["images"][0]["b64_json"].as_str(),
                        result["output_format"].as_str().unwrap_or("png"),
                    )
                };
                let encoded = encoded
                    .ok_or_else(|| "the runtime finished but returned no picture or clip".to_string())?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded.as_bytes())
                    .map_err(|e| format!("the result could not be decoded: {e}"))?;
                let extension = match extension {
                    "png" | "webm" | "jpg" | "jpeg" | "webp" | "mp4" => extension,
                    _ => {
                        if video {
                            "webm"
                        } else {
                            "png"
                        }
                    }
                };
                let name = format!("{id}.{extension}");
                let folder = output_dir();
                tokio::fs::create_dir_all(&folder).await.map_err(|e| e.to_string())?;
                tokio::fs::write(folder.join(&name), &bytes).await.map_err(|e| e.to_string())?;
                let mut done = progress;
                if done.is_object() {
                    done["stage"] = json!("done");
                    done["bytes"] = json!(bytes.len());
                    if video {
                        done["frame_count"] = result["frame_count"].clone();
                        done["fps"] = result["fps"].clone();
                    }
                }
                let _ = store.touch_generation(id, Some(&done));
                return Ok(name);
            }
            "failed" => return Err(Stop::Failed(runtime_message(&state))),
            "cancelled" => {
                if started.elapsed() > limit {
                    return Err(Stop::Failed("it ran past the time limit and was stopped".into()));
                }
                return Err(Stop::Cancelled);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_consistent() {
        let models = catalog();
        let mut ids: Vec<&str> = models.iter().map(|m| m.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), models.len(), "ids are unique");
        assert!(models.iter().any(|m| m.kind == "image") && models.iter().any(|m| m.kind == "video"));
        for model in &models {
            assert!(matches!(model.kind, "image" | "video"), "{}", model.id);
            assert!(!model.sizes.is_empty() && !model.files.is_empty(), "{}", model.id);
            assert!(
                model.files.iter().any(|f| matches!(f.slot, "diffusion_model" | "model")),
                "{}",
                model.id
            );
            for size in &model.sizes {
                assert!(size.width % 32 == 0 && size.height % 32 == 0, "{} {size:?}", model.id);
            }
            for wanted in &model.files {
                assert!(
                    crate::hf::valid_repo(wanted.repo) && crate::hf::valid_file(wanted.file),
                    "{wanted:?}"
                );
                assert!(
                    matches!(wanted.folder, "diffusion_models" | "text_encoders" | "vae" | "checkpoints"),
                    "{wanted:?}"
                );
                if let Some(convert) = wanted.convert {
                    assert!(crate::hf::valid_file(convert.from), "{wanted:?}");
                    assert!(
                        convert.from_gb > wanted.size_gb,
                        "converting makes the file smaller: {wanted:?}"
                    );
                    assert!(wanted.file.ends_with(".gguf") && !wanted.file.contains('/'), "{wanted:?}");
                }
                assert!(wanted.path().starts_with(models_dir()));
            }
            if !model.sigmas.is_empty() {
                assert_eq!(
                    model.sigmas.len() as u32,
                    model.steps + 1,
                    "{}: one sigma per step, plus the end",
                    model.id
                );
                assert!(model.fixed_steps, "{}", model.id);
            }
            assert_eq!(
                model.kind == "video",
                model.fps.is_some() && model.max_seconds.is_some(),
                "{}",
                model.id
            );
            // A licence that is not a plain open one always comes with its terms in words.
            assert_eq!(
                model.licence_note.is_some(),
                !matches!(model.licence, "Apache-2.0" | "MIT"),
                "{}",
                model.id
            );
        }
    }

    #[test]
    fn a_request_is_filled_in_from_the_model() {
        let request = GenerateRequest {
            model: "z-image-turbo".into(),
            prompt: "  a lotus  ".into(),
            ..Default::default()
        };
        let (model, settings, body) = plan(&request).unwrap();
        assert_eq!(model.id, "z-image-turbo");
        assert_eq!((settings["width"].as_u64(), settings["height"].as_u64()), (Some(1024), Some(1024)));
        assert_eq!(settings["steps"], 9);
        assert!(settings["seed"].as_u64().is_some(), "a seed is chosen and recorded");
        assert_eq!(body["prompt"], "a lotus");
        assert_eq!(body["model"]["recipe"], "z-image-turbo");
        assert_eq!(body["model"]["models"]["diffusion_model"], "diffusion_models/z_image_turbo-Q8_0.gguf");
        assert_eq!(body["model"]["models"]["vae"], "vae/ae.safetensors");
        assert_eq!(body["output_format"], "png");
        assert!(body.get("video_frames").is_none());
        assert_eq!(body["vae_tiling_params"]["enabled"], false);
        assert!(!model.speed.is_empty(), "every model says how long it takes here");
    }

    #[test]
    fn a_clip_gets_frames_the_model_accepts() {
        let request = GenerateRequest {
            model: "fastwan22-5b".into(),
            prompt: "a river".into(),
            seconds: Some(3),
            seed: Some(5),
            ..Default::default()
        };
        let (model, settings, body) = plan(&request).unwrap();
        assert_eq!(model.frames_for(3), 73, "24 fps x 3 s, as 4n + 1");
        assert_eq!(body["video_frames"], 73);
        assert_eq!(body["fps"], 24);
        assert_eq!(body["output_format"], "webm");
        assert_eq!(body["sample_params"]["sample_method"], "lcm");
        assert_eq!(body["sample_params"]["custom_sigmas"].as_array().unwrap().len(), 4);
        assert_eq!(body["model"]["models"]["t5xxl"], "text_encoders/umt5-xxl-encoder-Q8_0.gguf");
        assert_eq!(body["vae_tiling_params"]["tile_size_w"], 512, "clips are decoded in tiles");
        assert!(model.sizes.iter().any(|s| s.note.is_some()), "the slow size says so");
        assert!(model.speed.contains("5 minutes"));
        assert_eq!(settings["seed"], 5);
        assert_eq!(settings["seconds"], 3);
    }

    #[test]
    fn the_large_clip_model_says_what_it_costs() {
        let ltx = find("ltx25-distilled").unwrap();
        assert!(ltx.caveat.is_some_and(|c| c.contains("Large for this machine")));
        assert!(ltx.licence_note.is_some());
        let encoder = ltx.files.iter().find(|f| f.slot == "llm").unwrap();
        assert!(encoder.convert.is_some() && encoder.fetch_gb() > 20.0, "the download is the full-size file");
        assert!((ltx.download_gb() - 24.11).abs() < 0.01, "what stays on disk: {}", ltx.download_gb());
        let request =
            GenerateRequest { model: ltx.id.into(), prompt: "a river".into(), ..Default::default() };
        let (_, settings, body) = plan(&request).unwrap();
        assert_eq!(body["video_frames"], 121, "5 s at 24 fps, as 8n + 1");
        assert_eq!(body["sample_params"]["custom_sigmas"].as_array().unwrap().len(), 9);
        assert_eq!(body["vae_tiling_params"]["temporal_tiling"], true);
        assert_eq!(body["model"]["models"]["llm"], "text_encoders/gemma4-12b-with-proj-ltx-2.5-Q4_K.gguf");
        assert_eq!(settings["seconds"], 5);
    }

    #[test]
    fn stable_diffusion_uses_guidance_and_a_whole_checkpoint() {
        let request = GenerateRequest {
            model: "sd35-large".into(),
            prompt: "a lotus".into(),
            negative_prompt: Some("blurry".into()),
            ..Default::default()
        };
        let (model, settings, body) = plan(&request).unwrap();
        assert_eq!(body["model"]["recipe"], "sd35-large");
        assert_eq!(body["model"]["models"]["model"], "checkpoints/sd3.5_large-Q8_0.gguf");
        assert_eq!(body["model"]["models"]["t5xxl"], "text_encoders/t5xxl-Q8_0.gguf");
        assert_eq!(body["sample_params"]["guidance"]["txt_cfg"], 3.5);
        assert_eq!(body["negative_prompt"], "blurry");
        assert_eq!(settings["steps"], 28);
        assert!(model.licence_note.is_some());
    }

    #[test]
    fn removing_a_model_that_was_moved_removes_what_the_link_points_at() {
        let dir = std::env::temp_dir().join(format!("saraswati-studio-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("far")).unwrap();
        std::fs::create_dir_all(dir.join("near")).unwrap();

        // An ordinary file, and a half-finished download beside it.
        let plain = dir.join("near").join("plain.gguf");
        std::fs::write(&plain, b"12345").unwrap();
        std::fs::write(dir.join("near").join("plain.gguf.part"), b"123").unwrap();
        assert_eq!(remove_model_file(&plain), 8);
        assert!(!plain.exists() && !dir.join("near").join("plain.gguf.part").exists());

        // A file that lives elsewhere, with a link where it used to be.
        let far = dir.join("far").join("model.gguf");
        std::fs::write(&far, b"weights").unwrap();
        let link = dir.join("near").join("model.gguf");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&far, &link);
        #[cfg(not(windows))]
        let linked = std::os::unix::fs::symlink(&far, &link);
        // Windows lets only an administrator (or developer mode) make links; without that
        // right this half cannot be set up, and the first half above still stands.
        if linked.is_ok() {
            assert_eq!(remove_model_file(&link), 7, "the bytes that came back are the moved file's");
            assert!(!far.exists(), "the file on the other drive is gone");
            assert!(std::fs::symlink_metadata(&link).is_err(), "and so is the link");

            // A link to a file with another name is not followed: only the link goes.
            let other = dir.join("far").join("something-else.txt");
            std::fs::write(&other, b"keep me").unwrap();
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(&other, &link).unwrap();
            #[cfg(not(windows))]
            std::os::unix::fs::symlink(&other, &link).unwrap();
            assert_eq!(remove_model_file(&link), 0);
            assert!(other.exists() && std::fs::symlink_metadata(&link).is_err());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_requests_are_refused_with_a_reason() {
        let base =
            GenerateRequest { model: "z-image-turbo".into(), prompt: "a lotus".into(), ..Default::default() };
        let problem = |request: GenerateRequest| plan(&request).unwrap_err();
        assert!(
            problem(GenerateRequest { model: "nope".into(), ..base.clone() }).contains("not a Studio model")
        );
        assert!(problem(GenerateRequest { prompt: "  ".into(), ..base.clone() }).contains("describe"));
        assert!(problem(GenerateRequest { width: Some(1000), ..base.clone() }).contains("multiples of 32"));
        assert!(
            problem(GenerateRequest { width: Some(2048), height: Some(2048), ..base.clone() })
                .contains("largest size")
        );
        assert!(problem(GenerateRequest { steps: Some(0), ..base.clone() }).contains("between 1 and 60"));
        assert!(
            problem(GenerateRequest { image: Some("aGVsbG8=".into()), ..base.clone() })
                .contains("does not take a picture")
        );
        let clip =
            GenerateRequest { model: "fastwan22-5b".into(), prompt: "a river".into(), ..Default::default() };
        assert!(problem(GenerateRequest { seconds: Some(60), ..clip.clone() }).contains("1 to 5 seconds"));
        assert!(
            problem(GenerateRequest { steps: Some(20), ..clip.clone() }).contains("always takes 3 steps")
        );
        assert!(
            problem(GenerateRequest { image: Some("not base64!".into()), ..clip })
                .contains("not valid base64")
        );
    }

    #[test]
    fn a_picture_can_be_sent_as_a_data_address() {
        assert_eq!(strip_data_url("data:image/png;base64,aGVsbG8="), "aGVsbG8=");
        assert_eq!(strip_data_url("aGVsbG8="), "aGVsbG8=");
        let request = GenerateRequest {
            model: "flux2-klein-4b".into(),
            prompt: "make it night".into(),
            image: Some("data:image/png;base64,aGVsbG8=".into()),
            ..Default::default()
        };
        let (_, settings, body) = plan(&request).unwrap();
        assert_eq!(body["ref_images"][0], "aGVsbG8=");
        assert_eq!(settings["with_image"], true);
    }

    #[test]
    fn a_generation_nobody_is_running_becomes_interrupted() {
        let store = Store::in_memory().unwrap();
        let made = store
            .create_generation_if_idle("image", "z-image-turbo", "a lotus", &json!({}))
            .unwrap()
            .unwrap();
        assert_eq!(active(&store).map(|g| g.id), Some(made.id.clone()), "fresh: still counted as running");
        // Pretend its runner stopped writing long ago.
        store.set_generation_heartbeat_for_test(&made.id, crate::paths::now_ms() - STALE_AFTER_MS - 1);
        assert!(active(&store).is_none());
        let after = store.get_generation(&made.id).unwrap();
        assert_eq!(after.status, "interrupted");
        assert!(after.error.unwrap().contains("Start it again"));
        assert!(store.create_generation_if_idle("image", "m", "p", &json!({})).unwrap().is_some());
    }

    #[test]
    fn only_saraswatis_own_file_names_are_served() {
        let mut generation = Generation {
            id: "x".into(),
            kind: "image".into(),
            model: "m".into(),
            prompt: "p".into(),
            params: json!({}),
            status: "succeeded".into(),
            progress: None,
            file: Some("..\\..\\secrets.txt".into()),
            error: None,
            created_at: 0,
            started_at: None,
            finished_at: None,
            heartbeat_at: None,
        };
        assert!(output_file(&generation).is_none());
        generation.file = Some("sub/x.png".into());
        assert!(output_file(&generation).is_none());
        generation.file = None;
        assert!(output_file(&generation).is_none());
    }
}
