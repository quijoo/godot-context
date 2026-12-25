---
name: gdcontext
description: >-
  Navigate and read Godot files (.gd, .tscn, .tres, plain text) by semantic
  block without loading whole files. Inspect script/scene structure with
  resolved ExtResource paths, map ripgrep hits or res:// stack traces to
  enclosing blocks, and batch-read byte-bounded spans.
compatibility: >-
  Uses bundled scripts/gdcontext (scripts/gdcontext.exe on Windows); fall back
  to gdcontext on PATH only if --version matches.
---

# gdcontext

Run `<SKILL_DIR>/scripts/gdcontext` (resolves `res://` via `project.godot`; auto-reads NUL/newline/`rg --json` from stdin when args are omitted).

- **`outline`** — list block signatures, line ranges, `.tscn` trees, and resolved `ExtResource` paths (no bodies)
- **`locate`** — map `rg --json`, `file:line[:col]`, `file:start-end`, or JSONL to deduplicated enclosing blocks with preview
- **`read`** — batch-read exact spans verbatim, text only (folded by `--block-bytes`, `--total-bytes`)

## Examples

```bash
gdcontext outline res://scenes/player.tscn res://scripts/player.gd
fd -e gd -e tscn -0 . src/ | gdcontext outline

rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

gdcontext read --block-bytes 4096 --total-bytes 8192 scripts/combat.gd:36-52 scenes/enemy.tscn:42-49

rg --json 'Health' src/ | gdcontext locate --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --block-bytes 4096 --total-bytes 8192
```

## JSONL Output

```jsonc
// kind: class_decl | signal | const | enum | var | function | inner_class | gd_scene | (ext_|sub_|gd_)?resource | node | connection | editable | text

// outline --json
{"range":{"file":"combat.gd","start_line":36,"end_line":52},"kind":"function","name":"resolve_hit","signature":"func resolve_hit()"}

// locate --json
{"block":{"range":{"file":"enemy.tscn","start_line":42,"end_line":49},"kind":"node","name":"Weapon","scope":["Enemy","Pivot"],"signature":"Weapon (instance=res://weapon.tscn)"},"matches":[{"start_line":45,"end_line":45}]}
```

## Rules

- **Skip for trivial checks**: Use `rg -c` / `rg -n` directly for counts or single-line lookups.
- **Preview before `read`**: Start with `outline` or `locate`; only `read` bodies when needed (don't stack multiple `read` calls in one command).
- **Text by default, `--json` only to pipe**
- **Full reference**: [references/cli-reference.md](./references/cli-reference.md).
