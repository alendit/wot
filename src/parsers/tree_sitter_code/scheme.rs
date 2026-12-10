use tree_sitter::{Node, TreeCursor};

use crate::model::{NodeKind, OutlineNode};

use super::{node_range, node_text};

pub(super) fn extract(root: Node<'_>, source: &str, max_depth: usize) -> Vec<OutlineNode> {
    let mut nodes = Vec::new();
    append_forms(root, 0, source, max_depth, &mut nodes);
    nodes
}

// Only walk declaration contexts. Lists inside quoted data, initializers, and
// macro templates can have the same shape as declarations.
fn append_forms(
    container: Node<'_>,
    skip: usize,
    source: &str,
    depth_left: usize,
    output: &mut Vec<OutlineNode>,
) {
    if depth_left == 0 {
        return;
    }

    for form in datums(container, &mut container.walk()).skip(skip) {
        if form.kind() != "list" {
            continue;
        }
        let mut cursor = form.walk();
        let mut parts = datums(form, &mut cursor);
        let Some(keyword) = parts.next().and_then(|node| symbol(node, source)) else {
            continue;
        };
        if keyword == "begin" {
            append_forms(form, 1, source, depth_left, output);
            continue;
        }

        let Some((label, kind, body)) =
            declaration(form, keyword, parts.next(), parts.next(), source)
        else {
            continue;
        };
        let mut children = Vec::new();
        if let Some(body) = body {
            append_forms(body, 2, source, depth_left - 1, &mut children);
        }
        output.push(OutlineNode {
            label,
            kind,
            range: node_range(form),
            children,
        });
    }
}

fn declaration<'tree>(
    form: Node<'tree>,
    keyword: &str,
    target: Option<Node<'tree>>,
    value: Option<Node<'tree>>,
    source: &str,
) -> Option<(String, NodeKind, Option<Node<'tree>>)> {
    match keyword {
        "import" => return Some((keyword.into(), NodeKind::Import, None)),
        "export" => return Some((keyword.into(), NodeKind::Export, None)),
        _ => {}
    }
    let target = target?;
    let (name, kind, body) = match keyword {
        "define-library" | "library" | "define-module" => {
            (list_label(target, source)?, NodeKind::Module, Some(form))
        }
        "namespace" => (symbol(target, source)?.into(), NodeKind::Module, Some(form)),
        "define" | "define*" | "define-public" if target.kind() == "list" => (
            first_symbol(target, source)?.into(),
            NodeKind::Function,
            Some(form),
        ),
        "define" | "define*" | "define-public" => {
            let name = symbol(target, source)?.into();
            let lambda = value
                .filter(|node| node.kind() == "list")
                .and_then(|node| first_symbol(node, source).map(|name| (node, name)));
            match lambda {
                Some((node, "lambda" | "lambda*")) => (name, NodeKind::Function, Some(node)),
                Some((_, "case-lambda")) => (name, NodeKind::Function, None),
                _ => (name, NodeKind::ConfigKey, None),
            }
        }
        "define-syntax" | "define-macro" | "define-syntax-rule" => (
            binding_name(target, source)?.into(),
            NodeKind::Function,
            None,
        ),
        "define-record-type" => (binding_name(target, source)?.into(), NodeKind::Type, None),
        "define-values" => (list_label(target, source)?, NodeKind::ConfigKey, None),
        _ => return None,
    };
    Some((format!("{keyword} {name}"), kind, body))
}

fn binding_name<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    match node.kind() {
        "list" => first_symbol(node, source),
        _ => symbol(node, source),
    }
}

fn first_symbol<'a>(list: Node<'_>, source: &'a str) -> Option<&'a str> {
    symbol(datums(list, &mut list.walk()).next()?, source)
}

fn symbol<'a>(node: Node<'_>, source: &'a str) -> Option<&'a str> {
    (node.kind() == "symbol").then(|| node_text(node, source))
}

fn list_label(list: Node<'_>, source: &str) -> Option<String> {
    if list.kind() != "list" {
        return None;
    }

    let parts: Vec<_> = datums(list, &mut list.walk())
        .map(|part| node_text(part, source))
        .collect();
    Some(format!("({})", parts.join(" ")))
}

fn datums<'tree, 'cursor>(
    node: Node<'tree>,
    cursor: &'cursor mut TreeCursor<'tree>,
) -> impl Iterator<Item = Node<'tree>> + 'cursor
where
    'tree: 'cursor,
{
    node.named_children(cursor).filter(|child| {
        !matches!(
            child.kind(),
            "comment" | "block_comment" | "sexp_comment" | "directive"
        )
    })
}
