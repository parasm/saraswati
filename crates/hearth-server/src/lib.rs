//! Hearth server: REST + SSE on 127.0.0.1 over `hearth-core`, plus the built web UI.
//!
//! This is a library so that `hearth serve` (the CLI) and the Tauri shell can both start it
//! in-process. The API arrives in Phase 4.

/// Default loopback port. Chosen away from 8080 (llama-server's default) and 11434 (Ollama).
pub const DEFAULT_PORT: u16 = 7777;

/// The server reports the core version it was built against.
pub fn version() -> &'static str {
    hearth_core::VERSION
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_port_is_not_a_known_neighbour() {
        assert!(![8080, 11434, 8096, 7878, 8989, 9696, 6767].contains(&super::DEFAULT_PORT));
    }
}
