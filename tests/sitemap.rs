//! `sitemap.xml`, generated whenever `base-url` is set.

mod common;

use common::{Site, page};

fn site(config: &str) -> Site {
    Site::new(&[
        ("site.kdl", config),
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "aliases \"/team/\"", "")),
        (
            "notes/привет.md",
            &page("Hello", "updated \"2026-03-01\"", ""),
        ),
        ("blog/index.md", &page("Blog", "", "")),
        ("blog/one.md", &page("One", "date \"2026-01-01\"", "")),
        (
            "blog/two.md",
            &page("Two", "date \"2026-01-02\"\nupdated \"2026-02-01\"", ""),
        ),
        ("blog/three.md", &page("Three", "date \"2026-01-03\"", "")),
        (
            "blog/draft.md",
            &page("Draft", "date \"2026-01-04\"\ndraft #true", ""),
        ),
    ])
}

#[test]
fn lists_every_published_page_with_encoded_urls() {
    let site = site(
        "site { title \"Site\"; base-url \"https://example.com/sub/\"; }\ncollection \"blog\" { path \"blog\"; page-size 2; }",
    );
    site.build().unwrap();

    let base = "https://example.com/sub";
    assert_eq!(
        site.output("sitemap.xml"),
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
                "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
                "  <url><loc>{base}/</loc></url>\n",
                "  <url><loc>{base}/about/</loc></url>\n",
                "  <url><loc>{base}/blog/</loc></url>\n",
                "  <url><loc>{base}/blog/one/</loc><lastmod>2026-01-01T00:00:00Z</lastmod></url>\n",
                "  <url><loc>{base}/blog/page/2/</loc></url>\n",
                "  <url><loc>{base}/blog/three/</loc><lastmod>2026-01-03T00:00:00Z</lastmod></url>\n",
                "  <url><loc>{base}/blog/two/</loc><lastmod>2026-02-01T00:00:00Z</lastmod></url>\n",
                "  <url><loc>{base}/notes/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82/</loc><lastmod>2026-03-01T00:00:00Z</lastmod></url>\n",
                "</urlset>\n",
            ),
            base = base
        )
    );
}

#[test]
fn no_base_url_means_no_sitemap() {
    let site = site("site { title \"Site\"; }");
    site.build().unwrap();
    assert!(!site.has_output("sitemap.xml"));
}

#[test]
fn a_static_sitemap_collides_with_the_generated_one() {
    let site = site("site { title \"Site\"; base-url \"https://example.com/\"; }");
    site.write("static/sitemap.xml", "<urlset/>");
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`sitemap.xml` is produced by both"),
        "{error}"
    );
}
