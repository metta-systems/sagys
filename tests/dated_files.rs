//! Journal entries named `YYYY-MM-DD-slug.md`: the prefix supplies the date, not the URL.

mod common;

use common::{Site, page};

const JOURNAL: &str = "site { title \"Site\"; }\ncollection \"journal\" { path \"journal\"; }";

#[test]
fn file_name_dates_order_collections_and_leave_urls_clean() {
    let site = Site::new(&[
        ("site.kdl", JOURNAL),
        (
            "_layout.html",
            r#"{% for entry in collection("journal") %}{{ entry.url }}@{{ entry.date[:10] }} {% endfor %}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("journal/index.md", &page("Journal", "", "")),
        (
            "journal/2009-12-30-to-remain-the-webs-weavers.md",
            &page("Webs", "", ""),
        ),
        ("journal/2024-11-08-jtag.md", &page("JTAG", "", "")),
        (
            "journal/2025-01-23-prototyping.md",
            &page("Prototyping", "slug \"prototyping-in-rust\"", ""),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "/journal/prototyping-in-rust/@2025-01-23 /journal/jtag/@2024-11-08 /journal/to-remain-the-webs-weavers/@2009-12-30 "
    );
    assert!(site.has_output("journal/jtag/index.html"));
    assert!(!site.has_output("journal/2024-11-08-jtag/index.html"));
}

#[test]
fn a_dated_and_an_undated_file_with_the_same_name_collide() {
    let site = Site::new(&[
        ("site.kdl", JOURNAL),
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("journal/2024-11-08-jtag.md", &page("JTAG", "", "")),
        (
            "journal/jtag.md",
            &page("JTAG again", "date \"2024-11-09\"", ""),
        ),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`journal/jtag/index.html` is produced by both"),
        "{error}"
    );
}

#[test]
fn mismatched_dates_fail_the_build() {
    let site = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        (
            "notes/2024-11-08-idea.md",
            &page("Idea", "date \"2024-12-08\"", ""),
        ),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains(
            "2024-11-08-idea.md: the file name date 2024-11-08 does not match `date` 2024-12-08"
        ),
        "{error}"
    );
}
