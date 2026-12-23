use std::io::{self, Write};

use crate::cmd::{par_load_unique, range_col_width};
use crate::input::{read_stdin_entries, resolve_res_path};
use crate::json::block_to_jsonl;
use crate::model::ParsedFile;
use crate::parser::{outline_blocks, parse_file};
use crate::render::{ColorMode, Style, collect_tree_rows};

pub struct OutlineOptions {
    pub files: Vec<String>,
    pub stdin: bool,
    pub nul_delimited: bool,
    pub json: bool,
    pub color: ColorMode,
}

pub fn run(opts: OutlineOptions) -> i32 {
    if opts.files.is_empty() && !opts.stdin {
        eprintln!("gdcontext: outline requires at least one file (or --stdin)");
        return 2;
    }

    let mut targets: Vec<Result<String, String>> = opts
        .files
        .into_iter()
        .map(|f| Ok(resolve_res_path(&f)))
        .collect();

    if opts.stdin {
        match read_stdin_entries(opts.nul_delimited) {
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

    let style = Style::resolve(opts.color);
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

fn write_outline_text<W: Write>(out: &mut W, style: Style, parsed: &ParsedFile) -> io::Result<()> {
    style.write_file_header(out, &parsed.file)?;

    if parsed.total_lines == 0 {
        return writeln!(out, "  (empty)");
    }

    if let Some(ref tree) = parsed.tree {
        let width = range_col_width(parsed.blocks.iter().map(|b| b.range.format_lines().len()));
        for (idx, prefix) in collect_tree_rows(tree, None) {
            if let Some(block) = parsed.blocks.get(idx) {
                let range_str = block.range.format_lines();
                style.write_block_row(
                    out,
                    Some(&range_str),
                    width,
                    &prefix,
                    &block.signature,
                    None,
                )?;
            } else if let Some(label) = tree.virtual_label(idx, parsed.blocks.len()) {
                style.write_block_row(out, None, width, &prefix, label, None)?;
            }
        }
        return Ok(());
    }

    let blocks = outline_blocks(parsed);
    let width = range_col_width(blocks.iter().map(|b| b.range.format_lines().len()));

    for b in &blocks {
        let range_str = b.range.format_lines();
        style.write_block_row(out, Some(&range_str), width, "", &b.signature, None)?;
    }

    Ok(())
}
