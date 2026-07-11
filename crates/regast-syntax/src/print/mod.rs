use std::fmt::Write;

use serde_json::{Value, json};

use crate::{AstKind, Cursor, GroupKind, Pattern, RepKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JsonShape {
    #[default]
    Tree,
    Arena,
}

impl Pattern {
    #[must_use]
    pub fn to_json(&self, shape: JsonShape) -> Value {
        match shape {
            JsonShape::Tree => json!({
                "schema_version": 1,
                "pattern": self.source(),
                "shape": "tree",
                "root": cursor_json(self.root()),
            }),
            JsonShape::Arena => json!({
                "schema_version": 1,
                "pattern": self.source(),
                "shape": "arena",
                "root": self.root_id().0,
                "nodes": self.nodes().iter().enumerate().map(|(id, node)| json!({
                    "id": id,
                    "span": [node.span.start, node.span.end],
                    "parent": node.parent.map(|parent| parent.0),
                    "kind": kind_name(&node.kind),
                    "children": node.kind.children().iter().map(|child| child.0).collect::<Vec<_>>(),
                    "text": self.text(node.span),
                })).collect::<Vec<_>>(),
            }),
        }
    }

    #[must_use]
    pub fn to_sexpr(&self) -> String {
        sexpr(self.root())
    }

    #[must_use]
    pub fn to_dot(&self) -> String {
        let mut output = String::from("digraph ast {\n  node [shape=box];\n");
        for cursor in self.root().walk() {
            let label = format!(
                "{}\\n{}",
                kind_name(cursor.kind()),
                escape_dot(cursor.text())
            );
            writeln!(output, "  n{} [label=\"{}\"];", cursor.id().0, label)
                .expect("writing to String cannot fail");
            for child in cursor.children() {
                writeln!(output, "  n{} -> n{};", cursor.id().0, child.id().0)
                    .expect("writing to String cannot fail");
            }
        }
        output.push_str("}\n");
        output
    }
}

fn cursor_json(cursor: Cursor<'_>) -> Value {
    let mut value = json!({
        "id": cursor.id().0,
        "kind": kind_name(cursor.kind()),
        "span": [cursor.span().start, cursor.span().end],
        "text": cursor.text(),
    });
    let object = value.as_object_mut().expect("object literal");
    match cursor.kind() {
        AstKind::Literal { c, escaped } => {
            object.insert("c".into(), json!(c));
            object.insert("escaped".into(), json!(escaped));
        }
        AstKind::Class { negated, set, .. } => {
            object.insert("negated".into(), json!(negated));
            object.insert("set".into(), json!(set));
        }
        AstKind::Group { kind, .. } => match kind {
            GroupKind::Capture { index, name } => {
                object.insert("capture".into(), json!(index));
                object.insert("name".into(), json!(name));
            }
            GroupKind::NonCapture => {
                object.insert("capture".into(), Value::Null);
            }
        },
        AstKind::Repeat { kind, greedy, .. } => {
            object.insert("rep".into(), json!(rep_name(*kind)));
            object.insert("greedy".into(), json!(greedy));
        }
        AstKind::Empty | AstKind::Dot | AstKind::Alt { .. } | AstKind::Concat { .. } => {}
    }
    let children: Vec<_> = cursor.children().map(cursor_json).collect();
    if !children.is_empty() {
        object.insert("children".into(), Value::Array(children));
    }
    value
}

fn sexpr(cursor: Cursor<'_>) -> String {
    let children: Vec<_> = cursor.children().map(sexpr).collect();
    match cursor.kind() {
        AstKind::Empty => "(empty)".into(),
        AstKind::Literal { c, .. } => format!("(literal {c:?})"),
        AstKind::Dot => "(dot)".into(),
        AstKind::Class { .. } => format!("(class {:?})", cursor.text()),
        AstKind::Group { .. } => format!("(group {})", children.join(" ")),
        AstKind::Alt { .. } => format!("(alt {})", children.join(" ")),
        AstKind::Concat { .. } => format!("(concat {})", children.join(" ")),
        AstKind::Repeat { kind, greedy, .. } => format!(
            "(repeat {} {} {})",
            rep_name(*kind),
            if *greedy { "greedy" } else { "lazy" },
            children.join(" ")
        ),
    }
}

fn kind_name(kind: &AstKind) -> &'static str {
    match kind {
        AstKind::Empty => "empty",
        AstKind::Literal { .. } => "literal",
        AstKind::Dot => "dot",
        AstKind::Class { .. } => "class",
        AstKind::Group { .. } => "group",
        AstKind::Alt { .. } => "alt",
        AstKind::Concat { .. } => "concat",
        AstKind::Repeat { .. } => "repeat",
    }
}

fn rep_name(kind: RepKind) -> String {
    match kind {
        RepKind::ZeroOrOne => "zero_or_one".into(),
        RepKind::ZeroOrMore => "zero_or_more".into(),
        RepKind::OneOrMore => "one_or_more".into(),
        RepKind::Range { min, max } => max.map_or_else(
            || format!("range_{min}_unbounded"),
            |max| format!("range_{min}_{max}"),
        ),
    }
}

fn escape_dot(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}
