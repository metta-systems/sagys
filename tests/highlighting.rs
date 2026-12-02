//! Code highlighting with CSS classes, configured by the `highlight` section of site.kdl.

mod common;

use common::{Site, page};

const CODE: &str = "```rust\nfn main() {}\n```\n\n```\nplain block\n```";

#[test]
fn code_is_highlighted_with_classes_and_the_theme_css_is_published() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; }\nhighlight { theme \"github-light\"; stylesheet \"giallo.css\"; }",
        ),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", CODE)),
    ]);
    site.build().unwrap();

    let html = site.output("index.html");
    assert!(html.contains(r#"<pre class="giallo z-code""#), "{html}");
    assert!(html.contains(r#"data-lang="rust""#), "{html}");
    assert!(html.contains(r#"data-lang="plain""#), "{html}");
    assert!(
        !html.contains("style="),
        "classes, not inline styles: {html}"
    );
    let css = site.output("giallo.css");
    assert!(css.contains(".z-code"), "{css}");
}

#[test]
fn custom_theme_files_are_loaded_from_the_project() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; }\nhighlight { theme \"Tiny\"; theme-file \"themes/tiny.json\"; stylesheet \"code.css\"; }",
        ),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", CODE)),
    ]);
    site.write(
        "themes/tiny.json",
        r##"{"name": "Tiny", "type": "light", "colors": {"editor.foreground": "#111111", "editor.background": "#fefefe"}, "tokenColors": [{"scope": "keyword", "settings": {"foreground": "#aa0000"}}]}"##,
    );
    site.build().unwrap();

    let css = site.output("code.css");
    assert!(css.contains("#111111") || css.contains("#111"), "{css}");
    assert!(
        site.output("index.html")
            .contains(r#"<pre class="giallo z-code""#)
    );
}

#[test]
fn without_a_highlight_section_code_stays_plain() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", CODE)),
    ]);
    site.build().unwrap();
    assert!(
        site.output("index.html")
            .contains(r#"<pre><code class="language-rust">fn main() {}"#)
    );
}

#[test]
fn unknown_themes_fail_before_building() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; }\nhighlight { theme \"Missing\"; }",
        ),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", CODE)),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("site.kdl: highlighting theme `Missing` is neither built in"),
        "{error}"
    );
}

#[test]
fn the_theme_stylesheet_collides_with_other_outputs() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; }\nhighlight { theme \"github-light\"; stylesheet \"giallo.css\"; }",
        ),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        ("static/giallo.css", "/* by hand */"),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`giallo.css` is produced by both"),
        "{error}"
    );
}
