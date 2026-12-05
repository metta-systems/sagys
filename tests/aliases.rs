//! Aliases: redirect pages at a page's old URLs.

mod common;

use common::{Site, page};

#[test]
fn aliases_redirect_to_the_current_url() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        (
            "products/metta/index.md",
            &page(
                "Metta",
                "slug \"metta-os\"\naliases \"/metta/\" \"/2019/metta.html\"",
                "",
            ),
        ),
    ]);
    site.build().unwrap();

    for redirect in ["metta/index.html", "2019/metta.html"] {
        let html = site.output(redirect);
        assert!(
            html.contains(r#"<meta http-equiv="refresh" content="0; url=/products/metta-os/">"#),
            "{redirect}: {html}"
        );
        assert!(
            html.contains(r#"<link rel="canonical" href="/products/metta-os/">"#),
            "{html}"
        );
    }
    assert_eq!(site.output("products/metta-os/index.html"), "Metta");
}

#[test]
fn aliases_colliding_with_pages_or_each_other_are_errors() {
    let page_collision = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "", "")),
        ("team.md", &page("Team", "aliases \"/about/\"", "")),
    ]);
    let error = page_collision.build().unwrap_err();
    assert!(
        error.contains("`about/index.html` is produced by both"),
        "{error}"
    );

    let alias_collision = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("a.md", &page("A", "aliases \"/old/\"", "")),
        ("b.md", &page("B", "aliases \"/old\"", "")),
    ]);
    let error = alias_collision.build().unwrap_err();
    assert!(
        error.contains("`old/index.html` is produced by both"),
        "{error}"
    );
}

/// `about/./` names the same file as `about/`, so it must not slip past the collision check and
/// overwrite the page.
#[test]
fn aliases_with_dot_segments_are_rejected() {
    for alias in ["/about/./", "/./about/", "/about/./index.html"] {
        let site = Site::new(&[
            ("_layout.html", "{{ page.title }}"),
            ("index.md", &page("Home", "", "")),
            ("about.md", &page("About", "", "")),
            (
                "team.md",
                &page("Team", &format!("aliases \"{alias}\""), ""),
            ),
        ]);
        let error = site.build().unwrap_err();
        assert!(error.contains("must be a site path"), "{alias}: {error}");
    }
}

/// Names Windows cannot store would make the site build only on Unix.
#[test]
fn aliases_with_non_portable_names_are_rejected() {
    for alias in ["/aux/", "/blog/con.html", "/old*/", "/name./"] {
        let site = Site::new(&[
            ("_layout.html", ""),
            ("index.md", &page("Home", "", "")),
            (
                "team.md",
                &page("Team", &format!("aliases \"{alias}\""), ""),
            ),
        ]);
        let error = site.build().unwrap_err();
        assert!(error.contains("must be a site path"), "{alias}: {error}");
    }
}

#[test]
fn aliases_differing_from_a_page_only_in_case_are_errors() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "", "")),
        ("team.md", &page("Team", "aliases \"/About/\"", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`about/index.html` and `About/index.html` differ only in letter case"),
        "{error}"
    );
    assert!(!site.has_output(""));
}

/// Sites migrated from case-insensitive hosts often keep a lowercase alias of their own URL, which
/// is the page's own file on macOS; the error names the alias rather than the page twice.
#[test]
fn aliases_differing_from_their_own_page_only_in_case_are_errors() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("Boot.md", &page("Boot", "aliases \"/boot/\"", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains(
            "Boot.md: the alias `boot/index.html` differs from `Boot/index.html` only in letter case"
        ),
        "{error}"
    );
    assert!(error.contains("remove the alias"), "{error}");
}

/// Composed `é` and `e` plus a combining accent are one file name on macOS, so the alias would
/// overwrite the page there.
#[test]
fn aliases_differing_from_a_page_only_in_normalization_are_errors() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("caf\u{e9}.md", &page("Café", "", "")),
        ("team.md", &page("Team", "aliases \"/cafe\u{301}/\"", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("differ only in letter case or Unicode normalization"),
        "{error}"
    );
    assert!(!site.has_output(""));
}

#[test]
fn invalid_aliases_point_at_the_frontmatter_line() {
    let site = Site::new(&[
        ("_layout.html", ""),
        (
            "index.md",
            &page(
                "Home",
                "aliases \"/fine/\" \"https://elsewhere.example/\"",
                "",
            ),
        ),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains(
            "index.md:3:1: `aliases` entry \"https://elsewhere.example/\" must be a site path"
        ),
        "{error}"
    );
}

#[test]
fn drafts_publish_no_aliases() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        (
            "soon.md",
            &page("Soon", "draft #true\naliases \"/coming/\"", ""),
        ),
    ]);
    site.build().unwrap();
    assert!(!site.has_output("coming/index.html"));
}
