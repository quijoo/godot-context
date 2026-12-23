use crate::model::{Block, BlockKind, BlockTree, ParsedFile, Range};

#[derive(Debug, Clone, Copy)]
struct LineMeta {
    is_continuation_start: bool,
    ends_open: bool,
    indent: usize,
    is_blank: bool,
    is_comment_only: bool,
    is_doc_comment: bool,
    code_ends_with_colon: bool,
}

pub fn parse_gdscript(file: &str, content: &str) -> ParsedFile {
    let lines: Vec<&str> = content.lines().collect();
    let total_lines = lines.len();
    if total_lines == 0 {
        return ParsedFile {
            file: file.to_string(),
            total_lines: 0,
            blocks: Vec::new(),
            tree: None,
        };
    }

    let mut parser = GdParser {
        file,
        lines: &lines,
        metas: analyze_lines(&lines),
        blocks: Vec::new(),
        parent_links: Vec::new(),
    };
    parser.parse_scope(0, total_lines, 0, None);

    ParsedFile {
        file: file.to_string(),
        total_lines,
        blocks: parser.blocks,
        tree: BlockTree::from_parents(parser.parent_links),
    }
}

struct GdParser<'a> {
    file: &'a str,
    lines: &'a [&'a str],
    metas: Vec<LineMeta>,
    blocks: Vec<Block>,
    parent_links: Vec<Option<usize>>,
}

impl<'a> GdParser<'a> {
    fn push_block(
        &mut self,
        start_idx: usize,
        end_idx: usize,
        kind: BlockKind,
        name: Option<String>,
        signature: String,
        parent_idx: Option<usize>,
    ) -> usize {
        let idx = self.blocks.len();
        self.blocks.push(Block {
            range: Range {
                file: self.file.to_string(),
                start_line: start_idx + 1,
                end_line: end_idx + 1,
            },
            kind,
            name,
            signature,
            scope: Vec::new(),
        });
        self.parent_links.push(parent_idx);
        idx
    }

    fn consume_continuation(&self, start: usize, range_end: usize) -> usize {
        let mut end = start;
        while end + 1 < range_end && self.metas[end].ends_open {
            end += 1;
        }
        end
    }

    fn consume_indented_body(
        &self,
        header_end: usize,
        scope_indent: usize,
        range_end: usize,
    ) -> usize {
        let mut last_body = header_end;
        for (idx, m) in self
            .metas
            .iter()
            .enumerate()
            .take(range_end)
            .skip(header_end + 1)
        {
            if m.is_continuation_start || m.indent > scope_indent {
                last_body = idx;
            } else if !m.is_blank {
                break;
            }
        }
        last_body
    }

    fn find_child_indent(&self, start: usize, end: usize, parent_indent: usize) -> Option<usize> {
        self.metas[start..end]
            .iter()
            .find(|m| {
                !m.is_continuation_start
                    && !m.is_blank
                    && !m.is_comment_only
                    && m.indent > parent_indent
            })
            .map(|m| m.indent)
    }

    fn find_leading_inner_extends(
        &self,
        start: usize,
        end: usize,
        child_indent: usize,
    ) -> Option<(usize, String)> {
        for idx in start..end {
            let m = self.metas[idx];
            if m.is_continuation_start || m.is_blank || m.is_comment_only {
                continue;
            }
            if m.indent != child_indent {
                return None;
            }
            let code = strip_line_comment(self.lines[idx]).trim();
            if strip_keyword(code, "extends").is_some() {
                let ext_end = self.consume_continuation(idx, end);
                let joined = join_code_lines(&self.lines[idx..=ext_end]);
                let base = strip_keyword(joined.trim(), "extends")
                    .map(|s| collapse_whitespace(s.trim()))
                    .filter(|s| !s.is_empty())?;
                return Some((ext_end, base));
            }
            return None;
        }
        None
    }

    fn parse_scope(
        &mut self,
        range_start: usize,
        range_end: usize,
        scope_indent: usize,
        parent_idx: Option<usize>,
    ) {
        let mut i = range_start;
        let mut pending_start: Option<usize> = None;
        let mut pending_annotations: Vec<String> = Vec::new();

        while i < range_end {
            let meta = self.metas[i];

            if meta.is_continuation_start {
                i += 1;
                continue;
            }
            if meta.is_blank {
                pending_start = None;
                pending_annotations.clear();
                i += 1;
                continue;
            }
            if meta.indent < scope_indent {
                break;
            }
            if meta.indent == scope_indent && meta.is_doc_comment {
                pending_start.get_or_insert(i);
                i += 1;
                continue;
            }
            if meta.indent > scope_indent || meta.is_comment_only {
                pending_start = None;
                pending_annotations.clear();
                i += 1;
                continue;
            }

            // indent == scope_indent, non-blank, non-comment
            let (inline_anns, rest) = strip_leading_annotations(self.lines[i]);

            // File-header directives (@tool, @icon, class_name, extends) only at top level
            if parent_idx.is_none() && is_header_line(&inline_anns, rest) {
                let start_idx = pending_start.take().unwrap_or(i);
                pending_annotations.clear();

                let mut end_idx = self.consume_continuation(i, range_end);
                let mut header = HeaderInfo::default();
                header.absorb(&self.lines[i..=end_idx]);

                // Merge contiguous header directives (no blank lines between them)
                let mut next = end_idx + 1;
                while next < range_end
                    && !self.metas[next].is_blank
                    && !self.metas[next].is_comment_only
                    && self.metas[next].indent == scope_indent
                {
                    let (next_anns, next_rest) = strip_leading_annotations(self.lines[next]);
                    if !is_header_line(&next_anns, next_rest) {
                        break;
                    }
                    let next_end = self.consume_continuation(next, range_end);
                    header.absorb(&self.lines[next..=next_end]);
                    end_idx = next_end;
                    next = end_idx + 1;
                }

                let (name, signature) = header.into_meta();
                self.push_block(
                    start_idx,
                    end_idx,
                    BlockKind::ClassDecl,
                    name,
                    signature,
                    parent_idx,
                );
                i = end_idx + 1;
                continue;
            }

            // Standalone annotation line(s) (no declaration keyword on the same line)
            let rest_code = strip_line_comment(rest).trim();
            if !inline_anns.is_empty() && rest_code.is_empty() {
                let is_inspector_divider = inline_anns.iter().all(|a| {
                    matches!(
                        a.as_str(),
                        "@export_group" | "@export_subgroup" | "@export_category"
                    )
                });
                pending_start.get_or_insert(i);
                if !is_inspector_divider {
                    pending_annotations.extend(inline_anns);
                }
                i = self.consume_continuation(i, range_end) + 1;
                continue;
            }

            // Try matching a declaration at this scope
            let mut all_anns = std::mem::take(&mut pending_annotations);
            all_anns.extend(inline_anns);

            if let Some((kind, name, needs_body)) = classify_declaration(rest_code) {
                let start_idx = pending_start.take().unwrap_or(i);
                let header_end = self.consume_continuation(i, range_end);
                let has_body = (needs_body || kind == BlockKind::Var)
                    && self.metas[header_end].code_ends_with_colon;
                let full_end = if has_body {
                    self.consume_indented_body(header_end, scope_indent, range_end)
                } else {
                    header_end
                };

                let header_text = join_code_lines(&self.lines[i..=header_end]);
                let (_, decl_text) = strip_leading_annotations(&header_text);
                let signature = build_signature(kind, &all_anns, decl_text.trim(), name.as_deref());

                if kind == BlockKind::InnerClass && full_end > header_end {
                    let child_indent =
                        self.find_child_indent(header_end + 1, full_end + 1, scope_indent);
                    let mut class_header_end = header_end;
                    let mut class_sig = signature;
                    let mut body_start = header_end + 1;

                    if let Some(ci) = child_indent
                        && let Some((ext_end, ext_base)) =
                            self.find_leading_inner_extends(header_end + 1, full_end + 1, ci)
                    {
                        class_header_end = ext_end;
                        body_start = ext_end + 1;
                        if find_keyword_pos(&class_sig, "extends").is_none() {
                            class_sig = format!("{class_sig} extends {ext_base}");
                        }
                    }

                    let class_block_idx = self.push_block(
                        start_idx,
                        class_header_end,
                        kind,
                        name,
                        class_sig,
                        parent_idx,
                    );

                    let before_children = self.blocks.len();
                    if let Some(ci) = child_indent {
                        self.parse_scope(body_start, full_end + 1, ci, Some(class_block_idx));
                    }

                    // Keep `pass`-only inner classes as a single block covering their full body.
                    if self.blocks.len() == before_children {
                        self.blocks[class_block_idx].range.end_line = full_end + 1;
                    }
                } else {
                    self.push_block(start_idx, full_end, kind, name, signature, parent_idx);
                }

                i = full_end + 1;
                continue;
            }

            // Unrecognized statement: drop pending doc/annotations and advance past continuations
            pending_start = None;
            i = self.consume_continuation(i, range_end) + 1;
        }
    }
}

#[derive(Default)]
struct HeaderInfo {
    has_tool: bool,
    class_name: Option<String>,
    extends_base: Option<String>,
    has_icon_only: bool,
}

impl HeaderInfo {
    fn absorb(&mut self, slice: &[&str]) {
        let joined = join_code_lines(slice);
        let (anns, rest) = strip_leading_annotations(&joined);
        for a in &anns {
            match a.as_str() {
                "@tool" => self.has_tool = true,
                "@icon" => self.has_icon_only = true,
                _ => {}
            }
        }
        let rest = rest.trim();
        if let Some(after) = strip_keyword(rest, "class_name") {
            if let Some(name) = after.split_whitespace().next() {
                self.class_name = Some(name.trim_end_matches(':').to_string());
            }
            if let Some(ext_idx) = find_keyword_pos(after, "extends") {
                let base = after[ext_idx + "extends".len()..].trim();
                if !base.is_empty() {
                    self.extends_base = Some(base.to_string());
                }
            }
        } else if let Some(after) = strip_keyword(rest, "extends") {
            let mut base = after.trim();
            if let Some(cn_idx) = find_keyword_pos(after, "class_name") {
                base = after[..cn_idx].trim();
                let cn_rest = after[cn_idx + "class_name".len()..].trim();
                if let Some(name) = cn_rest.split_whitespace().next() {
                    self.class_name = Some(name.to_string());
                }
            }
            if !base.is_empty() {
                self.extends_base = Some(base.to_string());
            }
        }
    }

    fn into_meta(self) -> (Option<String>, String) {
        let mut parts = Vec::new();
        if self.has_tool {
            parts.push("@tool".to_string());
        }
        if let Some(ref cname) = self.class_name {
            parts.push(format!("class_name {cname}"));
        }
        if let Some(ref ext) = self.extends_base {
            parts.push(format!("extends {ext}"));
        }
        if parts.is_empty() && self.has_icon_only {
            parts.push("@icon".to_string());
        }
        (self.class_name, parts.join(" "))
    }
}

fn analyze_lines(lines: &[&str]) -> Vec<LineMeta> {
    let mut metas = Vec::with_capacity(lines.len());
    let mut in_triple_quote: Option<u8> = None;
    let mut bracket_depth: usize = 0;
    let mut prev_continued = false;

    for &line in lines {
        let indent = line
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();

        // Resync on syntax errors (unclosed brackets from an earlier block):
        // if we hit a column-0 top-level declaration outside a triple-quoted string,
        // reset bracket_depth so subsequent declarations are not swallowed.
        if bracket_depth > 0
            && in_triple_quote.is_none()
            && indent == 0
            && is_top_level_resync_line(line)
        {
            bracket_depth = 0;
        }

        let is_continuation_start =
            in_triple_quote.is_some() || bracket_depth > 0 || prev_continued;

        let trimmed = line.trim();
        let is_blank = trimmed.is_empty();
        let is_comment_only = !is_continuation_start && trimmed.starts_with('#');
        let is_doc_comment = !is_continuation_start && trimmed.starts_with("##");

        let bytes = line.as_bytes();
        let mut idx = 0usize;
        let mut in_single_quote: Option<u8> = None;
        let mut last_code_byte: Option<u8> = None;
        let mut trailing_backslash = false;

        while idx < bytes.len() {
            let b = bytes[idx];

            if let Some(q) = in_triple_quote {
                if b == b'\\' && idx + 1 < bytes.len() {
                    idx += 2;
                    continue;
                }
                if idx + 2 < bytes.len() && b == q && bytes[idx + 1] == q && bytes[idx + 2] == q {
                    in_triple_quote = None;
                    last_code_byte = Some(q);
                    idx += 3;
                    continue;
                }
                idx += 1;
                continue;
            }

            if let Some(q) = in_single_quote {
                if b == b'\\' && idx + 1 < bytes.len() {
                    idx += 2;
                    continue;
                }
                if b == q {
                    in_single_quote = None;
                    last_code_byte = Some(q);
                }
                idx += 1;
                continue;
            }

            match b {
                b'#' => break,
                b'"' | b'\'' => {
                    if idx + 2 < bytes.len() && bytes[idx + 1] == b && bytes[idx + 2] == b {
                        in_triple_quote = Some(b);
                        idx += 3;
                    } else {
                        in_single_quote = Some(b);
                        idx += 1;
                    }
                    last_code_byte = Some(b);
                }
                b'(' | b'[' | b'{' => {
                    bracket_depth += 1;
                    last_code_byte = Some(b);
                    idx += 1;
                }
                b')' | b']' | b'}' => {
                    bracket_depth = bracket_depth.saturating_sub(1);
                    last_code_byte = Some(b);
                    idx += 1;
                }
                b' ' | b'\t' | b'\r' => {
                    idx += 1;
                }
                b'\\' => {
                    // Check if only whitespace follows
                    if bytes[idx + 1..]
                        .iter()
                        .all(|c| matches!(c, b' ' | b'\t' | b'\r'))
                    {
                        trailing_backslash = true;
                        break;
                    }
                    last_code_byte = Some(b);
                    idx += 1;
                }
                _ => {
                    last_code_byte = Some(b);
                    idx += 1;
                }
            }
        }

        let ends_open = in_triple_quote.is_some() || bracket_depth > 0 || trailing_backslash;
        let code_ends_with_colon = !ends_open && last_code_byte == Some(b':');

        metas.push(LineMeta {
            is_continuation_start,
            ends_open,
            indent,
            is_blank,
            is_comment_only,
            is_doc_comment,
            code_ends_with_colon,
        });

        prev_continued = trailing_backslash;
    }

    metas
}

/// Strip leading `@annotation` or `@annotation(...)` prefixes from a line, returning
/// the annotation names (like `"@export"`, `"@onready"`, `"@rpc"`) and the remaining slice.
fn strip_leading_annotations(line: &str) -> (Vec<String>, &str) {
    let mut anns = Vec::new();
    let bytes = line.as_bytes();
    let mut pos = 0usize;

    loop {
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'@' {
            break;
        }
        let ann_start = pos;
        pos += 1;
        while pos < bytes.len() && is_ident_char(bytes[pos]) {
            pos += 1;
        }
        if pos == ann_start + 1 {
            pos = ann_start;
            break;
        }
        let ann_name = &line[ann_start..pos];
        anns.push(ann_name.to_string());

        // Skip optional balanced argument list `(...)`
        let save = pos;
        while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
            pos += 1;
        }
        if pos < bytes.len() && bytes[pos] == b'(' {
            let mut depth = 0usize;
            let mut in_quote: Option<u8> = None;
            while pos < bytes.len() {
                let b = bytes[pos];
                if let Some(q) = in_quote {
                    if b == b'\\' && pos + 1 < bytes.len() {
                        pos += 1 + line[pos + 1..].chars().next().map_or(0, char::len_utf8);
                        continue;
                    }
                    if b == q {
                        in_quote = None;
                    }
                    pos += 1;
                    continue;
                }
                match b {
                    b'"' | b'\'' => {
                        in_quote = Some(b);
                        pos += 1;
                    }
                    b'(' => {
                        depth += 1;
                        pos += 1;
                    }
                    b')' => {
                        depth = depth.saturating_sub(1);
                        pos += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => pos += 1,
                }
            }
        } else {
            pos = save;
        }
    }

    (anns, &line[pos..])
}

fn is_header_line(anns: &[String], rest: &str) -> bool {
    let rest_code = strip_line_comment(rest).trim();
    strip_keyword(rest_code, "class_name").is_some()
        || strip_keyword(rest_code, "extends").is_some()
        || (rest_code.is_empty()
            && !anns.is_empty()
            && anns.iter().all(|a| a == "@tool" || a == "@icon"))
}

fn classify_declaration(code: &str) -> Option<(BlockKind, Option<String>, bool)> {
    if let Some(after_static) = strip_keyword(code, "static") {
        if let Some(after) = strip_keyword(after_static, "var") {
            return Some((BlockKind::Var, extract_ident(after), false));
        }
        if let Some(after) = strip_keyword(after_static, "func") {
            return Some((BlockKind::Function, extract_ident(after), true));
        }
        return None;
    }
    for &(kw, kind, needs_body) in &[
        ("signal", BlockKind::Signal, false),
        ("const", BlockKind::Const, false),
        ("enum", BlockKind::Enum, false),
        ("var", BlockKind::Var, false),
        ("func", BlockKind::Function, true),
        ("class", BlockKind::InnerClass, true),
    ] {
        if let Some(after) = strip_keyword(code, kw) {
            return Some((kind, extract_ident(after), needs_body));
        }
    }
    None
}

fn build_signature(kind: BlockKind, anns: &[String], decl: &str, name: Option<&str>) -> String {
    match kind {
        BlockKind::Signal => collapse_whitespace(decl.trim_end_matches(':').trim()),
        BlockKind::Const => {
            // `const <name>[: <Type>]` — stop before `=` or `:=`
            let head = slice_before_assignment(decl).trim_end_matches(':').trim();
            collapse_whitespace(head)
        }
        BlockKind::Enum => match name {
            Some(n) => format!("enum {n}"),
            None => "enum".to_string(),
        },
        BlockKind::Var => {
            let head = slice_before_assignment(decl).trim_end_matches(':').trim();
            let core = collapse_whitespace(head);
            let mut prefix_anns: Vec<&str> = Vec::new();
            for a in anns {
                if a.starts_with("@export") || a == "@onready" {
                    prefix_anns.push(a.as_str());
                }
            }
            if prefix_anns.is_empty() {
                core
            } else {
                format!("{} {core}", prefix_anns.join(" "))
            }
        }
        BlockKind::Function => {
            // Strip trailing `:` (or inline `: pass` body after top-level `:`)
            let header = strip_func_body(decl);
            let core = normalize_func_sig(header);
            let has_rpc = anns.iter().any(|a| a == "@rpc");
            if has_rpc {
                format!("@rpc {core}")
            } else {
                core
            }
        }
        BlockKind::InnerClass => {
            let header = strip_top_level_colon(decl);
            collapse_whitespace(header)
        }
        _ => collapse_whitespace(decl),
    }
}

fn join_code_lines(slice: &[&str]) -> String {
    let mut parts = Vec::with_capacity(slice.len());
    for &line in slice {
        let code = strip_line_comment(line).trim();
        let code = code.strip_suffix('\\').unwrap_or(code).trim();
        if !code.is_empty() {
            parts.push(code);
        }
    }
    parts.join(" ")
}

/// Scan bytes outside single/double-quoted strings, tracking bracket nesting depth
/// and whether a `(` has been encountered. Returns the first byte index matching `pred`.
fn find_outside_strings(
    s: &str,
    mut pred: impl FnMut(usize, &[u8], usize, bool) -> bool,
) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut seen_paren = false;
    let mut in_quote: Option<u8> = None;
    let mut idx = 0usize;

    while idx < bytes.len() {
        let b = bytes[idx];
        if let Some(q) = in_quote {
            if b == b'\\' && idx + 1 < bytes.len() {
                idx += 1 + s[idx + 1..].chars().next().map_or(0, char::len_utf8);
                continue;
            }
            if b == q {
                in_quote = None;
            }
            idx += 1;
            continue;
        }
        if matches!(b, b'"' | b'\'') {
            in_quote = Some(b);
            idx += 1;
            continue;
        }
        if pred(idx, bytes, depth, seen_paren) {
            return Some(idx);
        }
        match b {
            b'(' => {
                depth += 1;
                seen_paren = true;
            }
            b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        idx += 1;
    }
    None
}

fn strip_line_comment(line: &str) -> &str {
    match find_outside_strings(line, |i, b, _, _| b[i] == b'#') {
        Some(idx) => &line[..idx],
        None => line,
    }
}

fn slice_before_assignment(decl: &str) -> &str {
    let stop = find_outside_strings(decl, |i, b, depth, _| {
        depth == 0 && (b[i] == b'=' || (b[i] == b':' && b.get(i + 1) == Some(&b'=')))
    });
    match stop {
        Some(idx) => &decl[..idx],
        None => decl,
    }
}

fn strip_func_body(decl: &str) -> &str {
    match find_outside_strings(decl, |i, b, depth, seen_paren| {
        seen_paren && depth == 0 && b[i] == b':'
    }) {
        Some(idx) => &decl[..idx],
        None => decl.trim_end_matches(':'),
    }
}

fn strip_top_level_colon(decl: &str) -> &str {
    match find_outside_strings(decl, |i, b, depth, _| depth == 0 && b[i] == b':') {
        Some(idx) => &decl[..idx],
        None => decl,
    }
}

fn normalize_func_sig(raw: &str) -> String {
    let collapsed = collapse_whitespace(raw);
    // Clean spaces right after `(` and right before `)` (e.g. from multi-line parameter lists)
    let mut out = String::with_capacity(collapsed.len());
    let chars: Vec<char> = collapsed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '(' {
            out.push('(');
            i += 1;
            while i < chars.len() && chars[i] == ' ' {
                i += 1;
            }
            continue;
        }
        if c == ' ' && i + 1 < chars.len() && chars[i + 1] == ')' {
            i += 1;
            continue;
        }
        if c == ',' && i + 1 < chars.len() && chars[i + 1] == ')' {
            // Drop trailing comma from multi-line parameter list
            i += 1;
            continue;
        }
        if c == ',' && i + 2 < chars.len() && chars[i + 1] == ' ' && chars[i + 2] == ')' {
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    let mut in_quote: Option<char> = None;
    let mut escaped = false;

    for ch in s.trim().chars() {
        if let Some(q) = in_quote {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_ws = false;
            in_quote = Some(ch);
            out.push(ch);
        } else if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            in_ws = false;
            out.push(ch);
        }
    }
    out
}

fn is_ident_start_char(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_ident_char_unicode(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_top_level_resync_line(line: &str) -> bool {
    let (anns, rest) = strip_leading_annotations(line);
    if is_header_line(&anns, rest) {
        return true;
    }
    let rest_code = strip_line_comment(rest).trim();
    classify_declaration(rest_code).is_some()
}

fn strip_keyword<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    match rest.chars().next() {
        None => Some(""),
        Some(c) if !is_ident_char_unicode(c) => Some(rest.trim_start()),
        _ => None,
    }
}

fn find_keyword_pos(s: &str, kw: &str) -> Option<usize> {
    for (i, _) in s.match_indices(kw) {
        let before_ok = s[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !is_ident_char_unicode(c));
        let after_ok = s[i + kw.len()..]
            .chars()
            .next()
            .is_none_or(|c| !is_ident_char_unicode(c));
        if before_ok && after_ok {
            return Some(i);
        }
    }
    None
}

fn extract_ident(s: &str) -> Option<String> {
    let mut chars = s.char_indices();
    let (_, first) = chars.next()?;
    if !is_ident_start_char(first) {
        return None;
    }
    let mut end = first.len_utf8();
    for (idx, c) in chars {
        if is_ident_char_unicode(c) {
            end = idx + c.len_utf8();
        } else {
            break;
        }
    }
    Some(s[..end].to_string())
}
