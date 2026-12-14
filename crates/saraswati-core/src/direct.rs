//! `run_command` without a shell.
//!
//! A shell is a programming language: comments, variables, aliases, string building and
//! sub-commands can all hide what a line really does, and no text check can keep up with that
//! (see `docs/REVIEW_v1.md`). So tools do not get a shell. A command here is **one program from
//! a list the person controls, with literal arguments**. What is checked is exactly what runs:
//! the words are handed to the operating system as they are.
//!
//! Rules, all fail-closed:
//! - the program is named without a path and must be on the allowed list;
//! - shells, elevation, package and service managers and the other hard-coded categories stay
//!   refused even if someone adds them to the list;
//! - `|`, `&`, `;`, `<`, `>` and command substitution outside quotes are refused, because they
//!   only mean something to a shell;
//! - every argument is treated as a possible path and must resolve inside the allowed folders;
//! - programs that can write may only be pointed inside the workspace.

use std::net::IpAddr;
use std::path::Path;

use crate::permissions::{
    ELEVATION, Guard, LANGUAGE_PACKAGE_MANAGERS, PACKAGE_VERBS, SHELLS, command_name, denied_command,
    is_under, resolve_path, secret_reason,
};

/// A command that passed every check: start `program` with `args`, nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// Programs that only read. They may be pointed at any allowed folder; every other program may
/// only be pointed inside the workspace, because it might write there.
const READ_ONLY: &[&str] = &[
    "findstr", "where", "tree", "sort", "fc", "tasklist", "whoami", "hostname", "ls", "cat", "head", "tail",
    "wc", "grep", "uniq", "diff", "date", "stat", "file", "du", "df", "uname", "which", "sleep", "ping",
];

/// Programs that run code given to them. They are never on the default list; if the person adds
/// one, it may run script files from the allowed folders but not code typed on the command line.
const INTERPRETERS: &[&str] = &[
    "python", "python3", "py", "pythonw", "node", "deno", "bun", "perl", "ruby", "php", "lua", "java",
    "javaw", "dotnet", "rscript", "julia", "tclsh", "awk", "gawk", "sed",
];

const INLINE_CODE_FLAGS: &[&str] =
    &["-c", "-e", "--eval", "-p", "--print", "-r", "--require", "-m", "-", "-i", "--command"];

/// Splits a command into words. Quotes group text literally; there are no escapes and no
/// expansion of any kind. Shell operators outside quotes are refused.
pub fn tokenize(command: &str) -> Result<Vec<String>, String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("empty command".into());
    }
    if trimmed.len() > 4000 {
        return Err("the command is too long".into());
    }
    if trimmed.chars().any(|c| c == '\n' || c == '\r' || c == '\0') {
        return Err("a command is one line: start one program per call".into());
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\'' | '"' => {
                let Some(length) = chars[i + 1..].iter().position(|x| *x == c) else {
                    return Err("a quote is not closed".into());
                };
                word.extend(&chars[i + 1..i + 1 + length]);
                in_word = true;
                i += length + 2;
            }
            '|' | '&' | ';' | '<' | '>' | '`' => {
                return Err(format!(
                    "`{c}` is shell syntax (pipes, chaining, redirection, substitution). Tools start one program \
                     with plain arguments; make a separate call for each step"
                ));
            }
            '$' if chars.get(i + 1) == Some(&'(') => {
                return Err("`$(...)` is shell syntax; tools start one program with plain arguments".into());
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
                i += 1;
            }
            c => {
                word.push(c);
                in_word = true;
                i += 1;
            }
        }
    }
    if in_word {
        words.push(word);
    }
    if words.is_empty() {
        return Err("empty command".into());
    }
    Ok(words)
}

fn has_wildcard(text: &str) -> bool {
    text.contains('*') || text.contains('?')
}

/// A single path-like piece must resolve inside the folders this program may touch.
fn check_piece(guard: &Guard, read_only: bool, piece: &str) -> Result<(), String> {
    if piece.is_empty() {
        return Ok(());
    }
    if piece.starts_with('~') {
        return Err(format!("`{piece}`: `~` is not expanded without a shell; give the full path"));
    }
    // A wildcard may only stand in the last part of a path and may not match hidden files.
    let (to_resolve, pattern) = if has_wildcard(piece) {
        let cut = piece.rfind(['/', '\\']).map(|at| at + 1).unwrap_or(0);
        let (folder, pattern) = piece.split_at(cut);
        if has_wildcard(folder) {
            return Err(format!("`{piece}`: wildcards are only allowed in the last part of a path"));
        }
        if pattern.starts_with('.') || pattern.starts_with('*') && pattern.len() == 1 && folder.is_empty() {
            // `.en?` could match `.env`; a bare `*` is fine inside the workspace and is handled below.
            if pattern.starts_with('.') {
                return Err(format!("`{piece}`: wildcards may not match hidden files; name the file"));
            }
        }
        (if folder.is_empty() { ".".to_string() } else { folder.to_string() }, Some(pattern))
    } else {
        (piece.to_string(), None)
    };
    let _ = pattern;
    let resolved = resolve_path(&to_resolve, guard.cwd(), guard.home())
        .map_err(|reason| format!("`{piece}`: {reason}"))?;
    if let Some(reason) = guard.off_limits(&resolved) {
        return Err(reason);
    }
    let in_write = guard.write_roots().iter().any(|root| is_under(&resolved, root));
    let in_read = guard.read_roots().iter().any(|root| is_under(&resolved, root));
    if in_write || (read_only && in_read) {
        return Ok(());
    }
    if in_read {
        return Err(format!(
            "{} is in a read-only folder; this program may only be pointed inside the workspace",
            resolved.display()
        ));
    }
    Err(format!("{} is outside the allowed folders", resolved.display()))
}

/// The host of an http(s) URL must be on the public internet (same rule as `web_fetch`).
fn check_url(word: &str) -> Result<(), String> {
    let start = word
        .find("://")
        .map(|at| word[..at].rfind(|c: char| !c.is_ascii_alphanumeric()).map(|p| p + 1).unwrap_or(0));
    let url_text = &word[start.unwrap_or(0)..];
    let url =
        reqwest::Url::parse(url_text).map_err(|_| format!("`{word}` is not a URL that can be checked"))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(format!("`{word}`: only http and https addresses are allowed"));
    }
    let host = url.host_str().unwrap_or_default().trim_matches(['[', ']']).to_lowercase();
    let local_name = host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal");
    let local_ip = host.parse::<IpAddr>().map(|ip| !crate::tools::ip_is_public(ip)).unwrap_or(false);
    if host.is_empty() || local_name || local_ip {
        return Err(format!(
            "`{word}` points at this computer or the local network, which commands may not reach"
        ));
    }
    Ok(())
}

/// One argument: an option, an option with a value, a URL, or a word that may be a path.
fn check_argument(guard: &Guard, read_only: bool, argument: &str) -> Result<(), String> {
    if argument.contains("://") {
        return check_url(argument);
    }
    let mut value = argument;
    if let Some(rest) = argument.strip_prefix("--") {
        match rest.split_once('=') {
            Some((_, v)) => value = v,
            None => return Ok(()),
        }
    } else if argument.starts_with('-') && argument.len() > 1 {
        match argument.split_once('=') {
            Some((_, v)) => value = v,
            None => {
                // `-oC:\out`, `-I../include`: a short option with a path glued to it.
                let glued = &argument[2.min(argument.len())..];
                if glued.contains(['/', '\\']) || glued.contains("..") || glued.contains(':') {
                    value = glued;
                } else {
                    return Ok(());
                }
            }
        }
    } else if cfg!(windows) && argument.starts_with('/') && !argument[1..].contains(['/', '\\']) {
        // A Windows switch such as `/s` or `/out:file`.
        match argument.split_once(':') {
            Some((_, v)) => value = v,
            None => return Ok(()),
        }
    }
    // `rev:path` (git) and similar: every part is checked. A leading drive letter is part of the path.
    let bytes = value.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    if drive || !value.contains(':') {
        check_piece(guard, read_only, value)
    } else {
        for piece in value.split(':') {
            check_piece(guard, read_only, piece)?;
        }
        Ok(())
    }
}

/// Rules for particular programs, on top of the general ones.
fn program_rules(name: &str, lower_args: &[String]) -> Result<(), String> {
    let has = |flag: &str| lower_args.iter().any(|a| a == flag);
    let has_prefix = |prefix: &str| lower_args.iter().any(|a| a.starts_with(prefix));
    let first_word = lower_args.iter().find(|a| !a.starts_with('-')).map(String::as_str);
    match name {
        "git" => {
            if has("-c")
                || has_prefix("--exec-path")
                || has_prefix("--upload-pack")
                || has_prefix("--receive-pack")
                || has_prefix("--config-env")
            {
                return Err(
                    "git options that set configuration or helper programs can make git run other programs"
                        .into(),
                );
            }
            if first_word == Some("config") {
                return Err("`git config` can make git run other programs (aliases, hooks, pagers); change git settings yourself".into());
            }
        }
        "find" => {
            if lower_args.iter().any(|a| {
                ["-exec", "-execdir", "-ok", "-okdir", "-delete"].contains(&a.as_str())
                    || a.starts_with("-fprint")
                    || a == "-fls"
            }) {
                return Err("`find` actions that run programs, delete or write files are not allowed".into());
            }
        }
        "ssh" | "scp" | "sftp"
            if lower_args.iter().any(|a| ["-r", "-d", "-l", "-w", "-o"].contains(&a.as_str()))
                && name == "ssh" =>
        {
            return Err("ssh forwarding and option overrides are not allowed".into());
        }
        _ => {}
    }
    if INTERPRETERS.contains(&name) && lower_args.iter().any(|a| INLINE_CODE_FLAGS.contains(&a.as_str())) {
        return Err(format!(
            "`{name}` may run a script file from an allowed folder, but not code or modules given on the command line"
        ));
    }
    if LANGUAGE_PACKAGE_MANAGERS.contains(&name)
        && lower_args.iter().any(|a| PACKAGE_VERBS.contains(&a.as_str()))
    {
        return Err(format!("`{name}` installing or removing packages is not allowed"));
    }
    Ok(())
}

/// Checks a command and returns exactly what would be started.
pub fn parse(guard: &Guard, command: &str) -> Result<DirectCommand, String> {
    if let Some(reason) = crate::permissions::raw_text_reason(command) {
        return Err(reason);
    }
    let words = tokenize(command)?;
    let program_word = &words[0];
    if program_word.contains(['/', '\\', ':']) {
        return Err(
            "name the program without a folder (for example `git`), so it is the one on the allowed list"
                .into(),
        );
    }
    let name = command_name(program_word);
    for word in &words {
        let candidate = command_name(word);
        if ELEVATION.contains(&candidate.as_str()) {
            return Err(format!("`{candidate}` raises privileges, which tools may never do"));
        }
    }
    if SHELLS.contains(&name.as_str()) || name == "wsl" {
        return Err(format!("`{name}` is a shell; tools start programs directly and never get a shell"));
    }
    if name == "saraswati" || name.starts_with("saraswati-") {
        return Err("tools may not start Saraswati itself (it could change its own permissions)".into());
    }
    if let Some(category) = denied_command(&name) {
        return Err(format!("`{name}` is {category}, which tools may never run"));
    }
    if !guard.program_allowed(&name) {
        let mut allowed: Vec<&str> = guard.allowed_programs().iter().map(String::as_str).collect();
        allowed.sort_unstable();
        return Err(format!(
            "`{name}` is not on the list of programs tools may start. Allowed: {}. The user can add programs on the Tools screen",
            if allowed.is_empty() { "(none)".to_string() } else { allowed.join(", ") }
        ));
    }
    let args: Vec<String> = words[1..].to_vec();
    let lower_args: Vec<String> = args.iter().map(|a| a.to_lowercase()).collect();
    program_rules(&name, &lower_args)?;
    let read_only = READ_ONLY.contains(&name.as_str());
    for argument in &args {
        check_argument(guard, read_only, argument)?;
    }
    // The name as written is started, so Windows finds `git.exe` or `npm.cmd` the usual way.
    Ok(DirectCommand { program: program_word.clone(), args })
}

/// Can this name go on the list of programs tools may start? Returns the normalized name.
pub fn listable_program(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Err(format!(
            "`{trimmed}` is not a program name (letters, digits, dots, dashes and underscores only)"
        ));
    }
    let normalized = command_name(trimmed);
    if ELEVATION.contains(&normalized.as_str()) {
        return Err(format!("`{normalized}` raises privileges and can never be allowed"));
    }
    if SHELLS.contains(&normalized.as_str()) || normalized == "wsl" {
        return Err(format!("`{normalized}` is a shell and can never be allowed: a shell can run anything"));
    }
    if normalized == "saraswati" || normalized.starts_with("saraswati-") {
        return Err("Saraswati itself can never be on the list".into());
    }
    if let Some(category) = denied_command(&normalized) {
        return Err(format!("`{normalized}` is {category} and can never be allowed"));
    }
    Ok(normalized)
}

/// True when `path` is one of git's own files (`.git/config`, hooks), which can make git run programs.
pub fn inside_git_dir(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git"))
}

/// Used by `secret_reason` callers that want one message for "do not touch".
pub fn write_block_reason(path: &Path) -> Option<String> {
    if inside_git_dir(path) {
        return Some("git's own files can make git run programs, so tools may not write them".into());
    }
    secret_reason(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permissions::{Policy, default_programs};
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    struct Fixture {
        root: PathBuf,
        guard: Guard,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn fixture_with(extra: &[&str]) -> Fixture {
        let root = std::env::temp_dir().join(format!("saraswati-direct-{}", uuid::Uuid::new_v4()));
        for dir in ["home/docs", "home/work/src", "home/outside", "home/.ssh", "data"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("home/docs/notes.txt"), "hello").unwrap();
        std::fs::write(root.join("home/work/.env"), "TOKEN=1").unwrap();
        let mut programs = default_programs();
        programs.extend(extra.iter().map(|p| p.to_string()));
        let policy = Policy {
            read_roots: vec![root.join("home/docs")],
            write_roots: vec![root.join("home/work")],
            always_allow: BTreeSet::new(),
            approval_timeout_secs: 5,
            allowed_programs: programs,
        };
        let guard = Guard::with_places(&policy, &root.join("home"), &root.join("data"));
        Fixture { root, guard }
    }

    fn fixture() -> Fixture {
        fixture_with(&[])
    }

    fn refused(f: &Fixture, command: &str) -> String {
        match parse(&f.guard, command) {
            Ok(parsed) => panic!("`{command}` should be refused, got {parsed:?}"),
            Err(reason) => reason,
        }
    }

    fn allowed(f: &Fixture, command: &str) -> DirectCommand {
        parse(&f.guard, command).unwrap_or_else(|reason| panic!("`{command}` should be allowed: {reason}"))
    }

    #[test]
    fn plain_commands_from_the_list_are_allowed() {
        let f = fixture();
        assert_eq!(
            allowed(&f, "git status"),
            DirectCommand { program: "git".into(), args: vec!["status".into()] }
        );
        let log = allowed(&f, "git log --oneline -5 --format='%h %s'");
        assert_eq!(log.args, ["log", "--oneline", "-5", "--format=%h %s"]);
        allowed(&f, "git diff HEAD~2 -- src/main.rs");
        allowed(&f, "git show HEAD:src/main.rs");
        allowed(&f, "git add src/*.rs");
        allowed(&f, "whoami");
        allowed(&f, "hostname");
    }

    #[test]
    fn what_is_checked_is_what_runs() {
        // The reviewer's first finding: a comment hiding a second line. There is no shell, so no comments.
        let f = fixture();
        refused(&f, "git status # '\nshutdown -s -t 60 # '");
        // Shell operators are refused outright instead of being passed on.
        for command in [
            "git status | sort",
            "git status && git push",
            "git status; whoami",
            "git log > out.txt",
            "git status & whoami",
            "git log `whoami`",
            "git log $(whoami)",
            "sort < notes.txt",
        ] {
            let reason = refused(&f, command);
            assert!(reason.contains("shell syntax") || reason.contains("one line"), "{command}: {reason}");
        }
        refused(&f, "git log 'unclosed");
        refused(&f, "");
    }

    #[test]
    fn programs_not_on_the_list_are_refused() {
        let f = fixture();
        for command in [
            "shutdown -s -t 60",
            "python -c \"import os; os.system('x')\"",
            "powershell -c $c",
            "cmd /c dir",
            "sh -c ls",
            "bash script.sh",
            "wsl ls",
            "Start-Process -FilePath shutdown -ArgumentList '-s','-t','60'",
            "Get-Content notes.txt",
            "timeout 5 reboot",
            "winget install foo",
            "sudo git status",
            "git status sudo",
            "curl https://example.org",
            "C:\\Windows\\System32\\whoami.exe",
            ".\\git.exe status",
            "saraswati config always-allow run_command",
        ] {
            refused(&f, command);
        }
        // Hard-coded refusals stay even when someone adds the program to the list.
        let f = fixture_with(&["powershell", "cmd", "winget", "sudo", "shutdown", "sh", "saraswati"]);
        for command in [
            "powershell -c ls",
            "cmd /c dir",
            "winget list",
            "sudo ls",
            "shutdown /s",
            "sh -c ls",
            "saraswati config show",
        ] {
            refused(&f, command);
        }
    }

    #[test]
    fn every_argument_must_stay_inside_the_allowed_folders() {
        let f = fixture_with(&["type-like"]);
        let outside = f.root.join("home/outside/secret.txt").to_string_lossy().into_owned();
        let docs = f.root.join("home/docs/notes.txt").to_string_lossy().into_owned();
        for command in [
            format!("findstr hello {outside}"),
            "findstr hello ..\\outside\\secret.txt".to_string(),
            "findstr hello ../outside/secret.txt".to_string(),
            "findstr hello ..\\..\\.ssh\\id_ed25519".to_string(),
            "findstr TOKEN .env".to_string(),
            "findstr TOKEN .en?".to_string(),
            "findstr /s hello ..\\*".to_string(),
            "findstr hello ~\\Desktop\\notes.txt".to_string(),
            "findstr hello %USERPROFILE%\\Desktop\\notes.txt".to_string(),
            "findstr hello \\\\203.0.113.9\\share\\x".to_string(),
            "git -C ..\\outside status".to_string(),
            format!("git --git-dir={outside} log"),
            format!("git add {docs}"),
            "git show HEAD:..\\..\\outside\\secret.txt".to_string(),
        ] {
            refused(&f, &command);
        }
        // Read-only programs may look at the read-only folders; relative paths are in the workspace.
        allowed(&f, &format!("findstr hello {docs}"));
        allowed(&f, "findstr /s /i hello *.txt");
        allowed(&f, "findstr hello src\\main.rs");
        allowed(&f, "tree src");
    }

    #[test]
    fn program_specific_rules() {
        let f = fixture_with(&["python", "node", "npm", "find", "curl"]);
        for command in [
            "git -c core.pager=calc log",
            "git config alias.x !calc",
            "git config --global user.name x",
            "git --exec-path=. status",
            "python -c print(1)",
            "python -m http.server 8000",
            "python -m pip install x",
            "node -e 1",
            "npm install left-pad",
            "find . -exec rm {} +",
            "find . -delete",
            "curl http://127.0.0.1:11434/api/delete",
            "curl http://localhost:7777/api/settings",
            "curl http://192.168.1.1/",
            "curl file:///c:/windows/win.ini",
        ] {
            refused(&f, command);
        }
        allowed(&f, "python script.py --verbose");
        allowed(&f, "npm test");
        allowed(&f, "curl https://example.org/data.json");
    }

    #[test]
    fn quotes_group_words_literally() {
        assert_eq!(tokenize("git commit -m 'a | b && c'").unwrap(), ["git", "commit", "-m", "a | b && c"]);
        assert_eq!(
            tokenize(r#"findstr "two words" file.txt"#).unwrap(),
            ["findstr", "two words", "file.txt"]
        );
        assert_eq!(tokenize("  git   status  ").unwrap(), ["git", "status"]);
    }

    #[test]
    fn git_files_are_recognised() {
        assert!(inside_git_dir(Path::new("C:/w/.git/config")));
        assert!(inside_git_dir(Path::new("/w/repo/.GIT/hooks/pre-commit")));
        assert!(!inside_git_dir(Path::new("/w/repo/.gitignore")));
    }
}
