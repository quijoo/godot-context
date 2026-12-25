<div align="center">

<img src="./assets/Logo.svg" width="112" height="112" alt="gdcontext logo" />

# gdcontext

**Stateless block-level context reader CLI & Agent Skill for Godot.**

[![Version](https://img.shields.io/badge/version-0.6.0-478CBF?style=flat-square)](Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-2024-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Godot](https://img.shields.io/badge/Godot-.gd%20%7C%20.tscn%20%7C%20.tres-478CBF?style=flat-square&logo=godotengine&logoColor=white)](https://godotengine.org/)
[![Dependencies](https://img.shields.io/badge/deps-0-2EA043?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MITNC--1.0-orange?style=flat-square)](LICENSE)

English | [简体中文](README.zh-CN.md)

</div>

Parses `.gd`, `.tscn`, `.tres`, and plain text into **flat semantic blocks** with `res://` resolution, `rg --json` / `jq` pipeline support, and byte-budget folding.

**Scene tree & script outline (`outline`)**

![gdcontext outline demo](./assets/demo_outline.png)

**Search → locate → filter → bounded read (`rg --json` + `locate` + `read`)**

![gdcontext search and bounded read demo](./assets/demo_search.png)

## Install

Install the prebuilt binary and Agent Skill into `<project>/.agents/skills/gdcontext`:

```bash
# Linux / macOS
curl -fsSL https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.sh \
  | bash -s -- /path/to/godot-project
```

```powershell
# Windows (PowerShell)
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.ps1))) C:\path\to\godot-project
```

> Flags: `--version <tag>`, `--agent-dir <dir>`, `--from-source`.

## Commands

| Command | Input | Purpose |
| :--- | :--- | :--- |
| `outline` | Paths or stdin (newline / NUL) | Signatures, line ranges, `.tscn` node trees, inner classes, `ExtResource` paths |
| `locate` | `file:line[:col]`, `file:start-end`, JSONL, `rg --json` | Map hits or stack traces to enclosing semantic blocks with preview (deduplicated) |
| `read` | `file[:range]` or piped JSONL | Batch-read exact spans with byte-folding caps (`--block-bytes`, `--total-bytes`) |

```bash
# Outline a directory
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline

# Locate from ripgrep or Godot stack traces
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# Search -> filter -> bounded read
rg --json 'Health' src/ |
  gdcontext locate --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --block-bytes 4096 --total-bytes 8192
```

See [CLI Reference](skill/references/cli-reference.md) for all flags and JSONL schemas.

## Benchmark

30 multi-hop Godot investigation tasks (5 sessions × 6 tasks, zero-hint, all 30/30) in Antigravity — **No Skill** vs **With `gdcontext` Skill**:

| Model | Total Tokens | Turns | Time |
| :--- | :---: | :---: | :---: |
| **Gemini Neon (Medium)** | 561.3k → **437.2k** (**-22%**) | 29 → **22** (**-24%**) | 267s → **232s** (**-13%**) |
| **Gemini Helium (Medium)** | 776.7k → **467.0k** (**-40%**) | 42 → **25** (**-40%**) | 235s → **161s** (**-31%**) |

## Development

```bash
make test   # cargo test
make check  # cargo clippy --all-targets
make skill  # package skill into dist/gdcontext
```

## License

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)
