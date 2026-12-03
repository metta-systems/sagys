//! The `url`, `page_by_path` and `collection` template helpers.

mod common;

use common::{Site, page};

const BLOG_CONFIG: &str = r#"site { title "Site"; }
collection "blog" { path "blog"; }
collection "changelog" { path "products/metta/changes"; sort "date-asc"; }"#;

fn dated(title: &str, date: &str) -> String {
    page(title, &format!("date \"{date}\""), "")
}

#[test]
fn url_resolves_source_paths_to_page_urls() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ url("/blog/index.md") }} {{ url("about.md") }} {{ url("/products/metta/index.md#install") }} {{ url("/about.md?ref=nav") }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "slug \"about-me\"", "")),
        ("blog/index.md", &page("Blog", "", "")),
        ("products/metta/index.md", &page("Metta", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "/blog/ /about-me/ /products/metta/#install /about-me/?ref=nav"
    );
}

#[test]
fn relative_urls_resolve_from_the_calling_template() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "products/metta/_layout.html",
            r#"{{ url("index.md") }} {{ url("architecture/scheduling.md") }} {{ url("../index.md") }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("products/index.md", &page("Products", "", "")),
        ("products/metta/index.md", &page("Metta", "", "")),
        (
            "products/metta/architecture/scheduling.md",
            &page("Scheduling", "", ""),
        ),
    ]);
    site.build().unwrap();

    // The same layout gives the same URLs on every page it renders.
    let expected = "/products/metta/ /products/metta/architecture/scheduling/ /products/";
    assert_eq!(site.output("products/metta/index.html"), expected);
    assert_eq!(
        site.output("products/metta/architecture/scheduling/index.html"),
        expected
    );
}

#[test]
fn missing_and_draft_pages_fail_the_build() {
    for (reference, culprit) in [
        ("/missing.md", "/missing.md"),
        ("/draft.md", "/draft.md"),
        ("../outside.md", "../outside.md"),
        ("/notes/", "/notes/"),
    ] {
        let site = Site::new(&[
            ("_layout.html", &format!(r#"{{{{ url("{reference}") }}}}"#)),
            ("index.md", &page("Home", "", "")),
            ("draft.md", &page("Draft", "draft #true", "")),
            ("blog/index.md", &page("Blog", "", "")),
        ]);
        let error = site.build().unwrap_err();
        assert!(
            error.contains(&format!(
                "page `{culprit}` (from `_layout.html`) is not a published page"
            )),
            "{reference}: {error}"
        );
        assert!(error.contains("sagys dev --drafts"), "{reference}: {error}");
    }
}

#[test]
fn url_resolves_directories_to_their_index_page() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ url("/") }} {{ url("/blog/") }} {{ url("blog/") }} {{ url("/blog/#latest") }} {{ page_by_path("/blog/").title }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/index.md", &page("Blog", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "/ /blog/ /blog/ /blog/#latest Blog"
    );
}

#[test]
fn url_of_a_file_suggests_asset() {
    for reference in ["/style.css", "/missing.js"] {
        let site = Site::new(&[
            ("_layout.html", &format!(r#"{{{{ url("{reference}") }}}}"#)),
            ("index.md", &page("Home", "", "")),
            ("style.css", "body {}"),
        ]);
        let error = site.build().unwrap_err();
        assert!(
            error.contains(&format!("page `{reference}` (from `_layout.html`)")),
            "{reference}: {error}"
        );
        assert!(error.contains("use `asset()`"), "{reference}: {error}");
    }
}

#[test]
fn page_by_path_returns_a_page_summary() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{% set metta = page_by_path("/products/metta/index.md") %}{{ metta.title }} {{ metta.url }} {{ metta.extra.logo }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        (
            "products/metta/index.md",
            &page("Metta", "extra logo=\"logo.svg\"", ""),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "Metta /products/metta/ logo.svg");
}

#[test]
fn collections_list_dated_pages_in_order() {
    let site = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        (
            "_layout.html",
            r#"{% for post in collection("blog") %}{{ post.title }}@{{ post.date[:10] }} {% endfor %}| {% for change in collection("changelog") %}{{ change.title }} {% endfor %}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/index.md", &page("Blog", "", "")),
        ("blog/first.md", &dated("First", "2026-01-05")),
        ("blog/2026/latest.md", &dated("Latest", "2026-11-30")),
        ("blog/middle.md", &dated("Middle", "2026-06-15T08:00:00Z")),
        (
            "blog/hidden.md",
            &page("Hidden", "date \"2026-12-01\"\ndraft #true", ""),
        ),
        ("products/metta/changes/v1.md", &dated("v1", "2025-01-01")),
        ("products/metta/changes/v2.md", &dated("v2", "2026-01-01")),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "Latest@2026-11-30 Middle@2026-06-15 First@2026-01-05 | v1 v2 "
    );
}

#[test]
fn collection_problems_are_reported() {
    let undated = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("blog/no-date.md", &page("No date", "", "")),
    ]);
    let error = undated.build().unwrap_err();
    assert!(
        error.contains("no-date.md: is in collection `blog` and needs a `date`"),
        "{error}"
    );

    let unknown = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        ("_layout.html", r#"{{ collection("news") }}"#),
        ("index.md", &page("Home", "", "")),
    ]);
    let error = unknown.build().unwrap_err();
    assert!(
        error.contains("collection `news` is not defined in site.kdl (defined: blog, changelog)"),
        "{error}"
    );
}

/// Dates are needed only inside collections: product pages elsewhere build without one, and
/// their `updated` comes from the file's modification time unless set explicitly.
#[test]
fn pages_outside_collections_need_no_date_and_take_updated_from_the_file() {
    use std::{
        fs::File,
        time::{Duration, UNIX_EPOCH},
    };

    let site = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        (
            "_layout.html",
            "date=[{{ page.date }}] updated=[{{ page.updated }}]",
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/post.md", &dated("Post", "2026-01-05")),
        ("products/metta/index.md", &page("Metta", "", "")),
        (
            "products/alpha/index.md",
            &page("Alpha", "updated \"2026-03-04\"", ""),
        ),
    ]);
    let metta_source = site.root.path().join("content/products/metta/index.md");
    let modified = UNIX_EPOCH + Duration::from_secs(1_796_083_200) + Duration::from_millis(250);
    File::options()
        .write(true)
        .open(&metta_source)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    site.build().unwrap();

    assert_eq!(
        site.output("products/metta/index.html"),
        "date=[] updated=[2026-12-01T00:00:00Z]"
    );
    assert_eq!(
        site.output("products/alpha/index.html"),
        "date=[] updated=[2026-03-04T00:00:00Z]"
    );
}

/// A landing page shows a few entries of any collection by slicing it; no extra feature needed.
#[test]
fn any_page_can_show_part_of_a_collection() {
    let site = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        (
            "_layout.html",
            r#"{% for post in collection("blog")[:2] %}{{ post.title }} {% endfor %}| {{ collection("blog") | length }}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/a.md", &dated("A", "2026-01-01")),
        ("blog/b.md", &dated("B", "2026-01-02")),
        ("blog/c.md", &dated("C", "2026-01-03")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "C B | 3");
}

#[test]
fn date_filter_formats_with_strftime() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ page.date | date("%b %d, %Y") }}|{{ page.date | date("%-d. %B %Y") }}|{{ "2024-03-05" | date("%Y/%m/%d") }}"#,
        ),
        ("index.md", &dated("Home", "2024-11-08")),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "Nov 08, 2024|8. November 2024|2024/03/05"
    );
}

#[test]
fn date_filter_rejects_bad_input() {
    for (template, problem) in [
        (
            r#"{{ none | date("%Y") }}"#,
            "the `date` filter needs a date",
        ),
        (
            r#"{{ "soon" | date("%Y") }}"#,
            "cannot read `soon` as a date",
        ),
        (
            r#"{{ page.date | date("%Q") }}"#,
            "`%Q` is not a valid `date` format",
        ),
    ] {
        let site = Site::new(&[
            ("_layout.html", template),
            ("index.md", &dated("Home", "2024-11-08")),
        ]);
        let error = site.build().unwrap_err();
        assert!(error.contains(problem), "{template}: {error}");
    }
}

#[test]
fn slugify_matches_heading_ids() {
    let site = Site::new(&[
        (
            "_layout.html",
            r#"{{ "Ünïcode & Friends: Part 2" | slugify }}={{ page.toc[0].id }}"#,
        ),
        (
            "index.md",
            &page("Home", "", "## Ünïcode & Friends: Part 2\n"),
        ),
    ]);
    site.build().unwrap();

    let output = site.output("index.html");
    let (filtered, heading_id) = output.split_once('=').unwrap();
    assert_eq!(filtered, heading_id);
    assert_eq!(filtered, "unicode-friends-part-2");
}

#[test]
fn pages_have_word_count_and_reading_time() {
    let words = "word ".repeat(401);
    let site = Site::new(&[
        (
            "_layout.html",
            "{{ page.word_count }} {{ page.reading_time }}",
        ),
        ("index.md", &page("Home", "", &words)),
        ("empty.md", &page("Empty", "", "")),
    ]);
    site.build().unwrap();

    // 401 words at 200 a minute round up to 3 minutes.
    assert_eq!(site.output("index.html"), "401 3");
    assert_eq!(site.output("empty/index.html"), "0 0");
}

#[test]
fn previous_and_next_are_chronological_neighbours_in_the_collection() {
    let site = Site::new(&[
        ("site.kdl", BLOG_CONFIG),
        (
            "_layout.html",
            "{% if previous %}{{ previous.title }}{% else %}-{% endif %} < {{ page.title }} > {% if next %}{{ next.title }}{% else %}-{% endif %}",
        ),
        ("index.md", &page("Home", "", "")),
        ("blog/index.md", &page("Blog", "", "")),
        ("blog/old.md", &dated("Old", "2024-01-01")),
        ("blog/middle.md", &dated("Middle", "2024-02-01")),
        ("blog/new.md", &dated("New", "2024-03-01")),
        // The changelog sorts oldest first; its neighbours are chronological all the same.
        ("products/metta/changes/one.md", &dated("One", "2023-01-01")),
        ("products/metta/changes/two.md", &dated("Two", "2023-02-01")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("blog/old/index.html"), "- < Old > Middle");
    assert_eq!(site.output("blog/middle/index.html"), "Old < Middle > New");
    assert_eq!(site.output("blog/new/index.html"), "Middle < New > -");
    assert_eq!(
        site.output("products/metta/changes/one/index.html"),
        "- < One > Two"
    );
    assert_eq!(
        site.output("products/metta/changes/two/index.html"),
        "One < Two > -"
    );
    // Collection index pages and other pages have no neighbours.
    assert_eq!(site.output("blog/index.html"), "- < Blog > -");
    assert_eq!(site.output("index.html"), "- < Home > -");
}

#[test]
fn nested_collections_give_neighbours_from_the_innermost() {
    // Depth, not declaration order, picks the innermost collection.
    let configs = [
        r#"site { title "Site"; }
collection "everything" { path "notes"; }
collection "drafts" { path "notes/drafts"; }"#,
        r#"site { title "Site"; }
collection "drafts" { path "notes/drafts/"; }
collection "everything" { path "notes"; }"#,
    ];
    for config in configs {
        let site = Site::new(&[
            ("site.kdl", config),
            (
                "_layout.html",
                "{% if previous %}{{ previous.title }}{% else %}-{% endif %} < {{ page.title }} > {% if next %}{{ next.title }}{% else %}-{% endif %}",
            ),
            ("index.md", &page("Home", "", "")),
            ("notes/a.md", &dated("A", "2024-01-01")),
            ("notes/drafts/b.md", &dated("B", "2024-02-01")),
            ("notes/c.md", &dated("C", "2024-03-01")),
            ("notes/drafts/d.md", &dated("D", "2024-04-01")),
        ]);
        site.build().unwrap();

        assert_eq!(site.output("notes/a/index.html"), "- < A > B", "{config}");
        assert_eq!(
            site.output("notes/drafts/b/index.html"),
            "- < B > D",
            "{config}"
        );
        assert_eq!(site.output("notes/c/index.html"), "B < C > D", "{config}");
    }
}

#[test]
fn children_of_lists_the_pages_below_any_page() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        (
            "products/_layout.html",
            r#"{% for product in children_of("/products/") %}{{ product.title }}:{% for doc in children_of(product) %} {{ doc.title }}{% endfor %};{% endfor %}"#,
        ),
        ("index.md", &page("Home", "", "")),
        ("products/index.md", &page("Products", "", "")),
        ("products/metta/index.md", &page("Metta", "weight 1", "")),
        ("products/metta/boot.md", &page("Boot", "", "")),
        ("products/metta/kernel.md", &page("Kernel", "", "")),
        ("products/vesper/index.md", &page("Vesper", "weight 2", "")),
        (
            "products/vesper/_layout.html",
            r#"{% for doc in children_of("../metta/index.md") %}{{ doc.title }} {% endfor %}"#,
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("products/index.html"),
        "Metta: Boot Kernel;Vesper:;"
    );
    assert_eq!(site.output("products/vesper/index.html"), "Boot Kernel ");
}
