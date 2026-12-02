//! `.shtml` files: templates published as HTML pages, such as `404.shtml` → `404.html`.

mod common;

use common::{Site, page};

#[test]
fn shtml_files_render_as_templates_to_html() {
    let site = Site::new(&[
        (
            "_base.html",
            "<title>{% block title %}{% endblock %}</title>{% block body %}{% endblock %}",
        ),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        (
            "404.shtml",
            r#"{% extends "_base.html" %}{% block title %}Not found{% endblock %}{% block body %}<a href="{{ url("/") }}">home</a> {{ page.url }} {% if page.title is none %}untitled{% endif %}{% endblock %}"#,
        ),
        (
            "docs/offline.shtml",
            r#"{{ url("../index.md") }}|{{ site.title }}|{{ "<b>" }}"#,
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("404.html"),
        r#"<title>Not found</title><a href="/">home</a> /404.html untitled"#
    );
    // Relative references resolve from the template's own directory, and values are escaped.
    assert_eq!(site.output("docs/offline.html"), "/|Test site|&lt;b&gt;");
    assert!(!site.has_output("404.shtml"));
    assert!(!site.has_output("docs/offline.shtml"));
}

#[test]
fn shtml_pages_can_be_linked_and_are_link_checked() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ content }}<a href="{{ asset("/404.html") }}">x</a>"#,
        ),
        ("index.md", &page("Home", "", "[lost](404.html)")),
        ("404.shtml", r#"<a href="/missing/">gone</a>"#),
    ]);
    let error = site.build().unwrap_err();

    // Links to the published page resolve; the page's own links are checked.
    assert!(!error.contains("`404.html`"), "{error}");
    assert!(error.contains("404.shtml"), "{error}");
    assert!(error.contains("/missing/"), "{error}");
}

#[test]
fn errors_in_shtml_pages_are_reported_with_the_others() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.subtitle }}"),
        ("index.md", &page("Home", "", "")),
        ("404.shtml", "{{ nothing.here }}"),
        ("_private.shtml", "{{ also.broken }}"),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("404.shtml: undefined value"), "{error}");
    assert!(error.contains("subtitle"), "{error}");
    // Private files are neither rendered nor published.
    assert!(!error.contains("_private.shtml"), "{error}");
}

#[test]
fn an_shtml_page_may_not_collide_with_a_page_or_file() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        ("404.shtml", "not found"),
        ("404.html", "<p>static</p>"),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("`404.html` is produced by both"), "{error}");
}
