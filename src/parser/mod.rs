pub mod gdscript;
pub mod godot_text;

use std::fs;
use std::path::Path;

use crate::model::{Block, BlockKind, ParsedFile, Range};
use crate::parser::godot_text::GodotTextFormat;

pub fn parse_file(file: &str) -> Result<ParsedFile, String> {
    let bytes = fs::read(file).map_err(|e| format!("failed to read file: {e}"))?;
    let content = String::from_utf8_lossy(&bytes);
    Ok(parse_content(file, &content))
}

pub fn parse_file_with_lines(file: &str) -> Result<(ParsedFile, Vec<String>), String> {
    let bytes = fs::read(file).map_err(|e| format!("failed to read file: {e}"))?;
    let content = String::from_utf8_lossy(&bytes);
    let trimmed = content.strip_prefix('\u{feff}').unwrap_or(&content);
    let parsed = parse_content(file, trimmed);
    let lines = trimmed.lines().map(str::to_string).collect();
    Ok((parsed, lines))
}

pub fn parse_content(file: &str, content: &str) -> ParsedFile {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    let parsed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match ext.as_deref() {
        Some("gd") => gdscript::parse_gdscript(file, content),
        Some("tscn") => {
            if let Some(parsed) = godot_text::parse_godot_text(file, content, GodotTextFormat::Tscn)
            {
                parsed
            } else {
                plain_text_parsed(file, content)
            }
        }
        Some("tres") => {
            if let Some(parsed) = godot_text::parse_godot_text(file, content, GodotTextFormat::Tres)
            {
                parsed
            } else {
                plain_text_parsed(file, content)
            }
        }
        _ => plain_text_parsed(file, content),
    }));

    let mut parsed = parsed.unwrap_or_else(|_| plain_text_parsed(file, content));
    parsed.populate_scopes();
    parsed
}

fn plain_text_parsed(file: &str, content: &str) -> ParsedFile {
    ParsedFile {
        file: file.to_string(),
        total_lines: content.lines().count(),
        blocks: Vec::new(),
        tree: None,
    }
}

/// Helper for `outline`: if a non-empty file has no structured blocks (plain text or
/// parse fallback), synthesize a single whole-file `text` block.
pub fn outline_blocks(parsed: &ParsedFile) -> Vec<Block> {
    if !parsed.blocks.is_empty() || parsed.total_lines == 0 {
        return parsed.blocks.clone();
    }
    let unit = if parsed.total_lines == 1 {
        "line"
    } else {
        "lines"
    };
    vec![Block {
        range: Range {
            file: parsed.file.clone(),
            start_line: 1,
            end_line: parsed.total_lines,
        },
        kind: BlockKind::Text,
        name: None,
        signature: format!("text ({} {unit})", parsed.total_lines),
        scope: Vec::new(),
    }]
}
