//! The application context shared by the CLI, the server and the shell: store, settings,
//! providers, tools and pending approvals.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use tokio::sync::oneshot;

use crate::permissions::Guard;
use crate::providers::ollama::Ollama;
use crate::providers::openai::OpenAiCompatible;
use crate::providers::{ModelInfo, Provider};
use crate::settings::{ProviderConfig, Settings};
use crate::store::{ModelSettings, Store};
use crate::tools::ToolRegistry;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error(transparent)]
    Provider(#[from] crate::providers::ProviderError),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

/// A person's answer to an approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApprovalDecision {
    pub allow: bool,
    /// Also mark this tool "always allow" from now on.
    pub always: bool,
}

/// Approval requests waiting for a person. The agent parks on a channel; the CLI prompt or the
/// API route resolves it. Requests nobody answers time out to "deny" in the agent.
/// What a waiting approval request is about, so any front end can show its card.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct PendingApproval {
    pub call_id: String,
    pub conversation_id: String,
    pub tool: String,
    pub arguments: serde_json::Value,
    pub reason: String,
    /// Milliseconds since the Unix epoch.
    pub requested_at: i64,
    /// When the request counts as "deny" if nobody answers.
    pub expires_at: i64,
}

#[derive(Default)]
pub struct ApprovalBroker {
    pending: Mutex<HashMap<String, (oneshot::Sender<ApprovalDecision>, PendingApproval)>>,
}

impl ApprovalBroker {
    pub fn register(&self, details: PendingApproval) -> oneshot::Receiver<ApprovalDecision> {
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap_or_else(|p| p.into_inner()).insert(details.call_id.clone(), (tx, details));
        rx
    }

    /// Returns false when there is no such pending request (already answered or timed out).
    pub fn resolve(&self, call_id: &str, decision: ApprovalDecision) -> bool {
        let entry = self.pending.lock().unwrap_or_else(|p| p.into_inner()).remove(call_id);
        match entry {
            Some((sender, _)) => sender.send(decision).is_ok(),
            None => false,
        }
    }

    pub fn forget(&self, call_id: &str) {
        self.pending.lock().unwrap_or_else(|p| p.into_inner()).remove(call_id);
    }

    pub fn pending_ids(&self) -> Vec<String> {
        self.pending.lock().unwrap_or_else(|p| p.into_inner()).keys().cloned().collect()
    }

    /// The requests waiting right now, oldest first.
    pub fn pending(&self) -> Vec<PendingApproval> {
        let mut list: Vec<PendingApproval> =
            self.pending.lock().unwrap_or_else(|p| p.into_inner()).values().map(|(_, d)| d.clone()).collect();
        list.sort_by_key(|d| d.requested_at);
        list
    }
}

pub struct Saraswati {
    pub store: Store,
    pub settings: Settings,
    pub approvals: ApprovalBroker,
    pub mcp: crate::mcp::McpManager,
    tools: RwLock<ToolRegistry>,
}

/// A model picked for a request: where it runs and the defaults Saraswati keeps for it.
pub struct ResolvedModel {
    pub provider: Arc<dyn Provider>,
    pub name: String,
    pub settings: ModelSettings,
}

/// The context window used when nothing else is known. Ollama's own default on this class of
/// card is 4,096 tokens, which silently truncates tool conversations.
pub const FALLBACK_NUM_CTX: u32 = 16_384;

impl Saraswati {
    pub fn open() -> Result<Self> {
        Ok(Self::with_store(Store::open_default()?))
    }

    pub fn with_store(store: Store) -> Self {
        Self {
            settings: Settings::new(store.clone()),
            store,
            approvals: ApprovalBroker::default(),
            mcp: crate::mcp::McpManager::default(),
            tools: RwLock::new(ToolRegistry::builtin()),
        }
    }

    pub fn tools(&self) -> ToolRegistry {
        self.tools.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Adds tools (for example an MCP server's) to the registry.
    pub fn add_tools(&self, tools: Vec<Arc<dyn crate::tools::Tool>>) {
        let mut registry = self.tools.write().unwrap_or_else(|p| p.into_inner());
        for tool in tools {
            registry.add(tool);
        }
    }

    /// Removes every tool of a set (for example when an MCP server is disconnected).
    pub fn remove_tool_set(&self, set: &str) {
        let mut registry = self.tools.write().unwrap_or_else(|p| p.into_inner());
        let kept: Vec<_> = registry.all().iter().filter(|t| t.set() != set).cloned().collect();
        let mut fresh = ToolRegistry::default();
        for tool in kept {
            fresh.add(tool);
        }
        *registry = fresh;
    }

    pub fn guard(&self) -> Result<Arc<Guard>> {
        Ok(Arc::new(Guard::new(&self.settings.policy()?)))
    }

    pub fn build_provider(config: &ProviderConfig) -> Arc<dyn Provider> {
        match config.kind.as_str() {
            "ollama" => Arc::new(Ollama::new(&config.name, &config.url)),
            "llamacpp" => Arc::new(OpenAiCompatible::llamacpp(&config.name, &config.url)),
            _ => Arc::new(OpenAiCompatible::new(&config.name, &config.url, config.api_key.clone())),
        }
    }

    pub fn providers(&self) -> Result<Vec<Arc<dyn Provider>>> {
        Ok(self.settings.providers()?.iter().map(Self::build_provider).collect())
    }

    pub fn provider(&self, name: &str) -> Result<Arc<dyn Provider>> {
        #[cfg(test)]
        if let Some(provider) = crate::agent::TEST_PROVIDER.with(|slot| slot.borrow().clone())
            && provider.name() == name
        {
            return Ok(provider);
        }
        self.settings
            .providers()?
            .iter()
            .find(|p| p.name == name)
            .map(Self::build_provider)
            .ok_or_else(|| AppError::Other(format!("no provider named `{name}` is configured")))
    }

    /// Every model the reachable providers report. Unreachable providers are skipped.
    pub async fn installed_models(&self) -> Result<Vec<ModelInfo>> {
        let mut all = Vec::new();
        for provider in self.providers()? {
            if provider.kind() == "llamacpp" {
                // llama-server only knows the model it is running; the registrations are Saraswati's.
                continue;
            }
            if let Ok(models) = provider.list_models().await {
                all.extend(models);
            }
        }
        for saved in self.store.list_models()? {
            if saved.provider == "llamacpp" && !all.iter().any(|m| m.name == saved.name) {
                all.push(ModelInfo {
                    name: saved.name.clone(),
                    provider: saved.provider.clone(),
                    size_bytes: saved
                        .notes
                        .as_ref()
                        .and_then(|n| n.get("size_bytes"))
                        .and_then(|v| v.as_u64()),
                    ..Default::default()
                });
            }
        }
        Ok(all)
    }

    /// Finds the provider that has `model` (or the default model when `None`) and its settings.
    pub async fn resolve_model(&self, model: Option<&str>) -> Result<ResolvedModel> {
        let name = match model {
            Some(name) => name.to_string(),
            None => self.settings.default_model()?.ok_or_else(|| {
                AppError::Other(
                    "no model given and no default model is set (`saraswati models default <name>`)".into(),
                )
            })?,
        };
        let known = self.store.get_model(&name)?;
        let provider = match &known {
            Some(settings) => self.provider(&settings.provider)?,
            None => {
                let mut found = None;
                let mut reachable = false;
                for provider in self.providers()? {
                    if let Ok(models) = provider.list_models().await {
                        reachable = true;
                        if models.iter().any(|m| m.name == name) {
                            found = Some(provider);
                            break;
                        }
                    }
                }
                match found {
                    Some(provider) => provider,
                    None if !reachable => {
                        return Err(AppError::Other(
                            "no model runtime is reachable (start one with `saraswati runtime start`)".into(),
                        ));
                    }
                    None => return Err(AppError::Other(format!("model `{name}` is not installed"))),
                }
            }
        };
        let settings = match known {
            Some(settings) => settings,
            None => {
                // First use: remember the provider and pick a context that the model supports.
                let max = provider.show(&name).await.ok().and_then(|d| d.max_context);
                let num_ctx = max.map(|m| m.min(FALLBACK_NUM_CTX as u64) as u32).unwrap_or(FALLBACK_NUM_CTX);
                let settings = ModelSettings {
                    name: name.clone(),
                    provider: provider.name().to_string(),
                    num_ctx: Some(num_ctx),
                    origin: Some("pulled".into()),
                    ..Default::default()
                };
                self.store.upsert_model(&settings)?;
                settings
            }
        };
        Ok(ResolvedModel { provider, name, settings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn approvals_resolve_once() {
        let broker = ApprovalBroker::default();
        let details = PendingApproval {
            call_id: "call-1".into(),
            conversation_id: "c".into(),
            tool: "write_file".into(),
            arguments: serde_json::json!({"path": "a.txt"}),
            reason: "writes a file".into(),
            requested_at: 1,
            expires_at: 2,
        };
        let rx = broker.register(details.clone());
        assert_eq!(broker.pending(), vec![details]);
        assert_eq!(broker.pending_ids(), ["call-1"]);
        assert!(broker.resolve("call-1", ApprovalDecision { allow: true, always: false }));
        assert!(rx.await.unwrap().allow);
        assert!(
            !broker.resolve("call-1", ApprovalDecision { allow: true, always: false }),
            "already answered"
        );
        assert!(!broker.resolve("missing", ApprovalDecision { allow: false, always: false }));
    }

    #[test]
    fn tool_sets_can_be_added_and_removed() {
        let app = Saraswati::with_store(Store::in_memory().unwrap());
        assert_eq!(app.tools().all().len(), 10);
        app.remove_tool_set("web");
        assert_eq!(app.tools().all().len(), 8);
        assert!(app.tools().get("web_fetch").is_none());
    }

    #[tokio::test]
    async fn resolving_without_a_default_explains_what_to_do() {
        let app = Saraswati::with_store(Store::in_memory().unwrap());
        let error = app.resolve_model(None).await.err().unwrap().to_string();
        assert!(error.contains("no default model"), "{error}");
    }
}

/// Memory that models can plan against right now.
#[derive(Debug, Clone, Copy, serde::Serialize, PartialEq)]
pub struct Budget {
    pub vram_total_gb: f64,
    pub vram_free_gb: f64,
    /// Free VRAM plus what Saraswati's own loaded models hold: what a newly loaded model could use.
    pub vram_budget_gb: f64,
    pub ram_total_gb: f64,
    /// Available now, plus what an idle image and video runtime would give back.
    pub ram_available_gb: f64,
}

impl Saraswati {
    /// Measures the VRAM and RAM available to models, in decimal GB.
    pub async fn budget(&self) -> Budget {
        let (total, free, ram_total, ram_available) = tokio::task::spawn_blocking(|| {
            let (gpus, _) = crate::probe::gpu_snapshot();
            let gpu = gpus.iter().max_by_key(|g| g.vram_total_bytes.unwrap_or(0));
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            (
                gpu.and_then(|g| g.vram_total_bytes).unwrap_or(0),
                gpu.and_then(|g| g.vram_free_bytes).unwrap_or(0),
                system.total_memory(),
                system.available_memory(),
            )
        })
        .await
        .unwrap_or((0, 0, 0, 0));
        let mut ours: u64 = 0;
        for provider in self.providers().unwrap_or_default() {
            if let Ok(models) = provider.loaded().await {
                ours += models.iter().map(|m| m.size_vram_bytes).sum::<u64>();
            }
        }
        // The image and video runtime keeps its last model in system RAM for a few minutes, and
        // is stopped the moment a chat model is wanted. Unless it is making something right
        // now, what it holds is therefore available to a chat model: without this, the large
        // models read "won't fit" for five minutes after every picture.
        let studio_ram = if crate::studio::active(&self.store).is_none() {
            tokio::task::spawn_blocking(|| {
                crate::runtime::managed_memory(crate::runtime::SD_NAME, crate::runtime::SD_PROGRAM)
            })
            .await
            .unwrap_or(0)
        } else {
            0
        };
        let gb = |bytes: u64| bytes as f64 / 1e9;
        Budget {
            vram_total_gb: gb(total),
            vram_free_gb: gb(free),
            vram_budget_gb: gb((free + ours).min(total)),
            ram_total_gb: gb(ram_total),
            ram_available_gb: gb((ram_available + studio_ram).min(ram_total)),
        }
    }

    /// Frees the GPU of everything Saraswati put there: every chat model, and the image and
    /// video runtime unless it is in the middle of making something. Returns what was unloaded.
    /// Only Saraswati's own runtimes are touched, never another program's use of the GPU.
    pub async fn unload_all(&self) -> Vec<String> {
        let mut unloaded = self.unload_chat_models().await;
        if crate::studio::active(&self.store).is_none() && crate::runtime::stop_sd_server() {
            unloaded.push("image and video runtime".into());
        }
        // A ComfyUI that is idle is asked to let go of its models; a busy one is left to finish.
        if matches!(self.yield_comfyui().await, Ok(true)) {
            unloaded.push("ComfyUI's models".into());
        }
        unloaded
    }

    /// The chat models Saraswati's own runtimes hold right now.
    pub async fn loaded_chat_models(&self) -> Vec<String> {
        let mut names = Vec::new();
        for provider in self.providers().unwrap_or_default() {
            if let Ok(models) = provider.loaded().await {
                names.extend(models.into_iter().map(|m| m.name));
            }
        }
        names
    }

    /// Unloads every chat model Saraswati's runtimes hold, and returns what was unloaded.
    pub async fn unload_chat_models(&self) -> Vec<String> {
        let mut unloaded = Vec::new();
        for provider in self.providers().unwrap_or_default() {
            if let Ok(models) = provider.loaded().await {
                for model in models {
                    if provider.unload(&model.name).await.is_ok() {
                        unloaded.push(model.name);
                    }
                }
            }
        }
        if crate::runtime::stop("llamacpp", "llama-server") {
            unloaded.push("llama-server".into());
        }
        // Unloading is asynchronous in Ollama (it finishes a request in flight first): wait
        // until it reports nothing loaded, so a reading of free GPU memory taken next is real.
        if !unloaded.is_empty() {
            for _ in 0..40 {
                let mut still_loaded = false;
                for provider in self.providers().unwrap_or_default() {
                    if matches!(provider.loaded().await, Ok(models) if !models.is_empty()) {
                        still_loaded = true;
                    }
                }
                if !still_loaded {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
        }
        unloaded
    }

    /// Refuses when a Lab job holds the GPU and `provider` is one of Saraswati's own runtimes
    /// (a remote server is not affected). Called before a model is loaded and again before
    /// every later request of a turn or benchmark, because a job can start in between.
    /// If the check itself fails, the answer is "busy": loading beside a job breaks both.
    pub fn refuse_while_lab_busy(&self, provider: &str) -> Result<()> {
        let managed = self.settings.providers()?.iter().any(|c| c.name == provider && c.managed);
        if !managed {
            return Ok(());
        }
        match crate::jobs::gpu_job_running(&self.store) {
            Ok(None) => Ok(()),
            Ok(Some(job)) => Err(AppError::Other(format!(
                "a Lab job ({}) is using the GPU. Wait for it to finish, or cancel it in the Lab, then ask again.",
                job.kind
            ))),
            Err(e) => {
                Err(AppError::Other(format!("could not check whether a Lab job is using the GPU: {e}")))
            }
        }
    }

    /// Refuses while the Studio is making a picture or clip and `provider` is one of Saraswati's
    /// own runtimes: loading a chat model beside it would slow both to a crawl or fail.
    pub fn refuse_while_studio_busy(&self, provider: &str) -> Result<()> {
        let managed = self.settings.providers()?.iter().any(|c| c.name == provider && c.managed);
        if !managed {
            return Ok(());
        }
        match crate::studio::active(&self.store) {
            None => Ok(()),
            Some(generation) => Err(AppError::Other(format!(
                "the Studio is making {} and has the GPU. Wait for it to finish, or stop it on the Studio screen, then ask again.",
                if generation.kind == "video" { "a clip" } else { "a picture" }
            ))),
        }
    }

    /// Makes sure the runtime for `resolved` is up and holds the GPU alone: one model at a time.
    /// Managed runtimes are started on demand; a llama-server model is (re)started with its own flags.
    pub async fn prepare_model(&self, resolved: &ResolvedModel) -> Result<()> {
        // A Lab job holds the GPU by itself; loading a chat model beside it would make both fail.
        self.refuse_while_lab_busy(resolved.provider.name())?;
        self.refuse_while_studio_busy(resolved.provider.name())?;
        let configs = self.settings.providers()?;
        let Some(config) = configs.iter().find(|c| c.name == resolved.provider.name()) else { return Ok(()) };
        if !config.managed {
            return Ok(());
        }
        // An idle image and video runtime keeps its last model in memory for a few minutes;
        // a chat model needs that room now.
        crate::runtime::stop_sd_server();
        // So does a ComfyUI that was used a moment ago. One that is working is not interrupted.
        self.yield_comfyui().await.map_err(AppError::Other)?;
        match config.kind.as_str() {
            "ollama" => {
                // A llama-server Saraswati started would be holding VRAM; stop it first.
                crate::runtime::stop("llamacpp", "llama-server");
                let options = crate::runtime::OllamaRuntime::load(&self.store);
                crate::runtime::start_ollama(&config.url, &options)
                    .await
                    .map_err(|e| AppError::Other(e.to_string()))?;
            }
            "llamacpp" => {
                let spec: crate::runtime::LlamaServerSpec = resolved
                    .settings
                    .notes
                    .as_ref()
                    .and_then(|n| n.get("llama_server"))
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .ok_or_else(|| {
                        AppError::Other(format!(
                            "`{}` has no llama-server settings; import it again",
                            resolved.name
                        ))
                    })?;
                let serving = resolved.provider.list_models().await.unwrap_or_default();
                let running = crate::runtime::managed_pid("llamacpp", "llama-server").is_some();
                if running && serving.iter().any(|m| m.name == spec.alias) {
                    return Ok(());
                }
                // Free the GPU: unload whatever Ollama holds.
                for other in self.providers()? {
                    if other.kind() == "ollama"
                        && let Ok(models) = other.loaded().await
                    {
                        for model in models {
                            let _ = other.unload(&model.name).await;
                        }
                    }
                }
                crate::runtime::start_llama_server(&config.url, &spec)
                    .await
                    .map_err(|e| AppError::Other(e.to_string()))?;
            }
            _ => {}
        }
        Ok(())
    }
}

impl Saraswati {
    /// Starts the managed Ollama if nothing answers at its address. Returns the PID when it was started now.
    pub async fn ensure_ollama(&self) -> Result<Option<u32>> {
        for config in self.settings.providers()? {
            if config.kind == "ollama" && config.managed {
                let options = crate::runtime::OllamaRuntime::load(&self.store);
                return crate::runtime::start_ollama(&config.url, &options)
                    .await
                    .map_err(|e| AppError::Other(e.to_string()));
            }
        }
        Ok(None)
    }
}

impl Saraswati {
    /// Connects the MCP servers from `mcp.json` (plus the bundled Sauron bridge) and registers their tools.
    pub async fn connect_mcp(&self) -> std::result::Result<Vec<crate::mcp::McpStatus>, String> {
        let (config, builtin) = crate::mcp::effective_config(&crate::paths::mcp_config_path())?;
        let tools = self.mcp.connect_all(&config, &builtin).await;
        self.add_tools(tools);
        Ok(self.mcp.status().await)
    }

    /// Drops every MCP connection and its tools, then connects again from the current `mcp.json`.
    pub async fn reconnect_mcp(&self) -> std::result::Result<Vec<crate::mcp::McpStatus>, String> {
        let sets: Vec<String> = self.tools().sets().into_iter().filter(|s| s.starts_with("mcp:")).collect();
        for set in sets {
            self.remove_tool_set(&set);
        }
        self.mcp.disconnect_all().await;
        self.connect_mcp().await
    }
}

/// A GGUF file to register as a model.
#[derive(Debug, Clone, Default)]
pub struct GgufRegistration {
    pub name: String,
    pub path: std::path::PathBuf,
    /// `llamacpp` runs the file in place with llama-server; `ollama` copies it into Ollama's store.
    pub provider: String,
    pub ctx: u32,
    pub label: Option<String>,
    pub origin: Option<String>,
    pub n_cpu_moe: Option<u32>,
    pub cpu_moe: bool,
    pub kv_cache: Option<String>,
    pub mmproj: Option<std::path::PathBuf>,
    /// Further llama-server flags (from the catalog, never from a request).
    pub extra_args: Vec<String>,
}

/// Model names become part of command lines and API paths, so they are kept simple.
pub fn valid_model_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
}

impl Saraswati {
    /// Registers a local GGUF file as a model and returns its saved settings.
    pub async fn register_gguf(&self, registration: GgufRegistration) -> Result<ModelSettings> {
        let GgufRegistration {
            name,
            path,
            provider,
            ctx,
            label,
            origin,
            n_cpu_moe,
            cpu_moe,
            kv_cache,
            mmproj,
            extra_args,
        } = registration;
        if !valid_model_name(&name) {
            return Err(AppError::Other(
                "a model name may contain letters, digits, dashes, underscores, dots and colons".into(),
            ));
        }
        if !path.is_file() {
            return Err(AppError::Other(format!("{} is not a file", path.display())));
        }
        let mut settings = ModelSettings {
            name: name.clone(),
            provider: provider.clone(),
            num_ctx: Some(ctx),
            label,
            origin: Some(origin.unwrap_or_else(|| format!("imported:{}", path.display()))),
            ..Default::default()
        };
        match provider.as_str() {
            "ollama" => {
                self.ensure_ollama().await?;
                let config = self
                    .settings
                    .providers()?
                    .into_iter()
                    .find(|p| p.kind == "ollama")
                    .ok_or_else(|| AppError::Other("no Ollama provider is configured".into()))?;
                settings.provider = config.name.clone();
                // Ollama does not quantize on import: the file is used as it is.
                self.provider(&config.name)?.import_gguf(&name, &path, None).await?;
            }
            "llamacpp" => {
                let spec = crate::runtime::LlamaServerSpec {
                    model_path: path.clone(),
                    alias: name.clone(),
                    ctx,
                    gpu_layers: None,
                    n_cpu_moe,
                    cpu_moe,
                    kv_cache_type: kv_cache,
                    mmproj,
                    extra_args,
                };
                let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                settings.notes = Some(serde_json::json!({ "llama_server": spec, "size_bytes": size }));
            }
            other => {
                return Err(AppError::Other(format!("unknown provider `{other}`: use ollama or llamacpp")));
            }
        }
        self.store.upsert_model(&settings)?;
        Ok(settings)
    }
}
