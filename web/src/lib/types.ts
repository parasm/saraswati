// Shapes of the HTTP API, mirrored from the server's routes.rs and the core crate it serialises.

export type Fit = 'gpu' | 'ram_offload' | 'wont_fit';
export type Tier = 'auto' | 'ask' | 'never';

export interface FitReport {
  fit: Fit;
  label: string;
  need_gb: number;
  usable_vram_gb: number;
  ctx: number;
  explanation: string;
}

export interface Budget {
  vram_total_gb: number;
  vram_free_gb: number;
  vram_budget_gb: number;
  ram_total_gb: number;
  ram_available_gb: number;
}

export interface LoadedModel {
  name: string;
  provider: string;
  size_bytes: number | null;
  size_vram_bytes: number | null;
  context_length: number | null;
  expires_at: string | null;
  gpu_percent: number | null;
}

export interface ModelBenchmark {
  tokens_per_sec: number | null;
  ttft_ms: number | null;
  load_ms: number | null;
  num_ctx: number | null;
  peak_vram_mib: number | null;
  gpu_percent: number | null;
  tool_passed: number | null;
  tool_total: number | null;
  when: number | null;
}

export interface InstalledModel {
  name: string;
  provider: string;
  title: string | null;
  size_bytes: number | null;
  parameter_size: string | null;
  quantization: string | null;
  family: string | null;
  num_ctx: number | null;
  think: boolean | null;
  role: string | null;
  label: string | null;
  origin: string | null;
  /** A warning from the catalog: the model is large or slow for this machine. */
  caveat?: string | null;
  capabilities: string[] | null;
  max_context: number | null;
  thinking_optional: boolean | null;
  license: string | null;
  /** For a model the Lab made: where it came from and the numbers reported for it. */
  lab?: {
    kind: 'fine-tuned' | 'modified';
    base: string | null;
    licence: string | null;
    method: string | null;
    preset: string | null;
    job: string | null;
    adapter: string | null;
    summary: string[];
  } | null;
  vision: boolean;
  tools: boolean;
  default: boolean;
  loaded: boolean;
  gpu_percent: number | null;
  fit: FitReport;
  benchmark: ModelBenchmark;
}

export interface CatalogEntry {
  name: string;
  title: string;
  provider: string;
  role: string;
  quant: string;
  file_gb: number;
  kv_gb_per_32k: number;
  default_ctx: number;
  license: string;
  vision: boolean;
  tools: boolean;
  moe: boolean;
  notes: string;
  hf_repo?: string;
  hf_file?: string;
  /** Everything that is downloaded, when that is more than what is held in memory (`file_gb`). */
  download_gb?: number;
  /** A warning: the model is large or slow for this machine, and what to expect. */
  caveat?: string;
}

export interface Recommended {
  entry: CatalogEntry;
  fit: FitReport;
  installed: boolean;
}

export interface ModelsResponse {
  installed: InstalledModel[];
  recommended: Recommended[];
  budget: Budget;
  default_model: string | null;
  runtime_reachable: boolean;
}

export interface ProviderStatus {
  name: string;
  kind: string;
  url: string;
  managed: boolean;
  reachable: boolean;
  version: string | null;
  error: string | null;
}

export interface UiSettings {
  theme: 'dark' | 'light';
  scale: number;
}

export interface StatusResponse {
  version: string;
  providers: ProviderStatus[];
  default_model: string | null;
  budget: Budget;
  loaded: LoadedModel[];
  ui: UiSettings;
}

export interface Conversation {
  id: string;
  title: string;
  model: string | null;
  system_prompt: string | null;
  tool_set: string | null;
  created_at: number;
  updated_at: number;
}

export interface ReplyStats {
  prompt_tokens?: number | null;
  completion_tokens?: number | null;
  load_ms?: number | null;
  prompt_eval_ms?: number | null;
  eval_ms?: number | null;
  total_ms?: number | null;
  ttft_ms?: number | null;
  done_reason?: string | null;
  tokens_per_sec?: number | null;
  context_used?: number | null;
  context_limit?: number | null;
  cancelled?: boolean;
}

export interface StoredToolCall {
  id: string;
  name: string;
  arguments: unknown;
}

export interface StoredMessage {
  id: string;
  conversation_id: string;
  seq: number;
  role: 'system' | 'user' | 'assistant' | 'tool';
  content: string;
  thinking: string | null;
  tool_calls: StoredToolCall[] | null;
  tool_call_id: string | null;
  tool_name: string | null;
  images: string[] | null;
  model: string | null;
  stats: ReplyStats | null;
  created_at: number;
}

/** A tool call that is waiting for a person to allow or deny it. Times are ms since the epoch. */
export interface PendingApproval {
  call_id: string;
  conversation_id: string;
  tool: string;
  arguments: unknown;
  reason: string;
  requested_at: number;
  expires_at: number;
}

export interface ConversationDetail {
  conversation: Conversation;
  messages: StoredMessage[];
  running: boolean;
  pending_approvals?: PendingApproval[];
}

export type AgentEvent =
  | { type: 'start'; conversation_id: string; model: string; provider: string; num_ctx: number; tools: string[] }
  | {
      type: 'context_trimmed';
      dropped_messages: number;
      shortened_results: number;
      estimated_tokens: number;
      num_ctx: number;
    }
  | { type: 'thinking'; text: string }
  | { type: 'content'; text: string }
  | {
      type: 'tool_request';
      call_id: string;
      tool: string;
      arguments: unknown;
      tier: Tier;
      reason: string;
      needs_approval: boolean;
    }
  | { type: 'tool_running'; call_id: string; tool: string }
  | { type: 'tool_result'; call_id: string; tool: string; ok: boolean; summary: string; content: string }
  | { type: 'tool_denied'; call_id: string; tool: string; decision: string; decided_by: string; reason: string }
  | {
      type: 'reply';
      message_id: string;
      stats: ReplyStats;
      tokens_per_sec?: number | null;
      context_used?: number;
      context_limit?: number;
    }
  | { type: 'error'; message: string }
  | { type: 'done'; steps: number; context_used: number; context_limit: number; cancelled: boolean };

export interface AuditEntry {
  id: number;
  ts: number;
  conversation_id: string | null;
  call_id: string | null;
  tool: string;
  arguments: unknown;
  tier: string;
  decision: string;
  decided_by: string;
  result_summary: string | null;
}

export interface ToolInfo {
  name: string;
  description: string;
  parameters: unknown;
  set: string;
  tier: Tier;
  always_allow: boolean;
  /** False for tools that must ask every time. Absent on older servers, which means true. */
  always_allow_eligible?: boolean;
  /** Single actions of this tool that are always allowed, for example `sauron:reload`. */
  always_allow_actions?: string[];
  source: 'builtin' | 'mcp' | 'sauron';
}

export interface Policy {
  read_roots: string[];
  write_roots: string[];
  always_allow: string[];
  approval_timeout_secs: number;
  /** Program names run_command may start. Absent on older servers. */
  allowed_programs?: string[];
}

export interface McpStatus {
  name: string;
  transport: string;
  connected: boolean;
  error: string | null;
  tools: string[];
  builtin: boolean;
}

export interface ToolsResponse {
  tools: ToolInfo[];
  sets: string[];
  default_sets: string;
  policy: Policy;
  max_steps: number;
  mcp: McpStatus[];
  never: string[];
}

export interface ProviderConfig {
  name: string;
  kind: string;
  url: string;
  api_key?: string;
  managed: boolean;
}

export interface Preset {
  name: string;
  prompt: string;
}

export interface OllamaRuntime {
  kv_cache_type: string | null;
  keep_alive: string;
  models_dir: string | null;
}

export interface SettingsResponse {
  providers: ProviderConfig[];
  server: {
    port: number;
    remote_access: boolean;
    tailscale_address: string | null;
    /** The saved switch for answering on the home network. Absent on older servers. */
    lan_access?: boolean;
    /** This computer's address on the home network, if it has one. */
    lan_address?: string | null;
    /** True when this running server is really listening on that address. */
    lan_listening?: boolean;
  };
  ui: UiSettings;
  presets: Preset[];
  max_steps: number;
  runtime: { ollama: OllamaRuntime };
  paths: Record<string, string | null>;
  version: string;
  restart_needed?: boolean;
}

export interface GpuInfo {
  index: number;
  name: string;
  vendor: string;
  source: string;
  driver_version: string | null;
  cuda_version: string | null;
  compute_capability: string | null;
  vram_total_bytes: number | null;
  vram_used_bytes: number | null;
  vram_free_bytes: number | null;
  utilization_percent: number | null;
  temperature_c: number | null;
  power_watts: number | null;
}

export interface GpuProcess {
  gpu_index: number;
  pid: number;
  name: string;
  kind: string;
  used_bytes: number | null;
}

export interface MachineReport {
  collected_at: number;
  os: { name: string; version: string; kernel: string; arch: string; graphical: boolean; session: string };
  cpu: {
    model: string;
    vendor: string;
    physical_cores: number | null;
    logical_cores: number;
    frequency_mhz: number | null;
    avx2: boolean;
    avx512: boolean;
  };
  memory: {
    total_bytes: number;
    used_bytes: number;
    available_bytes: number;
    modules: {
      capacity_bytes: number | null;
      configured_speed: number | null;
      reported_speed: number | null;
      part_number: string | null;
    }[];
  };
  gpus: GpuInfo[];
  gpu_processes: GpuProcess[];
  disks: {
    name: string;
    mount: string;
    file_system: string;
    kind: string;
    total_bytes: number;
    free_bytes: number;
    removable: boolean;
    holds_models: boolean;
  }[];
  physical_disks: { name: string; bus: string | null; media: string | null; size_bytes: number | null }[];
  warnings: string[];
}

export interface MachineLive {
  gpus: GpuInfo[];
  gpu_processes: GpuProcess[];
  ram: { total_bytes: number; available_bytes: number };
  cpu_percent: number;
  loaded: LoadedModel[];
  budget: Budget;
}

export type PullEvent =
  | { type: 'progress'; status: string; total: number | null; completed: number | null }
  | { type: 'done'; name: string }
  | { type: 'cancelled' }
  | { type: 'error'; message: string };

export type BenchEvent =
  | { type: 'progress'; step: string }
  | { type: 'done'; report: { tools_passed: number; tools_total: number } }
  | { type: 'error'; message: string };

// --- Hugging Face (download only) -----------------------------------------------------------------

export interface HfModel {
  id: string;
  downloads: number;
  likes: number;
  pipeline_tag: string | null;
  tags: string[];
  gated: boolean;
  license: string | null;
  context_length: number | null;
  last_modified: string | null;
}

export interface HfSearchResponse {
  models: HfModel[];
  token_set?: boolean;
}

export interface HfFile {
  path: string;
  size_bytes: number;
  sha256: string | null;
  quant: string | null;
  /** A vision projector: used next to a model file, not a model on its own. */
  is_projector: boolean;
  /** One piece of a model split over several files. */
  split_part: boolean;
}

export interface HfFileRow {
  file: HfFile;
  fit: FitReport;
  downloaded: boolean;
}

export interface HfFilesResponse {
  model: HfModel;
  files: HfFileRow[];
  budget: Budget;
  folder: string;
}

export type HfPullEvent =
  | { type: 'progress'; file: string; status: string; completed: number; total: number; bytes_per_sec: number }
  | { type: 'done'; name: string; path: string }
  | { type: 'error'; message: string }
  | { type: 'cancelled' };

export interface HfTokenStatus {
  set: boolean;
  source: 'environment' | 'file' | null;
}

/** GET /api/remote/link: how another device on the home network reaches this server. */
export interface RemoteLink {
  local: string;
  /** The full address for other devices, token included; null when not listening. */
  lan: string | null;
  /** An SVG document (black on white) of a QR code for `lan`. */
  lan_qr_svg: string | null;
  lan_enabled: boolean;
  lan_listening: boolean;
  lan_address: string | null;
  port: number;
}
