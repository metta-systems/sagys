//! KDL frontmatter: splitting it from Markdown and parsing it into typed metadata.

use {
    kdl::{KdlDocument, KdlNode, KdlValue},
    minijinja::Value,
    std::collections::{BTreeMap, HashSet},
    thiserror::Error,
    time::{
        Date, OffsetDateTime, Time, UtcOffset,
        format_description::well_known::{Iso8601, Rfc3339},
    },
};

const DELIMITER: &str = "+++";

/// A problem at a byte offset in the source text.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct MetadataError {
    pub offset: usize,
    pub message: String,
}

impl MetadataError {
    fn new(offset: usize, message: impl Into<String>) -> Self {
        Self {
            offset,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Metadata {
    pub title: String,
    pub description: Option<String>,
    /// A date without a time means midnight UTC.
    pub date: Option<OffsetDateTime>,
    pub updated: Option<OffsetDateTime>,
    pub layout: Option<String>,
    pub slug: Option<String>,
    pub weight: Option<i64>,
    pub tags: Vec<String>,
    pub draft: bool,
    pub aliases: Vec<String>,
    /// Arbitrary author data, available to templates as is.
    pub extra: BTreeMap<String, Value>,
}

/// Source text divided into frontmatter and Markdown body.
#[derive(Debug, PartialEq, Eq)]
struct SplitSource<'source> {
    frontmatter: &'source str,
    frontmatter_offset: usize,
    body: &'source str,
}

/// Parse a whole Markdown file into its metadata and body.
pub fn parse_source(source: &str) -> Result<(Metadata, &str), MetadataError> {
    let split = split_source(source)?;
    let metadata = parse_metadata(split.frontmatter).map_err(|error| MetadataError {
        offset: error.offset + split.frontmatter_offset,
        ..error
    })?;
    Ok((metadata, split.body))
}

fn split_source(source: &str) -> Result<SplitSource<'_>, MetadataError> {
    let byte_order_mark_length = source.len() - source.trim_start_matches('\u{feff}').len();
    let mut lines = source[byte_order_mark_length..].split_inclusive('\n');

    let opening = lines.next().unwrap_or_default();
    if opening.trim_end() != DELIMITER {
        return Err(MetadataError::new(
            byte_order_mark_length,
            "missing frontmatter: the file must start with a `+++` line",
        ));
    }

    let frontmatter_offset = byte_order_mark_length + opening.len();
    let mut line_offset = frontmatter_offset;
    for line in lines {
        if line.trim_end() == DELIMITER {
            return Ok(SplitSource {
                frontmatter: &source[frontmatter_offset..line_offset],
                frontmatter_offset,
                body: &source[line_offset + line.len()..],
            });
        }
        line_offset += line.len();
    }

    Err(MetadataError::new(
        byte_order_mark_length,
        "unclosed frontmatter: no closing `+++` line",
    ))
}

fn parse_metadata(frontmatter: &str) -> Result<Metadata, MetadataError> {
    let document: KdlDocument = frontmatter.parse().map_err(syntax_error)?;

    let mut metadata = Metadata::default();
    let mut seen_fields = HashSet::new();
    for node in document.nodes() {
        let field = node.name().value();
        if !seen_fields.insert(field) {
            return Err(node_error(node, "is specified more than once"));
        }
        match field {
            "title" => metadata.title = string(node)?,
            "description" => metadata.description = Some(string(node)?),
            "date" => metadata.date = Some(timestamp(node)?),
            "updated" => metadata.updated = Some(timestamp(node)?),
            "layout" => metadata.layout = Some(string(node)?),
            "slug" => metadata.slug = Some(slug(node)?),
            "weight" => metadata.weight = Some(integer(node)?),
            "tags" => metadata.tags = strings(node)?,
            "draft" => metadata.draft = boolean(node)?,
            "aliases" => metadata.aliases = strings(node)?,
            "extra" => metadata.extra = value_map(node)?,
            _ => {
                return Err(node_error(
                    node,
                    "is not a known field; put custom data under `extra`",
                ));
            }
        }
    }

    if metadata.title.trim().is_empty() {
        let message = "`title` is required and must not be empty";
        return Err(MetadataError::new(0, message));
    }
    Ok(metadata)
}

fn syntax_error(error: kdl::KdlError) -> MetadataError {
    let Some(diagnostic) = error.diagnostics.first() else {
        return MetadataError::new(0, error.to_string());
    };
    let mut message = diagnostic
        .message
        .clone()
        .unwrap_or_else(|| "invalid KDL".to_owned());
    if let Some(help) = &diagnostic.help {
        message = format!("{message} ({help})");
    }
    MetadataError::new(diagnostic.span.offset(), message)
}

fn node_error(node: &KdlNode, problem: &str) -> MetadataError {
    let name = node.name();
    MetadataError::new(
        name.span().offset(),
        format!("`{}` {problem}", name.value()),
    )
}

/// All arguments of a node that has nothing but arguments.
fn arguments(node: &KdlNode) -> Result<Vec<&KdlValue>, MetadataError> {
    let has_properties = node.entries().iter().any(|entry| entry.name().is_some());
    if has_properties || node.children().is_some() {
        return Err(node_error(node, "takes only plain values"));
    }
    Ok(node.entries().iter().map(|entry| entry.value()).collect())
}

fn single<'node, Converted>(
    node: &'node KdlNode,
    expected: &str,
    convert: impl Fn(&'node KdlValue) -> Option<Converted>,
) -> Result<Converted, MetadataError> {
    match arguments(node)?.as_slice() {
        [value] => convert(value),
        _ => None,
    }
    .ok_or_else(|| node_error(node, &format!("must be {expected}")))
}

fn string(node: &KdlNode) -> Result<String, MetadataError> {
    single(node, "one string", |value| {
        value.as_string().map(str::to_owned)
    })
}

/// A replacement for the last URL segment of the page.
fn slug(node: &KdlNode) -> Result<String, MetadataError> {
    let slug = string(node)?;
    let is_segment = !slug.is_empty()
        && !slug.contains(['/', '\\'])
        && !slug.starts_with(['.', '_'])
        && slug.trim() == slug;
    if !is_segment {
        return Err(node_error(
            node,
            "must be one URL segment: no slashes, no surrounding spaces, not starting with `.` or `_`",
        ));
    }
    Ok(slug)
}

fn integer(node: &KdlNode) -> Result<i64, MetadataError> {
    single(node, "one integer", |value| {
        i64::try_from(value.as_integer()?).ok()
    })
}

fn boolean(node: &KdlNode) -> Result<bool, MetadataError> {
    single(node, "`#true` or `#false`", KdlValue::as_bool)
}

fn strings(node: &KdlNode) -> Result<Vec<String>, MetadataError> {
    arguments(node)?
        .into_iter()
        .map(|value| value.as_string().map(str::to_owned))
        .collect::<Option<_>>()
        .ok_or_else(|| node_error(node, "must contain only strings"))
}

fn timestamp(node: &KdlNode) -> Result<OffsetDateTime, MetadataError> {
    single(
        node,
        "a YYYY-MM-DD date or an RFC 3339 timestamp",
        |value| {
            let text = value.as_string()?;
            if let Ok(timestamp) = OffsetDateTime::parse(text, &Rfc3339) {
                return Some(timestamp);
            }
            // ISO 8601 also covers week and ordinal dates, which we do not want to accept.
            let is_calendar_date = text.len() == "YYYY-MM-DD".len() && !text.contains('W');
            if !is_calendar_date {
                return None;
            }
            let date = Date::parse(text, &Iso8601::DATE).ok()?;
            Some(date.with_time(Time::MIDNIGHT).assume_offset(UtcOffset::UTC))
        },
    )
}

/// Properties and child nodes of `node` as one map.
fn value_map(node: &KdlNode) -> Result<BTreeMap<String, Value>, MetadataError> {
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
fn node_value(node: &KdlNode) -> Result<Value, MetadataError> {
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

fn scalar(node: &KdlNode, value: &KdlValue) -> Result<Value, MetadataError> {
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

#[cfg(test)]
mod tests {
    use {super::*, minijinja::Environment};

    fn parse(frontmatter: &str) -> Result<Metadata, MetadataError> {
        parse_metadata(frontmatter)
    }

    fn message(frontmatter: &str) -> String {
        parse(frontmatter).unwrap_err().message
    }

    #[test]
    fn parses_every_field() {
        let metadata = parse(
            r#"
title "Metta"
description "An experimental operating system."
date "2026-12-01"
updated "2026-12-02T10:30:00+02:00"
layout "_landing.html"
slug "metta-os"
weight -10
tags "rust" "kernel"
draft #true
aliases "/old/" "/older/"
extra logo="logo.svg"
"#,
        )
        .unwrap();

        assert_eq!(metadata.title, "Metta");
        assert_eq!(
            metadata.description.as_deref(),
            Some("An experimental operating system.")
        );
        assert_eq!(metadata.date.unwrap().unix_timestamp(), 1_796_083_200);
        assert_eq!(metadata.updated.unwrap().unix_timestamp(), 1_796_200_200);
        assert_eq!(metadata.layout.as_deref(), Some("_landing.html"));
        assert_eq!(metadata.slug.as_deref(), Some("metta-os"));
        assert_eq!(metadata.weight, Some(-10));
        assert_eq!(metadata.tags, ["rust", "kernel"]);
        assert!(metadata.draft);
        assert_eq!(metadata.aliases, ["/old/", "/older/"]);
        assert_eq!(metadata.extra["logo"].as_str(), Some("logo.svg"));
    }

    #[test]
    fn extra_reaches_templates_with_its_structure() {
        let metadata = parse(
            r#"
title "Metta"
extra logo="logo.svg" {
    platforms "arm" "x86"
    stars 5
    beta #true
    repository host="codeberg" { path "metta/metta" }
}
"#,
        )
        .unwrap();
        let rendered = Environment::new()
            .render_str(
                "{{ extra.logo }} {{ extra.platforms | join('+') }} {{ extra.stars + 1 }} \
                 {% if extra.beta %}beta{% endif %} {{ extra.repository.host }}:{{ extra.repository.path }}",
                minijinja::context!(extra => Value::from_pairs(metadata.extra)),
            )
            .unwrap();

        assert_eq!(rendered, "logo.svg arm+x86 6 beta codeberg:metta/metta");
    }

    #[test]
    fn rejects_malformed_fields() {
        assert!(message("").contains("`title` is required"));
        assert!(message("title \"\"").contains("`title` is required"));
        assert_eq!(message("title 5"), "`title` must be one string");
        assert_eq!(message("title \"a\" \"b\""), "`title` must be one string");
        assert_eq!(
            message("title text=\"a\""),
            "`title` takes only plain values"
        );
        assert_eq!(
            message("title \"a\"\ntitle \"b\""),
            "`title` is specified more than once"
        );
        assert_eq!(
            message("title \"a\"\nweight \"1\""),
            "`weight` must be one integer"
        );
        assert_eq!(
            message("title \"a\"\ntags 1"),
            "`tags` must contain only strings"
        );
        assert!(message("title \"a\"\nlogo \"x\"").contains("put custom data under `extra`"));
        assert!(message("title \"a\"\nextra \"x\"").contains("cannot mix"));
        assert!(message("title \"a\"\nextra a=1 { a 2; }").contains("`a` more than once"));
        assert!(message("title \"a\"\nextra { empty; }").contains("has no value"));
        for slug in ["", "a/b", "a\\\\b", "..", ".hidden", "_private", " padded"] {
            let error = message(&format!("title \"a\"\nslug \"{slug}\""));
            assert!(
                error.contains("must be one URL segment"),
                "{slug:?}: {error}"
            );
        }
    }

    #[test]
    fn rejects_malformed_dates() {
        for date in [
            "yesterday",
            "2026-13-01",
            "2026-02-30",
            "2026-W49-2",
            "2026-335",
            "20261201",
        ] {
            let error = message(&format!("title \"a\"\ndate \"{date}\""));
            assert!(error.contains("YYYY-MM-DD"), "{date}: {error}");
        }
    }

    #[test]
    fn splits_frontmatter_from_body() {
        let (metadata, body) =
            parse_source("+++\ntitle \"a\"\n+++\n\n# Body\n+++\nkept\n").unwrap();
        assert_eq!(metadata.title, "a");
        assert_eq!(body, "\n# Body\n+++\nkept\n");
    }

    #[test]
    fn splits_unusual_but_valid_sources() {
        for source in [
            "\u{feff}+++\ntitle \"a\"\n+++\nbody",
            "+++\r\ntitle \"a\"\r\n+++\r\nbody",
            "+++  \ntitle \"a\"\n+++ \nbody",
        ] {
            let (metadata, body) = parse_source(source).unwrap();
            assert_eq!((metadata.title.as_str(), body), ("a", "body"), "{source:?}");
        }
        assert_eq!(parse_source("+++\ntitle \"a\"\n+++").unwrap().1, "");
    }

    #[test]
    fn rejects_missing_or_unclosed_frontmatter() {
        for source in ["", "# Body\n", "\n+++\ntitle \"a\"\n+++\n"] {
            let error = parse_source(source).unwrap_err();
            assert!(error.message.contains("missing frontmatter"), "{source:?}");
        }
        let error = parse_source("+++\ntitle \"a\"\n").unwrap_err();
        assert!(error.message.contains("unclosed frontmatter"));
    }

    #[test]
    fn error_offsets_point_into_the_whole_file() {
        for (source, culprit) in [
            ("+++\ntitle \"a\"\n  bogus 1\n+++\n", "bogus"),
            ("\u{feff}+++\r\ntitle \"a\"\r\nbogus 1\r\n+++\r\n", "bogus"),
            ("+++\ntitle \"a\nweight 1\n+++\n", "\"a"),
        ] {
            let error = parse_source(source).unwrap_err();
            assert_eq!(
                Some(error.offset),
                source.find(culprit),
                "{source:?}: {error}"
            );
        }
    }
}
