//! The checked-in fixture site in `tests/fixtures/site`: blog, notes, misc and two products.

mod common;

use {
    common::Site,
    std::{collections::BTreeMap, path::Path},
};

fn fixture() -> Site {
    Site::from_directory(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/site"))
}

fn text(outputs: &BTreeMap<String, Vec<u8>>, path: &str) -> String {
    String::from_utf8(outputs[path].clone()).unwrap()
}

fn stylesheets(html: &str) -> Vec<&str> {
    html.match_indices(r#"rel="stylesheet" href=""#)
        .map(|(start, matched)| {
            let href = &html[start + matched.len()..];
            &href[..href.find('"').unwrap()]
        })
        .collect()
}

#[test]
fn builds_every_page_and_asset_at_its_url() {
    let site = fixture();
    site.build().unwrap();
    let outputs = site.outputs();

    let paths: Vec<_> = outputs.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            "blog/atom.xml",
            "blog/first-post/index.html",
            "blog/index.html",
            "blog/rss.xml",
            "blog/second-post/index.html",
            "favicon.ico",
            "index.html",
            "misc/index.html",
            "notes/index.html",
            "notes/rust/index.html",
            "products/alpha/index.html",
            "products/alpha/style.css",
            "products/index.html",
            "products/metta/architecture/index.html",
            "products/metta/architecture/scheduling/index.html",
            "products/metta/index.html",
            "products/metta/logo.svg",
            "products/metta/style.css",
            "site.css",
            "sitemap.xml",
        ]
    );

    let blog = text(&outputs, "blog/index.html");
    assert!(
        blog.contains(r#"<li><a href="/blog/second-post/">Second post</a></li><li><a href="/blog/first-post/">First post</a></li>"#),
        "{blog}"
    );
    assert!(
        blog.contains(r#"<link rel="alternate" type="application/rss+xml" href="/blog/rss.xml">"#),
        "{blog}"
    );
    let rss = text(&outputs, "blog/rss.xml");
    let second = rss
        .find("<link>https://example.com/blog/second-post/</link>")
        .unwrap();
    let first = rss
        .find("<link>https://example.com/blog/first-post/</link>")
        .unwrap();
    assert!(second < first, "newest first: {rss}");
    let atom = text(&outputs, "blog/atom.xml");
    assert!(
        atom.contains("<title>Blog · Fixture site</title>"),
        "{atom}"
    );
    assert!(atom.contains("<author><name>Ada</name></author>"), "{atom}");

    let catalog = text(&outputs, "products/index.html");
    let metta = catalog.find("<h2>Metta</h2>").unwrap();
    let alpha = catalog.find("<h2>Alpha</h2>").unwrap();
    assert!(metta < alpha, "weight orders the catalog: {catalog}");
    assert!(
        catalog.contains("<p>An experimental operating system.</p>"),
        "{catalog}"
    );

    let scheduling = text(
        &outputs,
        "products/metta/architecture/scheduling/index.html",
    );
    assert!(
        scheduling.contains(r#"<nav><a href="/">Home</a> / <a href="/products/">Products</a> / <a href="/products/metta/">Metta</a> / <a href="/products/metta/architecture/">Architecture</a> / Scheduling</nav>"#),
        "{scheduling}"
    );
    assert!(
        scheduling.contains(r#"<img src="/products/metta/logo.svg" alt="Metta logo">"#),
        "relative images resolve from nested pages: {scheduling}"
    );
    assert!(
        scheduling.contains(r#"<a href="/products/metta/">overview</a>"#),
        "{scheduling}"
    );
    let landing = text(&outputs, "products/metta/index.html");
    assert!(
        landing.contains(r#"<a href="/products/metta/architecture/scheduling/">scheduling</a>"#),
        "{landing}"
    );
    assert!(
        landing.contains(r#"<img src="/products/metta/logo.svg""#),
        "{landing}"
    );
    assert!(
        landing.contains(r#"<a href="/products/metta/architecture/">Architecture</a>"#),
        "{landing}"
    );
}

#[test]
fn each_page_loads_only_its_own_styles() {
    let site = fixture();
    site.build().unwrap();
    let outputs = site.outputs();

    for (page, expected) in [
        ("index.html", vec!["/site.css"]),
        ("blog/first-post/index.html", vec!["/site.css"]),
        ("products/index.html", vec!["/site.css"]),
        (
            "products/metta/index.html",
            vec!["/site.css", "/products/metta/style.css"],
        ),
        (
            "products/metta/architecture/scheduling/index.html",
            vec!["/site.css", "/products/metta/style.css"],
        ),
        (
            "products/alpha/index.html",
            vec!["/site.css", "/products/alpha/style.css"],
        ),
    ] {
        assert_eq!(stylesheets(&text(&outputs, page)), expected, "{page}");
    }
}

/// The Phase 2 exit criterion: a new product needs only content, templates and assets.
#[test]
fn a_third_product_needs_only_files() {
    let site = fixture();
    site.build().unwrap();
    let before = site.outputs();

    site.write(
        "content/products/gamma/index.md",
        "+++\ntitle \"Gamma\"\ndescription \"A third product.\"\nlayout \"_landing.html\"\nweight 3\n+++\n\nGamma.\n",
    );
    site.write(
        "content/products/gamma/_landing.html",
        r#"{% extends "_base.html" %}{% block head %}<link rel="stylesheet" href="{{ asset("gamma.css") }}">{% endblock %}"#,
    );
    site.write(
        "content/products/gamma/gamma.css",
        "body { color: green; }\n",
    );
    site.build().unwrap();
    let after = site.outputs();

    let catalog = text(&after, "products/index.html");
    assert!(
        catalog.contains(r#"<a href="/products/gamma/"><h2>Gamma</h2><p>A third product.</p></a>"#),
        "{catalog}"
    );
    assert_eq!(
        stylesheets(&text(&after, "products/gamma/index.html")),
        ["/site.css", "/products/gamma/gamma.css"]
    );

    // Only the catalog and the sitemap changed; every other existing output is identical.
    let changed: Vec<_> = before
        .iter()
        .filter(|(path, contents)| after.get(*path) != Some(*contents))
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(changed, ["products/index.html", "sitemap.xml"]);
    assert!(
        text(&after, "sitemap.xml").contains("<loc>https://example.com/products/gamma/</loc>"),
        "the new product is listed in the sitemap"
    );
    let added: Vec<_> = after
        .keys()
        .filter(|path| !before.contains_key(*path))
        .map(String::as_str)
        .collect();
    assert_eq!(
        added,
        ["products/gamma/gamma.css", "products/gamma/index.html"]
    );
}

#[test]
fn repeated_builds_are_identical() {
    let first = fixture();
    first.build().unwrap();
    let second = fixture();
    second.build().unwrap();

    assert_eq!(first.outputs(), second.outputs());
}
