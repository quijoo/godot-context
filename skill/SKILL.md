---
name: gdcontext
description: >-
  Block-level context reader for Godot projects (.gd, .tscn, .tres) and plain
  text. Use to inspect structure and scene trees, map ripgrep or stack-trace
  hits to enclosing functions or nodes, or batch-read bounded line spans with
  fd/rg/jq without loading whole files.
compatibility: >-
  Uses bundled scripts/gdcontext (or scripts/gdcontext.exe on Windows). Install
  prebuilt bundles (Linux x86_64, macOS arm64, Windows x86_64) via
  scripts/install-skill.sh or scripts/install-skill.ps1, or pass --from-source
  to build locally with Rust cargo.
---

# gdcontext

Stateless block-level reader for Godot (`.gd`, `.tscn`, `.tres`) and plain text. Pair with `fd`, `rg`, and `jq`:

- **`outline`** — structural overview (signatures, line ranges, `.tscn` scene trees, `.gd` inner-class trees, `ExtResource` paths)
- **`locate`** — map `file:line[:col]`, `file:start-end`, JSONL, or piped `rg --json` hits to enclosing blocks (deduplicated)
- **`read`** — batch-read exact verbatim spans in request order with hard byte-folding budgets (text only, no `--json`)

Prefer `<SKILL_DIR>/scripts/gdcontext` (`scripts/gdcontext.exe` on Windows); fall back to `gdcontext` on `PATH` only if `--version` matches. All commands auto-read piped stdin (auto-detecting NUL vs newline and `rg --json`) when no positional args are given, and accept `res://...` paths inside projects containing `project.godot`.

## Recipes

```bash
# Explore a subdirectory (scope scans; avoid outlining an entire large repo)
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline

# Inspect git-changed files (skip deleted)
git diff --name-only --diff-filter=ACMRT -z | gdcontext outline

# Search and locate enclosing functions / inner-class methods / scene nodes
rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate

# Map Godot stack-trace / error lines directly
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# Search -> filter -> bounded batch read
rg --json 'Health' src/ |
  gdcontext locate --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "inner_class" or .block.kind == "node")' |
  gdcontext read --max-bytes 16384 --max-total 32768
```

## Rules

- **Text for reading, `--json` for pipes**: Default text output is much more compact than JSONL; pass `--json` only when piping to `jq` or `read`.
- **Skip `outline` for known symbols**: Go straight to `rg --json ... | gdcontext locate`.
- **Bound dynamic `read` pipelines**: Always pass `--max-bytes 16384 --max-total 32768` (`--max-total` is a strict stdout cap). For huge `.tres` outlines, filter with `outline --json | jq -c 'select(.kind != "sub_resource")'`.
- **Use `rg --json` for ripgrep pipes**: `locate` auto-detects `rg --json` streams (never pipe plain `rg -n` when multi-line or non-UTF-8 safety matters) and all commands auto-detect NUL-delimited stdin (`fd -0`, `find -print0`, `git ... -z`).
- **Exit codes**: Partial failures log to `stderr` without blocking valid items (`exit 1`); folded spans and empty stdin succeed (`exit 0`); invalid CLI flags exit `2`.

## Reference

Full flags, JSONL schemas (`Range`/`Block`/`LocatedBlock` + `scope`), closed `kind` enums, and parser details: [references/cli-reference.md](./references/cli-reference.md).
