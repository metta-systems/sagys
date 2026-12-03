//! The check of the generated HTML: internal links must reach files, fragments must reach ids.

mod common;

use common::{Site, page};

fn site_with_layout(layout: &str, extra_files: &[(&str, &str)]) -> Site {
    let mut files = vec![
        ("_layout.html", layout.to_owned()),
        ("index.md", page("Home", "", "")),
        ("docs/index.md", page("Docs", "", "## Install\n\nSteps.")),
        ("notes/привет.md", page("Hello", "", "")),
    ];
    files.extend(
        extra_files
            .iter()
            .map(|(path, text)| (*path, (*text).to_owned())),
    );
    let borrowed: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    Site::new(&borrowed)
}

#[test]
fn valid_internal_references_pass() {
    let layout = concat!(
        r#"<a href="/">home</a> <a href="/docs/">docs</a> <a href="/docs">no slash</a> "#,
        r##"<a href="/docs/#install">anchor</a> <a href="#top" id="top">self</a> "##,
        r#"<a href="/notes/привет/">literal</a> <a href="/notes/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82/">encoded</a> "#,
        r#"<link rel="icon" href="/favicon.ico"> <img src="/favicon.ico" srcset="/favicon.ico 2x"> "#,
        r#"<a href="https://example.com/missing">external</a> <a href="mailto:a@example.com">mail</a> "#,
        r#"<a href="/docs/?page=2">query</a> <a>no href</a> {{ content }}"#,
    );
    let site = site_with_layout(layout, &[("static/favicon.ico", "icon")]);
    site.build().unwrap();
}

/// On Unix `\` is an ordinary file name character, so `a\b.txt` is one file at the top level and
/// must not satisfy a link to `/a/b.txt`.
#[cfg(unix)]
#[test]
fn backslashes_in_file_names_are_not_separators() {
    let site = site_with_layout(
        r#"<a href="/a/b.txt">nested</a>"#,
        &[("static/a\\b.txt", "")],
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("broken link `/a/b.txt`: nothing is published at `/a/b.txt`"),
        "{error}"
    );

    let site = site_with_layout(
        r#"<a href="/a%5Cb.txt">literal</a>"#,
        &[("static/a\\b.txt", "")],
    );
    site.build().unwrap();
    assert!(site.outputs().contains_key("a\\b.txt"));
    assert!(!site.outputs().contains_key("a/b.txt"));
}

/// Directory names are file names, not URL syntax: relative links inside `a#b/` and `a%20b/`
/// resolve within those directories.
#[test]
fn url_syntax_in_directory_names_is_literal() {
    let page = r##"<img src="image.png"><a href="#top" id="top">top</a>"##;
    let site = site_with_layout(
        "",
        &[
            ("static/a#b/index.html", page),
            ("static/a#b/image.png", ""),
            ("static/a%20b/index.html", page),
            ("static/a%20b/image.png", ""),
        ],
    );
    site.build().unwrap();

    let site = site_with_layout(
        "",
        &[("static/a#b/index.html", r#"<img src="missing.png">"#)],
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("nothing is published at `/a#b/missing.png`"),
        "{error}"
    );
}

#[test]
fn broken_template_links_fail_naming_the_page() {
    let site = site_with_layout(r#"<a href="/blog/">blog</a>"#, &[]);
    let error = site.build().unwrap_err();

    // The layout is shared, so every page reports it.
    assert!(
        error.contains(
            "index.md: broken link `/blog/`: nothing is published at `/blog/` (in index.html)"
        ),
        "{error}"
    );
    assert!(error.contains("(in docs/index.html)"), "{error}");
}

#[test]
fn missing_fragments_fail() {
    let site = site_with_layout(
        r#"{% if page.title == "Home" %}<a href="/docs/#usage">usage</a>{% endif %}"#,
        &[],
    );
    let error = site.build().unwrap_err();

    assert!(
        error.contains(
            "broken link `/docs/#usage`: `/docs/` has no element with id `usage` (in index.html)"
        ),
        "{error}"
    );
    assert_eq!(error.matches("broken link").count(), 1, "{error}");
}

#[test]
fn root_relative_markdown_links_are_checked() {
    let site = site_with_layout(
        "{{ content }}",
        &[(
            "about.md",
            &page("About", "", "[Missing](/missing/) [Docs](/docs/#install)"),
        )],
    );
    let error = site.build().unwrap_err();

    assert!(
        error.contains("about.md: broken link `/missing/`"),
        "{error}"
    );
    assert_eq!(error.matches("broken link").count(), 1, "{error}");
}

#[test]
fn srcset_candidates_are_checked() {
    let site = site_with_layout(
        r#"<img src="/a.png" srcset="/a.png 1x, /a-2x.png 2x">"#,
        &[("a.png", "png")],
    );
    let error = site.build().unwrap_err();
    assert!(error.contains("broken link `/a-2x.png`"), "{error}");
}

#[test]
fn static_html_files_are_checked_too() {
    let site = site_with_layout(
        "",
        &[(
            "static/404.html",
            r#"<a href="/">home</a> <a href="/gone/">gone</a>"#,
        )],
    );
    let error = site.build().unwrap_err();

    assert!(error.contains("broken link `/gone/`"), "{error}");
    assert!(error.contains("(in 404.html)"), "{error}");
    assert!(
        error.contains(&format!(
            "static{}404.html: broken link",
            std::path::MAIN_SEPARATOR
        )),
        "{error}"
    );
}
