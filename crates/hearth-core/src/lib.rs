//! Hearth core: everything important lives here and is reachable from the CLI and the HTTP API.
//!
//! Modules arrive phase by phase (see `docs/PLAN.md`): probe, providers, catalog, agent, tools,
//! permissions, store, jobs.

pub mod paths;
pub mod permissions;
pub mod probe;
pub mod store;

/// Version of the Hearth core library, shown by `hearth --version` and the server's status route.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
