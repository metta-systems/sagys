//! Links and images in Markdown, rewritten to page and asset URLs during the build.

mod common;

use common::{Site, page};

#[test]
fn markdown_links_point_to_page_urls() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "index.md",
            &page(
                "Home",
                "",
                "# Top\n\n[Metta](products/metta/index.md) [Docs](products/metta/architecture/scheduling.md#queues) [Blog](/blog/) [Kernel](https://kernel.org) [Top](#top)",
            ),
        ),
        ("blog/index.md", &page("Blog", "", "")),
        (
            "products/metta/index.md",
            &page("Metta", "slug \"metta-os\"", "[Back](../../index.md)"),
        ),
        (
            "products/metta/architecture/scheduling.md",
            &page(
                "Scheduling",
                "",
                "[Overview](../index.md \"Metta overview\")\n\n## Queues",
            ),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        concat!(
            r#"<h1 id="top">Top</h1>"#,
            "\n",
            r#"<p><a href="/products/metta-os/">Metta</a> "#,
            r#"<a href="/products/metta/architecture/scheduling/#queues">Docs</a> "#,
            r##"<a href="/blog/">Blog</a> <a href="https://kernel.org">Kernel</a> <a href="#top">Top</a></p>"##,
            "\n"
        )
    );
    assert_eq!(
        site.output("products/metta/architecture/scheduling/index.html"),
        "<p><a href=\"/products/metta-os/\" title=\"Metta overview\">Overview</a></p>\n<span id=\"continue-reading\"></span>\n<h2 id=\"queues\">Queues</h2>\n"
    );
}

/// The bug from Phase 2: a relative image broke on pages whose URL is deeper than their source.
#[test]
fn relative_images_work_from_every_page() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        ("products/metta/logo.svg", "<svg/>"),
        (
            "products/metta/index.md",
            &page("Metta", "", "![Logo](logo.svg)"),
        ),
        (
            "products/metta/scheduling.md",
            &page("Scheduling", "", "![Logo](logo.svg) ![Same](./logo.svg)"),
        ),
        (
            "products/metta/architecture/design.md",
            &page("Design", "", "![Logo](../logo.svg \"The logo\")"),
        ),
    ]);
    site.build().unwrap();

    let image = r#"<img src="/products/metta/logo.svg" alt="Logo" />"#;
    assert_eq!(
        site.output("products/metta/index.html"),
        format!("<p>{image}</p>\n")
    );
    assert_eq!(
        site.output("products/metta/scheduling/index.html"),
        format!(r#"<p>{image} <img src="/products/metta/logo.svg" alt="Same" /></p>"#) + "\n"
    );
    assert_eq!(
        site.output("products/metta/architecture/design/index.html"),
        r#"<p><img src="/products/metta/logo.svg" alt="Logo" title="The logo" /></p>"#.to_owned()
            + "\n"
    );
}

#[test]
fn email_and_autolinks_are_kept() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "index.md",
            &page(
                "Home",
                "",
                "<someone@example.com> <https://example.com/a.md>",
            ),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        concat!(
            r#"<p><a href="mailto:someone@example.com">someone@example.com</a> "#,
            r#"<a href="https://example.com/a.md">https://example.com/a.md</a></p>"#,
            "\n"
        )
    );
}

#[test]
fn attributes_are_escaped() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "index.md",
            &page(
                "Home",
                "",
                r#"[a](https://example.com/?a=1&b=2 "say \"hi\"") ![x \<y\> & "z"](https://example.com/i.png)"#,
            ),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        concat!(
            r#"<p><a href="https://example.com/?a=1&amp;b=2" title="say &quot;hi&quot;">a</a> "#,
            r#"<img src="https://example.com/i.png" alt="x &lt;y&gt; &amp; &quot;z&quot;" /></p>"#,
            "\n"
        )
    );
}

#[test]
fn broken_links_fail_the_build_naming_the_page() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        (
            "notes/rust.md",
            &page(
                "Rust",
                "",
                "[gone](missing.md) ![lost](lost.png) [url-style](../blog/)",
            ),
        ),
    ]);
    let error = site.build().unwrap_err();

    for problem in [
        "link `missing.md` points to `notes/missing.md`, which is not a published page",
        "link `lost.png` points to `notes/lost.png`, which is not a published file",
        "link `../blog/` points to `blog`, which is not a published file; link to pages by their `.md` source",
    ] {
        assert!(error.contains(problem), "{problem}\n{error}");
    }
    assert!(
        error.contains(&format!("notes{}rust.md: link", std::path::MAIN_SEPARATOR)),
        "{error}"
    );
}

#[test]
fn links_to_drafts_fail_outside_dev() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "[Soon](soon.md)")),
        ("soon.md", &page("Soon", "draft #true", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`soon.md`, which is not a published page"),
        "{error}"
    );
}

/// With drafts published the same link works, so the build succeeds, but it warns about the link
/// that will break once drafts are left out. Links between drafts go away together and do not warn.
#[test]
fn links_to_drafts_warn_when_drafts_are_published() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "index.md",
            &page("Home", "", "[Soon](soon.md) and [about](about.md)"),
        ),
        ("about.md", &page("About", "", "")),
        ("soon.md", &page("Soon", "draft #true", "[Later](later.md)")),
        ("later.md", &page("Later", "draft #true", "")),
    ]);
    let summary = site.build_summary(true).unwrap();
    assert_eq!(summary.warnings.len(), 1, "{:?}", summary.warnings);
    assert!(
        summary.warnings[0].ends_with(&format!(
            "content{}index.md: link `soon.md` points to the draft `soon.md`; a build without \
             drafts will fail",
            std::path::MAIN_SEPARATOR
        )),
        "{}",
        summary.warnings[0]
    );
    assert!(site.build_summary(false).is_err());
}

#[test]
fn broken_links_of_every_page_are_reported_together() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "[first](gone.md)")),
        ("a/one.md", &page("One", "", "[second](lost.md)")),
        ("b/two.md", &page("Two", "", "![third](missing.png)")),
    ]);
    let error = site.build().unwrap_err();

    for problem in [
        "link `gone.md` points to `gone.md`",
        "link `lost.md` points to `a/lost.md`",
        "link `missing.png` points to `b/missing.png`",
    ] {
        assert!(error.contains(problem), "{problem}\n{error}");
    }
    // Reported while loading, before anything is rendered.
    assert!(!site.root.path().join("cache/staging").exists(), "{error}");
}
