//! RSS and Atom feeds of collections.

mod common;

use common::{Site, page};

fn blog(config: &str) -> Site {
    Site::new(&[
        ("site.kdl", config),
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("blog/index.md", &page("Blog", "", "")),
        (
            "blog/old.md",
            &page(
                "Old",
                "date \"2026-01-01\"\ndescription \"First & oldest\"",
                "",
            ),
        ),
        (
            "blog/привет.md",
            &page("Hello", "date \"2026-02-01\"\nupdated \"2026-03-01\"", ""),
        ),
        (
            "blog/soon.md",
            &page("Soon", "date \"2026-04-01\"\ndraft #true", ""),
        ),
    ])
}

const FEEDS: &str = r#"site { title "Site"; base-url "https://example.com/sub/"; }
collection "blog" { path "blog"; sort "date-asc"; rss "blog/rss.xml"; atom "blog/atom.xml"; }"#;

#[test]
fn feeds_list_published_posts_newest_first_with_absolute_urls() {
    let site = blog(FEEDS);
    site.build().unwrap();

    let rss = site.output("blog/rss.xml");
    let channel = rss::Channel::read_from(rss.as_bytes()).unwrap();
    assert_eq!(channel.link(), "https://example.com/sub/blog/");
    let links: Vec<_> = channel
        .items()
        .iter()
        .map(|item| item.link().unwrap())
        .collect();
    // Newest first even though the collection itself sorts oldest first; drafts are left out.
    assert_eq!(
        links,
        [
            "https://example.com/sub/blog/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82/",
            "https://example.com/sub/blog/old/",
        ]
    );

    let atom = site.output("blog/atom.xml");
    assert!(
        atom.contains(r#"<link href="https://example.com/sub/blog/atom.xml" rel="self""#),
        "{atom}"
    );
    assert!(
        atom.contains(
            "<updated>2026-03-01T00:00:00Z</updated>\n  <author><name>Site</name></author>"
        ),
        "{atom}"
    );
    assert!(!atom.contains("Soon"), "{atom}");
}

#[test]
fn templates_link_feeds_through_site_feeds() {
    let site = blog(
        r#"site { title "Site"; base-url "https://example.com/sub/"; }
collection "blog" { path "blog"; rss "blog/rss.xml"; }"#,
    );
    site.write(
        "content/_layout.html",
        r#"<link rel="alternate" href="{{ site.feeds.blog.rss }}">{% if site.feeds.blog.atom %}atom{% else %}no atom{% endif %}"#,
    );
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        r#"<link rel="alternate" href="/sub/blog/rss.xml">no atom"#
    );
}

#[test]
fn feeds_need_a_base_url() {
    let site = blog(
        "site { title \"Site\"; }\ncollection \"blog\" {\n    path \"blog\"\n    rss \"blog/rss.xml\"\n}",
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("site.kdl:4:5: feeds need absolute URLs: set `base-url`"),
        "{error}"
    );
}

#[test]
fn feeds_collide_with_other_outputs() {
    let site = blog(FEEDS);
    site.write("content/blog/rss.xml", "<rss/>");
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`blog/rss.xml` is produced by both"),
        "{error}"
    );
    assert!(error.contains("site.kdl"), "{error}");
}

#[test]
fn feeds_carry_excerpts_with_absolute_links_and_file_name_dates() {
    let site = Site::new(&[
        ("site.kdl", FEEDS),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "")),
        ("blog/index.md", &page("Blog", "", "")),
        (
            "blog/2026-05-01-marked.md",
            &page(
                "Marked",
                "",
                "Teaser with a [link](/blog/index.md) and a note[^1].\n\nStill teaser.\n\n<!-- more -->\n\nHidden rest.\n\n[^1]: The note.",
            ),
        ),
        (
            "blog/2026-04-01-plain.md",
            &page("Plain", "", "First paragraph.\n\nSecond paragraph."),
        ),
        (
            "blog/2026-03-01-short.md",
            &page("Short", "", "Only one paragraph."),
        ),
    ]);
    site.build().unwrap();

    let rss = site.output("blog/rss.xml");
    let channel = rss::Channel::read_from(rss.as_bytes()).unwrap();
    let items = channel.items();
    let titles: Vec<_> = items.iter().map(|item| item.title().unwrap()).collect();
    assert_eq!(
        titles,
        ["Marked", "Plain", "Short"],
        "dates come from the file names"
    );
    assert_eq!(items[0].pub_date(), Some("Fri, 01 May 2026 00:00:00 +0000"));

    let marked = items[0].description().unwrap();
    assert!(marked.contains("Still teaser."), "{marked}");
    assert!(!marked.contains("Hidden rest"), "{marked}");
    assert!(
        marked.contains(r#"href="https://example.com/sub/blog/""#),
        "{marked}"
    );
    assert!(
        marked.contains(r#"href="https://example.com/sub/blog/marked/#"#),
        "footnote links point into the post: {marked}"
    );
    // The rss crate trims the trailing newline.
    assert_eq!(items[1].description(), Some("<p>First paragraph.</p>"));
    assert_eq!(items[2].description(), Some("<p>Only one paragraph.</p>"));

    let atom = site.output("blog/atom.xml");
    assert_eq!(atom.matches("<summary type=\"html\">").count(), 2, "{atom}");
    assert_eq!(atom.matches("<content type=\"html\">").count(), 1, "{atom}");

    // The anchor that "read more" links jump to.
    assert!(
        site.output("blog/plain/index.html")
            .contains("<p>First paragraph.</p>\n<span id=\"continue-reading\"></span>"),
    );
}
