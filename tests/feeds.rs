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
    assert_eq!(channel.items()[1].description(), Some("First & oldest"));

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
    assert!(
        atom.contains("<summary>First &amp; oldest</summary>"),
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
