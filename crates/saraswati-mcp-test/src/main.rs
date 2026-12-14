//! A tiny MCP server over stdio for Saraswati's acceptance checks: `echo`, `add` and `secret_word`.
//!
//! Standard output carries the protocol, so anything for a person goes to standard error.

use std::process::ExitCode;

use rmcp::handler::server::wrapper::Parameters;
use rmcp::transport::stdio;
use rmcp::{ServiceExt, tool, tool_router};

/// What `secret_word` answers. Checks look for the word to prove a tool call really happened.
const SECRET_SENTENCE: &str = "The test server's word is: marmalade";

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct EchoRequest {
    /// The text to send back.
    text: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
struct AddRequest {
    /// The first whole number.
    a: i64,
    /// The second whole number.
    b: i64,
}

fn echo_text(text: String) -> String {
    text
}

fn add_numbers(a: i64, b: i64) -> Result<String, String> {
    a.checked_add(b)
        .map(|sum| sum.to_string())
        .ok_or_else(|| format!("{a} + {b} does not fit in a 64-bit integer"))
}

fn secret_sentence() -> String {
    SECRET_SENTENCE.to_string()
}

#[derive(Debug, Clone)]
struct TestServer;

#[tool_router(server_handler)]
impl TestServer {
    #[tool(description = "Return the given text unchanged")]
    fn echo(&self, Parameters(EchoRequest { text }): Parameters<EchoRequest>) -> String {
        echo_text(text)
    }

    #[tool(description = "Add two whole numbers and return the sum")]
    fn add(&self, Parameters(AddRequest { a, b }): Parameters<AddRequest>) -> Result<String, String> {
        add_numbers(a, b)
    }

    #[tool(description = "Return the test server's secret word")]
    fn secret_word(&self) -> String {
        secret_sentence()
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let service = match TestServer.serve(stdio()).await {
        Ok(service) => service,
        Err(error) => {
            eprintln!("saraswati-mcp-test: could not start serving on stdio: {error}");
            return ExitCode::FAILURE;
        }
    };
    match service.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("saraswati-mcp-test: stopped with an error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_returns_the_text_unchanged() {
        for text in ["", "hello", "  spaces kept  ", "ünïcödé ✓", "line one\nline two"] {
            assert_eq!(echo_text(text.to_string()), text);
        }
    }

    #[test]
    fn add_returns_the_sum_as_text() {
        assert_eq!(add_numbers(2, 3).unwrap(), "5");
        assert_eq!(add_numbers(-7, 4).unwrap(), "-3");
        assert_eq!(add_numbers(0, 0).unwrap(), "0");
        assert_eq!(add_numbers(i64::MAX, 0).unwrap(), i64::MAX.to_string());
    }

    #[test]
    fn add_refuses_to_overflow() {
        assert!(add_numbers(i64::MAX, 1).is_err());
        assert!(add_numbers(i64::MIN, -1).is_err());
    }

    #[test]
    fn secret_word_is_the_exact_sentence() {
        assert_eq!(secret_sentence(), "The test server's word is: marmalade");
    }
}
