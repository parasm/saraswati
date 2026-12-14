//! Hugging Face integration: find GGUF models, see their files and sizes, and download one.
//!
//! Download only. Nothing is ever uploaded, and the token (optional; only gated repositories
//! need one) is sent to huggingface.co and nowhere else. API shapes were checked against the
//! live service on 2026-12-14: `GET /api/models?search=&filter=gguf`, `GET /api/models/<repo>`,
//! `GET /api/models/<repo>/tree/main` (file sizes and SHA-256 ids), and
//! `GET /<repo>/resolve/main/<file>` for the bytes.

use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub const HUB: &str = "https://huggingface.co";

#[derive(Debug, thiserror::Error)]
pub enum HfError {
    #[error("could not reach huggingface.co: {0}")]
    Network(String),
    #[error("{0} was not found on Hugging Face")]
    NotFound(String),
    #[error(
        "{0} is gated or private, or does not exist (Hugging Face gives the same answer for all three). If the name is right, accept its terms on huggingface.co, then add a read token (Settings, or `saraswati hf token set`)"
    )]
    NeedsToken(String),
    #[error("Hugging Face answered with an error: {0}")]
    Api(String),
    #[error("{0}")]
    Invalid(String),
    #[error("not enough disk space: {0}")]
    Disk(String),
    #[error(
        "the download does not match the published SHA-256 (expected {expected}, got {actual}); the file was removed"
    )]
    Checksum { expected: String, actual: String },
    #[error("cancelled; what was downloaded is kept and the next attempt resumes")]
    Cancelled,
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, HfError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HfModel {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub pipeline_tag: Option<String>,
    pub tags: Vec<String>,
    /// Needs an accepted licence and a token.
    pub gated: bool,
    pub license: Option<String>,
    /// The longest context the GGUF metadata declares.
    pub context_length: Option<u64>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HfFile {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: Option<String>,
    /// The quantization read from the file name, for example `Q4_K_M` or `UD-IQ3_XXS`.
    pub quant: Option<String>,
    /// A vision projector (`mmproj`), used next to a model file, not on its own.
    pub is_projector: bool,
    /// One piece of a model split over several files (`-00001-of-00003`).
    pub split_part: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct DownloadProgress {
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub bytes_per_sec: f64,
}

/// A repository id is `owner/name` with a conservative character set.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let ok = |part: Option<&str>| {
        part.is_some_and(|p| {
            !p.is_empty()
                && p.len() <= 96
                && !p.starts_with('.')
                && !p.contains("..")
                && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// A file path inside a repository: no backslashes, no `..`, no leading slash.
pub fn valid_file(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 300
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+@= ".contains(c))
        })
}

/// `Qwen3.5-4B-UD-Q4_K_XL.gguf` -> `UD-Q4_K_XL`; `model-q8_0.gguf` -> `Q8_0`.
pub fn quant_of(file_name: &str) -> Option<String> {
    let stem = file_name.rsplit('/').next().unwrap_or(file_name);
    let stem = stem.strip_suffix(".gguf").unwrap_or(stem);
    let upper = stem.to_uppercase();
    let tokens: Vec<&str> = upper.split(['-', '.']).collect();
    for (index, token) in tokens.iter().enumerate().rev() {
        let quant = token.starts_with('Q') && token.len() >= 2 && token.as_bytes()[1].is_ascii_digit();
        let i_quant = token.starts_with("IQ") && token.len() >= 3 && token.as_bytes()[2].is_ascii_digit();
        if quant || i_quant || matches!(*token, "F16" | "BF16" | "F32" | "MXFP4") {
            let prefix = if index > 0 && tokens[index - 1] == "UD" { "UD-" } else { "" };
            return Some(format!("{prefix}{token}"));
        }
    }
    None
}

fn is_split_part(path: &str) -> bool {
    // name-00001-of-00003.gguf
    let stem = path.strip_suffix(".gguf").unwrap_or(path);
    let mut pieces = stem.rsplitn(4, '-');
    let (total, of, index) = (pieces.next(), pieces.next(), pieces.next());
    matches!((index, of, total), (Some(i), Some("of"), Some(t)) if i.len() == 5 && t.len() == 5 && i.chars().all(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit()))
}

/// Reads `HF_TOKEN` from the environment, then from `.env` in Saraswati's data folder, then from
/// `.env` in the project folder (both git-ignored and off limits to tools).
pub fn token() -> Option<String> {
    if let Ok(value) = std::env::var("HF_TOKEN")
        && !value.trim().is_empty()
    {
        return Some(value.trim().to_string());
    }
    let mut files = vec![token_file()];
    if let Some(project) = crate::settings::project_dir() {
        files.push(project.join(".env"));
    }
    files.iter().find_map(|file| token_in(file))
}

pub fn token_file() -> PathBuf {
    crate::paths::data_dir().join(".env")
}

fn token_in(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"').trim_matches('\'');
        (key.trim() == "HF_TOKEN" && !value.is_empty()).then(|| value.to_string())
    })
}

/// Saves the token to `.env` in the data folder (other lines in the file are kept).
pub fn save_token(token: &str) -> Result<()> {
    let token = token.trim();
    if !token.starts_with("hf_")
        || token.len() < 20
        || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(HfError::Invalid(
            "that does not look like a Hugging Face token (they start with hf_)".into(),
        ));
    }
    write_env(Some(token))
}

pub fn clear_token() -> Result<()> {
    write_env(None)
}

fn write_env(token: Option<&str>) -> Result<()> {
    let file = token_file();
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    let mut lines: Vec<String> = existing
        .lines()
        .filter(|l| l.split_once('=').map(|(k, _)| k.trim()) != Some("HF_TOKEN"))
        .map(str::to_string)
        .collect();
    if let Some(token) = token {
        lines.push(format!("HF_TOKEN={token}"));
    }
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    std::fs::write(&file, text)?;
    Ok(())
}

/// Where downloaded GGUF files are kept: `<data folder>/models/gguf/<owner>__<name>/<file>`.
pub fn download_dir(repo: &str) -> PathBuf {
    crate::paths::stable_dir().join("models").join("gguf").join(repo.replace('/', "__"))
}

pub struct HfClient {
    client: reqwest::Client,
    token: Option<String>,
    base: String,
}

impl Default for HfClient {
    fn default() -> Self {
        Self::new(token())
    }
}

impl HfClient {
    pub fn new(token: Option<String>) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            .user_agent("Saraswati/0.1 (local model manager)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client, token, base: HUB.to_string() }
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    fn get(&self, url: &str) -> reqwest::RequestBuilder {
        let request = self.client.get(url);
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    async fn json(&self, url: &str, what: &str) -> Result<Value> {
        let response = self.get(url).send().await.map_err(|e| HfError::Network(e.to_string()))?;
        match response.status().as_u16() {
            200..=299 => response.json().await.map_err(|e| HfError::Api(e.to_string())),
            401 | 403 => Err(HfError::NeedsToken(what.to_string())),
            404 => Err(HfError::NotFound(what.to_string())),
            status => Err(HfError::Api(format!("HTTP {status} for {what}"))),
        }
    }

    /// GGUF repositories matching `query`, most downloaded first.
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<HfModel>> {
        let mut url = reqwest::Url::parse(&format!("{}/api/models", self.base))
            .map_err(|e| HfError::Api(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("search", query.trim())
            .append_pair("filter", "gguf")
            .append_pair("sort", "downloads")
            .append_pair("direction", "-1")
            .append_pair("limit", &limit.clamp(1, 50).to_string());
        let value = self.json(url.as_str(), "the search").await?;
        Ok(value.as_array().cloned().unwrap_or_default().iter().map(model_from).collect())
    }

    /// One repository, with its licence, gating and declared context length.
    pub async fn model(&self, repo: &str) -> Result<HfModel> {
        if !valid_repo(repo) {
            return Err(HfError::Invalid(format!("`{repo}` is not a repository id (owner/name)")));
        }
        let value = self.json(&format!("{}/api/models/{repo}", self.base), repo).await?;
        Ok(model_from(&value))
    }

    /// The GGUF files of a repository with their sizes and SHA-256 ids, smallest first.
    pub async fn files(&self, repo: &str) -> Result<Vec<HfFile>> {
        let mut files = self.all_files(repo).await?;
        files.retain(|f| f.path.to_lowercase().ends_with(".gguf"));
        Ok(files)
    }

    /// Every file of a repository (GGUF or not) with its size and SHA-256 id, smallest first.
    /// Image and video models are spread over `.safetensors` and `.gguf` files in several
    /// repositories, so the Studio needs the whole listing.
    pub async fn all_files(&self, repo: &str) -> Result<Vec<HfFile>> {
        if !valid_repo(repo) {
            return Err(HfError::Invalid(format!("`{repo}` is not a repository id (owner/name)")));
        }
        let value =
            self.json(&format!("{}/api/models/{repo}/tree/main?recursive=true", self.base), repo).await?;
        let mut files: Vec<HfFile> = value
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|entry| entry.get("type").and_then(Value::as_str) == Some("file"))
            .filter_map(|entry| {
                let path = entry.get("path")?.as_str()?.to_string();
                let lfs = entry.get("lfs");
                Some(HfFile {
                    size_bytes: lfs
                        .and_then(|l| l.get("size"))
                        .and_then(Value::as_u64)
                        .or_else(|| entry.get("size").and_then(Value::as_u64))
                        .unwrap_or(0),
                    sha256: lfs.and_then(|l| l.get("oid")).and_then(Value::as_str).map(str::to_string),
                    quant: quant_of(&path),
                    is_projector: path.to_lowercase().contains("mmproj"),
                    split_part: is_split_part(&path),
                    path,
                })
            })
            .collect();
        files.sort_by_key(|f| (f.is_projector, f.size_bytes));
        Ok(files)
    }

    /// Downloads one file into `download_dir(repo)`, resuming a partial download, and checks its
    /// SHA-256 against the one Hugging Face publishes. Returns the path of the finished file.
    pub async fn download(
        &self,
        repo: &str,
        file: &str,
        progress: mpsc::Sender<DownloadProgress>,
        cancel: CancellationToken,
    ) -> Result<PathBuf> {
        if !valid_repo(repo) {
            return Err(HfError::Invalid(format!("`{repo}` is not a repository id (owner/name)")));
        }
        if !valid_file(file) || !file.to_lowercase().ends_with(".gguf") {
            return Err(HfError::Invalid(format!("`{file}` is not a GGUF file name")));
        }
        self.download_into(repo, file, &download_dir(repo), progress, cancel).await
    }

    /// Downloads one file of any kind into `folder` (under its own file name), resuming a
    /// partial download and checking the published SHA-256, exactly as `download` does.
    pub async fn download_into(
        &self,
        repo: &str,
        file: &str,
        folder: &Path,
        progress: mpsc::Sender<DownloadProgress>,
        cancel: CancellationToken,
    ) -> Result<PathBuf> {
        if !valid_repo(repo) {
            return Err(HfError::Invalid(format!("`{repo}` is not a repository id (owner/name)")));
        }
        if !valid_file(file) {
            return Err(HfError::Invalid(format!("`{file}` is not a file name")));
        }
        let listed = self.all_files(repo).await?;
        let entry = listed
            .iter()
            .find(|f| f.path == file)
            .ok_or_else(|| HfError::NotFound(format!("{file} in {repo}")))?
            .clone();
        let folder = folder.to_path_buf();
        tokio::fs::create_dir_all(&folder).await?;
        let target = folder.join(file.rsplit('/').next().unwrap_or(file));
        let partial = PathBuf::from(format!("{}.part", target.display()));

        if let Ok(metadata) = tokio::fs::metadata(&target).await
            && metadata.len() == entry.size_bytes
        {
            let _ = progress
                .send(DownloadProgress {
                    status: "already downloaded".into(),
                    completed: entry.size_bytes,
                    total: entry.size_bytes,
                    bytes_per_sec: 0.0,
                })
                .await;
            return Ok(target);
        }
        let have = tokio::fs::metadata(&partial).await.map(|m| m.len()).unwrap_or(0).min(entry.size_bytes);
        check_disk_space(&folder, entry.size_bytes.saturating_sub(have))?;

        let url = format!("{}/{repo}/resolve/main/{file}", self.base);
        let mut request = self.get(&url);
        if have > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={have}-"));
        }
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(HfError::Cancelled),
            response = request.send() => response.map_err(|e| HfError::Network(e.to_string()))?,
        };
        let resumed = response.status().as_u16() == 206;
        match response.status().as_u16() {
            200 | 206 => {}
            401 | 403 => return Err(HfError::NeedsToken(repo.to_string())),
            404 => return Err(HfError::NotFound(format!("{file} in {repo}"))),
            // The partial file is already complete.
            416 => {}
            status => return Err(HfError::Api(format!("HTTP {status} for {file}"))),
        }
        let mut done = if resumed { have } else { 0 };
        if response.status().as_u16() != 416 {
            let mut output = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(resumed)
                .truncate(!resumed)
                .open(&partial)
                .await?;
            let started = std::time::Instant::now();
            let mut since_report = std::time::Instant::now();
            let begun_at = done;
            let mut stream = response.bytes_stream();
            loop {
                let chunk = tokio::select! {
                    _ = cancel.cancelled() => {
                        output.flush().await?;
                        return Err(HfError::Cancelled);
                    }
                    chunk = stream.next() => chunk,
                };
                let Some(chunk) = chunk else { break };
                let chunk = chunk.map_err(|e| HfError::Network(format!("the download broke off: {e}")))?;
                output.write_all(&chunk).await?;
                done += chunk.len() as u64;
                if since_report.elapsed().as_millis() >= 250 {
                    since_report = std::time::Instant::now();
                    let rate = (done - begun_at) as f64 / started.elapsed().as_secs_f64().max(0.001);
                    let _ = progress.try_send(DownloadProgress {
                        status: "downloading".into(),
                        completed: done,
                        total: entry.size_bytes,
                        bytes_per_sec: rate,
                    });
                }
            }
            output.flush().await?;
        }
        if done < entry.size_bytes
            && tokio::fs::metadata(&partial).await.map(|m| m.len()).unwrap_or(0) < entry.size_bytes
        {
            return Err(HfError::Network("the download ended early; run it again to resume".into()));
        }

        if let Some(expected) = &entry.sha256 {
            let _ = progress
                .send(DownloadProgress {
                    status: "checking SHA-256".into(),
                    completed: entry.size_bytes,
                    total: entry.size_bytes,
                    bytes_per_sec: 0.0,
                })
                .await;
            let path = partial.clone();
            let actual = tokio::task::spawn_blocking(move || sha256_file(&path))
                .await
                .map_err(|e| HfError::Api(e.to_string()))??;
            if !actual.eq_ignore_ascii_case(expected) {
                let _ = tokio::fs::remove_file(&partial).await;
                return Err(HfError::Checksum { expected: expected.clone(), actual });
            }
        }
        tokio::fs::rename(&partial, &target).await?;
        let _ = progress
            .send(DownloadProgress {
                status: "done".into(),
                completed: entry.size_bytes,
                total: entry.size_bytes,
                bytes_per_sec: 0.0,
            })
            .await;
        Ok(target)
    }
}

fn model_from(value: &Value) -> HfModel {
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let tags: Vec<String> = value
        .get("tags")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(|t| t.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let license = value
        .get("cardData")
        .and_then(|c| c.get("license"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| tags.iter().find_map(|t| t.strip_prefix("license:").map(str::to_string)));
    HfModel {
        id: text("id").or_else(|| text("modelId")).unwrap_or_default(),
        downloads: value.get("downloads").and_then(Value::as_u64).unwrap_or(0),
        likes: value.get("likes").and_then(Value::as_u64).unwrap_or(0),
        pipeline_tag: text("pipeline_tag"),
        // `gated` is false, or the string "auto" / "manual".
        gated: value.get("gated").map(|g| g.as_bool() != Some(false) && !g.is_null()).unwrap_or(false),
        license,
        context_length: value.get("gguf").and_then(|g| g.get("context_length")).and_then(Value::as_u64),
        last_modified: text("lastModified"),
        tags,
    }
}

/// Refuses a download that would leave the disk with less than 15% free.
fn check_disk_space(folder: &Path, needed: u64) -> Result<()> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let folder = std::fs::canonicalize(folder)
        .map(|p| crate::probe::strip_verbatim(&p))
        .unwrap_or_else(|_| folder.to_path_buf());
    let lower = folder.to_string_lossy().to_lowercase();
    let disk = disks
        .list()
        .iter()
        .filter(|d| lower.starts_with(&d.mount_point().to_string_lossy().to_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    let Some(disk) = disk else { return Ok(()) };
    let after = disk.available_space().saturating_sub(needed);
    let floor = disk.total_space() / 100 * 15;
    if disk.available_space() < needed || after < floor {
        return Err(HfError::Disk(format!(
            "this file needs {:.1} GB and {} has {:.1} GB free; at least 15% of the disk ({:.1} GB) is kept free",
            needed as f64 / 1e9,
            disk.mount_point().display(),
            disk.available_space() as f64 / 1e9,
            floor as f64 / 1e9
        )));
    }
    Ok(())
}

/// Free space on the disk that holds `folder`, and whether writing `needed` bytes there would
/// still leave 15% of that disk free. `Err` carries the sentence to show a person.
pub fn disk_room(folder: &Path, needed: u64) -> std::result::Result<u64, String> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let folder = std::fs::canonicalize(folder)
        .map(|p| crate::probe::strip_verbatim(&p))
        .unwrap_or_else(|_| folder.to_path_buf());
    let lower = folder.to_string_lossy().to_lowercase();
    let disk = disks
        .list()
        .iter()
        .filter(|d| lower.starts_with(&d.mount_point().to_string_lossy().to_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    let Some(disk) = disk else { return Ok(u64::MAX) };
    let floor = disk.total_space() / 100 * 15;
    if disk.available_space() < needed || disk.available_space() - needed < floor {
        return Err(format!(
            "this needs about {:.0} GB and {} has {:.0} GB free; at least 15% of the disk ({:.0} GB) is kept free",
            needed as f64 / 1e9,
            disk.mount_point().display(),
            disk.available_space() as f64 / 1e9,
            floor as f64 / 1e9
        ));
    }
    Ok(disk.available_space())
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quantization_is_read_from_file_names() {
        for (name, quant) in [
            ("Qwen3.5-4B-Q4_K_M.gguf", Some("Q4_K_M")),
            ("Qwen3.6-35B-A3B-UD-Q4_K_M.gguf", Some("UD-Q4_K_M")),
            ("Qwen3.8-27B-UD-IQ3_XXS.gguf", Some("UD-IQ3_XXS")),
            ("model-q8_0.gguf", Some("Q8_0")),
            ("Qwen3.5-4B-BF16.gguf", Some("BF16")),
            ("sub/dir/gemma-IQ4_XS.gguf", Some("IQ4_XS")),
            ("mmproj-F16.gguf", Some("F16")),
            ("some-model.gguf", None),
            ("Q-model.gguf", None),
        ] {
            assert_eq!(quant_of(name).as_deref(), quant, "{name}");
        }
    }

    #[test]
    fn repository_and_file_names_are_validated() {
        assert!(valid_repo("unsloth/Qwen3.5-4B-GGUF"));
        for bad in
            ["", "unsloth", "a/b/c", "../x", "a/..", "a b/c", "a/b?x=1", "https://huggingface.co/a/b", ".a/b"]
        {
            assert!(!valid_repo(bad), "{bad}");
        }
        assert!(valid_file("Qwen3.5-4B-Q4_K_M.gguf") && valid_file("sub/model.gguf"));
        for bad in
            ["", "/abs.gguf", "..\\x.gguf", "../x.gguf", "a/../b.gguf", "a//b.gguf", "x.gguf?download=true"]
        {
            assert!(!valid_file(bad), "{bad}");
        }
    }

    #[test]
    fn split_files_and_projectors_are_recognised() {
        assert!(is_split_part("big-model-Q4_K_M-00001-of-00003.gguf"));
        assert!(!is_split_part("big-model-Q4_K_M.gguf"));
        assert!(!is_split_part("model-1-of-3.gguf"));
    }

    #[test]
    fn models_are_read_from_api_objects() {
        let open = model_from(
            &json!({"id": "a/b", "downloads": 5, "likes": 2, "gated": false, "tags": ["gguf", "license:mit"],
            "gguf": {"context_length": 32768}, "pipeline_tag": "text-generation"}),
        );
        assert_eq!(
            (open.id.as_str(), open.gated, open.license.as_deref(), open.context_length),
            ("a/b", false, Some("mit"), Some(32768))
        );
        let gated =
            model_from(&json!({"modelId": "c/d", "gated": "manual", "cardData": {"license": "llama3"}}));
        assert!(gated.gated && gated.license.as_deref() == Some("llama3") && gated.id == "c/d");
        assert!(!model_from(&json!({"id": "e/f"})).gated, "search results omit the field");
    }

    #[test]
    fn token_file_round_trip_keeps_other_lines() {
        let dir = std::env::temp_dir().join(format!("saraswati-hf-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".env");
        std::fs::write(&file, "OTHER=1\nHF_TOKEN=\"hf_oldoldoldoldoldoldold\"\n").unwrap();
        assert_eq!(token_in(&file).as_deref(), Some("hf_oldoldoldoldoldoldold"));
        std::fs::write(&file, "OTHER=1\n").unwrap();
        assert_eq!(token_in(&file), None);
        assert!(save_token("not-a-token").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn download_folder_is_inside_the_data_folder() {
        let dir = download_dir("unsloth/Qwen3.5-4B-GGUF");
        assert!(
            dir.ends_with("models/gguf/unsloth__Qwen3.5-4B-GGUF")
                || dir.ends_with(r"models\gguf\unsloth__Qwen3.5-4B-GGUF")
        );
        assert!(dir.starts_with(crate::paths::stable_dir()));
    }
}
