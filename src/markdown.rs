//! Rendering Markdown to HTML with `pulldown-cmark`: heading ids, rewritten links and images, and
//! code blocks highlighted by `giallo` with CSS classes.

use {
    crate::links::{LinkTargets, resolve_link},
    giallo::{HighlightOptions, HtmlRenderer, Registry, ThemeVariant, parse_markdown_fence},
    pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, html},
    std::{collections::HashSet, path::Path},
};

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
    fn highlight(&self, fence: &str, code: &str) -> Result<String, String> {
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

/// Render one page's Markdown. Links and images are resolved from `page_directory`; every problem
/// (broken links, failed highlighting) is returned at once.
pub fn render_markdown(
    markdown: &str,
    page_directory: &Path,
    targets: &LinkTargets,
    highlighter: Option<&Highlighter>,
) -> Result<String, Vec<String>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let events: Vec<Event> = Parser::new_ext(markdown, options).collect();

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
    let mut index = 0;
    while index < events.len() {
        match &events[index] {
            Event::Start(Tag::Heading {
                level,
                id,
                classes,
                attrs,
            }) => {
                let id = match id {
                    Some(id) => id.to_string(),
                    None => unique_id(&heading_text(&events[index + 1..]), &mut used_ids),
                };
                used_ids.insert(id.clone());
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
            Event::Start(Tag::CodeBlock(kind)) if highlighter.is_some() => {
                let fence = match kind {
                    CodeBlockKind::Fenced(info) => info.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let mut code = String::new();
                index += 1;
                while !matches!(events[index], Event::End(TagEnd::CodeBlock)) {
                    if let Event::Text(text) = &events[index] {
                        code.push_str(text);
                    }
                    index += 1;
                }
                let highlighter = highlighter.expect("checked by the match guard");
                match highlighter.highlight(&fence, &code) {
                    Ok(html) => output.push(Event::Html(html.into())),
                    Err(problem) => problems.push(problem),
                }
            }
            event => output.push(event.clone()),
        }
        index += 1;
    }

    if !problems.is_empty() {
        return Err(problems);
    }
    let mut html_output = String::new();
    html::push_html(&mut html_output, output.into_iter());
    Ok(html_output)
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

    fn render(markdown: &str) -> String {
        render_markdown(markdown, Path::new(""), &LinkTargets::default(), None).unwrap()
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
        let highlighter = Highlighter::new("github-light", None).unwrap();
        let html = render_markdown(
            "```rust\nfn main() {}\n```\n\n```nonsense-language\nplain <text>\n```",
            Path::new(""),
            &LinkTargets::default(),
            Some(&highlighter),
        )
        .unwrap();
        assert!(html.starts_with("<pre class=\"giallo z-code\""), "{html}");
        assert!(html.contains("data-lang=\"rust\""), "{html}");
        assert!(html.contains("class=\"z-"), "{html}");
        assert!(!html.contains("style=\""), "classes only: {html}");
        assert!(
            html.contains("plain &lt;text&gt;"),
            "unknown languages fall back to plain: {html}"
        );
        assert!(highlighter.stylesheet().contains(".z-code"));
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
