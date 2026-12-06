//! Shortcodes: templates called from Markdown as `{{ name args… }}`, or as
//! `{% name args… %} body {% end %}` around part of the page. A call is one KDL node, so it takes
//! positional and keyword arguments.
//!
//! A `name.md` template's output is Markdown, spliced into the page before it is parsed. A
//! `name.html` template's output is HTML: it stands in the page as a placeholder that
//! [`render_markdown`](crate::markdown::render_markdown) replaces after parsing, so Markdown never
//! touches it.

use {
    crate::{
        kdl_fields::{scalar, syntax_error},
        links::LinkTargets,
        rendering::{asset_url, describe_template_error, format_value, page_url_of},
    },
    kdl::KdlDocument,
    minijinja::{Environment, State, UndefinedBehavior, Value, path_loader},
    pulldown_cmark::{Event, Options, Parser, Tag},
    std::{
        collections::{BTreeMap, HashMap},
        fs,
        ops::Range,
        path::Path,
        sync::Arc,
    },
};

/// How a shortcode's output joins the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `name.md`: Markdown, parsed with the page.
    Markdown,
    /// `name.html`: HTML, inserted after the page is parsed.
    Html,
}

/// The shortcode templates of a site.
pub struct Shortcodes {
    templates: Environment<'static>,
    kinds: HashMap<String, Kind>,
}

/// Variables a call's keyword arguments cannot use, since templates get them from sagys.
const RESERVED_NAMES: &[&str] = &["args", "nth", "page", "site", "body", "raw_body"];

impl Shortcodes {
    /// The templates in `folder`: `name.md` or `name.html` for each shortcode `name`.
    /// `site` and the link targets serve the templates' `site`, `asset()` and `url()`.
    pub fn load(folder: &Path, site: Value, targets: Arc<LinkTargets>) -> Result<Self, String> {
        let entries = fs::read_dir(folder)
            .map_err(|error| format!("cannot read the shortcodes folder: {error}"))?;
        let mut kinds = HashMap::new();
        for entry in entries {
            let path = entry
                .map_err(|error| format!("cannot read the shortcodes folder: {error}"))?
                .path();
            let kind = match path.extension().and_then(|extension| extension.to_str()) {
                Some("md") => Kind::Markdown,
                Some("html") => Kind::Html,
                _ => continue,
            };
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if kinds.insert(name.to_owned(), kind).is_some() {
                return Err(format!(
                    "shortcode `{name}` has both `{name}.md` and `{name}.html`; keep one"
                ));
            }
        }

        let mut templates = Environment::new();
        templates.set_loader(path_loader(folder));
        templates.set_undefined_behavior(UndefinedBehavior::Strict);
        templates.set_formatter(format_value);
        templates.add_global("site", site);
        // References resolve from the calling page, like links in its Markdown.
        let asset_targets = Arc::clone(&targets);
        templates.add_function("asset", move |state: &State, path: &str| {
            asset_url(&asset_targets, &calling_page(state)?, path)
        });
        templates.add_function("url", move |state: &State, reference: &str| {
            page_url_of(&targets, &calling_page(state)?, reference)
        });
        Ok(Self { templates, kinds })
    }

    fn template_name(&self, name: &str) -> Option<(String, Kind)> {
        self.kinds.get(name).map(|&kind| {
            let extension = match kind {
                Kind::Markdown => "md",
                Kind::Html => "html",
            };
            (format!("{name}.{extension}"), kind)
        })
    }
}

/// The content-relative source of the page whose shortcode is rendering.
fn calling_page(state: &State) -> Result<String, minijinja::Error> {
    state
        .lookup("page")
        .and_then(|page| page.get_attr("source").ok())
        .and_then(|source| source.as_str().map(str::to_owned))
        .ok_or_else(|| {
            minijinja::Error::new(
                minijinja::ErrorKind::InvalidOperation,
                "`asset()` and `url()` need the calling page",
            )
        })
}

/// A problem in a page's shortcodes, at a byte offset of its Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcodeError {
    pub offset: usize,
    pub message: String,
}

/// A page's Markdown with its shortcodes expanded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Expansion {
    /// The Markdown, with Markdown output spliced in and HTML output as placeholders.
    pub markdown: String,
    /// The HTML output of each placeholder, by its number.
    pub html: Vec<String>,
}

impl Expansion {
    /// The Markdown with HTML output in place of its placeholders, as for search.
    pub fn markdown_with_html(&self) -> String {
        replace_placeholders(&self.markdown, &self.html)
    }
}

/// Renders the body of an HTML shortcode, given as expanded Markdown and the HTML output of the
/// shortcodes inside it.
pub type BodyRenderer<'a> = dyn Fn(&str, &[String]) -> Result<String, Vec<String>> + 'a;

/// Expand every shortcode call in a page's Markdown. Calls inside code are left alone. Without
/// `shortcodes`, any call is an error. `page` is what templates see as `page`.
pub fn expand(
    markdown: &str,
    shortcodes: Option<&Shortcodes>,
    page: &Value,
    render_body: &BodyRenderer,
) -> Result<Expansion, Vec<ShortcodeError>> {
    let mut expander = Expander {
        source: markdown,
        code: code_ranges(markdown),
        shortcodes,
        page,
        render_body,
        counters: HashMap::new(),
        html: Vec::new(),
        problems: Vec::new(),
    };
    let markdown = expander.expand_range(0..markdown.len());
    if !expander.problems.is_empty() {
        return Err(expander.problems);
    }
    Ok(Expansion {
        markdown,
        html: expander.html,
    })
}

/// Byte ranges of code blocks and inline code, where calls are text.
fn code_ranges(markdown: &str) -> Vec<Range<usize>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    Parser::new_ext(markdown, options)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => Some(range),
            _ => None,
        })
        .collect()
}

/// A `{{ … }}` or `{% … %}` tag in the source.
struct TagSpan {
    /// `true` for `{% … %}`.
    is_block: bool,
    /// The whole tag, delimiters included.
    outer: Range<usize>,
    /// Between the delimiters.
    inner: Range<usize>,
}

struct Expander<'a> {
    source: &'a str,
    code: Vec<Range<usize>>,
    shortcodes: Option<&'a Shortcodes>,
    page: &'a Value,
    render_body: &'a BodyRenderer<'a>,
    /// Calls so far of each shortcode, for `nth`.
    counters: HashMap<String, usize>,
    html: Vec<String>,
    problems: Vec<ShortcodeError>,
}

impl Expander<'_> {
    fn problem(&mut self, offset: usize, message: impl Into<String>) {
        self.problems.push(ShortcodeError {
            offset,
            message: message.into(),
        });
    }

    /// The code range containing `offset`, if any.
    fn code_at(&self, offset: usize) -> Option<Range<usize>> {
        self.code
            .iter()
            .find(|range| range.contains(&offset))
            .cloned()
    }

    /// The next tag that starts in `range` outside code.
    fn next_tag(&self, range: Range<usize>) -> Option<TagSpan> {
        let mut position = range.start;
        while position < range.end {
            let relative = self.source[position..range.end].find(['{'])?;
            let start = position + relative;
            if let Some(code) = self.code_at(start) {
                position = code.end;
                continue;
            }
            let rest = &self.source[start..range.end];
            let is_block = rest.starts_with("{%");
            if !(is_block || rest.starts_with("{{")) {
                position = start + 1;
                continue;
            }
            let closing = if is_block { "%}" } else { "}}" };
            let inner_start = start + 2;
            let rest = &self.source[inner_start..range.end];
            // A `}}` later on the line closes a call with a broken string, which KDL then reports.
            let on_this_line = || {
                let line = &rest[..rest.find('\n').unwrap_or(rest.len())];
                line.find(closing)
            };
            match find_closing(rest, closing).or_else(on_this_line) {
                Some(length) => {
                    let inner = inner_start..inner_start + length;
                    return Some(TagSpan {
                        is_block,
                        outer: start..inner.end + 2,
                        inner,
                    });
                }
                // An unclosed `{{` is text.
                None => position = inner_start,
            }
        }
        None
    }

    /// The `{% end %}` closing the block tag that ends at `body_start`, with nested blocks.
    fn matching_end(&self, body_start: usize, limit: usize) -> Option<TagSpan> {
        let mut depth = 1;
        let mut position = body_start;
        while let Some(tag) = self.next_tag(position..limit) {
            position = tag.outer.end;
            if !tag.is_block || is_escape(&self.source[tag.inner.clone()]) {
                continue;
            }
            if self.source[tag.inner.clone()].trim() == "end" {
                depth -= 1;
                if depth == 0 {
                    return Some(tag);
                }
            } else {
                depth += 1;
            }
        }
        None
    }

    fn expand_range(&mut self, range: Range<usize>) -> String {
        let mut output = String::new();
        let mut position = range.start;
        while let Some(tag) = self.next_tag(position..range.end) {
            output.push_str(&self.source[position..tag.outer.start]);
            position = tag.outer.end;
            let inner = &self.source[tag.inner.clone()];

            if is_escape(inner) {
                let (open, close) = if tag.is_block {
                    ("{%", "%}")
                } else {
                    ("{{", "}}")
                };
                let unescaped = &inner.trim()[2..inner.trim().len() - 2];
                output.push_str(&format!("{open}{unescaped}{close}"));
                continue;
            }
            if tag.is_block && inner.trim() == "end" {
                self.problem(tag.outer.start, "`{% end %}` without a shortcode to close");
                continue;
            }
            let body = if tag.is_block {
                match self.matching_end(tag.outer.end, range.end) {
                    Some(end) => {
                        position = end.outer.end;
                        Some(tag.outer.end..end.outer.start)
                    }
                    None => {
                        self.problem(tag.outer.start, "this shortcode has no `{% end %}`");
                        position = range.end;
                        None
                    }
                }
            } else {
                None
            };
            if tag.is_block && body.is_none() {
                continue;
            }
            if let Some(expanded) = self.call(&tag, body) {
                output.push_str(&expanded);
            }
        }
        output.push_str(&self.source[position..range.end]);
        output
    }

    /// The output of one call, `None` after reporting a problem.
    fn call(&mut self, tag: &TagSpan, body: Option<Range<usize>>) -> Option<String> {
        let Some(shortcodes) = self.shortcodes else {
            self.problem(
                tag.outer.start,
                "shortcode call, but `site.kdl` names no `shortcodes` folder; write \
                 `{{/* … */}}` to show it as text",
            );
            return None;
        };
        let inner = &self.source[tag.inner.clone()];
        let call = match parse_call(inner) {
            Ok(call) => call,
            Err((offset, message)) => {
                self.problem(tag.inner.start + offset, message);
                return None;
            }
        };
        let Some((template_name, kind)) = shortcodes.template_name(&call.name) else {
            self.problem(
                tag.outer.start,
                format!(
                    "no shortcode `{0}`: the shortcodes folder has no `{0}.md` or `{0}.html`",
                    call.name
                ),
            );
            return None;
        };

        let nth = {
            let counter = self.counters.entry(call.name.clone()).or_default();
            *counter += 1;
            *counter
        };
        let mut variables: BTreeMap<String, Value> = call.keywords;
        variables.insert("args".to_owned(), Value::from(call.positional));
        variables.insert("nth".to_owned(), Value::from(nth));
        variables.insert("page".to_owned(), self.page.clone());
        if let Some(body) = body {
            // The body usually starts and ends with the newlines after and before its tags.
            let raw_body = trim_one_newline(&self.source[body.clone()]).to_owned();
            let expanded = self.expand_range(body);
            let expanded = trim_one_newline(&expanded).to_owned();
            let body = match kind {
                Kind::Markdown => Value::from(expanded),
                Kind::Html => match (self.render_body)(&expanded, &self.html) {
                    Ok(html) => Value::from_safe_string(html),
                    Err(problems) => {
                        for problem in problems {
                            self.problem(tag.outer.start, problem);
                        }
                        return None;
                    }
                },
            };
            variables.insert("body".to_owned(), body);
            variables.insert("raw_body".to_owned(), Value::from(raw_body));
        }

        let rendered = shortcodes
            .templates
            .get_template(&template_name)
            .and_then(|template| template.render(Value::from_pairs(variables)));
        match rendered {
            Ok(output) => Some(match kind {
                Kind::Markdown => output,
                Kind::Html => {
                    self.html.push(output);
                    placeholder(self.html.len() - 1)
                }
            }),
            Err(error) => {
                let (message, _) = describe_template_error(&error);
                self.problem(
                    tag.outer.start,
                    format!("shortcode `{}`: {message}", call.name),
                );
                None
            }
        }
    }
}

/// A parsed call: the shortcode's name and its arguments.
struct Call {
    name: String,
    positional: Vec<Value>,
    keywords: BTreeMap<String, Value>,
}

/// Parse the inside of a tag as one KDL node. Errors carry an offset into `inner`.
fn parse_call(inner: &str) -> Result<Call, (usize, String)> {
    let document: KdlDocument = inner.parse().map_err(|error| {
        let error = syntax_error(error);
        (
            error.offset,
            format!("invalid shortcode call: {}", error.message),
        )
    })?;
    let [node] = document.nodes() else {
        return Err((
            0,
            "a shortcode call is one name with its arguments, as in `{{ crate \"serde\" }}`"
                .to_owned(),
        ));
    };
    if node.children().is_some() {
        return Err((
            node.name().span().offset(),
            "a shortcode call takes no `{ … }` block; use `{% name %} … {% end %}`".to_owned(),
        ));
    }
    let mut positional = Vec::new();
    let mut keywords = BTreeMap::new();
    for entry in node.entries() {
        let value =
            scalar(node, entry.value()).map_err(|error| (entry.span().offset(), error.message))?;
        match entry.name() {
            None => positional.push(value),
            Some(key) => {
                let key = key.value();
                if RESERVED_NAMES.contains(&key) {
                    return Err((
                        entry.span().offset(),
                        format!("`{key}` is set by sagys and cannot be an argument name"),
                    ));
                }
                if keywords.insert(key.to_owned(), value).is_some() {
                    return Err((
                        entry.span().offset(),
                        format!("argument `{key}` is given more than once"),
                    ));
                }
            }
        }
    }
    Ok(Call {
        name: node.name().value().to_owned(),
        positional,
        keywords,
    })
}

/// Whether a tag's inside is an escaped call, `/* … */`, shown as text without the markers.
fn is_escape(inner: &str) -> bool {
    let inner = inner.trim();
    inner.len() >= 4 && inner.starts_with("/*") && inner.ends_with("*/")
}

/// The length of `text` up to `closing`, skipping quoted KDL strings.
// shortcut: raw strings (`#"…"#`) are not skipped, so `}}` inside one ends the call early.
fn find_closing(text: &str, closing: &str) -> Option<usize> {
    let mut in_string = false;
    let mut escaped = false;
    for (position, character) in text.char_indices() {
        if in_string {
            match character {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
        } else if character == '"' {
            in_string = true;
        } else if text[position..].starts_with(closing) {
            return Some(position);
        } else if character == '\n'
            && text[position + 1..]
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with('\n')
        {
            // A blank line ends the search, so a stray `{{` does not swallow the page.
            return None;
        }
    }
    None
}

fn trim_one_newline(text: &str) -> &str {
    let text = text
        .strip_prefix("\r\n")
        .or(text.strip_prefix('\n'))
        .unwrap_or(text);
    text.strip_suffix("\r\n")
        .or(text.strip_suffix('\n'))
        .unwrap_or(text)
}

/// Placeholders are private-use characters around a number: inert in Markdown, absent from
/// real text.
const PLACEHOLDER_START: char = '\u{E000}';
const PLACEHOLDER_END: char = '\u{E001}';

fn placeholder(index: usize) -> String {
    format!("{PLACEHOLDER_START}{index}{PLACEHOLDER_END}")
}

/// A piece of text with placeholders: plain text, or a shortcode's HTML.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    Html(&'a str),
}

/// Split `text` at its placeholders. Unknown placeholders stay text.
pub fn split_placeholders<'a>(text: &'a str, html: &'a [String]) -> Vec<Piece<'a>> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(PLACEHOLDER_START) {
        let after = &rest[start + PLACEHOLDER_START.len_utf8()..];
        let fragment = after.find(PLACEHOLDER_END).and_then(|end| {
            let fragment = after[..end]
                .parse::<usize>()
                .ok()
                .and_then(|index| html.get(index))?;
            Some((fragment, end))
        });
        let Some((fragment, end)) = fragment else {
            let next = start + PLACEHOLDER_START.len_utf8();
            pieces.push(Piece::Text(&rest[..next]));
            rest = &rest[next..];
            continue;
        };
        if start > 0 {
            pieces.push(Piece::Text(&rest[..start]));
        }
        pieces.push(Piece::Html(fragment));
        rest = &after[end + PLACEHOLDER_END.len_utf8()..];
    }
    if !rest.is_empty() {
        pieces.push(Piece::Text(rest));
    }
    pieces
}

/// The shortcode's HTML when `text` is nothing but one placeholder, give or take whitespace.
pub fn whole_placeholder<'a>(text: &str, html: &'a [String]) -> Option<&'a str> {
    match split_placeholders(text.trim(), html).as_slice() {
        [Piece::Html(fragment)] => html
            .iter()
            .find(|candidate| candidate == fragment)
            .map(String::as_str),
        _ => None,
    }
}

/// `text` with every placeholder replaced by its HTML.
pub fn replace_placeholders(text: &str, html: &[String]) -> String {
    if !text.contains(PLACEHOLDER_START) {
        return text.to_owned();
    }
    split_placeholders(text, html)
        .into_iter()
        .map(|piece| match piece {
            Piece::Text(text) | Piece::Html(text) => text,
        })
        .collect()
}

/// `text` without placeholders, for plain text such as heading ids and word counts.
pub fn strip_placeholders(text: &str) -> String {
    let mut stripped = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(PLACEHOLDER_START) {
        stripped.push_str(&rest[..start]);
        let after = &rest[start + PLACEHOLDER_START.len_utf8()..];
        rest = match after.find(PLACEHOLDER_END) {
            Some(end) if after[..end].bytes().all(|byte| byte.is_ascii_digit()) => {
                &after[end + PLACEHOLDER_END.len_utf8()..]
            }
            _ => after,
        };
    }
    stripped.push_str(rest);
    stripped
}

/// Whether `text` holds a placeholder.
pub fn has_placeholder(text: &str) -> bool {
    text.contains(PLACEHOLDER_START)
}

#[cfg(test)]
mod tests {
    use {super::*, tempfile::TempDir};

    fn shortcodes(files: &[(&str, &str)]) -> (TempDir, Shortcodes) {
        let folder = TempDir::new().unwrap();
        for (name, text) in files {
            fs::write(folder.path().join(name), text).unwrap();
        }
        let shortcodes = Shortcodes::load(
            folder.path(),
            minijinja::context! { title => "Site" },
            Arc::new(LinkTargets::default()),
        )
        .unwrap();
        (folder, shortcodes)
    }

    fn page() -> Value {
        minijinja::context! { title => "Post", source => "journal/post.md" }
    }

    /// Bodies of HTML shortcodes, "rendered" as `<p>…</p>` so tests can see it happened.
    fn render_body(markdown: &str, html: &[String]) -> Result<String, Vec<String>> {
        if markdown.contains("broken") {
            return Err(vec!["link `broken.md` is broken".to_owned()]);
        }
        Ok(format!("<p>{}</p>", replace_placeholders(markdown, html)))
    }

    fn run(
        markdown: &str,
        shortcodes: Option<&Shortcodes>,
    ) -> Result<Expansion, Vec<ShortcodeError>> {
        expand(markdown, shortcodes, &page(), &render_body)
    }

    #[test]
    fn markdown_shortcodes_take_positional_and_keyword_arguments() {
        let (_folder, shortcodes) = shortcodes(&[(
            "crate.md",
            "📦 [{{ args[0] }}](https://lib.rs/crates/{{ args[0] }}){% if gh is defined %} ([GitHub](https://github.com/{{ gh }})){% endif %}",
        )]);
        let expansion = run(
            "Tools: {{ crate \"cargo-aoc\" gh=\"gobanos/cargo-aoc\" }} and {{ crate serde }}.",
            Some(&shortcodes),
        )
        .unwrap();
        assert_eq!(
            expansion.markdown,
            "Tools: 📦 [cargo-aoc](https://lib.rs/crates/cargo-aoc) ([GitHub](https://github.com/gobanos/cargo-aoc)) and 📦 [serde](https://lib.rs/crates/serde)."
        );
        assert!(expansion.html.is_empty());
    }

    #[test]
    fn html_shortcodes_become_placeholders_with_escaped_arguments() {
        let (_folder, shortcodes) = shortcodes(&[(
            "video.html",
            "<iframe id=\"video-{{ nth }}\" src=\"https://example.com/{{ args[0] }}\" title=\"{{ page.title }} on {{ site.title }}\"></iframe>",
        )]);
        let expansion = run(
            "{{ video \"a<b\" }}\n\n{{ video \"c\" }}",
            Some(&shortcodes),
        )
        .unwrap();
        assert_eq!(
            expansion.markdown,
            format!("{}\n\n{}", placeholder(0), placeholder(1))
        );
        assert_eq!(
            expansion.html,
            [
                "<iframe id=\"video-1\" src=\"https://example.com/a&lt;b\" title=\"Post on Site\"></iframe>",
                "<iframe id=\"video-2\" src=\"https://example.com/c\" title=\"Post on Site\"></iframe>",
            ]
        );
        assert_eq!(
            expansion.markdown_with_html(),
            format!("{}\n\n{}", expansion.html[0], expansion.html[1])
        );
    }

    #[test]
    fn block_shortcodes_get_their_body() {
        let (_folder, shortcodes) = shortcodes(&[
            (
                "note.html",
                "<aside class=\"{{ args[0] }}\">{{ body }}</aside>|{{ raw_body }}",
            ),
            ("quote.md", "> {{ body }}\n> — {{ who }}"),
            ("badge.html", "<b>{{ args[0] }}</b>"),
        ]);
        let expansion = run(
            "{% note \"warning\" %}\nFlash **only** {{ badge \"now\" }}.\n{% end %}\n\n{% quote who=\"Ada\" %}\nHello {{ badge \"there\" }}\n{% end %}",
            Some(&shortcodes),
        )
        .unwrap();
        // The inner badge of the note is rendered into the note's body.
        assert_eq!(
            expansion.html[1],
            "<aside class=\"warning\"><p>Flash **only** <b>now</b>.</p></aside>|Flash **only** {{ badge &quot;now&quot; }}."
        );
        // A Markdown shortcode's body stays Markdown, and keeps its inner placeholders.
        assert!(
            expansion
                .markdown
                .ends_with(&format!("> Hello {}\n> — Ada", placeholder(2))),
            "{}",
            expansion.markdown
        );
    }

    #[test]
    fn code_and_escapes_are_left_alone() {
        let (_folder, shortcodes) = shortcodes(&[("x.md", "X")]);
        let markdown = "`{{ x }}` and\n\n```\n{{ x }}\n{% x %}\n```\n\n{{/* x \"a\" */}} {%/* x */%} {{ x }} { not } {{ unclosed";
        let expansion = run(markdown, Some(&shortcodes)).unwrap();
        assert_eq!(
            expansion.markdown,
            "`{{ x }}` and\n\n```\n{{ x }}\n{% x %}\n```\n\n{{ x \"a\" }} {% x %} X { not } {{ unclosed"
        );
    }

    #[test]
    fn nested_blocks_match_their_own_end() {
        let (_folder, shortcodes) = shortcodes(&[("box.md", "[{{ args[0] }}: {{ body }}]")]);
        let expansion = run(
            "{% box 1 %}a {% box 2 %}b{% end %} c{% end %}",
            Some(&shortcodes),
        )
        .unwrap();
        assert_eq!(expansion.markdown, "[1: a [2: b] c]");
    }

    #[test]
    fn problems_are_reported_at_their_call() {
        let (_folder, shortcodes) = shortcodes(&[
            ("x.md", "{{ missing_variable }}"),
            ("note.html", "{{ body }}"),
        ]);
        let markdown = "{{ nope }}\n{{ x }}\n{% end %}\n{{ x page=1 }}\n{{ x \"unterminated }}\n{% note %}[broken](broken.md){% end %}\n{% note %}never closed";
        let problems = run(markdown, Some(&shortcodes)).unwrap_err();
        let messages: Vec<_> = problems
            .iter()
            .map(|problem| (problem.offset, problem.message.as_str()))
            .collect();
        let at = |needle: &str| markdown.find(needle).unwrap();
        assert_eq!(messages[0].0, 0);
        assert!(
            messages[0].1.contains("no shortcode `nope`"),
            "{}",
            messages[0].1
        );
        assert_eq!(messages[1].0, at("{{ x }}"));
        assert!(
            messages[1].1.contains("shortcode `x`: undefined value"),
            "{}",
            messages[1].1
        );
        assert_eq!(messages[2].0, at("{% end %}"));
        assert!(
            messages[2].1.contains("without a shortcode"),
            "{}",
            messages[2].1
        );
        assert_eq!(messages[3].0, at("page=1"));
        assert!(
            messages[3].1.contains("`page` is set by sagys"),
            "{}",
            messages[3].1
        );
        assert!(
            messages[4].1.contains("invalid shortcode call"),
            "{}",
            messages[4].1
        );
        assert_eq!(messages[5].0, at("{% note %}[broken]"));
        assert_eq!(messages[5].1, "link `broken.md` is broken");
        assert_eq!(messages[6].0, at("{% note %}never"));
        assert!(
            messages[6].1.contains("no `{% end %}`"),
            "{}",
            messages[6].1
        );
        assert_eq!(messages.len(), 7, "{messages:?}");
    }

    #[test]
    fn without_a_shortcodes_folder_calls_are_errors() {
        let problems = run("Text {{ crate serde }} and `{{ code }}`.", None).unwrap_err();
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].offset, 5);
        assert!(problems[0].message.contains("names no `shortcodes` folder"));
        assert_eq!(
            run("No calls, {{/* escaped */}}.", None).unwrap().markdown,
            "No calls, {{ escaped }}."
        );
    }

    #[test]
    fn a_shortcode_needs_one_template() {
        let folder = TempDir::new().unwrap();
        fs::write(folder.path().join("x.md"), "").unwrap();
        fs::write(folder.path().join("x.html"), "").unwrap();
        let error = Shortcodes::load(folder.path(), Value::from(()), Arc::default())
            .err()
            .unwrap();
        assert!(error.contains("both `x.md` and `x.html`"), "{error}");
    }

    #[test]
    fn placeholders_split_text() {
        let html = ["<hr>".to_owned()];
        let text = format!("a {} b {}", placeholder(0), placeholder(7));
        assert_eq!(
            split_placeholders(&text, &html),
            [
                Piece::Text("a "),
                Piece::Html("<hr>"),
                Piece::Text(" b \u{E000}"),
                Piece::Text("7\u{E001}"),
            ]
        );
        assert_eq!(
            whole_placeholder(&format!(" {} ", placeholder(0)), &html),
            Some("<hr>")
        );
        assert_eq!(whole_placeholder(&text, &html), None);
        assert_eq!(strip_placeholders(&text), "a  b ");
    }
}
