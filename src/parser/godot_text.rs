use std::collections::HashMap;

use crate::model::{Block, BlockKind, BlockTree, ParsedFile, Range};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GodotTextFormat {
    Tscn,
    Tres,
}

#[derive(Debug)]
struct RawSection {
    kind: BlockKind,
    start_line: usize, // 1-based
    end_line: usize,   // 1-based
    attrs: Vec<(String, String)>,
    script_ref: Option<String>,
}

impl RawSection {
    fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

pub fn parse_godot_text(file: &str, content: &str, format: GodotTextFormat) -> Option<ParsedFile> {
    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();
    if total_lines == 0 {
        return Some(ParsedFile {
            file: file.to_string(),
            total_lines: 0,
            blocks: Vec::new(),
            tree: None,
        });
    }

    let mut sections: Vec<RawSection> = Vec::new();
    let mut in_string = false;

    for (idx, &raw_line) in lines.iter().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim_end_matches('\r');

        if !in_string
            && trimmed.starts_with('[')
            && let Some((tag, attrs)) = parse_section_header(trimmed)
            && let Some(kind) = map_section_kind(tag, format)
        {
            // Close previous section by trimming trailing blank lines
            if let Some(prev) = sections.last_mut() {
                prev.end_line = trim_trailing_blanks(&lines, prev.start_line, line_no - 1);
            }
            sections.push(RawSection {
                kind,
                start_line: line_no,
                end_line: line_no,
                attrs,
                script_ref: None,
            });
            continue;
        }

        // Inside a section body: look for top-level `script = ExtResource(...)`
        if !in_string
            && let Some(sec) = sections.last_mut()
            && matches!(
                sec.kind,
                BlockKind::Node | BlockKind::Resource | BlockKind::SubResource
            )
            && sec.script_ref.is_none()
            && let Some(res_ref) = extract_script_assignment(trimmed)
        {
            sec.script_ref = Some(res_ref);
        }

        update_multiline_string_state(trimmed, &mut in_string);
    }

    if let Some(last) = sections.last_mut() {
        last.end_line = trim_trailing_blanks(&lines, last.start_line, total_lines);
    }

    if sections.is_empty() {
        // Parse failure / non-Godot content: allow caller to fall back to plain text
        return None;
    }

    // Pass 1: build single-file ext_resource id -> path table
    let mut ext_res_map: HashMap<String, String> = HashMap::new();
    for sec in &sections {
        if sec.kind == BlockKind::ExtResource
            && let (Some(id), Some(path)) = (sec.attr("id"), sec.attr("path"))
        {
            ext_res_map.insert(id.to_string(), path.to_string());
        }
    }

    // Pass 2: construct Blocks
    let mut blocks = Vec::with_capacity(sections.len());
    for sec in &sections {
        let (name, signature) = build_section_meta(sec, &ext_res_map);
        blocks.push(Block {
            range: Range {
                file: file.to_string(),
                start_line: sec.start_line,
                end_line: sec.end_line,
            },
            kind: sec.kind,
            name,
            signature,
            scope: Vec::new(),
        });
    }

    let tree = if format == GodotTextFormat::Tscn {
        build_tscn_tree(&sections)
    } else {
        None
    };

    Some(ParsedFile {
        file: file.to_string(),
        total_lines,
        blocks,
        tree,
    })
}

fn trim_trailing_blanks(lines: &[&str], start_line: usize, mut end_line: usize) -> usize {
    while end_line > start_line && lines[end_line - 1].trim().is_empty() {
        end_line -= 1;
    }
    end_line
}

fn map_section_kind(tag: &str, format: GodotTextFormat) -> Option<BlockKind> {
    match format {
        GodotTextFormat::Tscn => match tag {
            "gd_scene" => Some(BlockKind::GdScene),
            "ext_resource" => Some(BlockKind::ExtResource),
            "sub_resource" => Some(BlockKind::SubResource),
            "node" => Some(BlockKind::Node),
            "connection" => Some(BlockKind::Connection),
            "editable" => Some(BlockKind::Editable),
            _ => None,
        },
        GodotTextFormat::Tres => match tag {
            "gd_resource" => Some(BlockKind::GdResource),
            "ext_resource" => Some(BlockKind::ExtResource),
            "sub_resource" => Some(BlockKind::SubResource),
            "resource" => Some(BlockKind::Resource),
            _ => None,
        },
    }
}

fn update_multiline_string_state(line: &str, in_string: &mut bool) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if *in_string {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 1 + line[i + 1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if bytes[i] == b'"' {
                *in_string = false;
            }
            i += 1;
        } else {
            if bytes[i] == b';' {
                // ConfigFile comment outside string
                break;
            }
            if bytes[i] == b'"' {
                *in_string = true;
            }
            i += 1;
        }
    }
}

fn parse_section_header(line: &str) -> Option<(&str, Vec<(String, String)>)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') || !trimmed.ends_with(']') {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let bytes = inner.as_bytes();
    let mut pos = 0usize;

    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let tag_start = pos;
    while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
        pos += 1;
    }
    if pos == tag_start {
        return None;
    }
    let tag = &inner[tag_start..pos];

    let mut attrs = Vec::new();
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let key_start = pos;
        while pos < bytes.len() && (bytes[pos].is_ascii_alphanumeric() || bytes[pos] == b'_') {
            pos += 1;
        }
        if pos == key_start {
            break;
        }
        let key = inner[key_start..pos].to_string();

        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            break;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }

        let value = if bytes[pos] == b'"' {
            parse_quoted(inner, &mut pos)?
        } else {
            parse_expr_value(inner, &mut pos)
        };
        attrs.push((key, value));
    }

    Some((tag, attrs))
}

fn parse_quoted(s: &str, pos: &mut usize) -> Option<String> {
    let bytes = s.as_bytes();
    if *pos >= bytes.len() || bytes[*pos] != b'"' {
        return None;
    }
    *pos += 1;
    let mut out = String::new();
    while *pos < bytes.len() {
        let b = bytes[*pos];
        if b == b'\\' && *pos + 1 < bytes.len() {
            let next_ch = s[*pos + 1..].chars().next()?;
            match next_ch {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            *pos += 1 + next_ch.len_utf8();
            continue;
        }
        if b == b'"' {
            *pos += 1;
            return Some(out);
        }
        let rest = &s[*pos..];
        let ch = rest.chars().next()?;
        out.push(ch);
        *pos += ch.len_utf8();
    }
    None
}

fn parse_expr_value(s: &str, pos: &mut usize) -> String {
    let bytes = s.as_bytes();
    let start = *pos;
    let mut depth = 0usize;
    let mut in_quote = false;
    while *pos < bytes.len() {
        let b = bytes[*pos];
        if in_quote {
            if b == b'\\' && *pos + 1 < bytes.len() {
                *pos += 1 + s[*pos + 1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if b == b'"' {
                in_quote = false;
            }
            *pos += 1;
            continue;
        }
        match b {
            b'"' => {
                in_quote = true;
                *pos += 1;
            }
            b'(' | b'[' | b'{' => {
                depth += 1;
                *pos += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                *pos += 1;
            }
            b' ' | b'\t' if depth == 0 => break,
            _ => *pos += 1,
        }
    }
    s[start..*pos].to_string()
}

fn extract_script_assignment(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("script")?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=')?;
    let val = rest.trim();
    if val.starts_with("ExtResource(") {
        Some(val.to_string())
    } else {
        None
    }
}

fn resolve_ext_resource(raw: &str, ext_res_map: &HashMap<String, String>) -> String {
    if let Some(inner) = raw
        .trim()
        .strip_prefix("ExtResource(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let id = inner.trim().trim_matches('"');
        if let Some(path) = ext_res_map.get(id) {
            return path.clone();
        }
    }
    raw.trim().to_string()
}

fn build_section_meta(
    sec: &RawSection,
    ext_res_map: &HashMap<String, String>,
) -> (Option<String>, String) {
    match sec.kind {
        BlockKind::GdScene => {
            let sig = match sec.attr("format") {
                Some(fmt) => format!("[gd_scene] format={fmt}"),
                None => "[gd_scene]".to_string(),
            };
            (None, sig)
        }
        BlockKind::GdResource => {
            let mut parts = vec!["[gd_resource]".to_string()];
            if let Some(ty) = sec.attr("type") {
                parts.push(format!("type=\"{ty}\""));
            }
            if let Some(cls) = sec.attr("script_class") {
                parts.push(format!("script_class=\"{cls}\""));
            }
            if let Some(fmt) = sec.attr("format") {
                parts.push(format!("format={fmt}"));
            }
            (None, parts.join(" "))
        }
        BlockKind::ExtResource => {
            let id = sec.attr("id").map(str::to_string);
            let ty = sec.attr("type").unwrap_or("Resource");
            let path = sec.attr("path").unwrap_or("");
            let id_str = id.as_deref().unwrap_or("?");
            let sig = format!("[ext_resource] {id_str} ({ty}) -> {path}");
            (id, sig)
        }
        BlockKind::SubResource => {
            let id = sec.attr("id").map(str::to_string);
            let ty = sec.attr("type").unwrap_or("Resource");
            let mut sig = match &id {
                Some(id_str) => format!("[sub_resource] {ty} (id=\"{id_str}\")"),
                None => format!("[sub_resource] {ty}"),
            };
            if let Some(ref script_raw) = sec.script_ref {
                let resolved = resolve_ext_resource(script_raw, ext_res_map);
                sig.push_str(&format!(" script={resolved}"));
            }
            (id, sig)
        }
        BlockKind::Node => {
            let name = sec.attr("name").unwrap_or("?").to_string();
            let descriptor = if let Some(ty) = sec.attr("type") {
                format!("({ty})")
            } else if let Some(inst) = sec.attr("instance") {
                let resolved = resolve_ext_resource(inst, ext_res_map);
                format!("(instance={resolved})")
            } else {
                "(override)".to_string()
            };
            let mut sig = format!("{name} {descriptor}");
            if let Some(ref script_raw) = sec.script_ref {
                let resolved = resolve_ext_resource(script_raw, ext_res_map);
                sig.push_str(&format!(" script={resolved}"));
            }
            (Some(name), sig)
        }
        BlockKind::Connection => {
            let signal = sec.attr("signal").map(str::to_string);
            let from = sec.attr("from").unwrap_or("?");
            let to = sec.attr("to").unwrap_or("?");
            let method = sec.attr("method").unwrap_or("?");
            let sig_name = signal.as_deref().unwrap_or("?");
            let fmt_ep = |node: &str, member: &str| {
                if node == "." {
                    format!(".{member}")
                } else {
                    format!("{node}.{member}")
                }
            };
            let sig = format!(
                "[connection] {} -> {}",
                fmt_ep(from, sig_name),
                fmt_ep(to, method)
            );
            (signal, sig)
        }
        BlockKind::Editable => {
            let path = sec.attr("path").map(str::to_string);
            let sig = format!("[editable] {}", path.as_deref().unwrap_or("?"));
            (path, sig)
        }
        BlockKind::Resource => {
            let sig = match &sec.script_ref {
                Some(script_raw) => {
                    let resolved = resolve_ext_resource(script_raw, ext_res_map);
                    format!("[resource] script={resolved}")
                }
                None => "[resource]".to_string(),
            };
            (None, sig)
        }
        _ => (None, sec.kind.as_str().to_string()),
    }
}

fn build_tscn_tree(sections: &[RawSection]) -> Option<BlockTree> {
    let mut tree = BlockTree::new(sections.len());
    let mut root_idx: Option<usize> = None;
    let mut path_to_idx: HashMap<String, usize> = HashMap::new();

    for (idx, sec) in sections.iter().enumerate() {
        if sec.kind != BlockKind::Node {
            continue;
        }
        let name = sec.attr("name").unwrap_or("?");
        match sec.attr("parent") {
            None => {
                root_idx.get_or_insert(idx);
                path_to_idx.insert(String::new(), idx);
            }
            Some(raw_parent) => {
                let mut cur_path = String::new();
                let mut cur_parent = root_idx;
                for seg in raw_parent.split('/').filter(|s| !s.is_empty() && *s != ".") {
                    if !cur_path.is_empty() {
                        cur_path.push('/');
                    }
                    cur_path.push_str(seg);
                    cur_parent = Some(match path_to_idx.get(&cur_path).copied() {
                        Some(existing) => existing,
                        None => {
                            let v_idx = tree.add_virtual(seg.to_string(), cur_parent);
                            path_to_idx.insert(cur_path.clone(), v_idx);
                            v_idx
                        }
                    });
                }
                if let Some(p_idx) = cur_parent {
                    tree.attach(idx, p_idx);
                }
                let node_path = if cur_path.is_empty() {
                    name.to_string()
                } else {
                    format!("{cur_path}/{name}")
                };
                path_to_idx.insert(node_path, idx);
            }
        }
    }

    tree.into_non_empty()
}
