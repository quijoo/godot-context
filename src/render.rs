use std::collections::HashSet;
use std::env;
use std::io::{self, IsTerminal, Write};

use crate::model::BlockTree;

const RESET: &str = "\x1b[0m";
const DIM: &str = "\x1b[2m";
const YELLOW: &str = "\x1b[33m";
const BOLD_GREEN: &str = "\x1b[1;32m";
const BOLD_MAGENTA: &str = "\x1b[1;35m";
const BOLD_CYAN: &str = "\x1b[1;36m";

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub color: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum FoldReason {
    BlockBytes { bytes: usize, limit: usize },
    TotalBytes { bytes: usize, limit: usize },
}

impl Style {
    pub fn resolve() -> Self {
        let no_color = env::var_os("NO_COLOR").is_some();
        let force_color = env::var_os("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0");
        let color = !no_color
            && (force_color
                || (io::stdout().is_terminal()
                    && env::var_os("TERM").is_none_or(|t| t != "dumb")));
        Self { color }
    }

    pub fn write_file_header<W: Write>(self, out: &mut W, file: &str) -> io::Result<()> {
        if self.color {
            writeln!(out, "{BOLD_CYAN}=== {file} ==={RESET}")
        } else {
            writeln!(out, "=== {file} ===")
        }
    }

    pub fn write_read_header<W: Write>(
        self,
        out: &mut W,
        file: &str,
        range_str: Option<&str>,
        line_count: usize,
    ) -> io::Result<()> {
        let unit = if line_count == 1 { "line" } else { "lines" };
        match (self.color, range_str) {
            (true, Some(r)) => writeln!(
                out,
                "{BOLD_CYAN}=== {file}:{RESET}{YELLOW}{r}{RESET}{BOLD_CYAN} ({line_count} {unit}) ==={RESET}"
            ),
            (true, None) => writeln!(
                out,
                "{BOLD_CYAN}=== {file} ({line_count} {unit}) ==={RESET}"
            ),
            (false, Some(r)) => writeln!(out, "=== {file}:{r} ({line_count} {unit}) ==="),
            (false, None) => writeln!(out, "=== {file} ({line_count} {unit}) ==="),
        }
    }

    pub fn write_folded_line<W: Write>(
        self,
        out: &mut W,
        file: &str,
        range_str: &str,
        line_count: usize,
        reason: FoldReason,
    ) -> io::Result<()> {
        let unit = if line_count == 1 { "line" } else { "lines" };
        let detail = match reason {
            FoldReason::BlockBytes { bytes, limit } => {
                format!("{line_count} {unit}, {bytes} bytes, block_bytes={limit}")
            }
            FoldReason::TotalBytes { bytes, limit } => {
                format!("{line_count} {unit}, {bytes} bytes, total_bytes={limit}")
            }
        };
        if self.color {
            writeln!(
                out,
                "{BOLD_MAGENTA}[folded]{RESET} {BOLD_CYAN}{file}:{RESET}{YELLOW}{range_str}{RESET} ({detail})"
            )
        } else {
            writeln!(out, "[folded] {file}:{range_str} ({detail})")
        }
    }

    pub fn write_folded_remaining<W: Write>(
        self,
        out: &mut W,
        remaining: usize,
        limit: usize,
    ) -> io::Result<()> {
        let unit = if remaining == 1 { "span" } else { "spans" };
        if self.color {
            writeln!(
                out,
                "{BOLD_MAGENTA}[folded]{RESET} {remaining} remaining {unit} omitted (total_bytes={limit})"
            )
        } else {
            writeln!(
                out,
                "[folded] {remaining} remaining {unit} omitted (total_bytes={limit})"
            )
        }
    }

    pub fn write_block_row<W: Write>(
        self,
        out: &mut W,
        range_str: Option<&str>,
        width: usize,
        tree_prefix: &str,
        label: &str,
        matches: Option<&str>,
    ) -> io::Result<()> {
        out.write_all(b"  ")?;
        match range_str {
            Some(r) => {
                let pad = width.saturating_sub(r.len());
                if self.color {
                    write!(out, "{YELLOW}{r}{RESET}")?;
                } else {
                    out.write_all(r.as_bytes())?;
                }
                write!(out, "{:pad$}", "")?;
            }
            None => write!(out, "{:width$}", "")?,
        }
        out.write_all(b"  ")?;

        if !tree_prefix.is_empty() {
            if self.color {
                write!(out, "{DIM}{tree_prefix}{RESET}")?;
            } else {
                out.write_all(tree_prefix.as_bytes())?;
            }
        }

        out.write_all(label.as_bytes())?;

        if let Some(m) = matches {
            if self.color {
                write!(out, "  {BOLD_GREEN}[matches: {m}]{RESET}")?;
            } else {
                write!(out, "  [matches: {m}]")?;
            }
        }
        out.write_all(b"\n")
    }

    pub fn write_preview_line<W: Write>(
        self,
        out: &mut W,
        width: usize,
        cont_prefix: &str,
        line_num: usize,
        text: &str,
    ) -> io::Result<()> {
        write!(out, "  {:width$}  ", "")?;
        if !cont_prefix.is_empty() {
            if self.color {
                write!(out, "{DIM}{cont_prefix}{RESET}")?;
            } else {
                out.write_all(cont_prefix.as_bytes())?;
            }
        }
        if self.color {
            write!(out, "{DIM}{line_num}:{RESET}")?;
        } else {
            write!(out, "{line_num}:")?;
        }
        if !text.is_empty() {
            write!(out, " {text}")?;
        }
        out.write_all(b"\n")
    }

    pub fn write_preview_omitted<W: Write>(
        self,
        out: &mut W,
        width: usize,
        cont_prefix: &str,
        omitted: usize,
    ) -> io::Result<()> {
        let unit = if omitted == 1 { "line" } else { "lines" };
        write!(out, "  {:width$}  ", "")?;
        if !cont_prefix.is_empty() {
            if self.color {
                write!(out, "{DIM}{cont_prefix}{RESET}")?;
            } else {
                out.write_all(cont_prefix.as_bytes())?;
            }
        }
        if self.color {
            writeln!(out, "{DIM}... (+{omitted} more matched {unit}){RESET}")
        } else {
            writeln!(out, "... (+{omitted} more matched {unit})")
        }
    }
}

/// Flatten all visible root subtrees of `tree` into `(node_idx, tree_prefix)` rows
/// in pre-order traversal. Used by both `outline` (`visible = None`) and `locate`
/// (`visible = Some(set)`).
pub fn collect_tree_rows(
    tree: &BlockTree,
    visible: Option<&HashSet<usize>>,
) -> Vec<(usize, String)> {
    let mut rows = Vec::new();
    let mut ancestor_has_more = Vec::new();
    for idx in 0..tree.len() {
        if tree.is_root(idx) && visible.is_none_or(|v| v.contains(&idx)) {
            rows.push((idx, String::new()));
            collect_children(tree, visible, idx, &mut ancestor_has_more, &mut rows);
        }
    }
    rows
}

fn collect_children(
    tree: &BlockTree,
    visible: Option<&HashSet<usize>>,
    parent_idx: usize,
    ancestor_has_more: &mut Vec<bool>,
    rows: &mut Vec<(usize, String)>,
) {
    let children: Vec<usize> = tree.children[parent_idx]
        .iter()
        .copied()
        .filter(|c| visible.is_none_or(|v| v.contains(c)))
        .collect();

    for (pos, child_idx) in children.iter().copied().enumerate() {
        let is_last = pos + 1 == children.len();
        let mut prefix = String::new();
        for &has_more in ancestor_has_more.iter() {
            prefix.push_str(if has_more { "│   " } else { "    " });
        }
        prefix.push_str(if is_last { "└── " } else { "├── " });
        rows.push((child_idx, prefix));

        ancestor_has_more.push(!is_last);
        collect_children(tree, visible, child_idx, ancestor_has_more, rows);
        ancestor_has_more.pop();
    }
}
