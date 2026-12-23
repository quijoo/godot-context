---
name: gdcontext
description: >-
  Block-level context reader for Godot projects (GDScript .gd, scenes .tscn,
  resources .tres) and plain text files. Use when exploring Godot codebases,
  inspecting scene trees and signal connections, mapping ripgrep or error-log
  line hits to enclosing functions or scene nodes, or batch-reading multiple
  line spans with fd/rg/jq pipelines without loading entire files into context.
compatibility: >-
  Bundled binary in `scripts/gdcontext` (or `scripts/gdcontext.exe` on Windows)
  matches the OS it was installed on. To install or rebuild for another OS, run
  `scripts/install-skill.sh <project_dir>` (Linux/macOS) or
  `scripts/install-skill.ps1 <project_dir>` (Windows) from the `gdcontext`
  source repository (requires Rust `cargo`, zero external crate dependencies).
---

# gdcontext: Block-Level Godot Context Reader

`gdcontext` treats Godot files (`.gd`, `.tscn`, `.tres`) and plain text as **flat, non-overlapping semantic blocks** without a daemon, index, or LSP. It handles only **structural overview (`outline`), hit-to-block mapping (`locate`), and bounded raw reading (`read`)** — pair it with `fd`, `rg`, and `jq`.

## Running the Binary

Prefer the bundled executable at `<SKILL_DIR>/scripts/gdcontext` (or `scripts/gdcontext.exe` on Windows) so the version always matches this skill; only fall back to `gdcontext` on `PATH` if its `--version` matches. All commands accept Godot `res://...` paths directly when invoked inside a project containing `project.godot` (normalized to relative paths in output).

## Choose Workflow by Task

| Task | Workflow |
|---|---|
| Explore an unfamiliar module or scene tree | `gdcontext outline <files>` (or `fd ... -0 . <subdir>/ \| gdcontext outline --stdin -0`) |
| Find a known symbol, string, or call site | Skip `outline`; run `rg --json '<pat>' <subdir>/ \| gdcontext locate --input rg` |
| Map Godot stack-trace / error lines | `gdcontext locate res://path/to/file.gd:45:12 ...` |
| Read matched blocks with context safety | `locate --json [\| jq -c ...] \| gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768` |

> **Scope your scans**: Do not run `outline` across an entire large repository at once (full-repo text outlines can exceed 1 MB). Always narrow `fd`/`rg` to the relevant subdirectory or file list first.

## Commands at a Glance

| Command | Input | Output | Purpose |
|---|---|---|---|
| `outline` | File paths (args or `--stdin [-0]`) | Text / JSONL (`Block`) | Signatures, line ranges, `.tscn` scene trees, `.gd` inner-class member trees, `ExtResource` paths |
| `locate` | `file:line[:col]`, `file:start-end`, JSONL, or `rg --json` (`--input rg`) | Text / JSONL (`LocatedBlock`) | Map hits to enclosing blocks; deduplicate hits per block; show sparse ancestor trees in text mode |
| `read` | `file`, `file:line`, `file:start-end`, or piped JSONL (`--stdin`) | Raw text spans (no `--json`) | Batch-read exact verbatim lines in request order with hard line/byte folding budgets |

## Core Pipeline Recipes

```bash
# 1. Structure scan of a specific directory (NUL-safe)
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline --stdin -0

# 2. Search and locate enclosing functions / inner-class methods / scene nodes
rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate --input rg

# 3. Search → filter → bounded batch read
rg --json 'Health' src/ |
  gdcontext locate --input rg --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "inner_class" or .block.kind == "node")' |
  gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768

# 4. Inspect git-changed files (skip deleted files) or Godot res:// stack traces
git diff --name-only --diff-filter=ACMRT -z | gdcontext outline --stdin -0
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88
```

## Key Rules & Constraints

- **Text for reading, JSONL for pipes**: Use default text mode when reading `outline`/`locate` directly (far more compact than JSONL). Pass `--json` only when piping to `jq` or `read --stdin`. Nested `.gd` inner-class members and `.tscn` child nodes include an optional `"scope": [...]` ancestor array in JSONL.
- **Guard context size on `read`**: Always pass `--max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768` on dynamic pipelines. `--max-total-bytes` is a **strict stdout byte cap** (covering headers, raw bodies, and `[folded]` summary lines). For huge `.tres` outlines, filter with `outline --json | jq -c 'select(.kind != "sub_resource")'`.
- **`rg --json` + `--input rg`**: Never pipe plain `rg -n` into `--input rg`, and never combine `-0` with `--input rg`. Use `-0` only with NUL-delimited sources (`fd -0`, `find -print0`, `git ... -z`).
- **Resilience & exit codes**: Partial failures (missing files, out-of-bounds spans, malformed entries) log to `stderr` without blocking valid items (`exit 1`); folded spans and empty `--stdin` streams succeed (`exit 0`); invalid CLI flags return `exit 2`.

## Detailed Reference

For full CLI flags, text output examples, JSONL schemas (`Range`/`Block`/`LocatedBlock` + `scope`), closed `kind` enumerations, parser details, and the full tool composition matrix, read [references/cli-reference.md](./references/cli-reference.md).
