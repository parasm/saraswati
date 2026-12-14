#!/usr/bin/env bash
# Hearth acceptance checks: the definition of done (BRIEF.md section 8).
#
#   scripts/accept.sh v1            checks 1-13
#   scripts/accept.sh all           checks 1-16
#   scripts/accept.sh <name>...     only the named checks (for example: build probe)
#
# One line per check: PASS, FAIL or SKIP with a reason. Exit status is non-zero if any check
# fails. SKIP is allowed only where the brief allows it. Detailed output of each check goes to
# target/accept/<name>.log.
#
# On Windows run this with Git Bash ("C:\Program Files\Git\bin\bash.exe" scripts/accept.sh v1),
# or use scripts\accept.ps1. Plain `bash` on PATH is the WSL launcher and has no distro.

set -u
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 2
# shellcheck source=scripts/env.sh
. scripts/env.sh

LOGDIR="$HEARTH_ROOT/target/accept"
mkdir -p "$LOGDIR"

MSG=""
NOT_YET=1 # return code for "not implemented": counted as FAIL, never as SKIP

# --- checks -------------------------------------------------------------------------------
# Each check sets MSG and returns 0 (PASS), 1 (FAIL) or 2 (SKIP, only where the brief allows).

check_build() {
  cargo build --release --workspace || { MSG="cargo build --release failed"; return 1; }
  cargo test --workspace || { MSG="cargo test failed"; return 1; }
  cargo fmt --all -- --check || { MSG="cargo fmt --check found unformatted code"; return 1; }
  cargo clippy --workspace --all-targets -- -D warnings || { MSG="cargo clippy reported warnings"; return 1; }
  if [ ! -f web/package.json ]; then
    MSG="Rust build, tests, fmt and clippy are clean, but the web UI is not scaffolded yet (Phase 6)"
    return 1
  fi
  (cd web && npm run build) || { MSG="web UI build failed"; return 1; }
  MSG="release build, tests, fmt, clippy and web build are clean"
}

check_probe()          { MSG="not implemented yet (Phase 1)"; return $NOT_YET; }
check_runtime()        { MSG="not implemented yet (Phase 3)"; return $NOT_YET; }
check_gpu()            { MSG="not implemented yet (Phase 3)"; return $NOT_YET; }
check_chat()           { MSG="not implemented yet (Phase 4)"; return $NOT_YET; }
check_tools_read()     { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
check_tools_ask()      { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
check_tools_deny()     { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
check_injection()      { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
check_mcp()            { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
# Sauron was found on this machine (C:\Users\paras\sauron), so this check may not SKIP.
check_sauron()         { MSG="not implemented yet (Phase 5)"; return $NOT_YET; }
check_bench()          { MSG="not implemented yet (Phase 3)"; return $NOT_YET; }
check_ui()             { MSG="not implemented yet (Phase 6)"; return $NOT_YET; }
check_finetune_smoke() { MSG="not implemented yet (Phase 7)"; return $NOT_YET; }
check_heretic_smoke()  { MSG="not implemented yet (Phase 7)"; return $NOT_YET; }
check_import()         { MSG="not implemented yet (Phase 7)"; return $NOT_YET; }

# --- harness ------------------------------------------------------------------------------

V1_CHECKS="build probe runtime gpu chat tools-read tools-ask tools-deny injection mcp sauron bench ui"
V2_CHECKS="finetune-smoke heretic-smoke import"
ALL_CHECKS="$V1_CHECKS $V2_CHECKS"

number_of() {
  local n=0 c
  for c in $ALL_CHECKS; do
    n=$((n + 1))
    if [ "$c" = "$1" ]; then printf '%02d' "$n"; return 0; fi
  done
  return 1
}

case "${1:-}" in
  v1)  SELECTED="$V1_CHECKS" ;;
  all) SELECTED="$ALL_CHECKS" ;;
  "")  echo "usage: scripts/accept.sh v1 | all | <check>..." >&2; exit 2 ;;
  *)   SELECTED="$*" ;;
esac

pass=0; fail=0; skip=0
for name in $SELECTED; do
  num="$(number_of "$name")" || { echo "unknown check: $name (known: $ALL_CHECKS)" >&2; exit 2; }
  fn="check_${name//-/_}"
  MSG=""
  # Run in the current shell so MSG survives; send the check's own output to its log.
  exec 3>&1 4>&2
  exec >"$LOGDIR/$name.log" 2>&1
  "$fn"
  rc=$?
  exec 1>&3 2>&4 3>&- 4>&-
  case $rc in
    0) status=PASS; pass=$((pass + 1)) ;;
    2) status=SKIP; skip=$((skip + 1)) ;;
    *) status=FAIL; fail=$((fail + 1)) ;;
  esac
  printf '%s  %s %-15s %s\n' "$status" "$num" "$name" "$MSG"
done

echo "---"
echo "$pass passed, $fail failed, $skip skipped (logs: target/accept/)"
[ "$fail" -eq 0 ]
