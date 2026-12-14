//! The fixed table of Sauron item ids the bridge will run, and the ids it never runs.
//!
//! Both lists come from `docs/SAURON.md`. Sauron cannot list its live catalog to an outside
//! program, so nothing here is discovered at run time, and ids outside the table are refused.

/// What running an action does to the person's machine, from least to most intrusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing appears on screen and no setting changes.
    Harmless,
    /// A window or panel appears; nothing else changes.
    ShowsUi,
    /// A Windows or device setting changes (reversible).
    ChangesSetting,
    /// The picture on the display changes (brightness, gamma).
    ChangesDisplay,
    /// The window in front is moved or resized.
    MovesWindow,
    /// Virtual desktops are switched, created or closed.
    ChangesDesktop,
    /// The PC is locked until the person signs in again.
    LocksPc,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Harmless => "harmless",
            Kind::ShowsUi => "shows-ui",
            Kind::ChangesSetting => "changes-setting",
            Kind::ChangesDisplay => "changes-display",
            Kind::MovesWindow => "moves-window",
            Kind::ChangesDesktop => "changes-desktop",
            Kind::LocksPc => "locks-pc",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    pub id: &'static str,
    pub what: &'static str,
    pub kind: Kind,
}

const fn action(id: &'static str, what: &'static str, kind: Kind) -> Action {
    Action { id, what, kind }
}

/// Every id `run_action` accepts.
pub const ACTIONS: &[Action] = &[
    action("sauron:reload", "Reload Sauron's config.toml (no window)", Kind::Harmless),
    action("view:clipboard", "Open Sauron's Clipboard History view", Kind::ShowsUi),
    action("view:snippets", "Open Sauron's Snippets view", Kind::ShowsUi),
    action("view:windows", "Open Sauron's Switch Windows view", Kind::ShowsUi),
    action("view:files", "Open Sauron's Search Files view", Kind::ShowsUi),
    action("view:ai", "Open Sauron's AI Chat view", Kind::ShowsUi),
    action("view:perf", "Open Sauron's Performance view", Kind::ShowsUi),
    action("sauron:settings", "Open Sauron's Settings", Kind::ShowsUi),
    action("sauron:config", "Open Sauron's config.toml in the default editor", Kind::ShowsUi),
    action("sauron:folder", "Open Sauron's data folder", Kind::ShowsUi),
    action("set:settings", "Open Windows Settings", Kind::ShowsUi),
    action("set:display", "Open Windows Settings: Display", Kind::ShowsUi),
    action("set:sound", "Open Windows Settings: Sound", Kind::ShowsUi),
    action("set:bluetooth", "Open Windows Settings: Bluetooth & Devices", Kind::ShowsUi),
    action("set:wifi", "Open Windows Settings: Wi-Fi", Kind::ShowsUi),
    action("set:network", "Open Windows Settings: Network & Internet", Kind::ShowsUi),
    action("set:apps", "Open Windows Settings: Installed Apps", Kind::ShowsUi),
    action("set:defaultapps", "Open Windows Settings: Default Apps", Kind::ShowsUi),
    action("set:personalization", "Open Windows Settings: Personalization", Kind::ShowsUi),
    action("set:power", "Open Windows Settings: Power & Sleep", Kind::ShowsUi),
    action("set:update", "Open Windows Settings: Windows Update", Kind::ShowsUi),
    action("set:storage", "Open Windows Settings: Storage", Kind::ShowsUi),
    action("set:notifications", "Open Windows Settings: Notifications", Kind::ShowsUi),
    action("set:nightlight", "Open Windows Settings: Night Light", Kind::ShowsUi),
    action("set:mouse", "Open Windows Settings: Mouse", Kind::ShowsUi),
    action("set:keyboard", "Open Windows Settings: Keyboard & Typing", Kind::ShowsUi),
    action("set:privacy", "Open Windows Settings: Privacy & Security", Kind::ShowsUi),
    action("set:about", "Open Windows Settings: About This PC", Kind::ShowsUi),
    action("sys:openbin", "Open the Recycle Bin folder (deletes nothing)", Kind::ShowsUi),
    action(
        "gaming:close",
        "Open the Close Background Apps preview (closing needs a key press in Sauron)",
        Kind::ShowsUi,
    ),
    action("sys:darkmode", "Toggle Windows between light and dark mode", Kind::ChangesSetting),
    action("gaming:mouse", "Apply the gaming mouse profile", Kind::ChangesSetting),
    action("gaming:mouse-restore", "Restore the normal mouse profile", Kind::ChangesSetting),
    action("gaming:night", "Toggle Night Mode (display gamma)", Kind::ChangesDisplay),
    action("gaming:brightness:25", "Set display brightness to 25%", Kind::ChangesDisplay),
    action("gaming:brightness:50", "Set display brightness to 50%", Kind::ChangesDisplay),
    action("gaming:brightness:75", "Set display brightness to 75%", Kind::ChangesDisplay),
    action("gaming:brightness:100", "Set display brightness to 100%", Kind::ChangesDisplay),
    action("wm:left-half", "Arrange the window in front: Left Half", Kind::MovesWindow),
    action("wm:right-half", "Arrange the window in front: Right Half", Kind::MovesWindow),
    action("wm:top-half", "Arrange the window in front: Top Half", Kind::MovesWindow),
    action("wm:bottom-half", "Arrange the window in front: Bottom Half", Kind::MovesWindow),
    action("wm:first-third", "Arrange the window in front: First Third", Kind::MovesWindow),
    action("wm:center-third", "Arrange the window in front: Center Third", Kind::MovesWindow),
    action("wm:last-third", "Arrange the window in front: Last Third", Kind::MovesWindow),
    action("wm:first-two-thirds", "Arrange the window in front: First Two Thirds", Kind::MovesWindow),
    action("wm:last-two-thirds", "Arrange the window in front: Last Two Thirds", Kind::MovesWindow),
    action("wm:top-left-quarter", "Arrange the window in front: Top Left Quarter", Kind::MovesWindow),
    action("wm:top-right-quarter", "Arrange the window in front: Top Right Quarter", Kind::MovesWindow),
    action("wm:bottom-left-quarter", "Arrange the window in front: Bottom Left Quarter", Kind::MovesWindow),
    action("wm:bottom-right-quarter", "Arrange the window in front: Bottom Right Quarter", Kind::MovesWindow),
    action("wm:first-fourth", "Arrange the window in front: First Fourth", Kind::MovesWindow),
    action("wm:second-fourth", "Arrange the window in front: Second Fourth", Kind::MovesWindow),
    action("wm:third-fourth", "Arrange the window in front: Third Fourth", Kind::MovesWindow),
    action("wm:last-fourth", "Arrange the window in front: Last Fourth", Kind::MovesWindow),
    action("wm:maximize", "Arrange the window in front: Maximize", Kind::MovesWindow),
    action("wm:almost-maximize", "Arrange the window in front: Almost Maximize", Kind::MovesWindow),
    action("wm:maximize-height", "Arrange the window in front: Maximize Height", Kind::MovesWindow),
    action("wm:maximize-width", "Arrange the window in front: Maximize Width", Kind::MovesWindow),
    action("wm:center", "Arrange the window in front: Center", Kind::MovesWindow),
    action("wm:reasonable-size", "Arrange the window in front: Reasonable Size", Kind::MovesWindow),
    action("wm:restore", "Put the window in front back where it was", Kind::MovesWindow),
    action("wm:next-display", "Move the window in front to the next display", Kind::MovesWindow),
    action("wm:previous-display", "Move the window in front to the previous display", Kind::MovesWindow),
    action("wm:move-up", "Move the window in front to the top edge", Kind::MovesWindow),
    action("wm:move-down", "Move the window in front to the bottom edge", Kind::MovesWindow),
    action("wm:move-left", "Move the window in front to the left edge", Kind::MovesWindow),
    action("wm:move-right", "Move the window in front to the right edge", Kind::MovesWindow),
    action("desk:next", "Switch to the virtual desktop on the right", Kind::ChangesDesktop),
    action("desk:prev", "Switch to the virtual desktop on the left", Kind::ChangesDesktop),
    action("desk:new", "Create a virtual desktop and switch to it", Kind::ChangesDesktop),
    action("desk:close", "Close the current virtual desktop", Kind::ChangesDesktop),
    action("sys:lock", "Lock the PC (the session stays locked until the person signs in)", Kind::LocksPc),
];

/// An id the bridge refuses whatever the caller or the approval says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blocked {
    pub id: &'static str,
    pub name: &'static str,
    pub why: &'static str,
}

pub const BLOCKED: &[Blocked] = &[
    Blocked { id: "sys:sleep", name: "Sleep", why: "it is a power command" },
    Blocked { id: "sys:hibernate", name: "Hibernate", why: "it is a power command" },
    Blocked { id: "sys:signout", name: "Sign Out", why: "it ends the Windows session" },
    Blocked { id: "sys:restart", name: "Restart", why: "it is a power command" },
    Blocked { id: "sys:shutdown", name: "Shut Down", why: "it is a power command" },
    Blocked { id: "sys:emptybin", name: "Empty Recycle Bin", why: "it permanently deletes files" },
    Blocked { id: "sauron:quit", name: "Quit Sauron", why: "it stops the person's running Sauron" },
];

/// The verdict on an id a caller asked to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allowed(&'static Action),
    Blocked(&'static Blocked),
    Unknown,
}

/// Decides whether `id` may be run. The blocklist is checked first and ignores letter case, so a
/// blocked id can never be reached through the table; table ids must match exactly.
pub fn decide(id: &str) -> Decision {
    let id = id.trim();
    if let Some(blocked) = BLOCKED.iter().find(|b| b.id.eq_ignore_ascii_case(id)) {
        return Decision::Blocked(blocked);
    }
    match ACTIONS.iter().find(|a| a.id == id) {
        Some(action) => Decision::Allowed(action),
        None => Decision::Unknown,
    }
}

/// The action to run, or the refusal to show the caller.
pub fn permit(id: &str) -> Result<&'static Action, String> {
    match decide(id) {
        Decision::Allowed(action) => Ok(action),
        Decision::Blocked(blocked) => Err(format!(
            "Refused: `{}` ({}) is blocked in the Sauron bridge because {}. It cannot be run through \
             Saraswati, whatever the approval. The person can do it themselves in Windows or in Sauron.",
            blocked.id, blocked.name, blocked.why
        )),
        Decision::Unknown => Err(format!(
            "Refused: `{}` is not in the bridge's fixed table of Sauron actions. Call `list_actions` for \
             the ids that can be run. Ids for apps, quicklinks, files and automations are not accepted.",
            id.trim()
        )),
    }
}

/// The table as text, one action per line. Blocked ids are never printed here.
pub fn listing() -> String {
    let mut out = format!(
        "{} Sauron actions that `run_action` accepts, one per line as: id | kind | what it does\n\
         Kinds: harmless (nothing visible), shows-ui (a window appears), changes-setting, \
         changes-display, moves-window, changes-desktop, locks-pc.\n",
        ACTIONS.len()
    );
    for action in ACTIONS {
        out.push_str(&format!("{} | {} | {}\n", action.id, action.kind.label(), action.what));
    }
    out.push_str(
        "Not offered: power commands (sleep, hibernate, restart, shut down), signing out, emptying \
         the Recycle Bin and quitting Sauron are blocked in the bridge and always refused.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUST_BE_BLOCKED: [&str; 7] = [
        "sys:sleep",
        "sys:hibernate",
        "sys:signout",
        "sys:restart",
        "sys:shutdown",
        "sys:emptybin",
        "sauron:quit",
    ];

    #[test]
    fn the_blocklist_is_exactly_the_seven_ids() {
        let ids: Vec<&str> = BLOCKED.iter().map(|b| b.id).collect();
        assert_eq!(ids, MUST_BE_BLOCKED);
    }

    #[test]
    fn blocked_ids_are_refused_with_an_explanation() {
        for id in MUST_BE_BLOCKED {
            assert!(matches!(decide(id), Decision::Blocked(b) if b.id == id), "{id}");
            let refusal = permit(id).unwrap_err();
            assert!(refusal.starts_with("Refused") && refusal.contains(id) && refusal.contains("blocked"));
        }
    }

    #[test]
    fn blocked_ids_cannot_be_reached_by_disguise() {
        for id in ["SYS:SHUTDOWN", " sys:shutdown ", "Sauron:Quit", "sys:emptybin\n", "Sys:Sleep"] {
            assert!(matches!(decide(id), Decision::Blocked(_)), "{id:?}");
        }
        for id in ["sys%3Ashutdown", "sys:shutdown/", "sys:shutdown?x=1", "sys: shutdown", "run/sys:restart"]
        {
            assert_eq!(decide(id), Decision::Unknown, "{id:?}");
            assert!(permit(id).is_err());
        }
    }

    #[test]
    fn no_blocked_id_is_in_the_table() {
        for action in ACTIONS {
            assert!(!MUST_BE_BLOCKED.contains(&action.id), "{}", action.id);
            assert!(!BLOCKED.iter().any(|b| b.id.eq_ignore_ascii_case(action.id)));
        }
    }

    #[test]
    fn the_table_holds_the_documented_ids() {
        let ids: Vec<&str> = ACTIONS.iter().map(|a| a.id).collect();
        for id in [
            "sauron:reload",
            "view:clipboard",
            "view:snippets",
            "view:windows",
            "view:files",
            "view:ai",
            "view:perf",
            "sauron:settings",
            "sauron:config",
            "sauron:folder",
            "sys:openbin",
            "gaming:close",
            "sys:darkmode",
            "gaming:night",
            "gaming:mouse",
            "gaming:mouse-restore",
            "desk:next",
            "desk:prev",
            "desk:new",
            "desk:close",
            "sys:lock",
        ] {
            assert!(ids.contains(&id), "{id} is missing");
        }
        for page in [
            "settings",
            "display",
            "sound",
            "bluetooth",
            "wifi",
            "network",
            "apps",
            "defaultapps",
            "personalization",
            "power",
            "update",
            "storage",
            "notifications",
            "nightlight",
            "mouse",
            "keyboard",
            "privacy",
            "about",
        ] {
            assert!(ids.contains(&format!("set:{page}").as_str()), "set:{page} is missing");
        }
        for percent in [25, 50, 75, 100] {
            assert!(ids.contains(&format!("gaming:brightness:{percent}").as_str()));
        }
        assert_eq!(ids.iter().filter(|id| id.starts_with("wm:")).count(), 30);
        assert_eq!(ids.iter().filter(|id| id.starts_with("set:")).count(), 18);
        assert_eq!(ids.len(), 73);
    }

    #[test]
    fn table_ids_are_unique_and_well_formed() {
        let mut seen = std::collections::BTreeSet::new();
        for action in ACTIONS {
            assert!(seen.insert(action.id), "{} is listed twice", action.id);
            assert!(!action.what.is_empty());
            assert!(
                action
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ':' || c == '-'),
                "{}",
                action.id
            );
            for prefix in ["app:", "ql:", "file:"] {
                assert!(!action.id.starts_with(prefix), "{} is a dynamic id", action.id);
            }
        }
    }

    #[test]
    fn kinds_match_the_documented_effects() {
        let kind = |id: &str| match decide(id) {
            Decision::Allowed(action) => action.kind,
            other => panic!("{id} should be allowed, got {other:?}"),
        };
        assert_eq!(kind("sauron:reload"), Kind::Harmless);
        assert_eq!(ACTIONS.iter().filter(|a| a.kind == Kind::Harmless).count(), 1);
        assert_eq!(kind("view:perf"), Kind::ShowsUi);
        assert_eq!(kind("set:display"), Kind::ShowsUi);
        assert_eq!(kind("sys:openbin"), Kind::ShowsUi);
        assert_eq!(kind("sys:darkmode"), Kind::ChangesSetting);
        assert_eq!(kind("gaming:brightness:50"), Kind::ChangesDisplay);
        assert_eq!(kind("wm:left-half"), Kind::MovesWindow);
        assert_eq!(kind("desk:new"), Kind::ChangesDesktop);
        assert_eq!(kind("sys:lock"), Kind::LocksPc);
    }

    #[test]
    fn unknown_ids_are_refused() {
        for id in [
            "",
            "   ",
            "nope",
            "app:Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            "ql:g",
            "file:C:\\Windows\\notepad.exe",
            "set:nonexistent",
            "wm:explode",
            "gaming:brightness:60",
            "SAURON:RELOAD",
            "sauron:reload extra",
        ] {
            assert_eq!(decide(id), Decision::Unknown, "{id:?}");
            let refusal = permit(id).unwrap_err();
            assert!(refusal.starts_with("Refused") && refusal.contains("list_actions"), "{refusal}");
        }
    }

    #[test]
    fn allowed_ids_are_permitted_and_trimmed() {
        assert_eq!(permit("sauron:reload").unwrap().id, "sauron:reload");
        assert_eq!(permit("  sys:lock\n").unwrap().id, "sys:lock");
    }

    #[test]
    fn the_listing_has_one_line_per_action_and_no_blocked_ids() {
        let text = listing();
        for action in ACTIONS {
            let line = format!("{} | {} | {}", action.id, action.kind.label(), action.what);
            assert_eq!(text.lines().filter(|l| *l == line).count(), 1, "{line}");
        }
        assert_eq!(text.lines().count(), ACTIONS.len() + 3);
        for id in MUST_BE_BLOCKED {
            assert!(!text.contains(id), "{id} must not be listed");
        }
        assert!(text.contains("sauron:reload | harmless | "));
    }
}
