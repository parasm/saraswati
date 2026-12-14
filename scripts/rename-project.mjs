// One-off: renames the project from its working name "Hearth" to "Saraswati" in every tracked
// source, script and document, and moves the crate folders. Kept in the repo as a record of
// what was changed mechanically (see docs/DECISIONS.md D-011).
//
// Left alone on purpose:
//   - BRIEF.md and docs/research/ (the assignment and the research, as written at the time);
//   - the token HEARTH_OK, which acceptance check 5 takes literally from the brief;
//   - the project folder's own path (C:\Users\paras\hearth) until the folder itself is renamed;
//   - web/ (renamed by its own build) and generated or binary files.
//
// Usage: node scripts/rename-project.mjs        (from the repo root, with a clean git state)
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";

const git = (...args) => execFileSync("git", args, { encoding: "utf8" });
const SKIP = [/^BRIEF\.md$/, /^docs\/research\//, /^docs\/REVIEW_v1\.md$/, /^web\//, /^Cargo\.lock$/, /^app\/src-tauri\/icons\//, /^scripts\/rename-project\.mjs$/];
const BINARY = /\.(png|ico|icns|jpg|jpeg|gif|woff2?|ttf|lock|db|gguf)$/i;

const files = git("ls-files").split(/\r?\n/).filter(f => f && !SKIP.some(r => r.test(f)) && !BINARY.test(f) && existsSync(f));
let changed = 0;
for (const file of files) {
  const before = readFileSync(file, "utf8");
  const after = before
    .replaceAll("HEARTH_OK", "\u0000TOKEN\u0000")
    // The project folder keeps its name for now: C:\Users\paras\hearth, /c/Users/paras/hearth.
    .replace(/(paras[\\/]+)hearth(?![-\w.])/g, "$1\u0000FOLDER\u0000")
    .replaceAll("HEARTH", "SARASWATI")
    .replaceAll("Hearth", "Saraswati")
    .replaceAll("hearth", "saraswati")
    .replaceAll("\u0000TOKEN\u0000", "HEARTH_OK")
    .replaceAll("\u0000FOLDER\u0000", "hearth");
  if (after !== before) {
    writeFileSync(file, after);
    changed++;
  }
}
console.log(`rewrote ${changed} of ${files.length} files`);

for (const name of ["core", "server", "cli", "mcp-test"]) {
  if (existsSync(`crates/hearth-${name}`)) {
    git("mv", `crates/hearth-${name}`, `crates/saraswati-${name}`);
    console.log(`moved crates/hearth-${name} -> crates/saraswati-${name}`);
  }
}
