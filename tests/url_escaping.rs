//! Names containing URL syntax get working URLs.

mod common;

use common::{Site, page};

/// `%`, `#` and `?` are URL syntax, so file names and terms containing them are escaped in URLs
/// (and only there: the output files keep their names). Other characters stay literal.
#[test]
fn url_syntax_in_names_is_escaped_in_urls() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; base-url \"https://example.com/\"; }\ntaxonomy \"tags\"",
        ),
        (
            "_layout.html",
            r#"<a href="{{ page.url }}">self</a>{% for tag in page.tags %} <a href="{{ term_url("tags", tag) }}">{{ tag }}</a>{% endfor %} <link href="{{ asset("/a#b.css") }}">"#,
        ),
        ("tags/_list.html", ""),
        ("tags/_term.html", "{{ page.url }}"),
        ("index.md", &page("Home", "", "")),
        ("100%.md", &page("Percent", "tags \"c#\"", "")),
        ("notes/привет.md", &page("Hello", "", "")),
        ("static/a#b.css", ""),
    ]);
    site.build().unwrap();

    let html = site.output("100%/index.html");
    assert!(html.contains(r#"<a href="/100%25/">"#), "{html}");
    assert!(html.contains(r#"<a href="/tags/c%23/">c#</a>"#), "{html}");
    assert!(html.contains(r#"<link href="/a%23b.css">"#), "{html}");
    assert_eq!(site.output("tags/c#/index.html"), "/tags/c%23/");
    let hello = site.output("notes/привет/index.html");
    assert!(hello.contains(r#"<a href="/notes/привет/">"#), "{hello}");

    let sitemap = site.output("sitemap.xml");
    for location in [
        "https://example.com/100%25/",
        "https://example.com/tags/c%23/",
    ] {
        assert!(
            sitemap.contains(&format!("<loc>{location}</loc>")),
            "{sitemap}"
        );
    }
}
