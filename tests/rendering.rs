//! Pages rendered through directory-local layouts by a real Maudit build.

mod common;

use {
    common::{Site, page},
    std::path::Path,
};

#[test]
fn pages_render_through_their_nearest_or_chosen_layout() {
    let site = Site::new(&[
        (
            "_layout.html",
            "site|{{ page.title }}|{{ page.url }}|{{ content }}",
        ),
        (
            "products/metta/_base.html",
            "metta[{% block body %}{% endblock %}]",
        ),
        (
            "products/metta/_layout.html",
            r#"{% extends "products/metta/_base.html" %}{% block body %}doc|{{ page.title }}|{{ content }}{% endblock %}"#,
        ),
        (
            "products/metta/_landing.html",
            "landing|{{ page.title }}|{{ page.extra.logo }}|{{ page.description }}",
        ),
        ("index.md", &page("Home", "", "Hello")),
        (
            "products/metta/index.md",
            &page(
                "Metta",
                "layout \"_landing.html\"\nextra logo=\"logo.svg\"",
                "",
            ),
        ),
        (
            "products/metta/architecture/scheduling.md",
            &page("Scheduling", "", "*Fair*"),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "site|Home|/|<p>Hello</p>\n");
    assert_eq!(
        site.output("products/metta/index.html"),
        "landing|Metta|logo.svg|"
    );
    assert_eq!(
        site.output("products/metta/architecture/scheduling/index.html"),
        "metta[doc|Scheduling|<p><em>Fair</em></p>\n]"
    );
    assert!(!site.has_output("_layout.html"));
    assert!(!site.has_output("products/metta/_landing.html"));
}

#[test]
fn metadata_is_escaped_but_content_is_not() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}|{{ content }}"),
        (
            "index.md",
            &page(r#"<a href='x' title=\"y\">&"#, "", "<b>trusted</b>"),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "&lt;a href=&#39;x&#39; title=&quot;y&quot;&gt;&amp;|<p><b>trusted</b></p>\n"
    );
}

#[test]
fn undefined_template_values_fail_the_build() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.subtitle }}"),
        ("blog/post.md", &page("Post", "", "")),
    ]);
    let error = site.build().unwrap_err();

    assert!(
        error.contains(&format!("blog{}post.md", std::path::MAIN_SEPARATOR)),
        "{error}"
    );
    assert!(error.contains("undefined"), "{error}");
}

#[test]
fn layout_problems_are_reported_before_building() {
    let site = Site::new(&[
        ("_layout.html", "line one\n{% if %}"),
        ("index.md", &page("Home", "", "")),
        (
            "notes/index.md",
            &page("Notes", "layout \"_missing.html\"", ""),
        ),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("(in _layout.html:2)"), "{error}");
    assert!(
        error.contains("layout `_missing.html` does not exist"),
        "{error}"
    );
    assert!(!Path::new(&site.root.path().join("dist")).exists());
}
