//! Mermaid diagrams: ```mermaid blocks become `<pre class="mermaid">` for `mermaid.js`, enabled by
//! `mermaid` in site.kdl. Layouts load the script only where `code_languages` lists `mermaid`.

mod common;

use common::{Site, page};

const LAYOUT: &str = r#"{% if "mermaid" in code_languages %}<script type="module" src="{{ asset("/js/mermaid.min.js") }}"></script>{% endif %}{{ content }}"#;
const DIAGRAM: &str = "```mermaid\ngraph TD;\n  A-->B;\n```\n\n```rust\nfn main() {}\n```";

fn site(config: &str) -> Site {
    Site::new(&[
        ("site.kdl", config),
        ("_layout.html", LAYOUT),
        ("index.md", &page("Home", "", "No diagrams here.")),
        ("design.md", &page("Design", "", DIAGRAM)),
        ("static/js/mermaid.min.js", "// mermaid"),
    ])
}

#[test]
fn diagrams_render_for_mermaid_js_next_to_highlighted_code() {
    let site = site("site { title \"Site\"; }\nmermaid\nhighlight { theme \"github-light\"; }");
    site.build().unwrap();

    let design = site.output("design/index.html");
    assert!(
        design.starts_with(r#"<script type="module" src="/js/mermaid.min.js"></script><pre class="mermaid">graph TD;"#),
        "{design}"
    );
    assert!(design.contains("A--&gt;B;"), "{design}");
    assert!(
        design.contains(r#"<pre class="giallo z-code" ><code data-lang="rust">"#),
        "{design}"
    );
    // Pages without diagrams do not load the script.
    assert_eq!(site.output("index.html"), "<p>No diagrams here.</p>\n");
}

#[test]
fn without_the_flag_mermaid_blocks_are_ordinary_code() {
    let site = site("site { title \"Site\"; }");
    site.build().unwrap();

    let design = site.output("design/index.html");
    assert!(
        design.contains(r#"<pre><code class="language-mermaid">graph TD;"#),
        "{design}"
    );
    // `code_languages` reports the language either way; the layout decides what to load.
    assert!(design.starts_with("<script"), "{design}");
}
