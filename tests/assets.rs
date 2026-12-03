//! Asset publishing, the `asset()` helper and the Maudit asset hooks.

mod common;

use {
    common::{Site, page},
    maudit::{BuildOutput, coronate, routes},
    sagys::{default_build_options, routing::ContentRoute},
    std::fs,
    tempfile::TempDir,
};

fn products_site() -> Site {
    let product_layout = r#"{% extends "_base.html" %}{% block head %}<link href="{{ asset("style.css") }}">{% endblock %}"#;
    Site::new(&[
        (
            "_base.html",
            r#"<link href="{{ asset("site.css") }}">{% block head %}{% endblock %}|{{ content }}"#,
        ),
        ("_layout.html", r#"{% extends "_base.html" %}"#),
        ("site.css", "site"),
        ("index.md", &page("Home", "", "")),
        ("products/metta/_layout.html", product_layout),
        ("products/metta/style.css", "metta"),
        ("products/metta/logo.svg", "<svg/>"),
        ("products/metta/_notes.txt", "private"),
        (
            "products/metta/index.md",
            &page("Metta", "", "![logo](logo.svg)"),
        ),
        (
            "products/metta/architecture/scheduling.md",
            &page("Scheduling", "", ""),
        ),
        ("products/alpha/_layout.html", product_layout),
        ("products/alpha/style.css", "alpha"),
        ("products/alpha/index.md", &page("Alpha", "", "")),
        ("static/favicon.ico", "icon"),
        ("static/.DS_Store", "junk"),
        ("static/_private.txt", "private"),
    ])
}

#[test]
fn each_page_links_only_its_own_styles() {
    let site = products_site();
    site.build().unwrap();

    let site_css = r#"<link href="/site.css">"#;
    assert_eq!(site.output("index.html"), format!("{site_css}|"));
    for (page, product) in [
        ("products/metta/index.html", "metta"),
        ("products/metta/architecture/scheduling/index.html", "metta"),
        ("products/alpha/index.html", "alpha"),
    ] {
        let html = site.output(page);
        let own_css = format!(r#"<link href="/products/{product}/style.css">"#);
        assert!(
            html.starts_with(&format!("{site_css}{own_css}|")),
            "{page}: {html}"
        );
        assert_eq!(html.matches("style.css").count(), 1, "{page}: {html}");
    }
}

#[test]
fn public_assets_are_copied_and_private_files_are_not() {
    let site = products_site();
    site.build().unwrap();

    assert_eq!(site.output("products/metta/style.css"), "metta");
    assert_eq!(site.output("products/alpha/style.css"), "alpha");
    assert_eq!(site.output("favicon.ico"), "icon");
    assert!(
        site.output("products/metta/index.html")
            .contains(r#"<img src="/products/metta/logo.svg" alt="logo" />"#)
    );
    assert!(site.has_output("products/metta/logo.svg"));
    for private in [
        "products/metta/_notes.txt",
        "products/metta/_layout.html",
        "products/metta/index.md",
        ".DS_Store",
        "_private.txt",
    ] {
        assert!(!site.has_output(private), "{private}");
    }
}

#[test]
fn missing_or_private_assets_fail_the_build() {
    for (reference, culprit) in [
        ("missing.css", "missing.css"),
        ("_layout.html", "_layout.html"),
        ("../outside.css", "../outside.css"),
    ] {
        let site = Site::new(&[
            (
                "_layout.html",
                &format!(r#"{{{{ asset("{reference}") }}}}"#),
            ),
            ("index.md", &page("Home", "", "")),
        ]);
        let error = site.build().unwrap_err();
        assert!(
            error.contains(&format!(
                "asset `{culprit}` (from `_layout.html`) is not a published file"
            )),
            "{error}"
        );
    }
}

#[test]
fn root_relative_assets_include_static_files() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ asset("/favicon.ico") }} {{ asset("/blog/cover.png") }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/cover.png", "png"),
        ("static/favicon.ico", "icon"),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "/favicon.ico /blog/cover.png");
}

/// Files Unix can create but Windows cannot, from every source of outputs: a page, a dated page,
/// a colocated asset and a static file.
#[cfg(unix)]
#[test]
fn non_portable_file_names_fail_before_building() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("aux.md", &page("Aux", "", "")),
        ("journal/2024-11-08-con.md", &page("Con", "", "")),
        ("blog/old*.png", "png"),
        ("static/notes./x.txt", "text"),
        ("fine.md", &page("Fine", "", "")),
    ]);
    let error = site.build().unwrap_err();

    for (output, segment) in [
        ("aux/index.html", "aux"),
        ("journal/con/index.html", "con"),
        ("blog/old*.png", "old*.png"),
        ("notes./x.txt", "notes."),
    ] {
        assert!(
            error.contains(&format!("`{output}` cannot be published from "))
                && error.contains(&format!("Windows cannot store a file named `{segment}`")),
            "{output}: {error}"
        );
    }
    assert!(!error.contains("fine"), "{error}");
    assert!(!site.has_output(""));
}

/// A slug is checked where it is written, on every platform.
#[test]
fn non_portable_slugs_point_at_the_frontmatter() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("printer.md", &page("Printer", "slug \"prn\"", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("printer.md:3:1: `slug` must be one URL segment"),
        "{error}"
    );
}

#[test]
fn colliding_outputs_fail_before_building() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("blog/hello.md", &page("Hello", "", "")),
        ("blog/hello/index.html", "shadow"),
        ("style.css", "content"),
        ("static/style.css", "static"),
        ("static/index.html", "static page"),
    ]);
    let error = site.build().unwrap_err();

    for output in ["blog/hello/index.html", "style.css", "index.html"] {
        assert!(
            error.contains(&format!("`{output}` is produced by both")),
            "{error}"
        );
    }
    assert!(!site.has_output(""));
}

/// Why templates link styles themselves: Maudit's `include_style` in a full build shares one asset
/// set across pages, so a style included by one page is injected into every later page.
#[test]
fn maudit_include_style_leaks_into_later_pages() {
    let site = TempDir::new().unwrap();
    let style = site.path().join("product.css");
    fs::write(&style, "body { color: red }").unwrap();

    let html = "<html><head></head><body></body></html>";
    let route = ContentRoute::new(
        vec![Some("product".to_owned()), Some("unrelated".to_owned())],
        move |page_index, ctx| {
            if page_index == 0 {
                ctx.assets.include_style(&style)?;
            }
            Ok(html.to_owned())
        },
    );
    let mut options = default_build_options();
    options.output_dir = site.path().join("dist");
    options.cache_dir = site.path().join("cache");
    let _: BuildOutput = coronate(routes![route], maudit::content_sources![], options).unwrap();

    let unrelated = fs::read_to_string(site.path().join("dist/unrelated/index.html")).unwrap();
    assert!(unrelated.contains("stylesheet"), "{unrelated}");
}

#[test]
fn asset_and_markdown_links_reach_generated_files() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; base-url \"https://example.com/sub/\"; }\n\
             collection \"blog\" { path \"blog\"; rss \"blog/rss.xml\"; }\n\
             highlight { theme \"github-light\"; stylesheet \"code.css\"; }",
        ),
        (
            "_layout.html",
            r#"<link rel="stylesheet" href="{{ asset("/code.css") }}"><a href="{{ asset("/sitemap.xml") }}">map</a>{{ content }}"#,
        ),
        ("index.md", &page("Home", "", "[Feed](blog/rss.xml)")),
        ("blog/index.md", &page("Blog", "", "")),
    ]);
    site.build().unwrap();

    let html = site.output("index.html");
    for expected in [
        r#"href="/sub/code.css""#,
        r#"href="/sub/sitemap.xml""#,
        r#"href="/sub/blog/rss.xml""#,
    ] {
        assert!(html.contains(expected), "{expected} in {html}");
    }
}
