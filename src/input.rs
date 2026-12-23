use std::env;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use crate::json::{JsonValue, decode_base64, parse_json};
use crate::model::Range;

/// Resolve Godot `res://...` paths to a path relative to the current working directory
/// by locating the nearest ancestor directory containing `project.godot`.
/// Non-`res://` paths are returned unchanged.
pub fn resolve_res_path(path: &str) -> String {
    let Some(rest) = path.strip_prefix("res://") else {
        return path.to_string();
    };
    let rel_in_project = rest.trim_start_matches('/');
    let Ok(cwd) = env::current_dir() else {
        return rel_in_project.to_string();
    };
    let Some(project_root) = find_godot_project_root(&cwd) else {
        return rel_in_project.to_string();
    };
    let target = if rel_in_project.is_empty() {
        project_root
    } else {
        project_root.join(rel_in_project)
    };
    make_relative_path(&cwd, &target)
}

fn find_godot_project_root(start: &Path) -> Option<PathBuf> {
    for dir in start.ancestors() {
        if dir.join("project.godot").is_file() {
            return Some(dir.to_path_buf());
        }
    }
    None
}

fn make_relative_path(base: &Path, target: &Path) -> String {
    let base_comps: Vec<Component<'_>> = base.components().collect();
    let target_comps: Vec<Component<'_>> = target.components().collect();

    let mut common = 0usize;
    while common < base_comps.len()
        && common < target_comps.len()
        && base_comps[common] == target_comps[common]
    {
        common += 1;
    }

    let mut parts: Vec<String> = Vec::new();
    for comp in &base_comps[common..] {
        if matches!(comp, Component::Normal(_)) {
            parts.push("..".to_string());
        }
    }
    for comp in &target_comps[common..] {
        match comp {
            Component::Normal(os) => parts.push(os.to_string_lossy().into_owned()),
            Component::ParentDir => parts.push("..".to_string()),
            _ => {}
        }
    }

    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadTarget {
    pub file: String,
    pub span: Option<(usize, usize)>,
}

/// Read stdin split by NUL (`nul_delimited = true`) or newline (`nul_delimited = false`).
/// Rejects invalid UTF-8 explicitly rather than silently lossy-converting.
pub fn read_stdin_entries(nul_delimited: bool) -> Result<Vec<Result<String, String>>, String> {
    let mut buf = Vec::new();
    io::stdin()
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read stdin: {e}"))?;

    let mut out = Vec::new();
    if nul_delimited {
        for chunk in buf.split(|&b| b == 0) {
            if chunk.is_empty() {
                continue;
            }
            match std::str::from_utf8(chunk) {
                Ok(s) => out.push(Ok(s.to_string())),
                Err(_) => out.push(Err("non-UTF-8 path in stdin is not supported".to_string())),
            }
        }
    } else {
        for raw_line in buf.split(|&b| b == b'\n') {
            let trimmed_bytes = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
            if trimmed_bytes.iter().all(|b| b.is_ascii_whitespace()) {
                continue;
            }
            match std::str::from_utf8(trimmed_bytes) {
                Ok(s) => out.push(Ok(s.to_string())),
                Err(_) => out.push(Err("non-UTF-8 input in stdin is not supported".to_string())),
            }
        }
    }
    Ok(out)
}

/// Parse a `locate` target spec: `file:line`, `file:line:col`, `file:start-end`,
/// or a JSONL record (`Range`, `Block`, or `LocatedBlock`).
pub fn parse_locate_entry(entry: &str) -> Result<Range, String> {
    let trimmed = entry.trim();
    if trimmed.starts_with('{') {
        let val = parse_json(trimmed).map_err(|e| format!("invalid JSON input: {e}"))?;
        return extract_range_from_json(&val);
    }
    parse_locate_spec(trimmed)
}

pub fn parse_locate_spec(spec: &str) -> Result<Range, String> {
    let (file_part, tail) = spec.rsplit_once(':').ok_or_else(|| {
        format!("invalid location '{spec}': expected file:line or file:start-end")
    })?;

    if file_part.is_empty() {
        return Err(format!("invalid location '{spec}': missing file path"));
    }

    // Check `file:start-end`
    if let Some((start_s, end_s)) = tail.split_once('-') {
        let (start_line, end_line) = parse_line_span(start_s, end_s, spec)?;
        return Ok(Range {
            file: resolve_res_path(file_part),
            start_line,
            end_line,
        });
    }

    // Check `file:line:col` vs `file:line`
    if let Ok(last_num) = tail.parse::<usize>() {
        if let Some((inner_file, mid)) = file_part.rsplit_once(':')
            && !inner_file.is_empty()
            && mid.bytes().all(|b| b.is_ascii_digit())
            && !mid.is_empty()
        {
            let line = parse_positive_line(mid, spec)?;
            // `last_num` is column (ignored for line-based block location)
            let _ = last_num;
            return Ok(Range {
                file: resolve_res_path(inner_file),
                start_line: line,
                end_line: line,
            });
        }
        if last_num == 0 {
            return Err(format!(
                "invalid location '{spec}': line numbers start at 1"
            ));
        }
        return Ok(Range {
            file: resolve_res_path(file_part),
            start_line: last_num,
            end_line: last_num,
        });
    }

    Err(format!(
        "invalid location '{spec}': expected file:line, file:line:col, or file:start-end"
    ))
}

/// Parse a `read` target entry: JSONL (`Range`, `Block`, `LocatedBlock`),
/// `file:line`, `file:start-end`, or bare `file`.
pub fn parse_read_entry(entry: &str) -> Result<ReadTarget, String> {
    let trimmed = entry.trim();
    if trimmed.starts_with('{') {
        let val = parse_json(trimmed).map_err(|e| format!("invalid JSON input: {e}"))?;
        let r = extract_range_from_json(&val)?;
        return Ok(ReadTarget {
            file: r.file,
            span: Some((r.start_line, r.end_line)),
        });
    }
    parse_read_spec(trimmed)
}

pub fn parse_read_spec(spec: &str) -> Result<ReadTarget, String> {
    if spec.is_empty() {
        return Err("empty read target".to_string());
    }

    if let Some((file_part, tail)) = spec.rsplit_once(':')
        && !file_part.is_empty()
    {
        if let Some((start_s, end_s)) = tail.split_once('-') {
            if !start_s.is_empty()
                && !end_s.is_empty()
                && start_s.bytes().all(|b| b.is_ascii_digit())
                && end_s.bytes().all(|b| b.is_ascii_digit())
            {
                let (start, end) = parse_line_span(start_s, end_s, spec)?;
                return Ok(ReadTarget {
                    file: resolve_res_path(file_part),
                    span: Some((start, end)),
                });
            }
        } else if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
            let line = parse_positive_line(tail, spec)?;
            return Ok(ReadTarget {
                file: resolve_res_path(file_part),
                span: Some((line, line)),
            });
        }
    }

    Ok(ReadTarget {
        file: resolve_res_path(spec),
        span: None,
    })
}

pub fn extract_range_from_json(val: &JsonValue) -> Result<Range, String> {
    let range_obj = if let Some(block) = val.get("block") {
        block
            .get("range")
            .ok_or_else(|| "JSON LocatedBlock missing 'block.range'".to_string())?
    } else if let Some(r) = val.get("range") {
        r
    } else {
        val
    };

    let file = range_obj
        .get("file")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "JSON Range missing string 'file'".to_string())?;
    let start_line = range_obj
        .get("start_line")
        .and_then(JsonValue::as_usize)
        .ok_or_else(|| "JSON Range missing integer 'start_line'".to_string())?;
    let end_line = range_obj
        .get("end_line")
        .and_then(JsonValue::as_usize)
        .ok_or_else(|| "JSON Range missing integer 'end_line'".to_string())?;

    if file.is_empty() {
        return Err("JSON Range has empty 'file'".to_string());
    }
    if start_line == 0 || end_line == 0 || start_line > end_line {
        return Err(format!(
            "invalid JSON Range for '{file}': {start_line}-{end_line}"
        ));
    }

    Ok(Range {
        file: resolve_res_path(file),
        start_line,
        end_line,
    })
}

/// Parse ripgrep `--json` output stream from stdin into `Range` matches.
pub fn parse_rg_json_stdin() -> Result<Vec<Result<Range, String>>, String> {
    let lines = read_stdin_entries(false)?;
    let mut results = Vec::new();

    for line_res in lines {
        let line = match line_res {
            Ok(l) => l,
            Err(e) => {
                results.push(Err(e));
                continue;
            }
        };
        let val = match parse_json(&line) {
            Ok(v) => v,
            Err(e) => {
                results.push(Err(format!("invalid ripgrep JSON line: {e}")));
                continue;
            }
        };
        let Some(msg_type) = val.get("type").and_then(JsonValue::as_str) else {
            results.push(Err("ripgrep JSON record missing 'type'".to_string()));
            continue;
        };
        if msg_type != "match" {
            continue;
        }

        match extract_rg_match_ranges(&val) {
            Ok(ranges) => {
                for r in ranges {
                    results.push(Ok(r));
                }
            }
            Err(e) => results.push(Err(e)),
        }
    }

    Ok(results)
}

fn extract_rg_match_ranges(val: &JsonValue) -> Result<Vec<Range>, String> {
    let data = val
        .get("data")
        .ok_or_else(|| "ripgrep match missing 'data'".to_string())?;

    let path_obj = data
        .get("path")
        .ok_or_else(|| "ripgrep match missing 'data.path'".to_string())?;

    let file = if let Some(text) = path_obj.get("text").and_then(JsonValue::as_str) {
        text.to_string()
    } else if path_obj.get("bytes").is_some() {
        return Err("non-UTF-8 path in ripgrep output is not supported".to_string());
    } else {
        return Err("ripgrep match missing 'data.path.text'".to_string());
    };

    let base_line = data
        .get("line_number")
        .and_then(JsonValue::as_usize)
        .ok_or_else(|| format!("{file}: ripgrep match missing 'data.line_number'"))?;
    if base_line == 0 {
        return Err(format!("{file}: invalid line_number 0 in ripgrep match"));
    }

    let line_bytes: Vec<u8> = if let Some(lines_obj) = data.get("lines") {
        if let Some(t) = lines_obj.get("text").and_then(JsonValue::as_str) {
            t.as_bytes().to_vec()
        } else if let Some(b64) = lines_obj.get("bytes").and_then(JsonValue::as_str) {
            decode_base64(b64)
                .map_err(|e| format!("{file}: invalid base64 in ripgrep lines: {e}"))?
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };

    let mut ranges = Vec::new();
    if let Some(submatches) = data.get("submatches").and_then(JsonValue::as_array) {
        for sm in submatches {
            let start_off = sm.get("start").and_then(JsonValue::as_usize).unwrap_or(0);
            let end_off = sm
                .get("end")
                .and_then(JsonValue::as_usize)
                .unwrap_or(start_off);
            let (s_line, e_line) =
                compute_line_span_from_offsets(base_line, &line_bytes, start_off, end_off);
            ranges.push(Range {
                file: file.clone(),
                start_line: s_line,
                end_line: e_line,
            });
        }
    }

    if ranges.is_empty() {
        let span_lines = count_spanned_lines(&line_bytes).max(1);
        ranges.push(Range {
            file,
            start_line: base_line,
            end_line: base_line + span_lines - 1,
        });
    }

    Ok(ranges)
}

fn compute_line_span_from_offsets(
    base_line: usize,
    bytes: &[u8],
    start_off: usize,
    end_off: usize,
) -> (usize, usize) {
    if bytes.is_empty() {
        return (base_line, base_line);
    }
    let s_clamped = start_off.min(bytes.len());
    let s_newlines = bytes[..s_clamped].iter().filter(|&&b| b == b'\n').count();
    let start_line = base_line + s_newlines;

    let e_clamped = end_off.min(bytes.len());
    let effective_end = if e_clamped > s_clamped {
        // Exclusive end byte: inspect up to the last included byte so a match ending
        // on `\n` does not spill onto the next line.
        e_clamped - 1
    } else {
        s_clamped
    };
    let e_newlines = bytes[..effective_end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count();
    let end_line = (base_line + e_newlines).max(start_line);
    (start_line, end_line)
}

fn count_spanned_lines(bytes: &[u8]) -> usize {
    if bytes.is_empty() {
        return 1;
    }
    let trimmed = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    trimmed.iter().filter(|&&b| b == b'\n').count() + 1
}

fn parse_line_span(start_s: &str, end_s: &str, full_spec: &str) -> Result<(usize, usize), String> {
    let start = parse_positive_line(start_s, full_spec)?;
    let end = parse_positive_line(end_s, full_spec)?;
    if start > end {
        return Err(format!(
            "invalid range '{full_spec}': start_line ({start}) > end_line ({end})"
        ));
    }
    Ok((start, end))
}

fn parse_positive_line(s: &str, full_spec: &str) -> Result<usize, String> {
    let n = s
        .parse::<usize>()
        .map_err(|_| format!("invalid line number '{s}' in '{full_spec}'"))?;
    if n == 0 {
        return Err(format!(
            "invalid line number 0 in '{full_spec}': line numbers start at 1"
        ));
    }
    Ok(n)
}
