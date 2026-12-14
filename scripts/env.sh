#!/usr/bin/env bash
# Sourced by accept.sh and helper scripts. Puts Hearth's user-level tools on PATH.
# Everything here is per-user; nothing is installed system-wide. Grows as phases install tools.

HEARTH_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export HEARTH_ROOT

# Rust (rustup, per-user). The interactive shell PATH on this PC is sometimes stale, so add it.
if [ -d "$HOME/.cargo/bin" ]; then
  PATH="$HOME/.cargo/bin:$PATH"
fi

# Tools unpacked under <repo>/tools (git-ignored): node, uv, ollama, llama.cpp, llmfit.
for d in "$HEARTH_ROOT"/tools/node "$HEARTH_ROOT"/tools/uv "$HEARTH_ROOT"/tools/ollama \
         "$HEARTH_ROOT"/tools/llama.cpp "$HEARTH_ROOT"/tools/llmfit; do
  if [ -d "$d" ]; then
    PATH="$d:$PATH"
  fi
done

# The release build of the CLI.
PATH="$HEARTH_ROOT/target/release:$PATH"
export PATH
