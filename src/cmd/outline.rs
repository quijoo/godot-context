use std::collections::{HashMap, HashSet};
use std::io::{self, IsTerminal, Write};

use crate::cmd::{par_load_unique, range_col_width};
use crate::input::{read_stdin_entries, resolve_res_path};
use crate::json::block_to_jsonl;
use crate::model::{Block, BlockKind, ParsedFile, format_line_span};
use crate::parser::{outline_blocks, parse_file};
use crate::render::{Style, collect_tree_rows};

const EXT_RESOURCE_FOLD_THRESHOLD: usize = 8;

pub struct OutlineOptions {
    pub files: Vec<String>,
    pub json: bool,
}

pub fn run(opts: OutlineOptions) -> i32 {
    let mut targets: Vec<Result<String, String>> = opts
        .files
        .into_iter()
        .map(|f| Ok(resolve_res_path(&f)))
        .collect();

    if targets.is_empty() {
        if io::stdin().is_terminal() {
            eprintln!("gdcontext: outline requires at least one file (or piped stdin)");
            return 2;
        }
        match read_stdin_entries() {
            Ok(entries) => {
                targets.extend(entries.into_iter().map(|r| r.map(|s| resolve_res_path(&s))));
            }
            Err(e) => {
                eprintln!("gdcontext: {e}");
                return 2;
            }
        }
    }

    if targets.is_empty() {
        return 0;
    }

    let parsed_map = par_load_unique(targets.iter().flatten().map(String::as_str), parse_file);

    let style = Style::resolve();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut had_error = false;
    let mut printed_any_file = false;

    for target in targets {
        let file = match target {
            Ok(f) => f,
            Err(e) => {
                eprintln!("gdcontext: {e}");
                had_error = true;
                continue;
            }
        };

        let parsed = match parsed_map.get(&file) {
            Some(Ok(p)) => p,
            Some(Err(e)) => {
                eprintln!("gdcontext: {file}: {e}");
                had_error = true;
                continue;
            }
            None => unreachable!(),
        };

        if opts.json {
            for b in &outline_blocks(parsed) {
                if writeln!(out, "{}", block_to_jsonl(b)).is_err() {
                    return 1;
                }
            }
        } else {
            if printed_any_file && writeln!(out).is_err() {
                return 1;
            }
            printed_any_file = true;
            if write_outline_text(&mut out, style, parsed).is_err() {
                return 1;
            }
        }
    }

    let _ = out.flush();
    if had_error { 1 } else { 0 }
}

struct OutlineRow {
    range: Option<String>,
    prefix: String,
    label: String,
}

enum BlockAction {
    Keep,
    Skip,
    Replace(String, String),
}

fn write_outline_text<W: Write>(out: &mut W, style: Style, parsed: &ParsedFile) -> io::Result<()> {
    style.write_file_header(out, &parsed.file)?;

    if parsed.total_lines == 0 {
        return writeln!(out, "  (empty)");
    }

    let rows = build_outline_rows(parsed);
    let width = range_col_width(rows.iter().filter_map(|r| r.range.as_deref().map(str::len)));

    for row in &rows {
        style.write_block_row(
            out,
            row.range.as_deref(),
            width,
            &row.prefix,
            &row.label,
            None,
        )?;
    }

    Ok(())
}

fn build_outline_rows(parsed: &ParsedFile) -> Vec<OutlineRow> {
    let mut rows = Vec::new();

    if let Some(ref tree) = parsed.tree {
        let fold_actions = compute_godot_fold_actions(&parsed.blocks);
        for (idx, prefix) in collect_tree_rows(tree, None) {
            if let Some(block) = parsed.blocks.get(idx) {
                push_block_row(&mut rows, block, fold_actions.as_ref().map(|a| &a[idx]), prefix);
            } else if let Some(label) = tree.virtual_label(idx, parsed.blocks.len()) {
                rows.push(OutlineRow {
                    range: None,
                    prefix,
                    label: label.to_string(),
                });
            }
        }
        return rows;
    }

    let blocks = outline_blocks(parsed);
    let fold_actions = compute_godot_fold_actions(&blocks);
    for (idx, block) in blocks.iter().enumerate() {
        push_block_row(
            &mut rows,
            block,
            fold_actions.as_ref().map(|a| &a[idx]),
            String::new(),
        );
    }

    rows
}

fn push_block_row(
    rows: &mut Vec<OutlineRow>,
    block: &Block,
    action: Option<&BlockAction>,
    prefix: String,
) {
    match action {
        Some(BlockAction::Skip) => {}
        Some(BlockAction::Replace(range, label)) => {
            rows.push(OutlineRow {
                range: Some(range.clone()),
                prefix,
                label: label.clone(),
            });
        }
        Some(BlockAction::Keep) | None => {
            rows.push(OutlineRow {
                range: Some(block.range.format_lines()),
                prefix,
                label: block.signature.clone(),
            });
        }
    }
}

fn compute_godot_fold_actions(blocks: &[Block]) -> Option<Vec<BlockAction>> {
    if !blocks
        .iter()
        .any(|b| matches!(b.kind, BlockKind::ExtResource | BlockKind::SubResource))
    {
        return None;
    }

    let mut inlined_paths: HashSet<&str> = HashSet::new();
    for b in blocks {
        if matches!(
            b.kind,
            BlockKind::Node | BlockKind::SubResource | BlockKind::Resource
        ) {
            extract_inlined_paths(b, &mut inlined_paths);
        }
    }

    let mut actions: Vec<BlockAction> = (0..blocks.len()).map(|_| BlockAction::Keep).collect();
    let mut remaining_ext: Vec<(usize, &str)> = Vec::new();
    let mut pure_sub: Vec<(usize, &str)> = Vec::new();

    for (idx, b) in blocks.iter().enumerate() {
        match b.kind {
            BlockKind::ExtResource => {
                let (ty, path) = parse_ext_resource_sig(&b.signature);
                if path.is_some_and(|p| inlined_paths.contains(p)) {
                    actions[idx] = BlockAction::Skip;
                } else {
                    remaining_ext.push((idx, ty));
                }
            }
            BlockKind::SubResource if !b.signature.contains(" script=") => {
                pure_sub.push((idx, parse_sub_resource_type(&b.signature)));
            }
            _ => {}
        }
    }

    if remaining_ext.len() > EXT_RESOURCE_FOLD_THRESHOLD {
        let first_idx = remaining_ext[0].0;
        let last_idx = remaining_ext.last().unwrap().0;
        let range = format_line_span(
            blocks[first_idx].range.start_line,
            blocks[last_idx].range.end_line,
        );
        let counts = format_type_counts(remaining_ext.iter().map(|&(_, ty)| ty));
        actions[first_idx] = BlockAction::Replace(range, format!("[ext_resource] {counts} (folded)"));
        for &(idx, _) in &remaining_ext[1..] {
            actions[idx] = BlockAction::Skip;
        }
    }

    if !pure_sub.is_empty() {
        let first_idx = pure_sub[0].0;
        let last_idx = pure_sub.last().unwrap().0;
        let range = format_line_span(
            blocks[first_idx].range.start_line,
            blocks[last_idx].range.end_line,
        );
        let counts = format_type_counts(pure_sub.iter().map(|&(_, ty)| ty));
        actions[first_idx] = BlockAction::Replace(range, format!("[sub_resource] {counts} (folded)"));
        for &(idx, _) in &pure_sub[1..] {
            actions[idx] = BlockAction::Skip;
        }
    }

    Some(actions)
}

fn extract_inlined_paths<'a>(block: &'a Block, out: &mut HashSet<&'a str>) {
    let head = if let Some((h, script_path)) = block.signature.rsplit_once(" script=") {
        if script_path.starts_with("res://") {
            out.insert(script_path);
        }
        h
    } else {
        block.signature.as_str()
    };

    if block.kind == BlockKind::Node
        && let Some((_, rest)) = head.rsplit_once("(instance=")
        && let Some(inst_path) = rest.strip_suffix(')')
        && inst_path.starts_with("res://")
    {
        out.insert(inst_path);
    }
}

fn parse_ext_resource_sig(sig: &str) -> (&str, Option<&str>) {
    if let Some((before_arrow, path)) = sig.split_once(" -> ") {
        let ty = before_arrow
            .rsplit_once('(')
            .and_then(|(_, rest)| rest.strip_suffix(')'))
            .unwrap_or("Resource");
        (ty, Some(path))
    } else {
        ("Resource", None)
    }
}

fn parse_sub_resource_type(sig: &str) -> &str {
    sig.strip_prefix("[sub_resource] ")
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or("Resource")
}

fn format_type_counts<'a>(types: impl IntoIterator<Item = &'a str>) -> String {
    let mut counts: HashMap<&'a str, usize> = HashMap::new();
    for ty in types {
        *counts.entry(ty).or_insert(0) += 1;
    }
    let mut pairs: Vec<(&'a str, usize)> = counts.into_iter().collect();
    pairs.sort_by(|(ty_a, cnt_a), (ty_b, cnt_b)| cnt_b.cmp(cnt_a).then_with(|| ty_a.cmp(ty_b)));
    pairs
        .into_iter()
        .map(|(ty, cnt)| format!("{cnt} {ty}"))
        .collect::<Vec<_>>()
        .join(", ")
}
