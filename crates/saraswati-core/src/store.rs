//! SQLite store: conversations, messages, audit log, settings, per-model defaults, benchmarks, jobs.
//!
//! One connection behind a mutex. Every operation is short and local, so async callers use it
//! directly without a blocking pool.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::now_ms;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("could not create the data folder: {0}")]
    Io(#[from] std::io::Error),
    #[error("stored value is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("not found: {0}")]
    NotFound(String),
}

pub type Result<T> = std::result::Result<T, StoreError>;

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS conversations (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  model TEXT,
  system_prompt TEXT,
  tool_set TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS messages (
  id TEXT PRIMARY KEY,
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  seq INTEGER NOT NULL,
  role TEXT NOT NULL,
  content TEXT NOT NULL,
  thinking TEXT,
  tool_calls TEXT,
  tool_call_id TEXT,
  tool_name TEXT,
  images TEXT,
  model TEXT,
  stats TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_by_conversation ON messages(conversation_id, seq);
CREATE TABLE IF NOT EXISTS audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts INTEGER NOT NULL,
  conversation_id TEXT,
  call_id TEXT,
  tool TEXT NOT NULL,
  arguments TEXT NOT NULL,
  tier TEXT NOT NULL,
  decision TEXT NOT NULL,
  decided_by TEXT NOT NULL,
  result_summary TEXT
);
CREATE INDEX IF NOT EXISTS audit_by_time ON audit(ts);
CREATE TABLE IF NOT EXISTS models (
  name TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  num_ctx INTEGER,
  think INTEGER,
  role TEXT,
  label TEXT,
  origin TEXT,
  notes TEXT,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS benchmarks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  model TEXT NOT NULL,
  provider TEXT NOT NULL,
  kind TEXT NOT NULL,
  num_ctx INTEGER,
  load_ms REAL,
  ttft_ms REAL,
  tokens_per_sec REAL,
  prompt_tokens_per_sec REAL,
  peak_vram_mib INTEGER,
  gpu_percent INTEGER,
  tool_passed INTEGER,
  tool_total INTEGER,
  details TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS benchmarks_by_model ON benchmarks(model, created_at);
CREATE TABLE IF NOT EXISTS jobs (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  status TEXT NOT NULL,
  config TEXT NOT NULL,
  pid INTEGER,
  log_path TEXT,
  result TEXT,
  created_at INTEGER NOT NULL,
  started_at INTEGER,
  finished_at INTEGER
);
CREATE TABLE IF NOT EXISTS generations (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL,
  model TEXT NOT NULL,
  prompt TEXT NOT NULL,
  params TEXT NOT NULL,
  status TEXT NOT NULL,
  progress TEXT,
  file TEXT,
  error TEXT,
  created_at INTEGER NOT NULL,
  started_at INTEGER,
  finished_at INTEGER,
  heartbeat_at INTEGER
);
CREATE INDEX IF NOT EXISTS generations_by_time ON generations(created_at);
"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    pub tool_set: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// One stored message. `role` is `system`, `user`, `assistant` or `tool`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct StoredMessage {
    pub id: String,
    pub conversation_id: String,
    pub seq: i64,
    pub role: String,
    pub content: String,
    pub thinking: Option<String>,
    /// Tool calls the assistant made in this message (JSON array), if any.
    pub tool_calls: Option<Value>,
    /// For `tool` messages: the call this answers.
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    /// Base64 images attached to a user message (JSON array of strings).
    pub images: Option<Value>,
    pub model: Option<String>,
    /// Per-reply stats: time to first token, tokens per second, context used.
    pub stats: Option<Value>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuditEntry {
    pub id: i64,
    pub ts: i64,
    pub conversation_id: Option<String>,
    pub call_id: Option<String>,
    pub tool: String,
    pub arguments: Value,
    /// `auto`, `ask` or `never`.
    pub tier: String,
    /// `allowed`, `denied`, `refused` (never tier), `timeout`, `invalid`.
    pub decision: String,
    /// `policy`, `user`, `always-allow`, `timeout`, `cli-flag`.
    pub decided_by: String,
    pub result_summary: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct NewAudit {
    pub conversation_id: Option<String>,
    pub call_id: Option<String>,
    pub tool: String,
    pub arguments: Value,
    pub tier: String,
    pub decision: String,
    pub decided_by: String,
    pub result_summary: Option<String>,
}

/// Per-model defaults and labels kept by Saraswati (the runtime owns the weights).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ModelSettings {
    pub name: String,
    pub provider: String,
    pub num_ctx: Option<u32>,
    pub think: Option<bool>,
    /// `fast`, `daily`, `strong`, `vision`, `finetune-base`, or none.
    pub role: Option<String>,
    /// `modified`, `fine-tuned`, or none. Shown everywhere the model is.
    pub label: Option<String>,
    /// Where it came from: `pulled`, `imported:<path>`, `lab:<job id>`.
    pub origin: Option<String>,
    pub notes: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Benchmark {
    #[serde(default)]
    pub id: i64,
    pub model: String,
    pub provider: String,
    /// `speed` (one row per context size) or `tools` (the ten-case test).
    pub kind: String,
    pub num_ctx: Option<u32>,
    pub load_ms: Option<f64>,
    pub ttft_ms: Option<f64>,
    pub tokens_per_sec: Option<f64>,
    pub prompt_tokens_per_sec: Option<f64>,
    pub peak_vram_mib: Option<u64>,
    /// Share of the loaded model that is on the GPU, 0 to 100.
    pub gpu_percent: Option<u32>,
    pub tool_passed: Option<u32>,
    pub tool_total: Option<u32>,
    pub details: Option<Value>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub id: String,
    /// `finetune` or `heretic`.
    pub kind: String,
    /// `queued`, `running`, `succeeded`, `failed`, `cancelled`, `interrupted`.
    pub status: String,
    pub config: Value,
    pub pid: Option<u32>,
    pub log_path: Option<String>,
    pub result: Option<Value>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

/// One picture or clip made in the Studio.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Generation {
    pub id: String,
    /// `image` or `video`.
    pub kind: String,
    /// The Studio model id it was made with.
    pub model: String,
    pub prompt: String,
    /// Size, steps, seed and the rest of what was asked for.
    pub params: Value,
    /// `queued`, `running`, `cancelling`, `succeeded`, `failed`, `cancelled`, `interrupted`.
    pub status: String,
    /// The latest reading from the runtime while it works: stage, step counts, elapsed time.
    pub progress: Option<Value>,
    /// File name inside the Studio folder, once there is one.
    pub file: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    /// Last time the process running it wrote to this row; a stale one means that process is gone.
    pub heartbeat_at: Option<i64>,
}

fn json_col(text: Option<String>) -> Option<Value> {
    text.and_then(|t| serde_json::from_str(&t).ok())
}

fn json_text(value: &Option<Value>) -> Option<String> {
    value.as_ref().map(|v| v.to_string())
}

impl Store {
    /// Opens (and creates) the database at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::init(Connection::open(path)?)
    }

    /// The default database in Saraswati's data folder.
    pub fn open_default() -> Result<Self> {
        Self::open(&crate::paths::db_path())
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A poisoned lock only means another thread panicked mid-call; the connection is still usable.
        self.conn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // --- settings ---------------------------------------------------------------------------

    pub fn get_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let text: Option<String> = self
            .lock()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        match text {
            Some(text) => Ok(Some(serde_json::from_str(&text)?)),
            None => Ok(None),
        }
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let text = serde_json::to_string(value)?;
        self.lock().execute(
            "INSERT INTO settings(key, value, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, text, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_setting(&self, key: &str) -> Result<()> {
        self.lock().execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    // --- conversations ----------------------------------------------------------------------

    pub fn create_conversation(
        &self,
        title: &str,
        model: Option<&str>,
        system_prompt: Option<&str>,
        tool_set: Option<&str>,
    ) -> Result<Conversation> {
        let now = now_ms();
        let conversation = Conversation {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.to_string(),
            model: model.map(str::to_string),
            system_prompt: system_prompt.map(str::to_string),
            tool_set: tool_set.map(str::to_string),
            created_at: now,
            updated_at: now,
        };
        self.lock().execute(
            "INSERT INTO conversations(id, title, model, system_prompt, tool_set, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                conversation.id,
                conversation.title,
                conversation.model,
                conversation.system_prompt,
                conversation.tool_set,
                now,
                now
            ],
        )?;
        Ok(conversation)
    }

    fn row_to_conversation(r: &rusqlite::Row<'_>) -> rusqlite::Result<Conversation> {
        Ok(Conversation {
            id: r.get(0)?,
            title: r.get(1)?,
            model: r.get(2)?,
            system_prompt: r.get(3)?,
            tool_set: r.get(4)?,
            created_at: r.get(5)?,
            updated_at: r.get(6)?,
        })
    }

    pub fn get_conversation(&self, id: &str) -> Result<Conversation> {
        self.lock()
            .query_row(
                "SELECT id, title, model, system_prompt, tool_set, created_at, updated_at
                 FROM conversations WHERE id = ?1",
                [id],
                Self::row_to_conversation,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("conversation {id}")))
    }

    /// Newest first. `search` matches the title or any message text.
    pub fn list_conversations(&self, search: Option<&str>) -> Result<Vec<Conversation>> {
        let conn = self.lock();
        let pattern = search.map(|s| format!("%{}%", s.replace('%', "\\%").replace('_', "\\_")));
        let mut statement = conn.prepare(
            "SELECT id, title, model, system_prompt, tool_set, created_at, updated_at
             FROM conversations c
             WHERE ?1 IS NULL
                OR c.title LIKE ?1 ESCAPE '\\'
                OR EXISTS (SELECT 1 FROM messages m WHERE m.conversation_id = c.id
                           AND m.role IN ('user', 'assistant') AND m.content LIKE ?1 ESCAPE '\\')
             ORDER BY updated_at DESC",
        )?;
        let rows = statement.query_map([pattern], Self::row_to_conversation)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn update_conversation(&self, conversation: &Conversation) -> Result<()> {
        let changed = self.lock().execute(
            "UPDATE conversations SET title = ?2, model = ?3, system_prompt = ?4, tool_set = ?5, updated_at = ?6
             WHERE id = ?1",
            params![
                conversation.id,
                conversation.title,
                conversation.model,
                conversation.system_prompt,
                conversation.tool_set,
                now_ms()
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound(format!("conversation {}", conversation.id)));
        }
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM conversations WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- messages ---------------------------------------------------------------------------

    /// Appends a message; `id`, `seq` and `created_at` are filled in and returned.
    pub fn append_message(&self, mut message: StoredMessage) -> Result<StoredMessage> {
        let conn = self.lock();
        let next: i64 = conn.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE conversation_id = ?1",
            [&message.conversation_id],
            |r| r.get(0),
        )?;
        message.seq = next;
        if message.id.is_empty() {
            message.id = uuid::Uuid::new_v4().to_string();
        }
        message.created_at = now_ms();
        conn.execute(
            "INSERT INTO messages(id, conversation_id, seq, role, content, thinking, tool_calls, tool_call_id,
                                  tool_name, images, model, stats, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                message.id,
                message.conversation_id,
                message.seq,
                message.role,
                message.content,
                message.thinking,
                json_text(&message.tool_calls),
                message.tool_call_id,
                message.tool_name,
                json_text(&message.images),
                message.model,
                json_text(&message.stats),
                message.created_at
            ],
        )?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![message.conversation_id, message.created_at],
        )?;
        Ok(message)
    }

    pub fn list_messages(&self, conversation_id: &str) -> Result<Vec<StoredMessage>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, conversation_id, seq, role, content, thinking, tool_calls, tool_call_id, tool_name,
                    images, model, stats, created_at
             FROM messages WHERE conversation_id = ?1 ORDER BY seq",
        )?;
        let rows = statement.query_map([conversation_id], |r| {
            Ok(StoredMessage {
                id: r.get(0)?,
                conversation_id: r.get(1)?,
                seq: r.get(2)?,
                role: r.get(3)?,
                content: r.get(4)?,
                thinking: r.get(5)?,
                tool_calls: json_col(r.get(6)?),
                tool_call_id: r.get(7)?,
                tool_name: r.get(8)?,
                images: json_col(r.get(9)?),
                model: r.get(10)?,
                stats: json_col(r.get(11)?),
                created_at: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Removes a message and everything after it (regenerate, edit-and-resend).
    pub fn truncate_from(&self, conversation_id: &str, seq: i64) -> Result<usize> {
        Ok(self.lock().execute(
            "DELETE FROM messages WHERE conversation_id = ?1 AND seq >= ?2",
            params![conversation_id, seq],
        )?)
    }

    // --- audit ------------------------------------------------------------------------------

    pub fn audit(&self, entry: NewAudit) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO audit(ts, conversation_id, call_id, tool, arguments, tier, decision, decided_by, result_summary)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                now_ms(),
                entry.conversation_id,
                entry.call_id,
                entry.tool,
                entry.arguments.to_string(),
                entry.tier,
                entry.decision,
                entry.decided_by,
                entry.result_summary
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn set_audit_result(&self, id: i64, summary: &str) -> Result<()> {
        self.lock().execute("UPDATE audit SET result_summary = ?2 WHERE id = ?1", params![id, summary])?;
        Ok(())
    }

    /// Newest first.
    pub fn list_audit(&self, limit: usize, conversation_id: Option<&str>) -> Result<Vec<AuditEntry>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, ts, conversation_id, call_id, tool, arguments, tier, decision, decided_by, result_summary
             FROM audit WHERE ?2 IS NULL OR conversation_id = ?2 ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64, conversation_id], |r| {
            let arguments: String = r.get(5)?;
            Ok(AuditEntry {
                id: r.get(0)?,
                ts: r.get(1)?,
                conversation_id: r.get(2)?,
                call_id: r.get(3)?,
                tool: r.get(4)?,
                arguments: serde_json::from_str(&arguments).unwrap_or(Value::String(arguments)),
                tier: r.get(6)?,
                decision: r.get(7)?,
                decided_by: r.get(8)?,
                result_summary: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // --- per-model settings -----------------------------------------------------------------

    pub fn upsert_model(&self, model: &ModelSettings) -> Result<()> {
        self.lock().execute(
            "INSERT INTO models(name, provider, num_ctx, think, role, label, origin, notes, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(name) DO UPDATE SET provider = excluded.provider, num_ctx = excluded.num_ctx,
               think = excluded.think, role = excluded.role, label = excluded.label, origin = excluded.origin,
               notes = excluded.notes, updated_at = excluded.updated_at",
            params![
                model.name,
                model.provider,
                model.num_ctx,
                model.think,
                model.role,
                model.label,
                model.origin,
                json_text(&model.notes),
                now_ms()
            ],
        )?;
        Ok(())
    }

    fn row_to_model(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelSettings> {
        Ok(ModelSettings {
            name: r.get(0)?,
            provider: r.get(1)?,
            num_ctx: r.get(2)?,
            think: r.get(3)?,
            role: r.get(4)?,
            label: r.get(5)?,
            origin: r.get(6)?,
            notes: json_col(r.get(7)?),
        })
    }

    pub fn get_model(&self, name: &str) -> Result<Option<ModelSettings>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT name, provider, num_ctx, think, role, label, origin, notes FROM models WHERE name = ?1",
                [name],
                Self::row_to_model,
            )
            .optional()?)
    }

    pub fn list_models(&self) -> Result<Vec<ModelSettings>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT name, provider, num_ctx, think, role, label, origin, notes FROM models ORDER BY name",
        )?;
        let rows = statement.query_map([], Self::row_to_model)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn delete_model(&self, name: &str) -> Result<()> {
        self.lock().execute("DELETE FROM models WHERE name = ?1", [name])?;
        Ok(())
    }

    // --- benchmarks -------------------------------------------------------------------------

    pub fn add_benchmark(&self, b: &Benchmark) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO benchmarks(model, provider, kind, num_ctx, load_ms, ttft_ms, tokens_per_sec,
                                    prompt_tokens_per_sec, peak_vram_mib, gpu_percent, tool_passed, tool_total,
                                    details, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                b.model,
                b.provider,
                b.kind,
                b.num_ctx,
                b.load_ms,
                b.ttft_ms,
                b.tokens_per_sec,
                b.prompt_tokens_per_sec,
                b.peak_vram_mib.map(|v| v as i64),
                b.gpu_percent,
                b.tool_passed,
                b.tool_total,
                json_text(&b.details),
                now_ms()
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Newest first; all models when `model` is `None`.
    pub fn list_benchmarks(&self, model: Option<&str>) -> Result<Vec<Benchmark>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, model, provider, kind, num_ctx, load_ms, ttft_ms, tokens_per_sec, prompt_tokens_per_sec,
                    peak_vram_mib, gpu_percent, tool_passed, tool_total, details, created_at
             FROM benchmarks WHERE ?1 IS NULL OR model = ?1 ORDER BY id DESC",
        )?;
        let rows = statement.query_map([model], |r| {
            Ok(Benchmark {
                id: r.get(0)?,
                model: r.get(1)?,
                provider: r.get(2)?,
                kind: r.get(3)?,
                num_ctx: r.get(4)?,
                load_ms: r.get(5)?,
                ttft_ms: r.get(6)?,
                tokens_per_sec: r.get(7)?,
                prompt_tokens_per_sec: r.get(8)?,
                peak_vram_mib: r.get::<_, Option<i64>>(9)?.map(|v| v as u64),
                gpu_percent: r.get(10)?,
                tool_passed: r.get(11)?,
                tool_total: r.get(12)?,
                details: json_col(r.get(13)?),
                created_at: r.get(14)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // --- jobs -------------------------------------------------------------------------------

    pub fn create_job(&self, kind: &str, config: &Value) -> Result<Job> {
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            kind: kind.to_string(),
            status: "queued".into(),
            config: config.clone(),
            pid: None,
            log_path: None,
            result: None,
            created_at: now_ms(),
            started_at: None,
            finished_at: None,
        };
        self.lock().execute(
            "INSERT INTO jobs(id, kind, status, config, created_at) VALUES(?1, ?2, ?3, ?4, ?5)",
            params![job.id, job.kind, job.status, job.config.to_string(), job.created_at],
        )?;
        Ok(job)
    }

    /// Creates a job only if no other job is queued or running. One statement, so two
    /// processes starting a job at the same moment cannot both succeed.
    pub fn create_job_if_idle(&self, kind: &str, config: &Value) -> Result<Option<Job>> {
        let job = Job {
            id: uuid::Uuid::new_v4().to_string(),
            kind: kind.to_string(),
            status: "queued".into(),
            config: config.clone(),
            pid: None,
            log_path: None,
            result: None,
            created_at: now_ms(),
            started_at: None,
            finished_at: None,
        };
        let created = self.lock().execute(
            "INSERT INTO jobs(id, kind, status, config, created_at)
             SELECT ?1, ?2, ?3, ?4, ?5
             WHERE NOT EXISTS (SELECT 1 FROM jobs WHERE status IN ('queued', 'running'))",
            params![job.id, job.kind, job.status, job.config.to_string(), job.created_at],
        )?;
        Ok((created == 1).then_some(job))
    }

    /// `queued` -> `running`. False if the job is no longer queued (cancelled, or already over).
    pub fn mark_job_running(&self, id: &str, pid: u32, log_path: &str, started_at: i64) -> Result<bool> {
        let changed = self.lock().execute(
            "UPDATE jobs SET status = 'running', pid = ?2, log_path = ?3, started_at = ?4
             WHERE id = ?1 AND status = 'queued'",
            params![id, pid, log_path, started_at],
        )?;
        if changed == 0 {
            // Still worth recording where the log is, whatever the status became.
            self.lock().execute(
                "UPDATE jobs SET pid = ?2, log_path = ?3, started_at = COALESCE(started_at, ?4) WHERE id = ?1",
                params![id, pid, log_path, started_at],
            )?;
        }
        Ok(changed == 1)
    }

    /// Progress and details. Never touches the status.
    pub fn set_job_result(&self, id: &str, result: &Value) -> Result<()> {
        self.lock().execute("UPDATE jobs SET result = ?2 WHERE id = ?1", params![id, result.to_string()])?;
        Ok(())
    }

    /// Ends a job that is still queued or running. False if it had already ended.
    pub fn finish_job(&self, id: &str, status: &str, result: &Value, finished_at: i64) -> Result<bool> {
        let changed = self.lock().execute(
            "UPDATE jobs SET status = ?2, result = ?3, finished_at = ?4
             WHERE id = ?1 AND status IN ('queued', 'running')",
            params![id, status, result.to_string(), finished_at],
        )?;
        Ok(changed == 1)
    }

    /// Marks a job that is still queued or running as cancelled, keeping its result.
    pub fn cancel_job(&self, id: &str, finished_at: i64) -> Result<bool> {
        let changed = self.lock().execute(
            "UPDATE jobs SET status = 'cancelled', finished_at = ?2
             WHERE id = ?1 AND status IN ('queued', 'running')",
            params![id, finished_at],
        )?;
        Ok(changed == 1)
    }

    pub fn update_job(&self, job: &Job) -> Result<()> {
        self.lock().execute(
            "UPDATE jobs SET status = ?2, pid = ?3, log_path = ?4, result = ?5, started_at = ?6, finished_at = ?7
             WHERE id = ?1",
            params![
                job.id,
                job.status,
                job.pid,
                job.log_path,
                json_text(&job.result),
                job.started_at,
                job.finished_at
            ],
        )?;
        Ok(())
    }

    fn row_to_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
        let config: String = r.get(3)?;
        Ok(Job {
            id: r.get(0)?,
            kind: r.get(1)?,
            status: r.get(2)?,
            config: serde_json::from_str(&config).unwrap_or(Value::Null),
            pid: r.get(4)?,
            log_path: r.get(5)?,
            result: json_col(r.get(6)?),
            created_at: r.get(7)?,
            started_at: r.get(8)?,
            finished_at: r.get(9)?,
        })
    }

    pub fn get_job(&self, id: &str) -> Result<Job> {
        self.lock()
            .query_row(
                "SELECT id, kind, status, config, pid, log_path, result, created_at, started_at, finished_at
                 FROM jobs WHERE id = ?1",
                [id],
                Self::row_to_job,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("job {id}")))
    }

    pub fn delete_job(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM jobs WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_jobs(&self) -> Result<Vec<Job>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, kind, status, config, pid, log_path, result, created_at, started_at, finished_at
             FROM jobs ORDER BY created_at DESC",
        )?;
        let rows = statement.query_map([], Self::row_to_job)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // --- generations (the Studio) -----------------------------------------------------------

    const GENERATION_COLUMNS: &str = "id, kind, model, prompt, params, status, progress, file, error, created_at, started_at, finished_at, heartbeat_at";

    /// Records a new generation only if none is queued, running or being cancelled: the GPU
    /// makes one picture or clip at a time. One statement, so two starts cannot both succeed.
    pub fn create_generation_if_idle(
        &self,
        kind: &str,
        model: &str,
        prompt: &str,
        params: &Value,
    ) -> Result<Option<Generation>> {
        let generation = Generation {
            id: uuid::Uuid::new_v4().to_string(),
            kind: kind.to_string(),
            model: model.to_string(),
            prompt: prompt.to_string(),
            params: params.clone(),
            status: "queued".into(),
            progress: None,
            file: None,
            error: None,
            created_at: now_ms(),
            started_at: None,
            finished_at: None,
            heartbeat_at: Some(now_ms()),
        };
        let created = self.lock().execute(
            "INSERT INTO generations(id, kind, model, prompt, params, status, created_at, heartbeat_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7
             WHERE NOT EXISTS (SELECT 1 FROM generations WHERE status IN ('queued', 'running', 'cancelling'))",
            params![
                generation.id,
                generation.kind,
                generation.model,
                generation.prompt,
                generation.params.to_string(),
                generation.status,
                generation.created_at
            ],
        )?;
        Ok((created == 1).then_some(generation))
    }

    /// `queued` -> `running`. False if it was cancelled before it began.
    pub fn mark_generation_running(&self, id: &str) -> Result<bool> {
        let now = now_ms();
        let changed = self.lock().execute(
            "UPDATE generations SET status = 'running', started_at = ?2, heartbeat_at = ?2
             WHERE id = ?1 AND status = 'queued'",
            params![id, now],
        )?;
        Ok(changed == 1)
    }

    /// Progress from the runtime, and proof that the process running it is alive. Never the status.
    pub fn touch_generation(&self, id: &str, progress: Option<&Value>) -> Result<()> {
        match progress {
            Some(progress) => self.lock().execute(
                "UPDATE generations SET progress = ?2, heartbeat_at = ?3 WHERE id = ?1",
                params![id, progress.to_string(), now_ms()],
            )?,
            None => self
                .lock()
                .execute("UPDATE generations SET heartbeat_at = ?2 WHERE id = ?1", params![id, now_ms()])?,
        };
        Ok(())
    }

    /// Asks the process running a generation to stop it. False if it is not active any more.
    pub fn request_generation_cancel(&self, id: &str) -> Result<bool> {
        let changed = self.lock().execute(
            "UPDATE generations SET status = 'cancelling' WHERE id = ?1 AND status IN ('queued', 'running')",
            params![id],
        )?;
        Ok(changed == 1)
    }

    /// Ends a generation that has not ended yet. False if it already had.
    pub fn finish_generation(
        &self,
        id: &str,
        status: &str,
        file: Option<&str>,
        error: Option<&str>,
    ) -> Result<bool> {
        let changed = self.lock().execute(
            "UPDATE generations SET status = ?2, file = ?3, error = ?4, finished_at = ?5
             WHERE id = ?1 AND status IN ('queued', 'running', 'cancelling')",
            params![id, status, file, error, now_ms()],
        )?;
        Ok(changed == 1)
    }

    fn row_to_generation(r: &rusqlite::Row<'_>) -> rusqlite::Result<Generation> {
        let params: String = r.get(4)?;
        Ok(Generation {
            id: r.get(0)?,
            kind: r.get(1)?,
            model: r.get(2)?,
            prompt: r.get(3)?,
            params: serde_json::from_str(&params).unwrap_or(Value::Null),
            status: r.get(5)?,
            progress: json_col(r.get(6)?),
            file: r.get(7)?,
            error: r.get(8)?,
            created_at: r.get(9)?,
            started_at: r.get(10)?,
            finished_at: r.get(11)?,
            heartbeat_at: r.get(12)?,
        })
    }

    pub fn get_generation(&self, id: &str) -> Result<Generation> {
        self.lock()
            .query_row(
                &format!("SELECT {} FROM generations WHERE id = ?1", Self::GENERATION_COLUMNS),
                [id],
                Self::row_to_generation,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(format!("generation {id}")))
    }

    /// Newest first.
    pub fn list_generations(&self, limit: usize) -> Result<Vec<Generation>> {
        let conn = self.lock();
        let mut statement = conn.prepare(&format!(
            "SELECT {} FROM generations ORDER BY created_at DESC LIMIT ?1",
            Self::GENERATION_COLUMNS
        ))?;
        let rows = statement.query_map([limit as i64], Self::row_to_generation)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Moves a generation's last sign of life into the past, to test what happens when its runner is gone.
    #[cfg(test)]
    pub(crate) fn set_generation_heartbeat_for_test(&self, id: &str, at: i64) {
        let _ =
            self.lock().execute("UPDATE generations SET heartbeat_at = ?2 WHERE id = ?1", params![id, at]);
    }

    pub fn delete_generation(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM generations WHERE id = ?1", params![id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_round_trip() {
        let store = Store::in_memory().unwrap();
        assert_eq!(store.get_setting::<String>("missing").unwrap(), None);
        store.set_setting("default_model", &"small:latest").unwrap();
        store.set_setting("default_model", &"other:latest").unwrap();
        assert_eq!(store.get_setting::<String>("default_model").unwrap().as_deref(), Some("other:latest"));
        store.delete_setting("default_model").unwrap();
        assert_eq!(store.get_setting::<String>("default_model").unwrap(), None);
    }

    #[test]
    fn conversations_and_messages() {
        let store = Store::in_memory().unwrap();
        let c = store.create_conversation("First", Some("m"), None, None).unwrap();
        let user = store
            .append_message(StoredMessage {
                conversation_id: c.id.clone(),
                role: "user".into(),
                content: "the code word is heron".into(),
                ..Default::default()
            })
            .unwrap();
        let assistant = store
            .append_message(StoredMessage {
                conversation_id: c.id.clone(),
                role: "assistant".into(),
                content: "noted".into(),
                tool_calls: Some(json!([{"id": "1", "name": "read_file", "arguments": {"path": "a"}}])),
                ..Default::default()
            })
            .unwrap();
        assert_eq!((user.seq, assistant.seq), (1, 2));
        let messages = store.list_messages(&c.id).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].tool_calls.as_ref().unwrap()[0]["name"], "read_file");

        assert_eq!(store.list_conversations(Some("heron")).unwrap().len(), 1);
        assert_eq!(store.list_conversations(Some("100%")).unwrap().len(), 0);

        assert_eq!(store.truncate_from(&c.id, 2).unwrap(), 1);
        assert_eq!(store.list_messages(&c.id).unwrap().len(), 1);

        let mut renamed = store.get_conversation(&c.id).unwrap();
        renamed.title = "Renamed".into();
        store.update_conversation(&renamed).unwrap();
        assert_eq!(store.get_conversation(&c.id).unwrap().title, "Renamed");

        store.delete_conversation(&c.id).unwrap();
        assert!(store.list_messages(&c.id).unwrap().is_empty(), "messages go with their conversation");
        assert!(matches!(store.get_conversation(&c.id), Err(StoreError::NotFound(_))));
    }

    #[test]
    fn audit_log_keeps_order_and_results() {
        let store = Store::in_memory().unwrap();
        let first = store
            .audit(NewAudit {
                tool: "read_file".into(),
                arguments: json!({"path": "notes.txt"}),
                tier: "auto".into(),
                decision: "allowed".into(),
                decided_by: "policy".into(),
                ..Default::default()
            })
            .unwrap();
        store.set_audit_result(first, "12 bytes").unwrap();
        store
            .audit(NewAudit {
                conversation_id: Some("c1".into()),
                tool: "run_command".into(),
                arguments: json!({"command": "sudo ls"}),
                tier: "never".into(),
                decision: "refused".into(),
                decided_by: "policy".into(),
                ..Default::default()
            })
            .unwrap();
        let all = store.list_audit(10, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].tool, "run_command", "newest first");
        assert_eq!(all[1].result_summary.as_deref(), Some("12 bytes"));
        assert_eq!(store.list_audit(10, Some("c1")).unwrap().len(), 1);
    }

    #[test]
    fn models_benchmarks_jobs() {
        let store = Store::in_memory().unwrap();
        let model = ModelSettings {
            name: "tiny:latest".into(),
            provider: "ollama".into(),
            num_ctx: Some(8192),
            think: Some(false),
            role: Some("fast".into()),
            ..Default::default()
        };
        store.upsert_model(&model).unwrap();
        store.upsert_model(&ModelSettings { num_ctx: Some(16384), ..model.clone() }).unwrap();
        assert_eq!(store.get_model("tiny:latest").unwrap().unwrap().num_ctx, Some(16384));
        assert_eq!(store.list_models().unwrap().len(), 1);

        store
            .add_benchmark(&Benchmark {
                model: "tiny:latest".into(),
                provider: "ollama".into(),
                kind: "speed".into(),
                num_ctx: Some(8192),
                tokens_per_sec: Some(101.5),
                peak_vram_mib: Some(3200),
                ..Default::default()
            })
            .unwrap();
        let rows = store.list_benchmarks(Some("tiny:latest")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].peak_vram_mib, Some(3200));
        assert!(store.list_benchmarks(Some("other")).unwrap().is_empty());

        let mut job = store.create_job("finetune", &json!({"base": "x"})).unwrap();
        job.status = "running".into();
        job.pid = Some(4242);
        store.update_job(&job).unwrap();
        assert_eq!(store.get_job(&job.id).unwrap().pid, Some(4242));
        assert_eq!(store.list_jobs().unwrap().len(), 1);
    }

    #[test]
    fn one_generation_at_a_time_and_endings_do_not_overwrite_each_other() {
        let store = Store::in_memory().unwrap();
        let first = store
            .create_generation_if_idle("image", "z-image-turbo", "a lotus", &json!({"width": 1024}))
            .unwrap()
            .expect("nothing else is running");
        assert!(
            store.create_generation_if_idle("video", "fastwan", "a river", &json!({})).unwrap().is_none()
        );
        assert!(store.mark_generation_running(&first.id).unwrap());
        store
            .touch_generation(&first.id, Some(&json!({"stage": "sampling", "completed": 3, "total": 8})))
            .unwrap();
        let running = store.get_generation(&first.id).unwrap();
        assert_eq!(running.status, "running");
        assert_eq!(running.progress.unwrap()["completed"], 3);
        assert!(store.request_generation_cancel(&first.id).unwrap());
        assert!(
            store.create_generation_if_idle("image", "m", "p", &json!({})).unwrap().is_none(),
            "still stopping"
        );
        assert!(store.finish_generation(&first.id, "cancelled", None, None).unwrap());
        assert!(
            !store.finish_generation(&first.id, "succeeded", Some("x.png"), None).unwrap(),
            "already over"
        );
        assert_eq!(store.get_generation(&first.id).unwrap().status, "cancelled");
        let second = store.create_generation_if_idle("image", "m", "p", &json!({})).unwrap().unwrap();
        assert!(store.finish_generation(&second.id, "succeeded", Some("b.png"), None).unwrap());
        let listed = store.list_generations(10).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed.iter().find(|g| g.id == second.id).unwrap().file.as_deref(), Some("b.png"));
        store.delete_generation(&second.id).unwrap();
        assert!(matches!(store.get_generation(&second.id), Err(StoreError::NotFound(_))));
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let dir = std::env::temp_dir().join(format!("saraswati-store-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("saraswati.db");
        let id = {
            let store = Store::open(&path).unwrap();
            store.create_conversation("Persist", None, None, None).unwrap().id
        };
        let store = Store::open(&path).unwrap();
        assert_eq!(store.get_conversation(&id).unwrap().title, "Persist");
        drop(store);
        let _ = std::fs::remove_dir_all(dir);
    }
}
