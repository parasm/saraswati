//! Saraswati core: everything important lives here and is reachable from the CLI and the HTTP API.
//!
//! Modules arrive phase by phase (see `docs/PLAN.md`): probe, providers, catalog, agent, tools,
//! permissions, store, jobs.

pub mod agent;
pub mod app;
pub mod apps;
pub mod bench;
pub mod bench_agent;
pub mod catalog;
pub mod comfyui;
pub mod direct;
pub mod hf;
pub mod jobs;
pub mod lab;
pub mod lab_data;
pub mod mcp;
pub mod paths;
pub mod permissions;
pub mod probe;
pub mod providers;
pub mod runtime;
pub mod settings;
pub mod store;
pub mod studio;
pub mod tools;

/// Version of the Saraswati core library, shown by `saraswati --version` and the server's status route.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
