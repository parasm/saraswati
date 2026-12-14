//! The `apps` tool set: see which applications are installed and start one by name.
//!
//! "Open Firefox at this address" and "start Spotify and Notepad" are the requests this serves.
//! The model names an application; Saraswati matches the name against what the operating system
//! lists (the Start menu, including Store apps), a person approves, and the application is
//! started directly, with no shell. An application can be handed one web address or one document
//! from an allowed folder, never free-form arguments.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::permissions::{Guard, SHELLS, Tier, Verdict, command_name};
use crate::providers::ToolSpec;
use crate::tools::{Tool, ToolContext, ToolOutput};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstalledApp {
    pub name: String,
    /// The Start-menu application id (Windows), used to start any app including Store apps.
    pub id: Option<String>,
    /// The program file, when the app has one. Needed to hand it an address or a document.
    pub exe: Option<PathBuf>,
}

/// Programs that run whatever they are handed. They may be started, but never given a target.
const SCRIPT_HOSTS: &[&str] = &[
    "wscript",
    "cscript",
    "mshta",
    "python",
    "pythonw",
    "py",
    "node",
    "java",
    "javaw",
    "regedit",
    "msiexec",
    "wt",
    "windowsterminal",
    "rundll32",
    "explorer",
];

/// Documents an application may be handed (the same idea as the `open` tool: never a program or script).
const DOCUMENTS: &[&str] = &[
    "txt", "md", "log", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "ini", "pdf", "png", "jpg",
    "jpeg", "gif", "webp", "bmp", "tif", "tiff", "mp3", "wav", "flac", "ogg", "m4a", "mp4", "mkv", "webm",
    "mov", "docx", "xlsx", "pptx", "odt", "ods", "odp", "rtf", "epub", "html", "htm",
];

type Cache = Mutex<Option<(Instant, Vec<InstalledApp>)>>;

/// The installed applications, read from the operating system and remembered for five minutes.
pub fn installed_apps() -> Vec<InstalledApp> {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((when, apps)) = guard.as_ref()
        && when.elapsed() < Duration::from_secs(300)
    {
        return apps.clone();
    }
    let apps = read_installed_apps();
    *guard = Some((Instant::now(), apps.clone()));
    apps
}

#[cfg(windows)]
fn read_installed_apps() -> Vec<InstalledApp> {
    // `Get-StartApps` lists everything the Start menu shows, Store apps included. Shortcut files
    // add the program file behind an entry, which is what can be handed an address.
    const SCRIPT: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'
$shell = New-Object -ComObject WScript.Shell
$links = @()
foreach ($root in @([Environment]::GetFolderPath('CommonPrograms'), [Environment]::GetFolderPath('Programs'))) {
  Get-ChildItem $root -Recurse -Filter *.lnk | ForEach-Object {
    $s = $shell.CreateShortcut($_.FullName)
    if ($s.TargetPath -like '*.exe') { $links += [ordered]@{ name = $_.BaseName; exe = $s.TargetPath } }
  }
}
[ordered]@{ start = @(Get-StartApps | ForEach-Object { [ordered]@{ name = $_.Name; id = $_.AppID } }); links = $links } | ConvertTo-Json -Depth 4 -Compress
"#;
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
        .stdin(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .output();
    match output {
        Ok(output) if output.status.success() => parse_windows_apps(&String::from_utf8_lossy(&output.stdout)),
        _ => Vec::new(),
    }
}

#[cfg(not(windows))]
fn read_installed_apps() -> Vec<InstalledApp> {
    // Desktop entries name the application and the program that starts it.
    let mut apps = Vec::new();
    let mut folders =
        vec![PathBuf::from("/usr/share/applications"), PathBuf::from("/usr/local/share/applications")];
    folders.push(crate::paths::home_dir().join(".local/share/applications"));
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            let field =
                |key: &str| text.lines().find_map(|l| l.strip_prefix(key).map(|v| v.trim().to_string()));
            if let (Some(name), Some(exec)) = (field("Name="), field("Exec=")) {
                let program = exec.split_whitespace().next().unwrap_or_default().to_string();
                if !program.is_empty() && !apps.iter().any(|a: &InstalledApp| a.name == name) {
                    apps.push(InstalledApp { name, id: None, exe: Some(PathBuf::from(program)) });
                }
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

#[cfg(any(windows, test))]
fn parse_windows_apps(json: &str) -> Vec<InstalledApp> {
    let Ok(value) = serde_json::from_str::<Value>(json.trim().trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let list = |key: &str| value.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let text =
        |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let links: Vec<(String, PathBuf)> =
        list("links").iter().map(|l| (text(l, "name"), PathBuf::from(text(l, "exe")))).collect();
    let exe_for = |name: &str, id: &str| -> Option<PathBuf> {
        // An id can itself be the program's path; otherwise a shortcut with the same name has it.
        if id.to_lowercase().ends_with(".exe") && id.contains(":\\") {
            return Some(PathBuf::from(id));
        }
        links.iter().find(|(link, _)| link.eq_ignore_ascii_case(name)).map(|(_, exe)| exe.clone())
    };
    let mut apps: Vec<InstalledApp> = list("start")
        .iter()
        .map(|a| (text(a, "name"), text(a, "id")))
        .filter(|(name, id)| !name.is_empty() && !id.is_empty())
        .map(|(name, id)| InstalledApp { exe: exe_for(&name, &id), name, id: Some(id) })
        .collect();
    for (name, exe) in &links {
        if !apps.iter().any(|a| a.name.eq_ignore_ascii_case(name)) && !name.is_empty() {
            apps.push(InstalledApp { name: name.clone(), id: None, exe: Some(exe.clone()) });
        }
    }
    // Uninstallers and help links are not applications anyone asks for by voice or prompt.
    apps.retain(|a| {
        let lower = a.name.to_lowercase();
        !(lower.starts_with("uninstall")
            || lower.contains("readme")
            || lower.ends_with(" help")
            || lower.contains("release notes"))
    });
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    apps
}

/// Finds the application a person or model most plausibly means. `Err` carries the close matches
/// when the name is ambiguous, or nothing when no application resembles it.
pub fn find_app<'a>(apps: &'a [InstalledApp], query: &str) -> Result<&'a InstalledApp, Vec<String>> {
    let wanted = query.trim().to_lowercase();
    if wanted.is_empty() {
        return Err(Vec::new());
    }
    let wanted = wanted.strip_suffix(".exe").unwrap_or(&wanted).to_string();
    let rank = |app: &InstalledApp| -> Option<u8> {
        let name = app.name.to_lowercase();
        let exe = app.exe.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_lowercase());
        if name == wanted {
            Some(0)
        } else if exe.as_deref() == Some(wanted.as_str()) {
            Some(1)
        } else if name.starts_with(&wanted) {
            Some(2)
        } else if name.split(|c: char| !c.is_alphanumeric()).any(|word| word == wanted) {
            Some(3)
        } else if name.contains(&wanted) {
            Some(4)
        } else {
            None
        }
    };
    let mut matches: Vec<(u8, &InstalledApp)> = apps.iter().filter_map(|a| rank(a).map(|r| (r, a))).collect();
    if matches.is_empty() {
        return Err(Vec::new());
    }
    let best = matches.iter().map(|(r, _)| *r).min().unwrap_or(0);
    matches.retain(|(r, _)| *r == best);
    if matches.len() == 1 {
        return Ok(matches[0].1);
    }
    // "Firefox" among "Firefox" and "Firefox Private Browsing": the plain one is meant.
    let shortest = matches.iter().map(|(_, a)| a).min_by_key(|a| a.name.len()).copied();
    if let Some(shortest) = shortest {
        let base = shortest.name.to_lowercase();
        if matches.iter().all(|(_, a)| a.name.to_lowercase().contains(&base)) {
            return Ok(shortest);
        }
    }
    Err(matches.iter().take(8).map(|(_, a)| a.name.clone()).collect())
}

fn valid_url(text: &str) -> Result<(), String> {
    let lower = text.to_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("only http and https addresses can be handed to an application".into());
    }
    if text.len() > 2000
        || text.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '`' || c.is_control())
    {
        return Err("that address contains characters that are not allowed".into());
    }
    // A leading dash would be read as an option by the application.
    reqwest::Url::parse(text).map(|_| ()).map_err(|_| "that is not a valid web address".to_string())
}

/// What a call would start: the application, and the single target it is handed, if any.
struct Plan {
    app: InstalledApp,
    target: Option<String>,
}

fn plan(arguments: &Value, guard: &Guard, apps: &[InstalledApp]) -> Result<Plan, Verdict> {
    let name = arguments.get("app").and_then(Value::as_str).map(str::trim).unwrap_or_default();
    if name.is_empty() {
        return Err(Verdict::never("no application named"));
    }
    let url = arguments.get("url").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let file = arguments.get("file").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    if url.is_some() && file.is_some() {
        return Err(Verdict::never("give an address or a file, not both"));
    }
    let mut target = None;
    if let Some(url) = url {
        valid_url(url).map_err(Verdict::never)?;
        target = Some(url.to_string());
    }
    if let Some(file) = file {
        let cleared = guard.check_read(file);
        if cleared.verdict.tier == Tier::Never {
            return Err(cleared.verdict);
        }
        let extension =
            cleared.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !cleared.path.is_file() || !DOCUMENTS.contains(&extension.as_str()) {
            return Err(Verdict::never(
                "an application can only be handed a document or media file from an allowed folder",
            ));
        }
        target = Some(cleared.path.display().to_string());
    }
    let app = match find_app(apps, name) {
        Ok(app) => app.clone(),
        // Nothing would be started; the tool answers with what it found instead.
        Err(_) => return Err(Verdict::auto("no such application is installed, so nothing would be started")),
    };
    if target.is_some() {
        let Some(exe) = &app.exe else {
            return Err(Verdict::never(format!(
                "{} can be started, but it cannot be handed an address or a file (it has no program file to pass it to)",
                app.name
            )));
        };
        let stem = command_name(&exe.to_string_lossy());
        if SHELLS.contains(&stem.as_str()) || SCRIPT_HOSTS.contains(&stem.as_str()) {
            return Err(Verdict::never(format!(
                "{} runs what it is handed, so tools may start it but not hand it anything",
                app.name
            )));
        }
    }
    Ok(Plan { app, target })
}

pub struct ListApps;

#[async_trait]
impl Tool for ListApps {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_apps".into(),
            description:
                "List the applications installed on this computer, optionally only those whose name contains \
                          some text. Use it to find the exact name before launch_app."
                    .into(),
            parameters: json!({
                "type": "object",
                "properties": { "query": { "type": "string", "description": "Part of an application's name" } },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "apps".into()
    }

    fn classify(&self, _arguments: &Value, _guard: &Guard) -> Verdict {
        Verdict::auto("read-only list of application names")
    }

    async fn run(&self, arguments: &Value, _context: &ToolContext) -> ToolOutput {
        let query = arguments.get("query").and_then(Value::as_str).unwrap_or_default().trim().to_lowercase();
        let apps = tokio::task::spawn_blocking(installed_apps).await.unwrap_or_default();
        if apps.is_empty() {
            return ToolOutput::error("the list of installed applications could not be read");
        }
        let names: Vec<&str> = apps
            .iter()
            .filter(|a| query.is_empty() || a.name.to_lowercase().contains(&query))
            .map(|a| a.name.as_str())
            .collect();
        if names.is_empty() {
            return ToolOutput::ok(
                format!("No installed application has `{query}` in its name."),
                "0 applications",
            );
        }
        let shown: Vec<&str> = names.iter().take(60).copied().collect();
        let more = if names.len() > shown.len() {
            format!("\n[{} more; narrow the query]", names.len() - shown.len())
        } else {
            String::new()
        };
        ToolOutput::ok(format!("{}{more}", shown.join("\n")), format!("{} application(s)", names.len()))
    }
}

pub struct LaunchApp;

#[async_trait]
impl Tool for LaunchApp {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "launch_app".into(),
            description: "Start an installed application by name, for example Firefox, Spotify or Notepad. Optionally hand \
                          it one web address (`url`, for a browser) or one document from an allowed folder (`file`). \
                          To start several applications, call this once for each. Needs the user's approval."
                .into(),
            parameters: json!({
                "type": "object",
                "required": ["app"],
                "properties": {
                    "app": { "type": "string", "description": "The application's name as the user said it or as list_apps shows it" },
                    "url": { "type": "string", "description": "An http or https address for the application to open" },
                    "file": { "type": "string", "description": "A document in an allowed folder for the application to open" }
                },
                "additionalProperties": false
            }),
        }
    }

    fn set(&self) -> String {
        "apps".into()
    }

    /// "Always allow" covers one application started on its own, or one exact application and
    /// target; it never covers an application with any target.
    fn approval_key(&self, arguments: &Value) -> String {
        let app = arguments.get("app").and_then(Value::as_str).unwrap_or_default().trim().to_lowercase();
        let resolved = find_app(&installed_apps(), &app).map(|a| a.name.to_lowercase()).unwrap_or(app);
        let target = arguments
            .get("url")
            .or_else(|| arguments.get("file"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty());
        match target {
            Some(target) => format!("launch_app:{resolved}:{target}"),
            None => format!("launch_app:{resolved}"),
        }
    }

    fn classify(&self, arguments: &Value, guard: &Guard) -> Verdict {
        match plan(arguments, guard, &installed_apps()) {
            Ok(Plan { app, target: Some(target) }) => {
                Verdict::ask(format!("starts {} and has it open {target}", app.name))
            }
            Ok(Plan { app, target: None }) => Verdict::ask(format!("starts {}", app.name)),
            Err(verdict) => verdict,
        }
    }

    async fn run(&self, arguments: &Value, context: &ToolContext) -> ToolOutput {
        let apps = tokio::task::spawn_blocking(installed_apps).await.unwrap_or_default();
        let planned = match plan(arguments, &context.guard, &apps) {
            Ok(planned) => planned,
            Err(verdict) if verdict.tier == Tier::Never => return ToolOutput::error(verdict.reason),
            Err(_) => {
                let name = arguments.get("app").and_then(Value::as_str).unwrap_or_default();
                let close = find_app(&apps, name).err().unwrap_or_default();
                return ToolOutput::error(if close.is_empty() {
                    format!("no installed application is called `{name}`. Use list_apps to see the names")
                } else {
                    format!(
                        "`{name}` matches several applications: {}. Call launch_app again with one of these names",
                        close.join(", ")
                    )
                });
            }
        };
        match start(&planned.app, planned.target.as_deref()) {
            Ok(()) => {
                let what = match &planned.target {
                    Some(target) => format!("Started {} with {target}", planned.app.name),
                    None => format!("Started {}", planned.app.name),
                };
                ToolOutput::ok(what.clone(), what.to_lowercase())
            }
            Err(e) => ToolOutput::error(format!("could not start {}: {e}", planned.app.name)),
        }
    }
}

/// Starts the application directly. No shell is involved, and at most one argument is passed.
fn start(app: &InstalledApp, target: Option<&str>) -> std::io::Result<()> {
    let mut command = match (target, &app.exe, &app.id) {
        (Some(target), Some(exe), _) => {
            let mut c = std::process::Command::new(exe);
            c.arg(target);
            c
        }
        (None, _, Some(id)) if cfg!(windows) => {
            // The shell's applications folder starts any Start-menu entry, Store apps included.
            let mut c = std::process::Command::new("explorer.exe");
            c.arg(format!("shell:AppsFolder\\{id}"));
            c
        }
        (None, Some(exe), _) => std::process::Command::new(exe),
        _ => return Err(std::io::Error::other("there is no way to start this application from here")),
    };
    if let Some(folder) = app.exe.as_deref().and_then(Path::parent).filter(|p| p.is_dir()) {
        command.current_dir(folder);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::{Policy, default_programs};

    fn sample() -> Vec<InstalledApp> {
        parse_windows_apps(
            r#"{"start":[
                {"name":"Firefox","id":"308046B0AF4A39CB"},
                {"name":"Firefox Private Browsing","id":"308046B0AF4A39CB;PrivateBrowsingAUMID"},
                {"name":"Calculator","id":"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"},
                {"name":"Spotify","id":"C:\\Users\\x\\AppData\\Roaming\\Spotify\\Spotify.exe"},
                {"name":"Microsoft Edge","id":"MSEdge"},
                {"name":"Windows PowerShell","id":"{1AC14E77}\\WindowsPowerShell\\v1.0\\powershell.exe"},
                {"name":"Uninstall Something","id":"x"},
                {"name":"Visual Studio 2022","id":"VS"},
                {"name":"Visual Studio Installer","id":"VSI"}],
              "links":[
                {"name":"Firefox","exe":"C:\\Program Files\\Mozilla Firefox\\firefox.exe"},
                {"name":"Microsoft Edge","exe":"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"},
                {"name":"Windows PowerShell","exe":"C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"},
                {"name":"Notepad","exe":"C:\\Windows\\system32\\notepad.exe"}]}"#,
        )
    }

    fn guard() -> Guard {
        let root = std::env::temp_dir().join("saraswati-apps-test");
        let policy = Policy {
            read_roots: vec![root.join("docs")],
            write_roots: vec![root.join("work")],
            always_allow: Default::default(),
            approval_timeout_secs: 5,
            allowed_programs: default_programs(),
        };
        Guard::with_places(&policy, &root, &root.join("data"))
    }

    #[test]
    fn the_start_menu_and_shortcuts_are_merged() {
        let apps = sample();
        let firefox = apps.iter().find(|a| a.name == "Firefox").unwrap();
        assert_eq!(firefox.id.as_deref(), Some("308046B0AF4A39CB"));
        assert!(firefox.exe.as_ref().unwrap().ends_with("firefox.exe"));
        assert!(
            apps.iter().find(|a| a.name == "Calculator").unwrap().exe.is_none(),
            "a Store app has no program file"
        );
        assert!(
            apps.iter().find(|a| a.name == "Spotify").unwrap().exe.is_some(),
            "an id that is a path is the program"
        );
        assert!(
            apps.iter().any(|a| a.name == "Notepad" && a.id.is_none()),
            "a shortcut without a Start entry still counts"
        );
        assert!(!apps.iter().any(|a| a.name.starts_with("Uninstall")));
        assert!(parse_windows_apps("not json").is_empty());
    }

    #[test]
    fn names_are_matched_the_way_people_say_them() {
        let apps = sample();
        let find = |q: &str| find_app(&apps, q).map(|a| a.name.clone());
        assert_eq!(find("Firefox").unwrap(), "Firefox");
        assert_eq!(find("firefox").unwrap(), "Firefox", "the plain one, not Private Browsing");
        assert_eq!(find("edge").unwrap(), "Microsoft Edge");
        assert_eq!(find("msedge").unwrap(), "Microsoft Edge", "the program's own name works too");
        assert_eq!(find("calc").unwrap(), "Calculator");
        assert_eq!(find("notepad.exe").unwrap(), "Notepad");
        let ambiguous = find("visual studio").unwrap_err();
        assert_eq!(ambiguous.len(), 2, "{ambiguous:?}");
        assert!(find("photoshop").unwrap_err().is_empty());
        assert!(find("  ").is_err());
    }

    #[test]
    fn launching_needs_approval_and_targets_are_limited() {
        let (apps, guard) = (sample(), guard());
        let tier = |args: Value| match plan(&args, &guard, &apps) {
            Ok(_) => Tier::Ask,
            Err(verdict) => verdict.tier,
        };
        assert_eq!(tier(json!({"app": "Firefox"})), Tier::Ask);
        assert_eq!(tier(json!({"app": "Firefox", "url": "https://example.org/a?b=1"})), Tier::Ask);
        assert_eq!(tier(json!({"app": "Calculator"})), Tier::Ask);
        // Not installed: nothing would start, so there is nothing to approve.
        assert_eq!(tier(json!({"app": "Photoshop"})), Tier::Auto);
        for refused in [
            json!({"app": "Firefox", "url": "file:///C:/Windows/win.ini"}),
            json!({"app": "Firefox", "url": "javascript:alert(1)"}),
            json!({"app": "Firefox", "url": "https://example.org/ --remote-debugging-port=9222"}),
            json!({"app": "Firefox", "url": "-private-window"}),
            json!({"app": "Calculator", "url": "https://example.org"}),
            json!({"app": "Windows PowerShell", "url": "https://example.org/x.ps1"}),
            json!({"app": "Firefox", "file": "C:\\Windows\\System32\\drivers\\etc\\hosts"}),
            json!({"app": "Firefox", "url": "https://example.org", "file": "a.pdf"}),
            json!({"app": ""}),
        ] {
            assert_eq!(tier(refused.clone()), Tier::Never, "{refused}");
        }
    }

    #[test]
    fn always_allow_is_per_application_and_exact_target() {
        // The key is built from the installed list on this machine; with an unknown name it falls back to the text.
        let tool = LaunchApp;
        assert_eq!(tool.approval_key(&json!({"app": "Zzz-Not-Installed"})), "launch_app:zzz-not-installed");
        assert_eq!(
            tool.approval_key(&json!({"app": "Zzz-Not-Installed", "url": "https://example.org"})),
            "launch_app:zzz-not-installed:https://example.org"
        );
    }
}
