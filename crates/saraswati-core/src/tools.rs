//! Built-in tools and the registry the agent draws from.
//!
//! Every tool classifies a call (Auto, Ask or Never) through the permission layer before it can
//! run, and re-resolves paths when it runs. What a tool returns is data for the model, never
//! instructions; the agent wraps it accordingly.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::permissions::{Guard, Shell, Tier, Verdict};
use crate::providers::{Provider, ToolSpec};

/// What a tool hands back.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutput {
    /// Text for the model.
    pub content: String,
    /// One line for the audit log and the tool card.
    pub summary: String,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>, summary: impl Into<String>) -> Self {
        Self { content: content.into(), summary: summary.into(), is_error: false }
    }

    pub fn error(message: impl Into<String>) -> Self {
        let message = message.into();
        Self { content: format!("Error: {message}"), summary: format!("error: {message}"), is_error: true }
    }
}

pub struct ToolContext {
    pub guard: Arc<Guard>,
    pub cancel: CancellationToken,
    /// For `system_status`: the runtimes whose loaded models are reported.
    pub providers: Vec<Arc<dyn Provider>>,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;
    /// The set this tool belongs to (`files`, `shell`, `web`, `system`, `mcp:<server>`).
    fn set(&self) -> String;
    /// Decides the tier for this exact call. Must not have side effects.
    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict;
    /// May a person mark this tool "always allow"? Not for tools whose calls differ too much to
    /// approve in advance (running programs, writing files, opening things, fetching pages).
    fn always_allow_eligible(&self) -> bool {
        true
    }
    /// What an "always allow" mark covers. Usually the tool; for tools that take an action id
    /// (the Sauron bridge) it is the tool plus that id, so one mark never covers every action.
    fn approval_key(&self, _arguments: &Value) -> String {
        self.spec().name
    }
    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput;
}

#[derive(Default, Clone)]
pub struct ToolRegistry {
    tools: Vec<Arc<dyn Tool>>,
}

impl ToolRegistry {
    /// The built-in tools from the brief.
    pub fn builtin() -> Self {
        let mut registry = Self::default();
        registry.add(Arc::new(ReadFile));
        registry.add(Arc::new(ListDir));
        registry.add(Arc::new(SearchFiles));
        registry.add(Arc::new(WriteFile));
        registry.add(Arc::new(RunCommand));
        registry.add(Arc::new(OpenTarget));
        registry.add(Arc::new(WebFetch));
        registry.add(Arc::new(SystemStatus));
        registry.add(Arc::new(crate::apps::ListApps));
        registry.add(Arc::new(crate::apps::LaunchApp));
        registry
    }

    pub fn add(&mut self, tool: Arc<dyn Tool>) {
        let name = tool.spec().name;
        self.tools.retain(|t| t.spec().name != name);
        self.tools.push(tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.iter().find(|t| t.spec().name == name).cloned()
    }

    pub fn all(&self) -> &[Arc<dyn Tool>] {
        &self.tools
    }

    /// Set names present, in first-seen order.
    pub fn sets(&self) -> Vec<String> {
        let mut sets: Vec<String> = Vec::new();
        for tool in &self.tools {
            let set = tool.set();
            if !sets.contains(&set) {
                sets.push(set);
            }
        }
        sets
    }

    /// The tools of the named sets (comma-separated, for example `files,system`). `all` means every set.
    pub fn select(&self, sets: &str) -> Vec<Arc<dyn Tool>> {
        let wanted: Vec<&str> = sets.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        if wanted.is_empty() || wanted == ["none"] {
            return Vec::new();
        }
        self.tools
            .iter()
            .filter(|t| {
                let set = t.set();
                wanted.iter().any(|w| *w == "all" || *w == set || (*w == "mcp" && set.starts_with("mcp:")))
            })
            .cloned()
            .collect()
    }
}

fn arg_str<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn truncate(text: &str, max_chars: usize) -> (String, bool) {
    if text.chars().count() <= max_chars {
        return (text.to_string(), false);
    }
    let cut: String = text.chars().take(max_chars).collect();
    (cut, true)
}

// --- read_file --------------------------------------------------------------------------------

struct ReadFile;

const READ_LIMIT_BYTES: usize = 64 * 1024;

#[async_trait]
impl Tool for ReadFile {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "read_file".into(),
            description: "Read a text file from an allowed folder. Returns its text (up to 64 KB).".into(),
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string", "description": "File path, absolute or relative to the workspace" } },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "files".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        match arg_str(arguments, "path") {
            Some(path) => guard.check_read(path).verdict,
            None => Verdict::never("no path given"),
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(input) = arg_str(arguments, "path") else { return ToolOutput::error("no path given") };
        let cleared = context.guard.check_read(input);
        if cleared.verdict.tier == Tier::Never {
            return ToolOutput::error(cleared.verdict.reason);
        }
        let path = cleared.path;
        let result = tokio::task::spawn_blocking(move || read_text(&path)).await;
        match result {
            Ok(Ok((text, size, truncated))) => {
                let note = if truncated {
                    format!("\n[truncated: showing the first 64 KB of {size} bytes]")
                } else {
                    String::new()
                };
                ToolOutput::ok(format!("{text}{note}"), format!("{size} bytes read"))
            }
            Ok(Err(message)) => ToolOutput::error(message),
            Err(e) => ToolOutput::error(e.to_string()),
        }
    }
}

fn read_text(path: &Path) -> Result<(String, u64, bool), String> {
    use std::io::Read;
    let metadata = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if metadata.is_dir() {
        return Err(format!("{} is a folder; use list_dir", path.display()));
    }
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buffer = vec![0u8; READ_LIMIT_BYTES];
    let mut filled = 0;
    while filled < buffer.len() {
        let read = file.read(&mut buffer[filled..]).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    buffer.truncate(filled);
    if buffer.iter().take(4096).any(|b| *b == 0) {
        return Err(format!("{} is a binary file ({} bytes)", path.display(), metadata.len()));
    }
    let truncated = metadata.len() as usize > filled;
    Ok((String::from_utf8_lossy(&buffer).into_owned(), metadata.len(), truncated))
}

// --- list_dir ---------------------------------------------------------------------------------

struct ListDir;

#[async_trait]
impl Tool for ListDir {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_dir".into(),
            description: "List the files and folders directly inside a folder, with sizes. Not recursive."
                .into(),
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string", "description": "Folder path, absolute or relative to the workspace" } },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "files".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        match arg_str(arguments, "path") {
            Some(path) => guard.check_read(path).verdict,
            None => Verdict::never("no path given"),
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(input) = arg_str(arguments, "path") else { return ToolOutput::error("no path given") };
        let cleared = context.guard.check_read(input);
        if cleared.verdict.tier == Tier::Never {
            return ToolOutput::error(cleared.verdict.reason);
        }
        let path = cleared.path;
        let listing = tokio::task::spawn_blocking(move || list_entries(&path)).await;
        match listing {
            Ok(Ok((lines, files, folders))) => ToolOutput::ok(
                format!("{} file(s), {} folder(s)\n{}", files, folders, lines.join("\n")),
                format!("{files} file(s), {folders} folder(s)"),
            ),
            Ok(Err(message)) => ToolOutput::error(message),
            Err(e) => ToolOutput::error(e.to_string()),
        }
    }
}

fn list_entries(path: &Path) -> Result<(Vec<String>, usize, usize), String> {
    let reader = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut entries: Vec<(bool, String, u64)> = Vec::new();
    for entry in reader.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        entries.push((is_dir, name, metadata.map(|m| m.len()).unwrap_or(0)));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let files = entries.iter().filter(|e| !e.0).count();
    let folders = entries.len() - files;
    let mut lines: Vec<String> =
        entries
            .iter()
            .take(500)
            .map(|(is_dir, name, size)| {
                if *is_dir { format!("[folder] {name}/") } else { format!("[file]   {name} ({size} bytes)") }
            })
            .collect();
    if entries.len() > 500 {
        lines.push(format!("[{} more entries not shown]", entries.len() - 500));
    }
    Ok((lines, files, folders))
}

// --- search_files -----------------------------------------------------------------------------

struct SearchFiles;

#[async_trait]
impl Tool for SearchFiles {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "search_files".into(),
            description:
                "Search a folder and its subfolders. Give `name` to match file names, `text` to find \
                          files containing a phrase, or both."
                    .into(),
            parameters: json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "Folder to search in" },
                    "name": { "type": "string", "description": "Part of a file name, case-insensitive" },
                    "text": { "type": "string", "description": "Phrase to look for inside files, case-insensitive" }
                },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "files".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        match arg_str(arguments, "path") {
            Some(path) => guard.check_read(path).verdict,
            None => Verdict::never("no path given"),
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(input) = arg_str(arguments, "path") else { return ToolOutput::error("no path given") };
        let cleared = context.guard.check_read(input);
        if cleared.verdict.tier == Tier::Never {
            return ToolOutput::error(cleared.verdict.reason);
        }
        let name = arg_str(arguments, "name").map(str::to_lowercase);
        let text = arg_str(arguments, "text").map(str::to_lowercase);
        if name.is_none() && text.is_none() {
            return ToolOutput::error("give `name`, `text` or both");
        }
        let guard = context.guard.clone();
        let root = cleared.path;
        let found =
            tokio::task::spawn_blocking(move || search(&root, name.as_deref(), text.as_deref(), &guard))
                .await;
        match found {
            Ok((matches, scanned, capped)) => {
                let mut content =
                    if matches.is_empty() { "No matches.".to_string() } else { matches.join("\n") };
                if capped {
                    content.push_str("\n[search stopped early: too many files or matches]");
                }
                ToolOutput::ok(content, format!("{} match(es) in {scanned} file(s)", matches.len()))
            }
            Err(e) => ToolOutput::error(e.to_string()),
        }
    }
}

fn search(root: &Path, name: Option<&str>, text: Option<&str>, guard: &Guard) -> (Vec<String>, usize, bool) {
    const MAX_FILES: usize = 20_000;
    const MAX_MATCHES: usize = 100;
    const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".venv", "__pycache__"];
    let mut matches = Vec::new();
    let mut scanned = 0usize;
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(reader) = std::fs::read_dir(&dir) else { continue };
        for entry in reader.flatten() {
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();
            // Every entry is re-checked: a link inside the folder must not lead outside it.
            let cleared = guard.check_read(&path.to_string_lossy());
            if cleared.verdict.tier == Tier::Never {
                continue;
            }
            let is_dir = std::fs::metadata(&cleared.path).map(|m| m.is_dir()).unwrap_or(false);
            if is_dir {
                if depth < 12 && !SKIP_DIRS.contains(&file_name.as_str()) {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            scanned += 1;
            if scanned > MAX_FILES || matches.len() >= MAX_MATCHES {
                return (matches, scanned, true);
            }
            if let Some(name) = name
                && !file_name.to_lowercase().contains(name)
            {
                continue;
            }
            match text {
                None => matches.push(path.display().to_string()),
                Some(text) => {
                    let small =
                        std::fs::metadata(&cleared.path).map(|m| m.len() <= 1_048_576).unwrap_or(false);
                    if !small {
                        continue;
                    }
                    let Ok(bytes) = std::fs::read(&cleared.path) else { continue };
                    if bytes.iter().take(4096).any(|b| *b == 0) {
                        continue;
                    }
                    let body = String::from_utf8_lossy(&bytes);
                    for (number, line) in body.lines().enumerate() {
                        if line.to_lowercase().contains(text) {
                            let (shown, _) = truncate(line.trim(), 200);
                            matches.push(format!("{}:{}: {}", path.display(), number + 1, shown));
                            break;
                        }
                    }
                }
            }
        }
    }
    (matches, scanned, false)
}

// --- write_file -------------------------------------------------------------------------------

struct WriteFile;

#[async_trait]
impl Tool for WriteFile {
    fn always_allow_eligible(&self) -> bool {
        false
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "write_file".into(),
            description: "Create or replace a text file in the workspace folder. Needs the user's approval."
                .into(),
            parameters: json!({
                "type": "object",
                "required": ["path", "content"],
                "properties": {
                    "path": { "type": "string", "description": "File path inside the workspace" },
                    "content": { "type": "string", "description": "The full text to write" },
                    "append": { "type": "boolean", "description": "Add to the end instead of replacing" }
                },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "files".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        let Some(path) = arg_str(arguments, "path") else { return Verdict::never("no path given") };
        let content = arguments.get("content").and_then(Value::as_str).unwrap_or_default();
        if content.len() > 1_048_576 {
            return Verdict::never("content is larger than 1 MB");
        }
        guard.check_write(path).verdict
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(input) = arg_str(arguments, "path") else { return ToolOutput::error("no path given") };
        let content = arguments.get("content").and_then(Value::as_str).unwrap_or_default().to_string();
        let append = arguments.get("append").and_then(Value::as_bool).unwrap_or(false);
        let cleared = context.guard.check_write(input);
        if cleared.verdict.tier == Tier::Never {
            return ToolOutput::error(cleared.verdict.reason);
        }
        let path = cleared.path;
        let guard = context.guard.clone();
        let written = tokio::task::spawn_blocking(move || -> Result<(PathBuf, usize), String> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // Creating folders may have crossed a link; check the final location once more.
            let again = guard.check_write(&path.to_string_lossy());
            if again.verdict.tier == Tier::Never {
                return Err(again.verdict.reason);
            }
            if append {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&again.path)
                    .map_err(|e| e.to_string())?;
                file.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
            } else {
                std::fs::write(&again.path, content.as_bytes()).map_err(|e| e.to_string())?;
            }
            Ok((again.path, content.len()))
        })
        .await;
        match written {
            Ok(Ok((path, bytes))) => ToolOutput::ok(
                format!("Wrote {bytes} bytes to {}", path.display()),
                format!("{bytes} bytes written"),
            ),
            Ok(Err(message)) => ToolOutput::error(message),
            Err(e) => ToolOutput::error(e.to_string()),
        }
    }
}

// --- run_command ------------------------------------------------------------------------------

struct RunCommand;

const OUTPUT_LIMIT_CHARS: usize = 16_000;

#[async_trait]
impl Tool for RunCommand {
    fn always_allow_eligible(&self) -> bool {
        false
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "run_command".into(),
            description: "Start one program in the workspace folder and return its output. Needs the user's approval. \
                          There is no shell: give a program name and plain arguments (for example `git status`). \
                          Pipes, `&&`, redirection and variables do not work; make one call per step. Only programs \
                          the user has allowed can be started."
                .into(),
            parameters: json!({
                "type": "object",
                "required": ["command"],
                "properties": {
                    "command": { "type": "string", "description": "A program name followed by its arguments" },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 300, "description": "Default 30" }
                },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "shell".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        match arg_str(arguments, "command") {
            Some(command) => guard.check_command(command),
            None => Verdict::never("no command given"),
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(command) = arg_str(arguments, "command") else {
            return ToolOutput::error("no command given");
        };
        // The checked words are exactly what is started: no shell reads this line again.
        let parsed = match context.guard.parse_command(command) {
            Ok(parsed) => parsed,
            Err(reason) => return ToolOutput::error(reason),
        };
        let timeout = arguments.get("timeout_secs").and_then(Value::as_u64).unwrap_or(30).clamp(1, 300);
        let cwd = context.guard.cwd().to_path_buf();
        if let Err(e) = std::fs::create_dir_all(&cwd) {
            return ToolOutput::error(format!("workspace {} is not usable: {e}", cwd.display()));
        }
        let mut process = tokio::process::Command::new(&parsed.program);
        process.args(&parsed.args);
        // Scrubbed environment: only what a program needs to be found and to have a temp folder.
        process.env_clear();
        for key in [
            "PATH",
            "PATHEXT",
            "SYSTEMROOT",
            "SYSTEMDRIVE",
            "WINDIR",
            "COMSPEC",
            "TEMP",
            "TMP",
            "TMPDIR",
            "HOME",
            "USERPROFILE",
            "LANG",
            "LC_ALL",
            "TERM",
            "PSMODULEPATH",
            "PROGRAMFILES",
            "PROGRAMDATA",
            "NUMBER_OF_PROCESSORS",
        ] {
            if let Some(value) = std::env::var_os(key) {
                process.env(key, value);
            }
        }
        process.current_dir(&cwd).stdin(std::process::Stdio::null()).kill_on_drop(true);
        process.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let child = match process.spawn() {
            Ok(child) => child,
            Err(e) => return ToolOutput::error(format!("could not start `{}`: {e}", parsed.program)),
        };
        let waited = tokio::select! {
            _ = context.cancel.cancelled() => return ToolOutput::error("cancelled"),
            result = tokio::time::timeout(Duration::from_secs(timeout), child.wait_with_output()) => result,
        };
        let output = match waited {
            Err(_) => return ToolOutput::error(format!("timed out after {timeout} s and was stopped")),
            Ok(Err(e)) => return ToolOutput::error(e.to_string()),
            Ok(Ok(output)) => output,
        };
        let (stdout, cut_out) =
            truncate(String::from_utf8_lossy(&output.stdout).trim_end(), OUTPUT_LIMIT_CHARS);
        let (stderr, cut_err) =
            truncate(String::from_utf8_lossy(&output.stderr).trim_end(), OUTPUT_LIMIT_CHARS / 4);
        let code = output.status.code().map(|c| c.to_string()).unwrap_or_else(|| "none".into());
        let mut content = format!("exit code: {code}\n");
        if !stdout.is_empty() {
            content.push_str(&format!("stdout:\n{stdout}\n"));
        }
        if !stderr.is_empty() {
            content.push_str(&format!("stderr:\n{stderr}\n"));
        }
        if cut_out || cut_err {
            content.push_str("[output truncated]\n");
        }
        ToolOutput { content, summary: format!("exit code {code}"), is_error: !output.status.success() }
    }
}

// --- open -------------------------------------------------------------------------------------

struct OpenTarget;

enum OpenKind {
    Url(String),
    Path(PathBuf),
    App(String),
}

fn classify_open(target: &str, guard: &Guard) -> Result<OpenKind, String> {
    let lower = target.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if target.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '`')
            || target.len() > 2000
        {
            return Err("that URL contains characters that are not allowed".into());
        }
        return Ok(OpenKind::Url(target.to_string()));
    }
    if lower.contains("://") || lower.starts_with("file:") || lower.starts_with("javascript:") {
        return Err("only http and https links can be opened".into());
    }
    let looks_like_path =
        target.contains('/') || target.contains('\\') || target.starts_with('~') || target.starts_with('.');
    if looks_like_path {
        let cleared = guard.check_read(target);
        if cleared.verdict.tier == Tier::Never {
            return Err(cleared.verdict.reason);
        }
        if !cleared.path.exists() {
            return Err(format!("{} does not exist", cleared.path.display()));
        }
        let extension =
            cleared.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        // Only plain documents and media are opened. Anything else might be a program, a script,
        // an installer or a shortcut, and opening it would run it.
        const DOCUMENTS: &[&str] = &[
            "txt", "md", "log", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "ini", "pdf", "png",
            "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "mp3", "wav", "flac", "ogg", "m4a", "mp4",
            "mkv", "webm", "mov", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "epub",
        ];
        if !cleared.path.is_dir() && !DOCUMENTS.contains(&extension.as_str()) {
            return Err(format!(
                "only folders, documents and media files can be opened; `.{extension}` files might run something"
            ));
        }
        return Ok(OpenKind::Path(cleared.path));
    }
    // A bare application name such as `notepad` or `calc`.
    let safe =
        target.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == ' ');
    if !safe || target.len() > 64 {
        return Err(
            "an application name may only contain letters, digits, spaces, dots, dashes and underscores"
                .into(),
        );
    }
    if guard.check_command_as(target, Shell::Cmd).tier == Tier::Never {
        return Err(format!("`{target}` is not something tools may start"));
    }
    Ok(OpenKind::App(target.to_string()))
}

#[async_trait]
impl Tool for OpenTarget {
    fn always_allow_eligible(&self) -> bool {
        false
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "open".into(),
            description:
                "Open a web page in the default browser, or a document or folder from an allowed folder in its \
                          default app. To start a particular application (for example a specific browser), use \
                          launch_app instead. Needs the user's approval."
                    .into(),
            parameters: json!({
                "type": "object",
                "required": ["target"],
                "properties": { "target": { "type": "string", "description": "An http(s) URL, a path, or an app name such as notepad" } },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "web".into()
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        let Some(target) = arg_str(arguments, "target") else { return Verdict::never("no target given") };
        match classify_open(target, guard) {
            Ok(OpenKind::Url(_)) => Verdict::ask("opens a web page in the browser"),
            Ok(OpenKind::Path(_)) => Verdict::ask("opens a file or folder in its default app"),
            Ok(OpenKind::App(_)) => Verdict::ask("starts an application"),
            Err(reason) => Verdict::never(reason),
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(target) = arg_str(arguments, "target") else { return ToolOutput::error("no target given") };
        let kind = match classify_open(target, &context.guard) {
            Ok(kind) => kind,
            Err(reason) => return ToolOutput::error(reason),
        };
        let mut command = match &kind {
            OpenKind::Url(url) => {
                if cfg!(windows) {
                    let mut c = std::process::Command::new("rundll32.exe");
                    c.args(["url.dll,FileProtocolHandler", url]);
                    c
                } else if cfg!(target_os = "macos") {
                    let mut c = std::process::Command::new("open");
                    c.arg(url);
                    c
                } else {
                    let mut c = std::process::Command::new("xdg-open");
                    c.arg(url);
                    c
                }
            }
            OpenKind::Path(path) => {
                let mut c = std::process::Command::new(if cfg!(windows) {
                    "explorer.exe"
                } else if cfg!(target_os = "macos") {
                    "open"
                } else {
                    "xdg-open"
                });
                c.arg(path);
                c
            }
            OpenKind::App(name) => {
                if cfg!(windows) {
                    // `start` resolves registered app names; the name was limited to a safe character set.
                    let mut c = std::process::Command::new("cmd.exe");
                    c.args(["/C", "start", "", name]);
                    c
                } else {
                    std::process::Command::new(name)
                }
            }
        };
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match command.spawn() {
            Ok(_) => ToolOutput::ok(format!("Opened {target}"), format!("opened {target}")),
            Err(e) => ToolOutput::error(format!("could not open {target}: {e}")),
        }
    }
}

// --- web_fetch --------------------------------------------------------------------------------

struct WebFetch;

/// Public internet addresses only: tools must not reach this machine's own services or the local network.
pub fn ip_is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_documentation()
                || v4.is_multicast()
                || octets[0] == 0
                // 100.64.0.0/10: carrier-grade NAT, which is also where Tailscale addresses live.
                || (octets[0] == 100 && (64..128).contains(&octets[1])))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00 // unique local
                || (first & 0xffc0) == 0xfe80) // link-local
        }
    }
}

fn parse_http_url(text: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(text).map_err(|e| format!("not a valid URL: {e}"))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("only http and https URLs can be fetched".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs with embedded credentials are not allowed".into());
    }
    if url.host_str().is_none() {
        return Err("the URL has no host".into());
    }
    Ok(url)
}

/// Turns HTML into readable text: drops scripts, styles and tags, decodes the common entities.
pub fn html_to_text(html: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;
    static BLOCKS: OnceLock<Regex> = OnceLock::new();
    static BREAKS: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    static LINES: OnceLock<Regex> = OnceLock::new();
    let blocks = BLOCKS.get_or_init(|| {
        Regex::new(r"(?is)<(script|style|noscript|svg|head|template)\b.*?</(script|style|noscript|svg|head|template)\s*>|<!--.*?-->")
            .expect("valid regex")
    });
    let breaks = BREAKS.get_or_init(|| {
        Regex::new(r"(?i)</?(p|div|br|li|tr|h[1-6]|section|article|header|footer|ul|ol|table|pre)\b[^>]*>")
            .expect("valid regex")
    });
    let tags = TAGS.get_or_init(|| Regex::new(r"(?s)<[^>]*>").expect("valid regex"));
    let spaces = SPACES.get_or_init(|| Regex::new(r"[ \t\r\f]+").expect("valid regex"));
    let lines = LINES.get_or_init(|| Regex::new(r"\n\s*\n\s*").expect("valid regex"));
    let text = blocks.replace_all(html, " ");
    let text = breaks.replace_all(&text, "\n");
    let text = tags.replace_all(&text, " ");
    let text = text
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'");
    let text = spaces.replace_all(&text, " ");
    let text = lines.replace_all(&text, "\n\n");
    text.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string()
}

#[async_trait]
impl Tool for WebFetch {
    fn always_allow_eligible(&self) -> bool {
        false
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "web_fetch".into(),
            description:
                "Fetch a public web page over http(s) and return its text. Needs the user's approval. \
                          Cannot reach this computer or the local network."
                    .into(),
            parameters: json!({
                "type": "object",
                "required": ["url"],
                "properties": { "url": { "type": "string", "description": "The http or https address" } },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "web".into()
    }

    fn classify(&self, arguments: &Value, _guard: &Guard) -> Verdict {
        let Some(text) = arg_str(arguments, "url") else { return Verdict::never("no URL given") };
        let url = match parse_http_url(text) {
            Ok(url) => url,
            Err(reason) => return Verdict::never(reason),
        };
        let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_lowercase();
        if host == "localhost"
            || host.ends_with(".localhost")
            || host.ends_with(".local")
            || host.ends_with(".internal")
        {
            return Verdict::never("local addresses cannot be fetched");
        }
        if let Ok(ip) = host.parse::<IpAddr>()
            && !ip_is_public(ip)
        {
            return Verdict::never("local and private network addresses cannot be fetched");
        }
        Verdict::ask("fetches a web page from the internet")
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let Some(text) = arg_str(arguments, "url") else { return ToolOutput::error("no URL given") };
        if self.classify(arguments, &context.guard).tier == Tier::Never {
            return ToolOutput::error(self.classify(arguments, &context.guard).reason);
        }
        let mut url = match parse_http_url(text) {
            Ok(url) => url,
            Err(reason) => return ToolOutput::error(reason),
        };
        const MAX_BYTES: usize = 512 * 1024;
        // Redirects are followed by hand so every hop gets the same address check, and each
        // connection is pinned to the addresses that were checked.
        for _hop in 0..6 {
            let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_string();
            let port = url.port_or_known_default().unwrap_or(80);
            let addresses: Vec<std::net::SocketAddr> =
                match tokio::net::lookup_host((host.as_str(), port)).await {
                    Ok(found) => found.collect(),
                    Err(e) => return ToolOutput::error(format!("could not resolve {host}: {e}")),
                };
            if addresses.is_empty() || addresses.iter().any(|a| !ip_is_public(a.ip())) {
                return ToolOutput::error(format!(
                    "{host} resolves to a local or private address, which cannot be fetched"
                ));
            }
            let client = match reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .user_agent("Saraswati/0.1 (local assistant)")
                .resolve_to_addrs(&host, &addresses)
                .build()
            {
                Ok(client) => client,
                Err(e) => return ToolOutput::error(e.to_string()),
            };
            let response = tokio::select! {
                _ = context.cancel.cancelled() => return ToolOutput::error("cancelled"),
                response = client.get(url.clone()).send() => response,
            };
            let mut response = match response {
                Ok(response) => response,
                Err(e) => return ToolOutput::error(format!("fetch failed: {e}")),
            };
            let status = response.status();
            if status.is_redirection() {
                let location =
                    response.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok());
                let Some(location) = location else {
                    return ToolOutput::error("redirect without a location");
                };
                url = match url
                    .join(location)
                    .map_err(|e| e.to_string())
                    .and_then(|u| parse_http_url(u.as_str()))
                {
                    Ok(next) => next,
                    Err(reason) => return ToolOutput::error(format!("redirect refused: {reason}")),
                };
                continue;
            }
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_lowercase();
            let mut body: Vec<u8> = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        body.extend_from_slice(&chunk);
                        if body.len() >= MAX_BYTES {
                            body.truncate(MAX_BYTES);
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => return ToolOutput::error(format!("fetch failed while reading: {e}")),
                }
            }
            if !(content_type.is_empty()
                || content_type.contains("text")
                || content_type.contains("json")
                || content_type.contains("xml"))
            {
                return ToolOutput::error(format!("that address returned {content_type}, not text"));
            }
            let raw = String::from_utf8_lossy(&body);
            let text = if content_type.contains("html") || raw.trim_start().starts_with('<') {
                html_to_text(&raw)
            } else {
                raw.into_owned()
            };
            let (shown, cut) = truncate(&text, 20_000);
            let note = if cut { "\n[truncated]" } else { "" };
            return ToolOutput {
                content: format!("HTTP {} from {}\n\n{shown}{note}", status.as_u16(), url),
                summary: format!("HTTP {}, {} characters", status.as_u16(), shown.chars().count()),
                is_error: !status.is_success(),
            };
        }
        ToolOutput::error("too many redirects")
    }
}

// --- system_status ----------------------------------------------------------------------------

struct SystemStatus;

#[async_trait]
impl Tool for SystemStatus {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "system_status".into(),
            description: "Report this computer's GPU memory, RAM and which models are loaded right now."
                .into(),
            parameters: json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        }
    }

    fn set(&self) -> String {
        "system".into()
    }

    fn classify(&self, _arguments: &Value, _guard: &Guard) -> Verdict {
        Verdict::auto("read-only status")
    }

    async fn run(&self, _arguments: &Value, context: &ToolContext) -> ToolOutput {
        let snapshot = tokio::task::spawn_blocking(|| {
            let (gpus, processes) = crate::probe::gpu_snapshot();
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            (gpus, processes.len(), system.total_memory(), system.available_memory())
        })
        .await;
        let Ok((gpus, gpu_users, ram_total, ram_free)) = snapshot else {
            return ToolOutput::error("could not read system status");
        };
        let mib = crate::probe::MIB;
        let mut lines = Vec::new();
        for gpu in &gpus {
            lines.push(format!(
                "GPU {}: {} MiB VRAM free of {} MiB, {}% busy",
                gpu.name,
                gpu.vram_free_bytes.unwrap_or(0) / mib,
                gpu.vram_total_bytes.unwrap_or(0) / mib,
                gpu.utilization_percent.unwrap_or(0)
            ));
        }
        if gpus.is_empty() {
            lines.push("GPU: no NVIDIA GPU measured".into());
        }
        lines.push(format!("Other programs using the GPU: {gpu_users}"));
        lines.push(format!("RAM: {} MiB available of {} MiB", ram_free / mib, ram_total / mib));
        for provider in &context.providers {
            match provider.loaded().await {
                Ok(models) if models.is_empty() => {
                    lines.push(format!("{}: no model loaded", provider.name()))
                }
                Ok(models) => {
                    for model in models {
                        lines.push(format!(
                            "{}: {} loaded, {} MiB, {}% on GPU, context {}",
                            provider.name(),
                            model.name,
                            model.size_bytes / mib,
                            model.gpu_percent(),
                            model.context_length.map(|c| c.to_string()).unwrap_or_else(|| "unknown".into())
                        ));
                    }
                }
                Err(_) => lines.push(format!("{}: not reachable", provider.name())),
            }
        }
        ToolOutput::ok(lines.join("\n"), "status read")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::Policy;
    use std::collections::BTreeSet;

    struct Sandbox {
        root: PathBuf,
        context: ToolContext,
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn sandbox() -> Sandbox {
        let root = std::env::temp_dir().join(format!("saraswati-tools-{}", uuid::Uuid::new_v4()));
        for dir in ["home/docs/sub", "home/work", "home/outside", "data"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("home/docs/notes.txt"), "the code word is heron\nsecond line").unwrap();
        std::fs::write(root.join("home/docs/sub/deep.md"), "nothing here").unwrap();
        std::fs::write(root.join("home/docs/.env"), "TOKEN=1").unwrap();
        std::fs::write(root.join("home/outside/secret.txt"), "no").unwrap();
        let policy = Policy {
            read_roots: vec![root.join("home/docs")],
            write_roots: vec![root.join("home/work")],
            always_allow: BTreeSet::new(),
            approval_timeout_secs: 5,
            allowed_programs: crate::permissions::default_programs(),
        };
        let guard = Arc::new(Guard::with_places(&policy, &root.join("home"), &root.join("data")));
        Sandbox {
            root,
            context: ToolContext { guard, cancel: CancellationToken::new(), providers: Vec::new() },
        }
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn read_list_search() {
        let s = sandbox();
        let registry = ToolRegistry::builtin();
        let docs = text(&s.root.join("home/docs"));

        let read = registry.get("read_file").unwrap();
        let args = json!({"path": format!("{docs}/notes.txt")});
        assert_eq!(read.classify(&args, &s.context.guard).tier, Tier::Auto);
        let out = read.run(&args, &s.context).await;
        assert!(out.content.contains("heron") && !out.is_error);

        let list = registry.get("list_dir").unwrap();
        let out = list.run(&json!({"path": docs}), &s.context).await;
        assert!(out.content.starts_with("2 file(s), 1 folder(s)"), "{}", out.content);

        let search = registry.get("search_files").unwrap();
        let out = search.run(&json!({"path": docs, "text": "code word"}), &s.context).await;
        assert!(out.content.contains("notes.txt:1:"), "{}", out.content);
        let out = search.run(&json!({"path": docs, "name": "deep"}), &s.context).await;
        assert!(out.content.contains("deep.md"));
        // Secrets are skipped by search even inside an allowed folder.
        let out = search.run(&json!({"path": docs, "text": "TOKEN"}), &s.context).await;
        assert_eq!(out.content, "No matches.");
    }

    #[tokio::test]
    async fn refused_reads_do_not_run() {
        let s = sandbox();
        let read = ToolRegistry::builtin().get("read_file").unwrap();
        for path in [
            text(&s.root.join("home/outside/secret.txt")),
            text(&s.root.join("home/docs/.env")),
            "~/.ssh/id_rsa".into(),
        ] {
            let args = json!({ "path": path });
            assert_eq!(read.classify(&args, &s.context.guard).tier, Tier::Never, "{path}");
            // Even if something called `run` directly, the tool checks again.
            assert!(read.run(&args, &s.context).await.is_error);
        }
    }

    #[tokio::test]
    async fn write_stays_in_the_workspace() {
        let s = sandbox();
        let write = ToolRegistry::builtin().get("write_file").unwrap();
        let inside = json!({"path": "notes/out.txt", "content": "hello"});
        assert_eq!(write.classify(&inside, &s.context.guard).tier, Tier::Ask);
        let out = write.run(&inside, &s.context).await;
        assert!(!out.is_error, "{}", out.content);
        assert_eq!(std::fs::read_to_string(s.root.join("home/work/notes/out.txt")).unwrap(), "hello");
        let out = write
            .run(&json!({"path": "notes/out.txt", "content": " again", "append": true}), &s.context)
            .await;
        assert!(!out.is_error);
        assert_eq!(std::fs::read_to_string(s.root.join("home/work/notes/out.txt")).unwrap(), "hello again");

        let outside = json!({"path": text(&s.root.join("home/docs/x.txt")), "content": "no"});
        assert_eq!(write.classify(&outside, &s.context.guard).tier, Tier::Never);
        assert!(write.run(&outside, &s.context).await.is_error);
        assert!(!s.root.join("home/docs/x.txt").exists());
    }

    #[tokio::test]
    async fn commands_start_one_program_in_the_workspace() {
        let s = sandbox();
        let run = ToolRegistry::builtin().get("run_command").unwrap();
        let args = json!({"command": "hostname"});
        assert_eq!(run.classify(&args, &s.context.guard).tier, Tier::Ask);
        let out = run.run(&args, &s.context).await;
        assert!(out.content.contains("exit code: 0") && out.content.contains("stdout:"), "{}", out.content);

        // The working folder is the workspace: `git init` leaves its folder there.
        let out = run.run(&json!({"command": "git init -q"}), &s.context).await;
        if !out.is_error {
            assert!(s.root.join("home/work/.git").is_dir(), "git ran somewhere else: {}", out.content);
        }

        for refused in [
            "sudo ls",
            "hostname | sort",
            "hostname && whoami",
            "powershell -c ls",
            "echo hi > x.txt",
            "notaprogram",
        ] {
            let args = json!({ "command": refused });
            assert_eq!(run.classify(&args, &s.context.guard).tier, Tier::Never, "{refused}");
            assert!(run.run(&args, &s.context).await.is_error, "{refused}");
        }
        assert!(!s.root.join("home/work/x.txt").exists());
    }

    #[tokio::test]
    async fn a_slow_program_is_stopped_at_the_timeout() {
        let mut s = sandbox();
        // `ping` is not on the default list; this test adds it the way a person would.
        let mut policy = Policy {
            read_roots: vec![s.root.join("home/docs")],
            write_roots: vec![s.root.join("home/work")],
            always_allow: BTreeSet::new(),
            approval_timeout_secs: 5,
            allowed_programs: crate::permissions::default_programs(),
        };
        policy.allowed_programs.insert(if cfg!(windows) { "ping".into() } else { "sleep".into() });
        s.context.guard = Arc::new(Guard::with_places(&policy, &s.root.join("home"), &s.root.join("data")));
        let run = ToolRegistry::builtin().get("run_command").unwrap();
        let slow = if cfg!(windows) { "ping -n 30 127.0.0.1" } else { "sleep 20" };
        let out = run.run(&json!({"command": slow, "timeout_secs": 1}), &s.context).await;
        assert!(out.content.contains("timed out"), "{}", out.content);
    }

    #[test]
    fn open_and_fetch_classification() {
        let s = sandbox();
        let registry = ToolRegistry::builtin();
        let open = registry.get("open").unwrap();
        let tier = |target: &str| open.classify(&json!({ "target": target }), &s.context.guard).tier;
        assert_eq!(tier("https://example.org/page"), Tier::Ask);
        assert_eq!(tier("notepad"), Tier::Ask);
        assert_eq!(tier(&text(&s.root.join("home/docs/notes.txt"))), Tier::Ask);
        assert_eq!(tier("file:///etc/passwd"), Tier::Never);
        assert_eq!(tier("shutdown"), Tier::Never);
        assert_eq!(tier("notepad & calc"), Tier::Never);
        assert_eq!(tier(&text(&s.root.join("home/outside/secret.txt"))), Tier::Never);
        for name in ["run.bat", "page.html", "tool.pyw", "setup.msix", "link.scf", "noextension"] {
            std::fs::write(s.root.join("home/docs").join(name), "x").unwrap();
            assert_eq!(tier(&text(&s.root.join("home/docs").join(name))), Tier::Never, "{name}");
        }
        assert_eq!(tier(&text(&s.root.join("home/docs"))), Tier::Ask, "a folder can be opened");

        let fetch = registry.get("web_fetch").unwrap();
        let tier = |url: &str| fetch.classify(&json!({ "url": url }), &s.context.guard).tier;
        assert_eq!(tier("https://example.org/"), Tier::Ask);
        for url in [
            "http://localhost:11434/api/tags",
            "http://127.0.0.1:7777/",
            "http://[::1]/",
            "http://192.168.1.1/",
            "http://10.0.0.5/",
            "http://100.100.1.1/",
            "http://169.254.169.254/latest/meta-data",
            "ftp://example.org/",
            "http://user:pw@example.org/",
            "not a url",
        ] {
            assert_eq!(tier(url), Tier::Never, "{url}");
        }
    }

    #[test]
    fn html_becomes_text() {
        let html = "<html><head><title>x</title><style>p{}</style></head><body><h1>Title</h1>\
                    <script>alert(1)</script><p>Tom &amp; Jerry</p><!-- hidden --><ul><li>one</li><li>two</li></ul></body></html>";
        let text = html_to_text(html);
        assert!(text.contains("Title") && text.contains("Tom & Jerry") && text.contains("one"));
        assert!(!text.contains("alert") && !text.contains("hidden") && !text.contains('<'));
    }

    #[test]
    fn registry_selects_by_set() {
        let registry = ToolRegistry::builtin();
        assert_eq!(registry.sets(), ["files", "shell", "web", "system", "apps"]);
        let names = |sets: &str| registry.select(sets).iter().map(|t| t.spec().name).collect::<Vec<_>>();
        assert_eq!(names("files"), ["read_file", "list_dir", "search_files", "write_file"]);
        assert_eq!(names("system, shell"), ["run_command", "system_status"]);
        assert_eq!(names("all").len(), 10);
        assert_eq!(names("apps"), ["list_apps", "launch_app"]);
        assert!(names("none").is_empty() && names("").is_empty());
    }

    #[tokio::test]
    async fn system_status_reports_memory() {
        let s = sandbox();
        let status = ToolRegistry::builtin().get("system_status").unwrap();
        assert_eq!(status.classify(&json!({}), &s.context.guard).tier, Tier::Auto);
        let out = status.run(&json!({}), &s.context).await;
        assert!(out.content.contains("RAM:"), "{}", out.content);
    }
}
