//! A client-side search index in elasticlunr.js format, as Zola writes it.

use {
    elasticlunr::Index,
    pulldown_cmark::{Event, Options, Parser, TagEnd},
};

/// One page in the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDocument {
    /// The page's URL, which is also its id; `search.js` links to it.
    pub url: String,
    pub title: String,
    /// Plain text of the page.
    pub body: String,
}

/// The plain text of Markdown: words and code, without markup or raw HTML, whitespace collapsed.
pub fn plain_text(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES;
    let mut text = String::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak | Event::HardBreak | Event::Rule => text.push(' '),
            // Keep words of neighbouring blocks and cells apart.
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_)
                | TagEnd::TableCell
                | TagEnd::TableRow
                | TagEnd::FootnoteDefinition,
            ) => text.push(' '),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The index file: plain JSON for a `.json` output, otherwise the `window.searchIndex = …;`
/// script that Zola's `search.js` loads.
pub fn search_index(documents: &[SearchDocument], output: &str) -> String {
    let mut index = Index::new(&["title", "body"]);
    for document in documents {
        index.add_doc(
            &document.url,
            [document.title.as_str(), document.body.as_str()],
        );
    }
    let json = index.to_json();
    if output.ends_with(".json") {
        json
    } else {
        format!("window.searchIndex = {json};")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_drops_markup_but_keeps_words_apart() {
        assert_eq!(
            plain_text(
                "# Title\n\nSome *emphasis* and `code`.\nNext line.\n\n- one\n- two\n\n| a | b |\n|---|---|\n| c | d |\n\n<div>raw</div>\n\n```rust\nfn main() {}\n```"
            ),
            "Title Some emphasis and code. Next line. one two a b c d fn main() {}"
        );
    }

    #[test]
    fn index_has_the_elasticlunr_layout() {
        let documents = [SearchDocument {
            url: "/journal/jtag/".to_owned(),
            title: "JTAG debugging".to_owned(),
            body: "Connecting the debugger".to_owned(),
        }];
        let script = search_index(&documents, "search_index.en.js");
        assert!(script.starts_with("window.searchIndex = {"), "{script}");
        assert!(script.ends_with("};"), "{script}");
        for expected in [
            r#""fields":["title","body"]"#,
            r#""ref":"id""#,
            r#""version":"0.9.5""#,
            r#""documentStore""#,
            r#""/journal/jtag/""#,
        ] {
            assert!(script.contains(expected), "{expected} in {script}");
        }

        let json = search_index(&documents, "search.json");
        assert!(json.starts_with('{') && json.ends_with('}'), "{json}");
    }
}
