use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, IsTerminal, Write};

use crate::cmd::{par_load_unique, range_col_width};
use crate::input::{parse_locate_entry, read_stdin_entries};
use crate::json::located_block_to_jsonl;
use crate::model::{
    Block, BlockKind, BlockTree, LocatedBlock, Match, ParsedFile, Range, format_line_span,
};
use crate::parser::parse_file_with_lines;
use crate::render::{MAX_PREVIEW_LINE_CHARS, Style, collect_tree_rows, truncate_preview_line};

const MAX_PREVIEW_LINES_PER_BLOCK: usize = 10;

pub struct LocateOptions {
    pub specs: Vec<String>,
    pub json: bool,
}

pub fn run(opts: LocateOptions) -> i32 {
    let mut had_error = false;
    let mut ranges: Vec<Range> = Vec::new();

    if opts.specs.is_empty() {
        if io::stdin().is_terminal() {
            eprintln!("gdcontext: locate requires at least one location (or piped stdin)");
            return 2;
        }
        match read_stdin_entries() {
            Ok(entries) => {
                for entry in entries {
                    match entry.and_then(|s| parse_locate_entry(&s)) {
                        Ok(rs) => ranges.extend(rs),
                        Err(e) => {
                            eprintln!("gdcontext: {e}");
                            had_error = true;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("gdcontext: {e}");
                return 2;
            }
        }
    } else {
        for spec in &opts.specs {
            match parse_locate_entry(spec) {
                Ok(rs) => ranges.extend(rs),
                Err(e) => {
                    eprintln!("gdcontext: {e}");
                    had_error = true;
                }
            }
        }
    }

    if ranges.is_empty() {
        return if had_error { 1 } else { 0 };
    }

    let mut file_order: Vec<String> = Vec::new();
    let mut ranges_by_file: HashMap<String, Vec<Range>> = HashMap::new();
    for r in ranges {
        if !ranges_by_file.contains_key(&r.file) {
            file_order.push(r.file.clone());
        }
        ranges_by_file.entry(r.file.clone()).or_default().push(r);
    }

    let parsed_map = par_load_unique(file_order.iter().map(String::as_str), parse_file_with_lines);

    let style = Style::resolve();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut printed_any_file = false;

    for file in &file_order {
        let (parsed, lines) = match parsed_map.get(file) {
            Some(Ok((p, l))) => (p, l.as_slice()),
            Some(Err(e)) => {
                eprintln!("gdcontext: {file}: {e}");
                had_error = true;
                continue;
            }
            None => unreachable!(),
        };

        let (located_file, file_had_err) = locate_in_file(parsed, lines, &ranges_by_file[file]);
        if file_had_err {
            had_error = true;
        }
        if located_file.is_empty() {
            continue;
        }

        if opts.json {
            for lb in located_file.to_located_blocks(parsed) {
                if writeln!(out, "{}", located_block_to_jsonl(&lb)).is_err() {
                    return 1;
                }
            }
        } else {
            if printed_any_file && writeln!(out).is_err() {
                return 1;
            }
            printed_any_file = true;
            if write_locate_text(&mut out, style, parsed, lines, &located_file).is_err() {
                return 1;
            }
        }
    }

    let _ = out.flush();
    if had_error { 1 } else { 0 }
}

struct FallbackHit {
    kind: BlockKind,
    matches: Vec<Match>,
}

struct FileLocateResult {
    structured_hits: BTreeMap<usize, Vec<Match>>,
    fallback_hits: BTreeMap<(usize, usize), FallbackHit>,
}

impl FileLocateResult {
    fn is_empty(&self) -> bool {
        self.structured_hits.is_empty() && self.fallback_hits.is_empty()
    }

    fn to_located_blocks(&self, parsed: &ParsedFile) -> Vec<LocatedBlock> {
        let mut items: Vec<LocatedBlock> = self
            .structured_hits
            .iter()
            .map(|(&idx, matches)| LocatedBlock {
                block: parsed.blocks[idx].clone(),
                matches: matches.clone(),
            })
            .chain(
                self.fallback_hits
                    .iter()
                    .map(|(&(start_line, end_line), fb)| LocatedBlock {
                        block: Block {
                            range: Range {
                                file: parsed.file.clone(),
                                start_line,
                                end_line,
                            },
                            kind: fb.kind,
                            name: None,
                            signature: fb.kind.as_str().to_string(),
                            scope: Vec::new(),
                        },
                        matches: fb.matches.clone(),
                    }),
            )
            .collect();
        items.sort_by_key(|lb| (lb.block.range.start_line, lb.block.range.end_line));
        items
    }
}

fn is_blank_line(lines: &[String], line_num: usize) -> bool {
    lines
        .get(line_num.saturating_sub(1))
        .is_none_or(|s| s.trim().is_empty())
}

/// Trim leading and trailing blank lines from `start..=end` (1-based inclusive).
/// Returns `None` if every line in the span is blank.
fn trim_blank_span(lines: &[String], start: usize, end: usize) -> Option<(usize, usize)> {
    let mut s = start;
    while s <= end && is_blank_line(lines, s) {
        s += 1;
    }
    if s > end {
        return None;
    }
    let mut e = end;
    while e > s && is_blank_line(lines, e) {
        e -= 1;
    }
    Some((s, e))
}

fn locate_in_file(
    parsed: &ParsedFile,
    lines: &[String],
    ranges: &[Range],
) -> (FileLocateResult, bool) {
    let mut structured_hits: BTreeMap<usize, Vec<Match>> = BTreeMap::new();
    let mut fallback_hits: BTreeMap<(usize, usize), FallbackHit> = BTreeMap::new();
    let mut had_error = false;

    for r in ranges {
        if parsed.total_lines == 0 || r.start_line == 0 || r.end_line > parsed.total_lines {
            eprintln!(
                "gdcontext: {}: line range out of bounds (file has {} lines)",
                r.format_file_range(),
                parsed.total_lines
            );
            had_error = true;
            continue;
        }

        let mut range_had_non_blank = false;
        let mut cursor = r.start_line;
        for (idx, block) in parsed.blocks.iter().enumerate() {
            if block.range.end_line < r.start_line {
                continue;
            }
            if block.range.start_line > r.end_line {
                break;
            }

            if cursor < block.range.start_line {
                let gap_end = block.range.start_line - 1;
                if let Some((ts, te)) = trim_blank_span(lines, cursor, gap_end) {
                    fallback_hits
                        .entry((ts, te))
                        .or_insert_with(|| FallbackHit {
                            kind: BlockKind::Text,
                            matches: Vec::new(),
                        })
                        .matches
                        .push(Match {
                            start_line: ts,
                            end_line: te,
                        });
                }
            }

            range_had_non_blank = true;
            structured_hits.entry(idx).or_default().push(Match {
                start_line: r.start_line.max(block.range.start_line),
                end_line: r.end_line.min(block.range.end_line),
            });

            cursor = block.range.end_line + 1;
        }

        if cursor <= r.end_line
            && let Some((ts, te)) = trim_blank_span(lines, cursor, r.end_line)
        {
            range_had_non_blank = true;
            fallback_hits
                .entry((ts, te))
                .or_insert_with(|| FallbackHit {
                    kind: BlockKind::Text,
                    matches: Vec::new(),
                })
                .matches
                .push(Match {
                    start_line: ts,
                    end_line: te,
                });
        }

        if !range_had_non_blank {
            fallback_hits
                .entry((r.start_line, r.end_line))
                .or_insert_with(|| FallbackHit {
                    kind: BlockKind::Blank,
                    matches: Vec::new(),
                })
                .matches
                .push(Match {
                    start_line: r.start_line,
                    end_line: r.end_line,
                });
        }
    }

    for matches in structured_hits
        .values_mut()
        .chain(fallback_hits.values_mut().map(|fb| &mut fb.matches))
    {
        normalize_matches(matches);
    }

    (
        FileLocateResult {
            structured_hits,
            fallback_hits,
        },
        had_error,
    )
}

fn normalize_matches(matches: &mut Vec<Match>) {
    if matches.len() <= 1 {
        return;
    }
    matches.sort();
    let mut merged: Vec<Match> = Vec::with_capacity(matches.len());
    for m in matches.drain(..) {
        if let Some(last) = merged.last_mut()
            && m.start_line <= last.end_line
        {
            if m.end_line > last.end_line {
                last.end_line = m.end_line;
            }
        } else {
            merged.push(m);
        }
    }
    *matches = merged;
}

fn format_matches(matches: &[Match]) -> String {
    matches
        .iter()
        .map(|m| m.format_span())
        .collect::<Vec<_>>()
        .join(", ")
}

fn tree_cont_prefix(tree_prefix: &str) -> String {
    tree_prefix
        .replace("├── ", "│   ")
        .replace("└── ", "    ")
}

fn write_preview_matches<W: Write>(
    out: &mut W,
    style: Style,
    width: usize,
    cont_prefix: &str,
    matches: &[Match],
    lines: &[String],
) -> io::Result<()> {
    let total_matched: usize = matches
        .iter()
        .flat_map(|m| m.start_line..=m.end_line)
        .filter(|&line_num| !is_blank_line(lines, line_num))
        .count();
    let mut emitted = 0usize;
    for m in matches {
        for line_num in m.start_line..=m.end_line {
            let raw_text = lines
                .get(line_num.saturating_sub(1))
                .map(|s| s.trim())
                .unwrap_or("");
            if raw_text.is_empty() {
                continue;
            }
            if emitted >= MAX_PREVIEW_LINES_PER_BLOCK {
                let omitted = total_matched.saturating_sub(emitted);
                if omitted > 0 {
                    style.write_preview_omitted(out, width, cont_prefix, omitted)?;
                }
                return Ok(());
            }
            let text = truncate_preview_line(raw_text, MAX_PREVIEW_LINE_CHARS);
            style.write_preview_line(out, width, cont_prefix, line_num, &text)?;
            emitted += 1;
        }
    }
    Ok(())
}

fn write_locate_text<W: Write>(
    out: &mut W,
    style: Style,
    parsed: &ParsedFile,
    lines: &[String],
    result: &FileLocateResult,
) -> io::Result<()> {
    style.write_file_header(out, &parsed.file)?;

    if let Some(ref tree) = parsed.tree {
        return write_locate_tree_text(out, style, parsed, lines, tree, result);
    }

    let items = result.to_located_blocks(parsed);
    let width = range_col_width(items.iter().map(|lb| lb.block.range.format_lines().len()));

    for lb in &items {
        let range_str = lb.block.range.format_lines();
        let m_str = format_matches(&lb.matches);
        style.write_block_row(
            out,
            Some(&range_str),
            width,
            "",
            &lb.block.signature,
            Some(&m_str),
        )?;
        if lb.block.kind != BlockKind::Blank {
            write_preview_matches(out, style, width, "", &lb.matches, lines)?;
        }
    }

    Ok(())
}

fn write_locate_tree_text<W: Write>(
    out: &mut W,
    style: Style,
    parsed: &ParsedFile,
    lines: &[String],
    tree: &BlockTree,
    result: &FileLocateResult,
) -> io::Result<()> {
    let mut visible: HashSet<usize> = HashSet::new();
    for &idx in result.structured_hits.keys() {
        let mut cur = Some(idx);
        while let Some(node_idx) = cur {
            if !visible.insert(node_idx) {
                break;
            }
            cur = tree.parent[node_idx];
        }
    }

    let width = range_col_width(
        result
            .structured_hits
            .keys()
            .map(|&idx| parsed.blocks[idx].range.format_lines().len())
            .chain(
                result
                    .fallback_hits
                    .keys()
                    .map(|&(s, e)| format_line_span(s, e).len()),
            ),
    );

    let tree_rows = collect_tree_rows(tree, Some(&visible));
    let fallback_list: Vec<(usize, usize)> = result.fallback_hits.keys().copied().collect();
    let mut fb_idx = 0usize;

    let flush_fallbacks =
        |out: &mut W, fb_idx: &mut usize, before_line: Option<usize>| -> io::Result<()> {
            while *fb_idx < fallback_list.len()
                && before_line.is_none_or(|limit| fallback_list[*fb_idx].0 < limit)
            {
                let (s, e) = fallback_list[*fb_idx];
                let range_str = format_line_span(s, e);
                let fb = &result.fallback_hits[&(s, e)];
                let m_str = format_matches(&fb.matches);
                style.write_block_row(
                    out,
                    Some(&range_str),
                    width,
                    "",
                    fb.kind.as_str(),
                    Some(&m_str),
                )?;
                if fb.kind != BlockKind::Blank {
                    write_preview_matches(out, style, width, "", &fb.matches, lines)?;
                }
                *fb_idx += 1;
            }
            Ok(())
        };

    for (pos, &(node_idx, ref tree_prefix)) in tree_rows.iter().enumerate() {
        let node_start = tree_rows[pos..]
            .iter()
            .find_map(|&(idx, _)| parsed.blocks.get(idx).map(|b| b.range.start_line));
        if let Some(start) = node_start {
            flush_fallbacks(out, &mut fb_idx, Some(start))?;
        }

        if let Some(block) = parsed.blocks.get(node_idx) {
            if let Some(matches) = result.structured_hits.get(&node_idx) {
                let range_str = block.range.format_lines();
                let m_str = format_matches(matches);
                style.write_block_row(
                    out,
                    Some(&range_str),
                    width,
                    tree_prefix,
                    &block.signature,
                    Some(&m_str),
                )?;
                let cont = tree_cont_prefix(tree_prefix);
                write_preview_matches(out, style, width, &cont, matches, lines)?;
            } else {
                let ancestor_label = match block.kind {
                    BlockKind::InnerClass => block.signature.as_str(),
                    _ => block.name.as_deref().unwrap_or(&block.signature),
                };
                style.write_block_row(out, None, width, tree_prefix, ancestor_label, None)?;
            }
        } else if let Some(label) = tree.virtual_label(node_idx, parsed.blocks.len()) {
            style.write_block_row(out, None, width, tree_prefix, label, None)?;
        }
    }

    flush_fallbacks(out, &mut fb_idx, None)
}
