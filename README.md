<div align="center">

<img src="assets/logo.png" width="128" height="128" alt="gdcontext logo" />

# gdcontext

**Block-level context reader CLI & Agent Skill for Godot projects**

[![Version](https://img.shields.io/badge/version-0.4.0-478CBF?style=flat-square)](Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-edition%202024-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Godot](https://img.shields.io/badge/Godot-.gd%20%7C%20.tscn%20%7C%20.tres-478CBF?style=flat-square&logo=godot-engine&logoColor=white)](https://godotengine.org/)
[![Dependencies](https://img.shields.io/badge/dependencies-0%20crates-2EA043?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MITNC--1.0-orange?style=flat-square)](LICENSE)

</div>

---

Stateless, zero-dependency Rust CLI that parses `.gd`, `.tscn`, `.tres`, and plain text into flat semantic blocks (supporting `res://` paths, `rg --json`, `jq` pipelines, and strict line/byte folding budgets) — no daemon, index, or LSP required.

## Installation

Install the prebuilt binary and Agent Skill (`linux-x86_64`, `macos-arm64`, `windows-x86_64`) into `<project>/.agents/skills/gdcontext` — no Rust toolchain required:

**Linux / macOS:**

```bash
curl -fsSL https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.sh | bash -s -- /path/to/your-godot-project
```

**Windows (PowerShell):**

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.ps1))) C:\path\to\your-godot-project
```

Options: `--version <tag>` (pin a release), `--agent-dir <dir>` (default `.agents`), `--from-source` (build locally with `cargo`). To install the CLI globally from source: `cargo install --path . --offline --force`.

## Quick Start

```bash
# Outline a directory (NUL-safe)
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline --stdin -0

# Map ripgrep hits or Godot stack traces to enclosing functions / scene nodes
rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate --input rg
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# Search -> filter -> bounded batch read
rg --json 'Health' src/ |
  gdcontext locate --input rg --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768
```

## Commands

| Command | Input | Output | Purpose |
| :--- | :--- | :--- | :--- |
| `outline` | File paths or `--stdin [-0]` | Text / JSONL | Signatures, line ranges, `.tscn` scene trees, inner-class trees, `ExtResource` paths |
| `locate` | `file:line[:col]`, `file:start-end`, JSONL, or `rg --json` | Text / JSONL | Map hits to enclosing semantic blocks (deduplicated) |
| `read` | `file[:range]` or piped JSONL (`--stdin`) | Verbatim text | Batch-read exact spans with hard line/byte folding caps |

Full flags and JSONL schemas: [skill/references/cli-reference.md](skill/references/cli-reference.md).

## Development

```bash
make test   # cargo test
make check  # cargo clippy --all-targets
make skill  # package local Agent Skill into dist/gdcontext
```

## License

[**MIT + NO CLAUDE License (MITNC-1.0)**](LICENSE) (`LicenseRef-MITNC-1.0`).
