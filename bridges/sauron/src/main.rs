//! `saraswati-sauron-bridge`: an MCP server over stdio that exposes the Sauron launcher as tools.
//!
//! Sauron's only outside entry point is the `sauron://` deeplink, so every action here is
//! `sauron.exe --deeplink "sauron://..."` handed to the instance that is already running. The
//! bridge never starts, stops, restarts or edits Sauron. See `docs/SAURON.md`.
//!
//! Standard output carries the protocol, so anything for a person goes to standard error.

mod actions;
mod deeplink;
mod sauron;

use std::process::ExitCode;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::transport::stdio;
use rmcp::{ServiceExt, tool, tool_router};

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct RunActionRequest {
    /// An action id from `list_actions`, for example `sauron:reload`.
    id: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct SearchRequest {
    /// The text to type into Sauron's search box.
    query: String,
}

/// Every tool answers the same thing where there can be no Sauron.
fn windows_only() -> Result<(), String> {
    if cfg!(windows) { Ok(()) } else { Err(sauron::NOT_WINDOWS.to_string()) }
}

/// Runs blocking work (starting a process, waiting for a file) off the async thread.
async fn blocking<F>(work: F) -> Result<String, String>
where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|e| Err(format!("the bridge failed internally: {e}")))
}

fn list_actions_text() -> Result<String, String> {
    windows_only()?;
    Ok(actions::listing())
}

fn run_action_blocking(id: &str) -> Result<String, String> {
    windows_only()?;
    // The table and the blocklist are checked before anything touches the machine.
    let action = actions::permit(id)?;
    let sent = sauron::deliver(&deeplink::run_url(action.id))?;
    Ok(format!("{} [{}]: {sent}", action.what, action.kind.label()))
}

fn search_blocking(query: &str) -> Result<String, String> {
    windows_only()?;
    let query = deeplink::check_query(query)?;
    sauron::deliver(&deeplink::search_url(query))
}

fn open_blocking() -> Result<String, String> {
    windows_only()?;
    sauron::deliver(&deeplink::open_url())
}

#[derive(Debug, Clone)]
struct SauronBridge;

#[tool_router(server_handler)]
impl SauronBridge {
    #[tool(
        description = "Report whether the Sauron launcher is installed and running on this PC, with its paths and version. Read-only: changes nothing and shows nothing."
    )]
    async fn status(&self) -> Result<String, String> {
        blocking(sauron::status).await
    }

    #[tool(
        description = "List the Sauron actions that run_action accepts, one per line as `id | kind | what it does`. Read-only. The kind says what the person will see: harmless, shows-ui, changes-setting, changes-display, moves-window, changes-desktop or locks-pc."
    )]
    async fn list_actions(&self) -> Result<String, String> {
        list_actions_text()
    }

    #[tool(
        description = "Run one Sauron action by id on the person's PC, for example `sauron:reload`. Only ids from list_actions are accepted. Power commands, signing out, emptying the Recycle Bin and quitting Sauron are always refused. Most actions are visible on the person's screen. The result says whether the running Sauron accepted the request, not whether the action worked."
    )]
    async fn run_action(
        &self,
        Parameters(RunActionRequest { id }): Parameters<RunActionRequest>,
    ) -> Result<String, String> {
        blocking(move || run_action_blocking(&id)).await
    }

    #[tool(
        description = "Show Sauron's launcher window (the Eye) on the person's screen with the given text typed in its search box. Nothing is run; the person picks a result."
    )]
    async fn search(
        &self,
        Parameters(SearchRequest { query }): Parameters<SearchRequest>,
    ) -> Result<String, String> {
        blocking(move || search_blocking(&query)).await
    }

    #[tool(description = "Show Sauron's launcher window (the Eye) on the person's screen. Nothing is run.")]
    async fn open(&self) -> Result<String, String> {
        blocking(open_blocking).await
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let service = match SauronBridge.serve(stdio()).await {
        Ok(service) => service,
        Err(error) => {
            eprintln!("saraswati-sauron-bridge: could not start serving on stdio: {error}");
            return ExitCode::FAILURE;
        }
    };
    match service.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("saraswati-sauron-bridge: stopped with an error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_and_unknown_ids_are_refused_before_anything_runs() {
        // These return before `deliver`, so no process is started and Sauron is never involved.
        for id in ["sys:shutdown", "sys:restart", "sys:sleep", "sys:hibernate", "sys:signout", "sys:emptybin"]
        {
            let refusal = run_action_blocking(id).unwrap_err();
            if cfg!(windows) {
                assert!(refusal.contains("blocked"), "{refusal}");
            } else {
                assert_eq!(refusal, sauron::NOT_WINDOWS);
            }
        }
        let quit = run_action_blocking("sauron:quit").unwrap_err();
        let unknown = run_action_blocking("app:calc").unwrap_err();
        let empty = search_blocking("   ").unwrap_err();
        if cfg!(windows) {
            assert!(quit.contains("blocked") && quit.contains("stops the person's running Sauron"), "{quit}");
            assert!(unknown.contains("not in the bridge's fixed table"), "{unknown}");
            assert!(empty.contains("empty"), "{empty}");
        } else {
            for refusal in [quit, unknown, empty] {
                assert_eq!(refusal, sauron::NOT_WINDOWS);
            }
        }
    }

    #[test]
    fn the_listing_is_offered_on_windows_only() {
        let listing = list_actions_text();
        assert_eq!(listing.is_ok(), cfg!(windows));
        match listing {
            Ok(text) => {
                assert!(text.contains("sauron:reload | harmless"));
                assert!(!text.contains("sauron:quit") && !text.contains("sys:shutdown"));
            }
            Err(message) => assert_eq!(message, sauron::NOT_WINDOWS),
        }
    }
}
