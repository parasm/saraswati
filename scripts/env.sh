#!/usr/bin/env bash
# Sourced by accept.sh and helper scripts. Puts Saraswati's user-level tools on PATH.
# Everything here is per-user; nothing is installed system-wide. Grows as phases install tools.

SARASWATI_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export SARASWATI_ROOT

# Rust (rustup, per-user). The interactive shell PATH on this PC is sometimes stale, so add it.
if [ -d "$HOME/.cargo/bin" ]; then
  PATH="$HOME/.cargo/bin:$PATH"
fi

# Tools unpacked under <repo>/tools (git-ignored): node, uv, ollama, llama.cpp, llmfit.
for d in "$SARASWATI_ROOT"/tools/node "$SARASWATI_ROOT"/tools/uv "$SARASWATI_ROOT"/tools/ollama \
         "$SARASWATI_ROOT"/tools/llama.cpp "$SARASWATI_ROOT"/tools/llmfit; do
  if [ -d "$d" ]; then
    PATH="$d:$PATH"
  fi
done

# The release build of the CLI.
PATH="$SARASWATI_ROOT/target/release:$PATH"
export PATH

# uv keeps its downloads and its Python inside the repo's tools folder, not in the user profile.
export UV_CACHE_DIR="$SARASWATI_ROOT/tools/uv-cache"
export UV_PYTHON_INSTALL_DIR="$SARASWATI_ROOT/tools/uv-python"
