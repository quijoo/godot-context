# gdcontext CLI & Protocol Reference

All commands resolve `res://...` via the nearest ancestor `project.godot` (normalized to relative paths) and auto-read stdin when positional args are omitted (auto-detecting NUL, newline, and `rg --json`).

## Commands

### `gdcontext outline [OPTIONS] [FILE]...`
List structural block signatures and 1-based inclusive line ranges (no bodies).

- **Text-mode folding (`.tscn`/`.tres`)**: Omits `ext_resource` blocks already inlined via `script=`/`instance=`, folds remaining `ext_resource` blocks when `> 8` remain, keeps scripted `sub_resource` blocks verbatim, and folds pure-data `sub_resource` blocks into a single `<start>-<end>  [sub_resource] <count> <Type>, ... (folded)` summary line.
- `--json`: Emit lossless flat `Block` JSONL (no tree nesting or folding).

### `gdcontext locate [OPTIONS] [LOCATION]...`
Map positions/ranges to enclosing blocks with preview (deduplicated).

- **Inputs**: `file:line[:col]` (column ignored), `file:start-end`, JSONL (`Range`/`Block`/`LocatedBlock`), or `rg --json` (including multi-line `-U` via byte offsets; rejects non-UTF-8 paths).
- **Preview**: Text mode shows up to 10 non-blank matched lines per block, truncating each preview line to 160 chars (`...`).
- `--json`: Emit flat `LocatedBlock` JSONL (omits unmatched `.tscn` ancestors).
- **Mapping**: Multiple hits in one block merge with sorted, overlap-merged `matches`. Cross-block spans return all covered blocks in file order with `text` for non-blank uncovered gaps (omitting blank-only gaps). Ranges covering only blank lines outside structured blocks emit a single `kind: "blank"` block (no preview lines). Outside-block non-blank / unsupported files fall back to `kind: "text"`.

### `gdcontext read [OPTIONS] [TARGET]...`
Batch-read verbatim raw line spans in exact request order (no merging, expansion, or line numbers). Text only (`--json` unsupported).

- **Inputs**: `file` (whole file), `file:line`, `file:start-end`, or JSONL (`Range`, `Block` via `.range`, `LocatedBlock` via `.block.range`).
- `--block-bytes <N>` (`N >= 1`): Fold any span whose raw body exceeds `N` bytes to `=== <file>:<range> (<L> lines, <B> bytes, folded) ===` followed by a 1-line first-non-empty-line preview (max 160 chars, `...`) and continue.
- `--total-bytes <N>` (`N >= 1`): Strict cumulative **stdout** cap (headers, separators, bodies, folded previews, summary). On overflow, stops and emits the folded header + 1-line preview (if 1 span remains and fits) or `[folded] <K> remaining spans omitted (total_bytes=<N>)` (omitted if `N` is too small so stdout never exceeds `N`).

## JSONL Schema

Line numbers are 1-based inclusive (`start_line == end_line` renders as `<line>` in text).

```text
Range        { "file": string, "start_line": int, "end_line": int }
Block        { "range": Range, "kind": string, "name"?: string, "scope"?: string[], "signature": string }
Match        { "start_line": int, "end_line": int }
LocatedBlock { "block": Block, "matches": Match[] }
```

- `scope`: Outer-to-inner ancestor names; emitted only on nested blocks (`.gd` inner-class members, `.tscn` child nodes).
- `jq` paths: `.kind`, `.name`, `.scope`, `.range.file` on `outline --json`; `.block.*`, `.matches` on `locate --json`. Always pass `jq -c`.

## Parser & `kind` Boundaries

Single-file text only (no cross-file resolution, type inference, or LSP).

| Type | `kind` values | Behavior |
| :--- | :--- | :--- |
| `.gd` | `class_decl`, `signal`, `const`, `enum`, `var`, `function`, `inner_class` | Flat non-overlapping blocks; Unicode IDs; contiguous `@tool`/`class_name`/`extends` -> `class_decl`; leading `##` & `@...` (incl. `@export_group`/`_subgroup`/`_category`) attach to following decl; inner classes with members split into header (merging standalone leading `extends`) + member blocks (`name` bare, `scope` enclosing); `pass`-only inner classes stay 1 block; comment-only -> `text`. |
| `.tscn` | `gd_scene`, `ext_resource`, `sub_resource`, `node`, `connection`, `editable` | Local `ExtResource` resolution in `signature` (`script=` on `node`/`sub_resource`, `instance=`, `override`); missing `parent="..."` segments synthesize virtual ancestors for tree/`scope` without fake blocks. |
| `.tres` | `gd_resource`, `ext_resource`, `sub_resource`, `resource` | Local `ExtResource` resolution in `signature` (`script=` on `resource`/`sub_resource`). |
| Other | `text` | Whole-file `text (<N> lines)` in `outline`; exact span in `locate`. |

## Piping

```bash
find . -name '*.gd' -print0 | gdcontext outline                     # POSIX NUL-safe alternative to fd -0
git diff --name-only --diff-filter=ACMRT -z | gdcontext outline     # existing changed files only
rg --json -U 'func \w+\(\n' src/ | gdcontext locate --json          # multi-line rg matches
gdcontext outline --json src/a.gd | gdcontext read --block-bytes 4096 --total-bytes 8192
```

## Text Output & Color

- **Headers**: `=== <file> ===` (`outline`/`locate`), `=== <file>:<range> (<N> lines) ===` (`read`).
- **Empty files**: `  (empty)` in `outline`; `=== <file> (0 lines) ===` in `read`.
- **Tree**: Left-aligned range column; `├── `, `└── `, `│   ` connectors; unmatched ancestors in `locate` leave range blank and omit `[matches: ...]`.
- **Color**: Auto-enabled on TTY (or `CLICOLOR_FORCE` != `0`) when `NO_COLOR` is unset and `TERM != dumb`. Never emitted in pipes, `--json`, or raw `read` bodies.

## Exit Codes

- `0`: Success (including `[folded]` spans and empty stdin).
- `1`: Partial item failure (missing file, out-of-bounds range, malformed entry, non-UTF-8 path); valid items still emit to stdout, errors to stderr (`gdcontext: <file>[:<range>]: <msg>`).
- `2`: Invalid CLI flags, missing required arguments, or stdin I/O failure.
