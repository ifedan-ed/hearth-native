//! The page's document as Hearth stores it and the web editor edits it:
//! ProseMirror's JSON (a tree of nodes with a type, attributes, children,
//! marks and text), the shape of Hearth's `Node` and `Mark` (the server's
//! internal/notes/doc and the web's Tiptap schema).
//!
//! The core never interprets a node it does not know: unknown types and
//! attributes travel through untouched, so a page made by a newer web
//! editor survives an edit on a phone.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Attributes: JSON values by name, in a fixed order so two equal nodes
/// compare equal. A null attribute is never kept (Yjs never stores one:
/// the editor falls back to the default, so null and absent mean the
/// same).
pub type Attrs = BTreeMap<String, Value>;

/// One node of the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Node {
    /// The node's type (`paragraph`, `heading`, `text`, ...).
    #[serde(rename = "type")]
    pub kind: String,
    /// Its attributes (`level`, `checked`, `src`, ...).
    #[serde(default, skip_serializing_if = "Attrs::is_empty", deserialize_with = "attrs_without_nulls")]
    pub attrs: Attrs,
    /// Its children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<Node>,
    /// A text node's marks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// A text node's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A mark on a run of text (`bold`, `link` with its `href`, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Mark {
    /// The mark's type.
    #[serde(rename = "type")]
    pub kind: String,
    /// Its attributes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", deserialize_with = "mark_attrs")]
    pub attrs: BTreeMap<String, String>,
}

/// Reads attributes, dropping nulls (see [`Attrs`]).
fn attrs_without_nulls<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Attrs, D::Error> {
    let m: Option<BTreeMap<String, Value>> = Option::deserialize(d)?;
    Ok(m.unwrap_or_default().into_iter().filter(|(_, v)| !v.is_null()).collect())
}

/// Reads a mark's attributes. Every mark the editor has keeps strings
/// (a link's `href`, `target`, `rel`, `class`; a highlight's `color`);
/// nulls are dropped, and any other value is kept as its JSON text so it
/// still round-trips.
fn mark_attrs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let m: Option<BTreeMap<String, Value>> = Option::deserialize(d)?;
    Ok(m.unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| match v {
            Value::Null => None,
            Value::String(s) => Some((k, s)),
            other => Some((k, other.to_string())),
        })
        .collect())
}

impl Node {
    /// An element node.
    pub fn elem(kind: &str, attrs: Attrs, content: Vec<Node>) -> Node {
        Node { kind: kind.into(), attrs, content, ..Default::default() }
    }

    /// A text node.
    pub fn text(text: &str, marks: Vec<Mark>) -> Node {
        Node { kind: "text".into(), text: Some(text.into()), marks, ..Default::default() }
    }

    /// An empty page: one empty paragraph, as the web's new page.
    pub fn empty_doc() -> Node {
        Node::elem("doc", Attrs::new(), vec![Node::elem("paragraph", Attrs::new(), vec![])])
    }

    /// A text node.
    pub fn is_text(&self) -> bool {
        self.kind == "text"
    }

    /// An attribute as text (`""` when absent or not text).
    pub fn attr_str(&self, name: &str) -> &str {
        self.attrs.get(name).and_then(Value::as_str).unwrap_or("")
    }

    /// The document's words, blocks on lines of their own: what search
    /// reads and the list's second line starts from.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        self.write_plain(&mut out);
        out.trim_end().to_string()
    }

    fn write_plain(&self, out: &mut String) {
        if let Some(t) = &self.text {
            out.push_str(t);
            return;
        }
        match self.kind.as_str() {
            "hardBreak" => out.push('\n'),
            "markdownInline" => out.push_str(self.attr_str("source")),
            _ => {
                for c in &self.content {
                    c.write_plain(out);
                }
                if is_textblock(&self.kind) && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }

    /// The node in its sorted form: marks in a fixed order. Nodes read
    /// from Yjs and from Hearth then compare equal whenever they mean the
    /// same document.
    pub fn normalized(mut self) -> Node {
        self.marks.sort();
        self.content = self.content.into_iter().map(Node::normalized).collect();
        // Text nodes side by side with the same marks are one run.
        let mut merged: Vec<Node> = Vec::with_capacity(self.content.len());
        for n in self.content.drain(..) {
            if n.text.as_deref() == Some("") {
                continue;
            }
            if let (Some(last), true) = (merged.last_mut(), n.is_text())
                && last.is_text()
                && last.marks == n.marks
            {
                last.text.get_or_insert_default().push_str(n.text.as_deref().unwrap_or(""));
                continue;
            }
            merged.push(n);
        }
        self.content = merged;
        self
    }
}

/// The node types whose children are inline (text, breaks, chips): one
/// line of the editor each.
pub fn is_textblock(kind: &str) -> bool {
    matches!(kind, "paragraph" | "heading" | "codeBlock" | "markdown")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nulls_are_dropped_and_runs_merge() {
        let n: Node = serde_json::from_str(
            r#"{"type":"paragraph","attrs":{"a":null,"b":1},"content":[
                {"type":"text","text":"a","marks":[{"type":"italic"},{"type":"bold"}]},
                {"type":"text","text":"b","marks":[{"type":"bold"},{"type":"italic"}]},
                {"type":"text","text":""}]}"#,
        )
        .unwrap();
        let n = n.normalized();
        assert_eq!(n.attrs.len(), 1);
        assert_eq!(n.content.len(), 1);
        assert_eq!(n.content[0].text.as_deref(), Some("ab"));
    }

    #[test]
    fn plain_text_puts_blocks_on_lines() {
        let d: Node = serde_json::from_str(
            r#"{"type":"doc","content":[{"type":"heading","attrs":{"level":1},"content":[{"type":"text","text":"Title"}]},
            {"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"one"}]}]}]}]}"#,
        )
        .unwrap();
        assert_eq!(d.plain_text(), "Title\none");
    }
}
