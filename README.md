# gdcontext

Block-level file reading CLI tool and Agent Skill for Godot projects (`.gd`, `.tscn`, `.tres`) and plain text files.

`gdcontext` parses Godot files into flat, non-overlapping semantic blocks without requiring a daemon, index, or LSP. It focuses on three composable commands designed to pair with `fd`, `rg`, and `jq`:

- **`outline`** — Structural overview of GDScript signatures, inner classes, `.tscn` scene trees, `ExtResource` paths, and line ranges.
- **`locate`** — Maps `file:line[:col]`, `file:start-end`, or `rg --json` hits to their enclosing blocks.
- **`read`** — Batch-reads verbatim line spans with hard line and byte folding budgets to protect AI context windows.

Zero external Rust crate dependencies.

## Installation

### Prerequisites

- [Rust toolchain](https://rustup.rs) (`cargo`, Rust edition 2024)

### Install CLI

```bash
git clone git@github.com:quijoo/godot-context.git
cd godot-context
cargo install --path . --offline --force
```

Or using `make`:

```bash
make install
```

### Install as an Agent Skill

Build a native binary and install the skill into your Godot project's `.agents/skills/gdcontext` (or `.agent/skills/gdcontext`):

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

Use `--agent-dir <dir>` (or `-AgentDir <dir>` on Windows) to override the target agent directory.

## Quick Usage

```bash
# Structural outline of a directory
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline --stdin -0

# Search with ripgrep and locate enclosing functions or scene nodes
rg --json -g '*.gd' -g '*.tscn' 'receive_hit' src/ | gdcontext locate --input rg

# Locate from Godot res:// stack traces
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# Search -> filter -> bounded batch read
rg --json 'Health' src/ |
  gdcontext locate --input rg --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384 --max-total-bytes 32768
```

For full CLI flags and JSONL schemas, see [skill/references/cli-reference.md](skill/references/cli-reference.md).

## Development

```bash
make test   # Run tests (cargo test)
make check  # Run clippy (cargo clippy --all-targets)
make skill  # Package skill into dist/gdcontext
```

## License

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE) (`LicenseRef-MITNC-1.0`).
