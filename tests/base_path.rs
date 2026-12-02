//! Deploying under a sub-path: `base-url "https://example.com/sub/"` prefixes every generated URL.

mod common;

use {
    common::{Site, page},
    std::{fs, path::Path},
};

const SUB_CONFIG: &str = r#"site { title "Site"; base-url "https://example.com/sub/"; }"#;

#[test]
fn generated_urls_carry_the_base_path() {
    let site = Site::new(&[
        ("site.kdl", SUB_CONFIG),
        (
            "_layout.html",
            r#"{{ site.base_path }}|{{ page.url }}|{{ url("/docs/index.md#install") }}|{{ asset("site.css") }}|{% for child in children %}{{ child.url }}{% endfor %}|{{ content }}"#,
        ),
        ("site.css", "css"),
        (
            "index.md",
            &page(
                "Home",
                "",
                "[Docs](docs/index.md) [Blog](/docs/) ![Logo](logo.svg)",
            ),
        ),
        ("logo.svg", "<svg/>"),
        (
            "docs/index.md",
            &page("Docs", "aliases \"/manual/\"", "## Install"),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        concat!(
            "/sub|/sub/|/sub/docs/#install|/sub/site.css|/sub/docs/|",
            r#"<p><a href="/sub/docs/">Docs</a> <a href="/sub/docs/">Blog</a> <img src="/sub/logo.svg" alt="Logo" /></p>"#,
            "\n"
        )
    );
    // Files stay where they are: `dist/` is what gets deployed at `/sub/`.
    assert!(site.has_output("docs/index.html"));
    assert!(
        site.output("manual/index.html")
            .contains(r#"url=/sub/docs/""#)
    );
}

#[test]
fn hardcoded_root_links_in_templates_are_reported() {
    let site = Site::new(&[
        ("site.kdl", SUB_CONFIG),
        (
            "_layout.html",
            r#"<link rel="stylesheet" href="/site.css">"#,
        ),
        ("site.css", "css"),
        ("index.md", &page("Home", "", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("broken link `/site.css`: `/site.css` is outside the site's base path `/sub/`; use `url()` and `asset()` in templates"),
        "{error}"
    );
}

#[test]
fn links_to_missing_pages_below_the_base_path_are_still_broken() {
    let site = Site::new(&[
        ("site.kdl", SUB_CONFIG),
        (
            "_layout.html",
            r#"<a href="/sub/missing/">x</a> <a href="/sub/">home</a> <a href="/sub">bare</a>"#,
        ),
        ("index.md", &page("Home", "", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("broken link `/sub/missing/`: nothing is published at `/missing/`"),
        "{error}"
    );
    assert_eq!(error.matches("broken link").count(), 1, "{error}");
}

/// The whole fixture site builds unchanged under a sub-path: its templates use only `url()`,
/// `asset()` and page URLs, and its Markdown uses source paths or root-relative links.
#[test]
fn the_fixture_site_builds_under_a_sub_path() {
    let site =
        Site::from_directory(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/site"));
    let config_path = site.root.path().join("site.kdl");
    let config = fs::read_to_string(&config_path).unwrap();
    fs::write(
        &config_path,
        config.replace("https://example.com/", "https://example.com/docs/site/"),
    )
    .unwrap();
    site.build().unwrap();

    let home = site.output("index.html");
    assert!(home.contains(r#"href="/docs/site/site.css""#), "{home}");
    assert!(
        home.contains(r#"<a href="/docs/site/blog/">blog</a>"#),
        "{home}"
    );
    let scheduling = site.output("products/metta/architecture/scheduling/index.html");
    assert!(
        scheduling.contains(r#"<a href="/docs/site/products/">Products</a>"#),
        "{scheduling}"
    );
    assert!(
        scheduling.contains(r#"<img src="/docs/site/products/metta/logo.svg""#),
        "{scheduling}"
    );
}
