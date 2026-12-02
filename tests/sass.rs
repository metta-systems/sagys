//! Sass stylesheets, compiled to CSS when the site is published.

mod common;

use common::{Site, page};

#[test]
fn product_and_static_stylesheets_compile_and_link() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"<link rel="stylesheet" href="{{ asset("/site.css") }}">"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("_theme.scss", "$ink: #222;"),
        (
            "products/metta/_layout.html",
            r#"<link rel="stylesheet" href="{{ asset("style.css") }}">"#,
        ),
        ("products/metta/index.md", &page("Metta", "", "")),
        (
            "products/metta/style.scss",
            "@use \"theme\";\nbody { color: theme.$ink; .note { margin: 0; } }",
        ),
        ("static/_reset.scss", "* { box-sizing: border-box; }"),
        (
            "static/site.scss",
            "@use \"reset\";\nmain { padding: 1rem; }",
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("products/metta/style.css"),
        "body{color:#222}body .note{margin:0}"
    );
    assert_eq!(
        site.output("site.css"),
        "*{box-sizing:border-box}main{padding:1rem}"
    );
    assert_eq!(
        site.output("products/metta/index.html"),
        r#"<link rel="stylesheet" href="/products/metta/style.css">"#
    );
    for private in [
        "products/metta/style.scss",
        "_theme.scss",
        "_theme.css",
        "_reset.css",
        "site.scss",
    ] {
        assert!(!site.has_output(private), "{private}");
    }
}

#[test]
fn sass_errors_fail_before_building() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("style.scss", "body { color: $nowhere; }"),
    ]);
    let error = site.build().unwrap_err();
    assert!(error.contains("style.scss: cannot compile Sass"), "{error}");
    assert!(error.contains("Undefined variable"), "{error}");
    assert!(!site.has_output(""), "nothing was built");
}

#[test]
fn a_stylesheet_and_its_compiled_name_collide() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("style.scss", "body { margin: 0; }"),
        ("style.css", "body{}"),
    ]);
    let error = site.build().unwrap_err();
    assert!(error.contains("`style.css` is produced by both"), "{error}");
}
