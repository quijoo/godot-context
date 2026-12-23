# gdcontext CLI & Protocol Reference

## Commands & Flags

### `gdcontext outline [OPTIONS] [FILE]...`
Enumerate structural blocks (signatures and 1-based inclusive line ranges, without bodies) for one or more files.

- `--json`: Output flat `Block` records as JSON Lines (no tree nesting).
- `--stdin`: Read file paths from stdin (newline-delimited by default).
- `-0, --null`: Split stdin paths on NUL bytes (requires `--stdin`).
- `--color <auto|always|never>`: Highlight file headers, line ranges, and tree connectors in text mode (default `auto`: enabled only when stdout is a TTY and `NO_COLOR` is unset; never applied to `--json`).

### `gdcontext locate [OPTIONS] [LOCATION]...`
Map file positions or ranges to their enclosing structural blocks.

- **Accepted inputs**:
  - Positional or `--stdin` text specs: `file:line`, `file:line:col` (column ignored for line mapping), `file:start-end`.
  - Positional or `--stdin` JSONL records: `Range`, `Block`, or `LocatedBlock`.
  - Ripgrep JSON stream via `--input rg`.
- `--json`: Output flat `LocatedBlock` records as JSON Lines (never includes unmatched `.tscn` ancestors).
- `--stdin`: Read locations or JSONL from stdin.
- `-0, --null`: Split stdin entries on NUL bytes (requires `--stdin`; incompatible with `--input rg`).
- `--input rg`: Parse `rg --json` match stream from stdin (maps multi-line `-U` matches via byte offsets; rejects non-UTF-8 paths with an explicit error).
- `--color <auto|always|never>`: Colorize text output (default `auto`).
- **Mapping rules**:
  - Multiple hits inside the same block merge into one `LocatedBlock` with ascending, deduplicated, overlap-merged `matches`.
  - A span crossing multiple blocks returns all covered blocks in file order; uncovered gaps fall back to `kind: "text"`.
  - Hits in unsupported/plain-text files or outside any parsed block fall back to `kind: "text"` with the exact requested span.
  - Godot `res://...` paths are automatically resolved relative to the nearest ancestor directory containing `project.godot` and normalized to relative paths in output.

### `gdcontext read [OPTIONS] [TARGET]...`
Batch-read verbatim raw line spans in exact request order (no implicit merging or expansion, no per-line numbers).

- **Accepted targets**: `file` (whole file), `file:line`, `file:start-end`, or JSONL records (`Range`, `Block`, `LocatedBlock`) via `--stdin` (or positional args). Also accepts `res://...` paths.
- `--stdin`: Read targets or JSONL from stdin.
- `-0, --null`: Split stdin targets on NUL bytes (requires `--stdin`).
- `--max-block-lines <N>`: Fold any requested span whose line count exceeds `N` (`N >= 1`) into `[folded] <file>:<range> (<lines> lines, max_block_lines=<N>)` without printing its body.
- `--max-block-bytes <N>`: Fold any requested span whose raw byte size exceeds `N` (`N >= 1`) into `[folded] <file>:<range> (<lines> lines, <bytes> bytes, max_block_bytes=<N>)`.
- `--max-total-bytes <N>`: Strict cumulative **stdout byte cap** (`N >= 1`) covering all emitted bytes (headers, separators, raw bodies, per-block `[folded]` lines, and the final summary line). When remaining spans would exceed `N`, `read` stops and emits `[folded] <file>:<range> (<lines> lines, <bytes> bytes, max_total_bytes=<N>)` (for 1 remaining span, if it fits) or `[folded] <K> remaining spans omitted (max_total_bytes=<N>)` (reserving room for the summary; if `N` is too small for even the summary line, it is omitted so stdout never exceeds `N`).
- `--color <auto|always|never>`: Highlight headers, line ranges, and `[folded]` tags (raw file lines are never colorized).
- Text output only (`--json` is intentionally unsupported).

## JSONL Data Protocol

All line numbers are **1-based inclusive** (`1 <= start_line <= end_line`). Single-line spans have `start_line == end_line` in JSON and render as `<line>` in text mode. File paths are relative to the command working directory.

```text
Range        { "file": string, "start_line": int, "end_line": int }
Block        { "range": Range, "kind": string, "name"?: string, "scope"?: string[], "signature": string }
Match        { "start_line": int, "end_line": int }
LocatedBlock { "block": Block, "matches": Match[] }
```

### Concrete JSONL Examples

`outline --json` (`Block`):

```json
{"range":{"file":"combat.gd","start_line":36,"end_line":52},"kind":"function","name":"resolve_hit","signature":"func resolve_hit()"}
{"range":{"file":"player_states.gd","start_line":766,"end_line":769},"kind":"function","name":"_init","scope":["_InputOptimization"],"signature":"func _init() -> void"}
```

`locate --json` (`LocatedBlock`):

```json
{"block":{"range":{"file":"enemy.tscn","start_line":42,"end_line":49},"kind":"node","name":"Weapon","scope":["Enemy","Pivot"],"signature":"Weapon (instance=res://weapon.tscn)"},"matches":[{"start_line":45,"end_line":45}]}
```

- `"scope"` is emitted only for nested blocks (`.gd` inner-class members and `.tscn` child nodes) as an outer-to-inner array of ancestor names; top-level blocks omit `"scope"`.
- `gdcontext read --stdin` automatically extracts `range` from `Range`, `Block` (`.range`), or `LocatedBlock` (`.block.range`), and also accepts plain-text targets on stdin.
- `jq` field paths: use `.kind`, `.name`, `.scope`, `.range.file` on `outline --json`; use `.block.kind`, `.block.name`, `.block.scope`, `.block.range.file`, `.matches` on `locate --json`.

## Closed `kind` Enumerations & Parser Boundaries

| File Type | `kind` Values | Notes |
|---|---|---|
| `.gd` | `class_decl`, `signal`, `const`, `enum`, `var`, `function`, `inner_class` | Flat non-overlapping blocks; Unicode identifiers supported; contiguous file headers (`@tool`/`class_name`/`extends`) merge into `class_decl`; leading `##` doc comments & `@...` annotations (including `@export_group`/`@export_subgroup`/`@export_category`) attach to their following declaration; inner classes with members split into an `inner_class` header block (merging standalone leading `extends` lines into the class header & signature) plus non-overlapping member blocks (rendered as a tree in text mode with sparse ancestor context in `locate`; `name` is the bare member identifier, `scope` holds enclosing class names); `pass`-only inner classes remain single blocks; comment-only `.gd` falls back to whole-file `text` in `outline`. |
| `.tscn` | `gd_scene`, `ext_resource`, `sub_resource`, `node`, `connection`, `editable` | Single-file local `ExtResource` `id -> path` resolution in `signature` (`script=<path>` on `node` and `sub_resource`, `instance=<path>`, `override`); missing local parent segments in `parent="..."` (e.g. inherited or editable scenes) synthesize virtual ancestors for text tree presentation and JSON `scope` without emitting fake blocks. |
| `.tres` | `gd_resource`, `ext_resource`, `sub_resource`, `resource` | Single-file local `ExtResource` path resolution in `signature` (`script=<path>` on `resource` and `sub_resource`). |
| Fallback / plain text | `text` | Whole-file block `text (<N> lines)` in `outline`; exact requested span in `locate`. |

All signature enrichment stays strictly within the single file's text (no cross-file resolution, type inference, or LSP).

## Tool Composition Matrix

| Upstream Tool / Source | Upstream Command | Downstream `gdcontext` Command | Notes |
|---|---|---|---|
| `fd` | `fd -e gd -e tscn -0 . src/` | `gdcontext outline --stdin -0 [--json]` | NUL-safe for spaces in paths |
| `find` | `find . -name '*.gd' -print0` | `gdcontext outline --stdin -0 [--json]` | POSIX alternative to `fd` |
| `rg` (ripgrep) | `rg --json [-U] [-g ...] 'pat'` | `gdcontext locate --input rg [--json]` | Handles multi-line `-U`; do **not** add `-0` |
| `git` | `git diff --name-only --diff-filter=ACMRT -z` | `gdcontext outline --stdin -0` | Inspect only existing changed files |
| `jq` | `jq -c 'select(...)'` | `gdcontext read --stdin --max-block-lines 120 --max-block-bytes 16384` | Always use `-c` (compact single-line JSONL) |
| Error logs / traces | `[res://]file:line[:col]` | `gdcontext locate [--stdin] [--json]` | Resolves `res://` via `project.godot`; column ignored |
| `gdcontext outline --json` | `gdcontext outline --json ...` | `gdcontext read --stdin --max-block-lines 120` | Directly consumable without `jq` |
| `gdcontext locate --json` | `gdcontext locate --json ...` | `gdcontext read --stdin --max-block-lines 120` | Directly consumable without `jq` |

## Output Formats (Text Mode)

- **File headers**: `=== <file> ===` (`outline`/`locate`), `=== <file>:<range> (<N> lines) ===` (`read`).
- **Empty files**: `  (empty)` in `outline`; `=== <file> (0 lines) ===` header only in `read`.
- **`read` body**: Raw verbatim lines without per-line numbers.
- **`read` folded item**: `[folded] <file>:<range> (<N> lines, max_block_lines=<M>)`, `[folded] <file>:<range> (<N> lines, <B> bytes, max_block_bytes=<M>)`, or `[folded] <file>:<range> (<N> lines, <B> bytes, max_total_bytes=<M>)`.
- **`.tscn` tree**: Range column left-aligned; scene nodes use `├── `, `└── `, `│   ` connectors in the signature column; unmatched ancestors in `locate` leave the range column blank and omit `[matches: ...]`.

## Exit Codes

| Code | Meaning |
|---|---|
| `0` | Success (including normal `[folded]` items in `read` and empty `--stdin` streams across all commands). |
| `1` | One or more target items failed (missing file, out-of-bounds range, malformed location/JSONL entry, non-UTF-8 path); remaining valid targets still output to `stdout`, diagnostics written to `stderr` (`gdcontext: <file>[:<range>]: <msg>`). |
| `2` | Invalid CLI flags, missing required arguments, or stdin I/O failure. |
