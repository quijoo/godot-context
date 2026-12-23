<div align="center">

<img src="assets/logo.png" width="128" height="128" alt="gdcontext logo" />

# gdcontext

**Block-level context reader CLI & Agent Skill for Godot projects**

[![Version](https://img.shields.io/badge/version-0.4.0-478CBF?style=flat-square)](Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-edition%202024-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Godot](https://img.shields.io/badge/Godot-.gd%20%7C%20.tscn%20%7C%20.tres-478CBF?style=flat-square&logo=godot-engine&logoColor=white)](https://godotengine.org/)
[![Dependencies](https://img.shields.io/badge/dependencies-0%20crates-2EA043?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MITNC--1.0-orange?style=flat-square)](LICENSE)

[Features](#features) •
[Installation](#installation) •
[Quick Start](#quick-start) •
[Commands](#commands) •
[Development](#development) •
[License](#license)

</div>

---

## Overview

`gdcontext` treats Godot files (`.gd`, `.tscn`, `.tres`) and plain text files as **flat, non-overlapping semantic blocks** — without a daemon, index, or LSP.

Built in pure Rust with **zero external crate dependencies**, it pairs cleanly with standard CLI tools (`fd`, `rg`, `jq`) so AI agents and developers can explore large Godot codebases without flooding context windows.

## Features

- **Godot-native parsing** — Understands GDScript functions, inner classes, signals, `.tscn` scene trees, `ExtResource` paths, and `.tres` resources.
- **`res://` path support** — Pass Godot `res://...` paths (including stack trace line/column numbers) directly inside any project containing `project.godot`.
- **Context-safe batch reading** — Hard `--max-block-lines`, `--max-block-bytes`, and `--max-total-bytes` budgets automatically fold oversized blocks.
- **UNIX-composable** — Compact text output for humans/LLMs, structured JSONL (`--json`) for `jq` pipelines, and NUL-safe `--stdin -0` / `rg --json` ingestion.
- **Zero dependencies & instant startup** — Compiles completely offline with only the Rust standard library.

## Installation

### Prerequisites

- [Rust toolchain](https://rustup.rs) (`cargo`, Rust edition 2024)

### 1. Install CLI

```bash
git clone git@github.com:quijoo/godot-context.git
cd godot-context
cargo install --path . --offline --force
```

Or via `make`:

```bash
make install
```

### 2. Install as an Agent Skill

Compile a native binary and install the self-contained Agent Skill into `<project>/.agents/skills/gdcontext` (auto-detects `.agents` or `.agent`):

**Linux / macOS:**

```bash
./scripts/install-skill.sh /path/to/your-godot-project
# or
make install-skill PROJECT=/path/to/your-godot-project
```

**Windows (PowerShell):**

```powershell
.\scripts\install-skill.ps1 C:\path\to\your-godot-project
```

> [!TIP]
> Pass `--agent-dir <dir>` (or `-AgentDir <dir>` on Windows) to install into a custom agent configuration directory.

## Quick Start

```bash
# 1. Inspect the structure of a directory (NUL-safe)
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline --stdin -0

# 2. Search with ripgrep and map hits to enclosing functions or scene nodes
rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate --input rg

# 3. Map Godot error logs / stack traces directly
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# 4. Search -> filter -> bounded batch read
rg --json 'Health' src/ |
  gdcontext locate --input rg --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768
```

## Commands

| Command | Input | Output | Purpose |
| :--- | :--- | :--- | :--- |
| `outline` | File paths (args or `--stdin [-0]`) | Text / JSONL | Signatures, line ranges, `.tscn` scene trees, inner-class trees, `ExtResource` paths |
| `locate` | `file:line[:col]`, `file:start-end`, JSONL, or `rg --json` (`--input rg`) | Text / JSONL | Map hits to enclosing semantic blocks and deduplicate hits per block |
| `read` | `file`, `file:line`, `file:start-end`, or piped JSONL (`--stdin`) | Verbatim text | Batch-read exact source spans with strict line/byte folding caps |

For complete CLI flags, JSONL schemas, and parser details, see [skill/references/cli-reference.md](skill/references/cli-reference.md).

## Development

```bash
make test   # Run unit and integration tests (cargo test)
make check  # Lint with clippy (cargo clippy --all-targets)
make skill  # Package standalone Agent Skill into dist/gdcontext
```

## License

Licensed under the [**MIT + NO CLAUDE License (MITNC-1.0)**](LICENSE) (`LicenseRef-MITNC-1.0`).
