//! Rendering Markdown to HTML with `pulldown-cmark`: heading ids, rewritten links and images, and
//! code blocks rendered by pluggable renderers, chosen by the fence's language.

use {
    crate::links::{LinkTargets, escape, resolve_link},
    giallo::{HighlightOptions, HtmlRenderer, Registry, ThemeVariant, parse_markdown_fence},
    pulldown_cmark::{
        CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd, html,
    },
    std::{
        collections::{BTreeSet, HashMap, HashSet},
        path::Path,
    },
};

/// Turns one code block into HTML. `info` is the whole fence info string (`rust,linenos`), so a
/// renderer can read its own options; `code` is the block's text.
pub trait CodeBlockRenderer: Send + Sync {
    fn render(&self, info: &str, code: &str) -> Result<String, String>;
}

/// Code block renderers by fence language, with an optional fallback for every other block.
/// Blocks nobody renders stay plain `<pre><code class="language-…">`.
#[derive(Default)]
pub struct CodeBlockRenderers {
    by_language: HashMap<String, Box<dyn CodeBlockRenderer>>,
    fallback: Option<Box<dyn CodeBlockRenderer>>,
}

impl CodeBlockRenderers {
    /// Render blocks of `language` with `renderer`, replacing any earlier one.
    pub fn register(&mut self, language: &str, renderer: impl CodeBlockRenderer + 'static) {
        self.by_language
            .insert(language.to_owned(), Box::new(renderer));
    }

    /// Render blocks of every unregistered language, including blocks without one.
    pub fn set_fallback(&mut self, renderer: impl CodeBlockRenderer + 'static) {
        self.fallback = Some(Box::new(renderer));
    }

    fn renderer_for(&self, language: &str) -> Option<&dyn CodeBlockRenderer> {
        self.by_language
            .get(language)
            .or(self.fallback.as_ref())
            .map(Box::as_ref)
    }
}

/// The language of a fence: its first word, before any `,` options.
pub fn fence_language(info: &str) -> &str {
    info.split([',', ' ', '\t']).next().unwrap_or("").trim()
}

/// Mermaid diagrams for `mermaid.js`, which renders every `<pre class="mermaid">` in the browser.
pub struct MermaidRenderer;

impl CodeBlockRenderer for MermaidRenderer {
    fn render(&self, _info: &str, code: &str) -> Result<String, String> {
        Ok(format!("<pre class=\"mermaid\">{}</pre>\n", escape(code)))
    }
}

/// The id of the anchor that replaces the summary marker, as in Zola, so "read more" links can jump
/// to where the summary ends.
pub const CONTINUE_READING_ID: &str = "continue-reading";

/// One heading in a page's table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// 1 for `#`, up to 6.
    pub level: u8,
    /// The heading's `id`.
    pub id: String,
    /// The heading's plain text.
    pub title: String,
    /// Headings nested below this one.
    pub children: Vec<TocEntry>,
}

/// Nest headings into a tree, as Zola does: a heading belongs below the nearest earlier heading of
/// a higher level (smaller number), or at the top when there is none.
fn nest_headings(headings: Vec<(u8, String, String)>) -> Vec<TocEntry> {
    fn insert(entries: &mut Vec<TocEntry>, entry: TocEntry) {
        match entries.last_mut() {
            Some(last) if last.level < entry.level => insert(&mut last.children, entry),
            _ => entries.push(entry),
        }
    }
    let mut toc = Vec::new();
    for (level, id, title) in headings {
        insert(
            &mut toc,
            TocEntry {
                level,
                id,
                title,
                children: Vec::new(),
            },
        );
    }
    toc
}

/// A page's rendered Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderedMarkdown {
    /// The page's headings as a tree, for tables of contents.
    pub toc: Vec<TocEntry>,
    pub html: String,
    /// The page's excerpt: the HTML before its first `<!-- more -->` line or, without one, up to the
    /// end of its first top-level paragraph when more content follows it. `None` otherwise.
    pub summary: Option<String>,
    /// The languages of the page's code blocks, so layouts can load scripts such as `mermaid.js`
    /// only where needed.
    pub code_languages: BTreeSet<String>,
    /// Words of text and code, as Zola counts them for `word_count` and `reading_time`.
    pub word_count: usize,
}

/// Highlights code blocks with one theme, emitting CSS classes instead of inline styles.
pub struct Highlighter {
    registry: Registry,
    theme: String,
    renderer: HtmlRenderer,
}

/// The class prefix Zola uses, so its generated theme CSS matches.
const CLASS_PREFIX: &str = "z-";

impl Highlighter {
    /// The built-in grammars and themes, plus a custom theme file (a VS Code theme in JSON).
    pub fn new(theme: &str, theme_file: Option<&Path>) -> Result<Self, String> {
        let mut registry =
            Registry::builtin().map_err(|error| format!("cannot load grammars: {error}"))?;
        if let Some(theme_file) = theme_file {
            registry
                .add_theme_from_path(theme_file)
                .map_err(|error| format!("cannot load theme {}: {error}", theme_file.display()))?;
        }
        if !registry.contains_theme(theme) {
            return Err(format!(
                "highlighting theme `{theme}` is neither built in nor in `theme-file`"
            ));
        }
        registry.link_grammars();
        Ok(Self {
            registry,
            theme: theme.to_owned(),
            renderer: HtmlRenderer {
                css_class_prefix: Some(CLASS_PREFIX.to_owned()),
                ..HtmlRenderer::default()
            },
        })
    }

    /// The stylesheet that colors the classes of highlighted code.
    pub fn stylesheet(&self) -> String {
        self.registry
            .generate_css(&self.theme, CLASS_PREFIX)
            .expect("the theme is checked when the highlighter is made")
    }

    /// One code block; unknown languages are rendered as plain text.
    pub fn highlight(&self, fence: &str, code: &str) -> Result<String, String> {
        let fence = parse_markdown_fence(fence);
        let language = if fence.lang.is_empty() {
            "plain"
        } else {
            &fence.lang
        };
        let options = HighlightOptions::new(language, ThemeVariant::Single(self.theme.as_str()))
            .fallback_to_plain(true);
        let highlighted = self
            .registry
            .highlight(code, &options)
            .map_err(|error| format!("cannot highlight a `{language}` code block: {error}"))?;
        Ok(self.renderer.render(&highlighted, &fence.options))
    }
}

impl CodeBlockRenderer for Highlighter {
    fn render(&self, info: &str, code: &str) -> Result<String, String> {
        self.highlight(info, code)
    }
}

/// Render one page's Markdown. Links and images are resolved from `page_directory`; every problem
/// (broken links, failed code blocks) is returned at once.
pub fn render_markdown(
    markdown: &str,
    page_directory: &Path,
    targets: &LinkTargets,
    code_blocks: &CodeBlockRenderers,
) -> Result<RenderedMarkdown, Vec<String>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let events: Vec<Event> = Parser::new_ext(markdown, options).collect();
    let word_count = events
        .iter()
        .map(|event| match event {
            Event::Text(text) | Event::Code(text) => text.split_whitespace().count(),
            _ => 0,
        })
        .sum();

    let mut problems = Vec::new();
    let rewrite = |url: &CowStr, problems: &mut Vec<String>| -> CowStr<'static> {
        match resolve_link(targets, page_directory, url) {
            Ok(Some(rewritten)) => rewritten.into(),
            Ok(None) => url.to_string().into(),
            Err(problem) => {
                problems.push(problem);
                url.to_string().into()
            }
        }
    };

    let mut output: Vec<Event> = Vec::with_capacity(events.len());
    let mut used_ids = HashSet::new();
    let mut code_languages = BTreeSet::new();
    // Every heading as (level, id, plain text), in order.
    let mut headings = Vec::new();
    // Where the summary ends in `output`: the start of the first marker's HTML block.
    let mut summary_end = None;
    let mut index = 0;
    while index < events.len() {
        match &events[index] {
            Event::Html(text)
                if summary_end.is_none()
                    && is_summary_marker(text)
                    && matches!(output.last(), Some(Event::Start(Tag::HtmlBlock))) =>
            {
                summary_end = Some(output.len() - 1);
                output.push(Event::Html(
                    format!("<span id=\"{CONTINUE_READING_ID}\"></span>\n").into(),
                ));
            }
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => {
                let title = heading_text(&events[index + 1..]);
                let id = match id {
                    Some(id) => id.to_string(),
                    None => unique_id(&title, &mut used_ids),
                };
                used_ids.insert(id.clone());
                headings.push((heading_level(*level), id.clone(), title));
                output.push(Event::Start(Tag::Heading {
                    level: *level,
                    id: Some(id.into()),
                    classes: classes.clone(),
                    attrs: attrs.clone(),
                }));
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let dest_url = match link_type {
                    LinkType::Autolink | LinkType::Email => dest_url.to_string().into(),
                    _ => rewrite(dest_url, &mut problems),
                };
                output.push(Event::Start(Tag::Link {
                    link_type: *link_type,
                    dest_url,
                    title: title.clone(),
                    id: id.clone(),
                }));
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                output.push(Event::Start(Tag::Image {
                    link_type: *link_type,
                    dest_url: rewrite(dest_url, &mut problems),
                    title: title.clone(),
                    id: id.clone(),
                }));
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let info = match kind {
                    CodeBlockKind::Fenced(info) => info.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let language = fence_language(&info);
                if !language.is_empty() {
                    code_languages.insert(language.to_owned());
                }
                match code_blocks.renderer_for(language) {
                    Some(renderer) => {
                        let mut code = String::new();
                        index += 1;
                        while !matches!(events[index], Event::End(TagEnd::CodeBlock)) {
                            if let Event::Text(text) = &events[index] {
                                code.push_str(text);
                            }
                            index += 1;
                        }
                        match renderer.render(&info, &code) {
                            Ok(html) => output.push(Event::Html(html.into())),
                            Err(problem) => problems.push(problem),
                        }
                    }
                    None => output.push(events[index].clone()),
                }
            }
            event => output.push(event.clone()),
        }
        index += 1;
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    // Without a marker the excerpt is everything up to the first top-level paragraph, and the
    // anchor goes after it, so "read more" links work on every page that has an excerpt.
    // A page that ends with that paragraph has nothing more to read, so it gets no excerpt.
    if summary_end.is_none()
        && let Some(end) = first_paragraph_end(&output)
        && end < output.len()
    {
        output.insert(
            end,
            Event::Html(format!("<span id=\"{CONTINUE_READING_ID}\"></span>\n").into()),
        );
        summary_end = Some(end);
    }
    let summary = summary_end.map(|end| {
        let mut summary = String::new();
        html::push_html(&mut summary, output[..end].iter().cloned());
        summary
    });
    let mut html_output = String::new();
    html::push_html(&mut html_output, output.into_iter());
    Ok(RenderedMarkdown {
        toc: nest_headings(headings),
        html: html_output,
        summary,
        code_languages,
        word_count,
    })
}

/// The position just after the end of the first paragraph that is not inside a list, quote or
/// other container.
fn first_paragraph_end(events: &[Event]) -> Option<usize> {
    let mut depth = 0usize;
    for (position, event) in events.iter().enumerate() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(end) => {
                depth -= 1;
                if depth == 0 && matches!(end, TagEnd::Paragraph) {
                    return Some(position + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether an HTML block is the summary marker, `<!-- more -->`, on a line of its own; spacing
/// inside the comment does not matter.
fn is_summary_marker(html: &str) -> bool {
    html.trim()
        .strip_prefix("<!--")
        .and_then(|rest| rest.strip_suffix("-->"))
        .is_some_and(|inner| inner.trim() == "more")
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The plain text of a heading, from the events after its start up to its end.
fn heading_text(events: &[Event]) -> String {
    let mut text = String::new();
    for event in events {
        match event {
            Event::End(TagEnd::Heading(_)) => break,
            Event::Text(part) | Event::Code(part) => text.push_str(part),
            _ => {}
        }
    }
    text
}

/// A slug for heading text, unique within the page (`setup`, `setup-1`, …).
fn unique_id(text: &str, used_ids: &mut HashSet<String>) -> String {
    let base = slug::slugify(text);
    let mut id = base.clone();
    let mut counter = 1;
    while used_ids.contains(&id) {
        id = format!("{base}-{counter}");
        counter += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_with(markdown: &str, code_blocks: &CodeBlockRenderers) -> RenderedMarkdown {
        render_markdown(
            markdown,
            Path::new(""),
            &LinkTargets::default(),
            code_blocks,
        )
        .unwrap()
    }

    fn render(markdown: &str) -> String {
        render_with(markdown, &CodeBlockRenderers::default()).html
    }

    #[test]
    fn words_of_text_and_code_are_counted() {
        let markdown = "# Title here\n\nSome *emphasised* `code` text.\n\n```\nlet x = 1;\n```\n\n<div>raw html</div>\n";
        let rendered = render_with(markdown, &CodeBlockRenderers::default());
        // 2 heading + 4 paragraph + 4 code block words; raw HTML is not text.
        assert_eq!(rendered.word_count, 10);
    }

    #[test]
    fn headings_get_unique_ids_unless_given_one() {
        assert_eq!(
            render(
                "## JTAG debugger\n\n## Setup\n\n## Setup\n\n## Custom {#mine}\n\n## The `gdb` tool"
            ),
            concat!(
                "<h2 id=\"jtag-debugger\">JTAG debugger</h2>\n",
                "<h2 id=\"setup\">Setup</h2>\n",
                "<h2 id=\"setup-1\">Setup</h2>\n",
                "<h2 id=\"mine\">Custom</h2>\n",
                "<h2 id=\"the-gdb-tool\">The <code>gdb</code> tool</h2>\n",
            )
        );
    }

    #[test]
    fn the_more_marker_ends_the_summary_and_becomes_an_anchor() {
        let rendered = render_with(
            "Intro with a note[^1].\n\n- a list\n\n<!--more-->\n\nThe rest.\n\n<!-- more -->\n\nEnd.\n\n[^1]: The note.",
            &CodeBlockRenderers::default(),
        );
        let summary = rendered.summary.expect("a summary");
        assert!(summary.starts_with("<p>Intro with a note"), "{summary}");
        assert!(summary.ends_with("<li>a list</li>\n</ul>\n"), "{summary}");
        assert!(!summary.contains("The rest"), "{summary}");
        assert!(!summary.contains("continue-reading"), "{summary}");

        let html = rendered.html;
        assert_eq!(
            html.matches("<span id=\"continue-reading\"></span>")
                .count(),
            1,
            "{html}"
        );
        assert!(!html.contains("<!--more-->"), "{html}");
        // Only the first marker counts; later ones stay comments.
        assert!(html.contains("<!-- more -->"), "{html}");
        assert!(
            html.contains("The rest") && html.contains("The note"),
            "{html}"
        );
    }

    #[test]
    fn without_a_marker_the_first_paragraph_is_the_summary() {
        let rendered = render_with(
            "# Title\n\n- a list item\n\n> a quote\n\nFirst, with <!-- more --> inline.\n\nSecond.\n\n```html\n<!-- more -->\n```",
            &CodeBlockRenderers::default(),
        );
        assert_eq!(
            rendered.summary.as_deref(),
            Some(concat!(
                "<h1 id=\"title\">Title</h1>\n<ul>\n<li>a list item</li>\n</ul>\n",
                "<blockquote>\n<p>a quote</p>\n</blockquote>\n",
                "<p>First, with <!-- more --> inline.</p>\n",
            ))
        );
        let html = rendered.html;
        assert!(
            html.contains("inline.</p>\n<span id=\"continue-reading\"></span>\n<p>Second.</p>"),
            "{html}"
        );
    }

    #[test]
    fn without_more_to_read_there_is_no_summary() {
        for markdown in [
            "# Title\n\n- only\n- a list",
            "# Title\n\nJust one paragraph.",
        ] {
            let rendered = render_with(markdown, &CodeBlockRenderers::default());
            assert_eq!(rendered.summary, None, "{markdown}");
            assert!(
                !rendered.html.contains("continue-reading"),
                "{}",
                rendered.html
            );
        }
        // An explicit marker always makes a summary, even with nothing after it.
        let rendered = render_with("Teaser.\n\n<!-- more -->", &CodeBlockRenderers::default());
        assert_eq!(rendered.summary.as_deref(), Some("<p>Teaser.</p>\n"));
    }

    #[test]
    fn headings_nest_into_a_table_of_contents() {
        let rendered = render_with(
            "### Preface\n\n## Setup\n\n### Wiring\n\n#### Pins\n\n### The `gdb` tool\n\n## Usage {#use}\n\n# Appendix",
            &CodeBlockRenderers::default(),
        );
        let outline: Vec<String> = {
            fn walk(entries: &[TocEntry], depth: usize, lines: &mut Vec<String>) {
                for entry in entries {
                    lines.push(format!(
                        "{}{} {} #{}",
                        "  ".repeat(depth),
                        entry.level,
                        entry.title,
                        entry.id
                    ));
                    walk(&entry.children, depth + 1, lines);
                }
            }
            let mut lines = Vec::new();
            walk(&rendered.toc, 0, &mut lines);
            lines
        };
        assert_eq!(
            outline,
            [
                "3 Preface #preface",
                "2 Setup #setup",
                "  3 Wiring #wiring",
                "    4 Pins #pins",
                "  3 The gdb tool #the-gdb-tool",
                "2 Usage #use",
                "1 Appendix #appendix",
            ]
        );
        assert!(
            render_with("No headings.", &CodeBlockRenderers::default())
                .toc
                .is_empty()
        );
    }

    #[test]
    fn supports_zola_default_extensions_but_not_math() {
        let html = render("| a | b |\n|---|---|\n| 1 | 2 |\n\n~~old~~\n\nlaunch $QEMU and $ARGS");
        assert!(html.contains("<table>"), "{html}");
        assert!(html.contains("<del>old</del>"), "{html}");
        assert!(html.contains("<p>launch $QEMU and $ARGS</p>"), "{html}");
    }

    #[test]
    fn code_blocks_are_plain_without_a_highlighter() {
        assert_eq!(
            render("```rust\nlet x = 1 < 2;\n```"),
            "<pre><code class=\"language-rust\">let x = 1 &lt; 2;\n</code></pre>\n"
        );
    }

    #[test]
    fn code_blocks_are_highlighted_with_classes() {
        let mut code_blocks = CodeBlockRenderers::default();
        code_blocks.set_fallback(Highlighter::new("github-light", None).unwrap());
        let rendered = render_with(
            "```rust\nfn main() {}\n```\n\n```nonsense-language\nplain <text>\n```",
            &code_blocks,
        );
        let html = rendered.html;
        assert!(html.starts_with("<pre class=\"giallo z-code\""), "{html}");
        assert!(html.contains("data-lang=\"rust\""), "{html}");
        assert!(html.contains("class=\"z-"), "{html}");
        assert!(!html.contains("style=\""), "classes only: {html}");
        assert!(
            html.contains("plain &lt;text&gt;"),
            "unknown languages fall back to plain: {html}"
        );
        assert!(
            Highlighter::new("github-light", None)
                .unwrap()
                .stylesheet()
                .contains(".z-code")
        );
    }

    struct Shouting;

    impl CodeBlockRenderer for Shouting {
        fn render(&self, info: &str, code: &str) -> Result<String, String> {
            if code.contains("fail") {
                return Err(format!("cannot shout `{info}`"));
            }
            Ok(format!("<p>{}</p>", code.trim().to_uppercase()))
        }
    }

    #[test]
    fn renderers_are_chosen_by_language_with_a_fallback() {
        let mut code_blocks = CodeBlockRenderers::default();
        code_blocks.register("shout", Shouting);
        code_blocks.register("mermaid", MermaidRenderer);
        let rendered = render_with(
            "```shout,loud\nhello\n```\n\n```mermaid\ngraph TD; A-->B & C<D;\n```\n\n```rust\nlet x = 1;\n```\n\n    indented",
            &code_blocks,
        );

        assert_eq!(
            rendered.html,
            concat!(
                "<p>HELLO</p>",
                "<pre class=\"mermaid\">graph TD; A--&gt;B &amp; C&lt;D;\n</pre>\n",
                "<pre><code class=\"language-rust\">let x = 1;\n</code></pre>\n",
                "<pre><code>indented</code></pre>\n",
            )
        );
        let languages: Vec<_> = rendered.code_languages.iter().map(String::as_str).collect();
        assert_eq!(languages, ["mermaid", "rust", "shout"]);
    }

    #[test]
    fn renderer_failures_are_reported() {
        let mut code_blocks = CodeBlockRenderers::default();
        code_blocks.set_fallback(Shouting);
        let problems = render_markdown(
            "```text,x\nplease fail\n```",
            Path::new(""),
            &LinkTargets::default(),
            &code_blocks,
        )
        .unwrap_err();
        assert_eq!(problems, ["cannot shout `text,x`"]);
    }

    #[test]
    fn fence_languages() {
        assert_eq!(fence_language("rust"), "rust");
        assert_eq!(fence_language("rust,linenos,hl_lines=2"), "rust");
        assert_eq!(fence_language("mermaid title"), "mermaid");
        assert_eq!(fence_language(""), "");
    }

    #[test]
    fn unknown_themes_are_errors() {
        let error = Highlighter::new("no-such-theme", None).err().unwrap();
        assert!(
            error.contains("neither built in nor in `theme-file`"),
            "{error}"
        );
    }
}
