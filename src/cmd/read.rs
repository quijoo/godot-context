use std::fs;
use std::io::{self, Write};

use crate::cmd::par_load_unique;
use crate::input::{ReadTarget, parse_read_entry, read_stdin_entries};
use crate::model::format_line_span;
use crate::render::{ColorMode, FoldReason, Style};

pub struct ReadOptions {
    pub specs: Vec<String>,
    pub stdin: bool,
    pub nul_delimited: bool,
    pub max_block_lines: Option<usize>,
    pub max_block_bytes: Option<usize>,
    pub max_total_bytes: Option<usize>,
    pub color: ColorMode,
}

struct IndexedFile {
    bytes: Vec<u8>,
    line_starts: Vec<usize>,
    line_ends: Vec<usize>,
}

impl IndexedFile {
    fn load(path: &str) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("failed to read file: {e}"))?;
        let mut line_starts = Vec::new();
        let mut line_ends = Vec::new();

        if !bytes.is_empty() {
            let mut pos = 0usize;
            while pos < bytes.len() {
                line_starts.push(pos);
                match bytes[pos..].iter().position(|&b| b == b'\n') {
                    Some(rel) => {
                        let end = pos + rel + 1;
                        line_ends.push(end);
                        pos = end;
                    }
                    None => {
                        line_ends.push(bytes.len());
                        break;
                    }
                }
            }
        }

        Ok(Self {
            bytes,
            line_starts,
            line_ends,
        })
    }

    fn total_lines(&self) -> usize {
        self.line_starts.len()
    }

    fn slice_lines(&self, start_line: usize, end_line: usize) -> &[u8] {
        let start_byte = self.line_starts[start_line - 1];
        let end_byte = self.line_ends[end_line - 1];
        &self.bytes[start_byte..end_byte]
    }
}

pub fn run(opts: ReadOptions) -> i32 {
    if opts.specs.is_empty() && !opts.stdin {
        eprintln!("gdcontext: read requires at least one target (or --stdin)");
        return 2;
    }

    let mut had_error = false;
    let mut targets: Vec<ReadTarget> = Vec::new();

    for spec in &opts.specs {
        match parse_read_entry(spec) {
            Ok(t) => targets.push(t),
            Err(e) => {
                eprintln!("gdcontext: {e}");
                had_error = true;
            }
        }
    }

    if opts.stdin {
        match read_stdin_entries(opts.nul_delimited) {
            Ok(entries) => {
                for entry in entries {
                    match entry.and_then(|s| parse_read_entry(&s)) {
                        Ok(t) => targets.push(t),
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
    }

    if targets.is_empty() {
        return if had_error { 1 } else { 0 };
    }

    let file_map = par_load_unique(targets.iter().map(|t| t.file.as_str()), IndexedFile::load);

    let style = Style::resolve(opts.color);
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut emitted_any = false;
    let mut emitted_bytes: usize = 0;
    let mut pending_buf: Vec<u8> = Vec::new();
    let mut pending_start_idx: Option<usize> = None;
    let max_summary_len = opts
        .max_total_bytes
        .map(|limit| {
            render_buf(true, |b| {
                style.write_folded_remaining(b, targets.len(), limit)
            })
            .len()
        })
        .unwrap_or(0);

    for (idx, target) in targets.iter().enumerate() {
        let indexed = match file_map.get(&target.file) {
            Some(Ok(idx)) => idx,
            Some(Err(e)) => {
                eprintln!("gdcontext: {}: {e}", target.file);
                had_error = true;
                continue;
            }
            None => unreachable!(),
        };

        let total = indexed.total_lines();
        let has_prior_output = emitted_any || !pending_buf.is_empty();

        let (item_buf, single_fold_info) = match target.span {
            None if total == 0 => {
                let mut buf = Vec::new();
                if has_prior_output {
                    buf.push(b'\n');
                }
                let _ = style.write_read_header(&mut buf, &target.file, None, 0);
                (buf, None)
            }
            _ => {
                let (start_line, end_line) = match target.span {
                    None => (1, total),
                    Some((s, e)) => {
                        if total == 0 || s == 0 || s > e || e > total {
                            let span_str = format_line_span(s, e);
                            eprintln!(
                                "gdcontext: {}:{span_str}: line range out of bounds (file has {total} lines)",
                                target.file
                            );
                            had_error = true;
                            continue;
                        }
                        (s, e)
                    }
                };

                let line_count = end_line - start_line + 1;
                let range_str = format_line_span(start_line, end_line);
                let raw = indexed.slice_lines(start_line, end_line);
                let byte_count = raw.len();

                let per_block_fold = if let Some(limit) = opts.max_block_lines
                    && line_count > limit
                {
                    Some(FoldReason::BlockLines { limit })
                } else if let Some(limit) = opts.max_block_bytes
                    && byte_count > limit
                {
                    Some(FoldReason::BlockBytes {
                        bytes: byte_count,
                        limit,
                    })
                } else {
                    None
                };

                let mut buf = Vec::new();
                if has_prior_output {
                    buf.push(b'\n');
                }
                if let Some(reason) = per_block_fold {
                    let _ = style.write_folded_line(
                        &mut buf,
                        &target.file,
                        &range_str,
                        line_count,
                        reason,
                    );
                } else {
                    let _ = style.write_read_header(
                        &mut buf,
                        &target.file,
                        Some(&range_str),
                        line_count,
                    );
                    buf.extend_from_slice(raw);
                    if !raw.ends_with(b"\n") {
                        buf.push(b'\n');
                    }
                }
                (buf, Some((range_str, line_count, byte_count)))
            }
        };

        if let Some(limit) = opts.max_total_bytes {
            let projected = emitted_bytes
                .saturating_add(pending_buf.len())
                .saturating_add(item_buf.len());

            if projected > limit {
                let fold_start_idx = pending_start_idx.unwrap_or(idx);
                pending_buf.clear();

                let remaining = targets.len() - fold_start_idx;
                let fallback_summary = || {
                    render_buf(emitted_any, |b| {
                        style.write_folded_remaining(b, remaining, limit)
                    })
                };
                let fold_buf = if remaining == 1
                    && let Some((ref range_str, line_count, byte_count)) = single_fold_info
                {
                    let candidate = render_buf(emitted_any, |b| {
                        style.write_folded_line(
                            b,
                            &target.file,
                            range_str,
                            line_count,
                            FoldReason::TotalBytes {
                                bytes: byte_count,
                                limit,
                            },
                        )
                    });
                    if emitted_bytes.saturating_add(candidate.len()) <= limit {
                        candidate
                    } else {
                        fallback_summary()
                    }
                } else {
                    fallback_summary()
                };

                if emitted_bytes.saturating_add(fold_buf.len()) <= limit
                    && out.write_all(&fold_buf).is_err()
                {
                    return 1;
                }
                break;
            }

            let is_last = idx + 1 == targets.len();
            if is_last || projected.saturating_add(max_summary_len) <= limit {
                if !pending_buf.is_empty() {
                    if out.write_all(&pending_buf).is_err() {
                        return 1;
                    }
                    emitted_bytes = emitted_bytes.saturating_add(pending_buf.len());
                    pending_buf.clear();
                    pending_start_idx = None;
                }
                if out.write_all(&item_buf).is_err() {
                    return 1;
                }
                emitted_bytes = emitted_bytes.saturating_add(item_buf.len());
                emitted_any = true;
            } else {
                if pending_start_idx.is_none() {
                    pending_start_idx = Some(idx);
                }
                pending_buf.extend_from_slice(&item_buf);
            }
        } else {
            if out.write_all(&item_buf).is_err() {
                return 1;
            }
            emitted_any = true;
        }
    }

    if !pending_buf.is_empty() && out.write_all(&pending_buf).is_err() {
        return 1;
    }

    let _ = out.flush();
    if had_error { 1 } else { 0 }
}

fn render_buf(leading_newline: bool, f: impl FnOnce(&mut Vec<u8>) -> io::Result<()>) -> Vec<u8> {
    let mut buf = Vec::new();
    if leading_newline {
        buf.push(b'\n');
    }
    let _ = f(&mut buf);
    buf
}
