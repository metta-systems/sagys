//! Typed access to KDL nodes, with errors that point at the offending node.

use {
    kdl::{KdlDocument, KdlNode, KdlValue},
    minijinja::Value,
    std::collections::BTreeMap,
    thiserror::Error,
};

/// A problem at a byte offset in the source text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct SourceError {
    pub offset: usize,
    pub message: String,
}

impl SourceError {
    pub fn new(offset: usize, message: impl Into<String>) -> Self {
        Self {
            offset,
            message: message.into(),
        }
    }
}

/// One-based position of a byte offset, counting columns in characters.
pub fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..text.floor_char_boundary(offset)];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

pub fn syntax_error(error: kdl::KdlError) -> SourceError {
    let Some(diagnostic) = error.diagnostics.first() else {
        return SourceError::new(0, error.to_string());
    };
    let mut message = diagnostic
        .message
        .clone()
        .unwrap_or_else(|| "invalid KDL".to_owned());
    if let Some(help) = &diagnostic.help {
        message = format!("{message} ({help})");
    }
    SourceError::new(diagnostic.span.offset(), message)
}

pub fn node_error(node: &KdlNode, problem: &str) -> SourceError {
    let name = node.name();
    SourceError::new(
        name.span().offset(),
        format!("`{}` {problem}", name.value()),
    )
}

/// All arguments of a node that has nothing but arguments.
pub fn arguments(node: &KdlNode) -> Result<Vec<&KdlValue>, SourceError> {
    let has_properties = node.entries().iter().any(|entry| entry.name().is_some());
    if has_properties || node.children().is_some() {
        return Err(node_error(node, "takes only plain values"));
    }
    Ok(node.entries().iter().map(|entry| entry.value()).collect())
}

pub fn single<'node, Converted>(
    node: &'node KdlNode,
    expected: &str,
    convert: impl Fn(&'node KdlValue) -> Option<Converted>,
) -> Result<Converted, SourceError> {
    match arguments(node)?.as_slice() {
        [value] => convert(value),
        _ => None,
    }
    .ok_or_else(|| node_error(node, &format!("must be {expected}")))
}

pub fn string(node: &KdlNode) -> Result<String, SourceError> {
    single(node, "one string", |value| {
        value.as_string().map(str::to_owned)
    })
}

pub fn integer(node: &KdlNode) -> Result<i64, SourceError> {
    single(node, "one integer", |value| {
        i64::try_from(value.as_integer()?).ok()
    })
}

pub fn boolean(node: &KdlNode) -> Result<bool, SourceError> {
    single(node, "`#true` or `#false`", KdlValue::as_bool)
}

pub fn strings(node: &KdlNode) -> Result<Vec<String>, SourceError> {
    arguments(node)?
        .into_iter()
        .map(|value| value.as_string().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or_else(|| node_error(node, "must contain only strings"))
}

/// Properties and child nodes of `node` as one map.
pub fn value_map(node: &KdlNode) -> Result<BTreeMap<String, Value>, SourceError> {
    let mut map = BTreeMap::new();
    let mut insert = |key: &str, value: Value| {
        if map.insert(key.to_owned(), value).is_some() {
            return Err(node_error(node, &format!("defines `{key}` more than once")));
        }
        Ok(())
    };

    for entry in node.entries() {
        let Some(name) = entry.name() else {
            return Err(node_error(node, "cannot mix plain values with named ones"));
        };
        insert(name.value(), scalar(node, entry.value())?)?;
    }
    for child in node.children().into_iter().flat_map(KdlDocument::nodes) {
        insert(child.name().value(), node_value(child)?)?;
    }
    Ok(map)
}

/// One argument is a scalar, several are a list, properties and children are a map.
pub fn node_value(node: &KdlNode) -> Result<Value, SourceError> {
    let is_map =
        node.children().is_some() || node.entries().iter().any(|entry| entry.name().is_some());
    if is_map {
        return Ok(Value::from_pairs(value_map(node)?));
    }
    match node.entries() {
        [] => Err(node_error(node, "has no value")),
        [entry] => scalar(node, entry.value()),
        entries => entries
            .iter()
            .map(|entry| scalar(node, entry.value()))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::from),
    }
}

pub fn scalar(node: &KdlNode, value: &KdlValue) -> Result<Value, SourceError> {
    Ok(match value {
        KdlValue::String(text) => Value::from(text.as_str()),
        KdlValue::Integer(number) => Value::from(
            i64::try_from(*number).map_err(|_| node_error(node, "has an integer out of range"))?,
        ),
        KdlValue::Float(number) => Value::from(*number),
        KdlValue::Bool(flag) => Value::from(*flag),
        KdlValue::Null => Value::from(()),
    })
}
