#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Range {
    pub file: String,
    pub start_line: usize,
    pub end_line: usize,
}

impl Range {
    pub fn format_lines(&self) -> String {
        format_line_span(self.start_line, self.end_line)
    }

    pub fn format_file_range(&self) -> String {
        format!("{}:{}", self.file, self.format_lines())
    }
}

pub fn format_line_span(start_line: usize, end_line: usize) -> String {
    if start_line == end_line {
        start_line.to_string()
    } else {
        format!("{start_line}-{end_line}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    // GDScript
    ClassDecl,
    Signal,
    Const,
    Enum,
    Var,
    Function,
    InnerClass,
    // TSCN
    GdScene,
    Editable,
    Node,
    Connection,
    // TRES
    GdResource,
    Resource,
    // Shared TSCN / TRES
    ExtResource,
    SubResource,
    // Fallback
    Text,
    Blank,
}

impl BlockKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BlockKind::ClassDecl => "class_decl",
            BlockKind::Signal => "signal",
            BlockKind::Const => "const",
            BlockKind::Enum => "enum",
            BlockKind::Var => "var",
            BlockKind::Function => "function",
            BlockKind::InnerClass => "inner_class",
            BlockKind::GdScene => "gd_scene",
            BlockKind::Editable => "editable",
            BlockKind::Node => "node",
            BlockKind::Connection => "connection",
            BlockKind::GdResource => "gd_resource",
            BlockKind::Resource => "resource",
            BlockKind::ExtResource => "ext_resource",
            BlockKind::SubResource => "sub_resource",
            BlockKind::Text => "text",
            BlockKind::Blank => "blank",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub range: Range,
    pub kind: BlockKind,
    pub name: Option<String>,
    pub signature: String,
    pub scope: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Match {
    pub start_line: usize,
    pub end_line: usize,
}

impl Match {
    pub fn format_span(self) -> String {
        format_line_span(self.start_line, self.end_line)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedBlock {
    pub block: Block,
    pub matches: Vec<Match>,
}

/// Logical tree metadata for non-JSON presentation (`.tscn` scene hierarchy and
/// `.gd` inner-class member hierarchy) and JSON `scope` derivation.
/// Indices `0..blocks.len()` map 1:1 to `ParsedFile.blocks`; indices `blocks.len()..`
/// represent virtual ancestors (e.g. inherited `.tscn` parent paths) labeled by `virtual_labels`.
#[derive(Debug, Clone)]
pub struct BlockTree {
    pub parent: Vec<Option<usize>>,
    pub children: Vec<Vec<usize>>,
    pub virtual_labels: Vec<String>,
}

impl BlockTree {
    pub fn new(block_count: usize) -> Self {
        Self {
            parent: vec![None; block_count],
            children: vec![Vec::new(); block_count],
            virtual_labels: Vec::new(),
        }
    }

    pub fn attach(&mut self, child: usize, parent: usize) {
        self.parent[child] = Some(parent);
        self.children[parent].push(child);
    }

    pub fn add_virtual(&mut self, label: String, parent: Option<usize>) -> usize {
        let idx = self.parent.len();
        self.parent.push(parent);
        self.children.push(Vec::new());
        self.virtual_labels.push(label);
        if let Some(p) = parent {
            self.children[p].push(idx);
        }
        idx
    }

    pub fn from_parents(parent: Vec<Option<usize>>) -> Option<Self> {
        if parent.iter().all(Option::is_none) {
            return None;
        }
        let mut tree = Self::new(parent.len());
        for (idx, p) in parent.into_iter().enumerate() {
            if let Some(p_idx) = p {
                tree.attach(idx, p_idx);
            }
        }
        Some(tree)
    }

    pub fn into_non_empty(self) -> Option<Self> {
        if self.virtual_labels.is_empty() && self.parent.iter().all(Option::is_none) {
            None
        } else {
            Some(self)
        }
    }

    pub fn len(&self) -> usize {
        self.parent.len()
    }

    pub fn is_root(&self, idx: usize) -> bool {
        self.parent[idx].is_none()
    }

    pub fn virtual_label(&self, idx: usize, block_count: usize) -> Option<&str> {
        idx.checked_sub(block_count)
            .and_then(|v| self.virtual_labels.get(v).map(String::as_str))
    }
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub file: String,
    pub total_lines: usize,
    pub blocks: Vec<Block>,
    pub tree: Option<BlockTree>,
}

impl ParsedFile {
    pub fn populate_scopes(&mut self) {
        let Some(ref tree) = self.tree else {
            return;
        };
        let block_count = self.blocks.len();
        let names: Vec<String> = self
            .blocks
            .iter()
            .map(|b| b.name.clone().unwrap_or_else(|| b.signature.clone()))
            .collect();
        let max_depth = tree.len();
        for (idx, block) in self.blocks.iter_mut().enumerate() {
            let mut scope = Vec::new();
            let mut cur = tree.parent[idx];
            while let Some(p_idx) = cur {
                if scope.len() >= max_depth {
                    break;
                }
                let label = if p_idx < block_count {
                    &names[p_idx]
                } else {
                    &tree.virtual_labels[p_idx - block_count]
                };
                scope.push(label.clone());
                cur = tree.parent[p_idx];
            }
            scope.reverse();
            block.scope = scope;
        }
    }
}
