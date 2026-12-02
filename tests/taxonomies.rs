//! Taxonomy pages: `/tags/` and `/tags/<term>/`, rendered with templates in `content/tags/`.

mod common;

use common::{Site, page};

const TAGS: &str = "site { title \"Site\"; base-url \"https://example.com/\"; }\ntaxonomy \"tags\"";

fn tagged_site(config: &str) -> Site {
    Site::new(&[
        ("site.kdl", config),
        (
            "_layout.html",
            r#"{{ page.title }}{% if term %} (term){% endif %}|{% for tag in page.tags %}<a href="{{ term_url("tags", tag) }}">{{ tag }}</a>{% endfor %}"#,
        ),
        (
            "tags/_list.html",
            r#"{{ page.title }} at {{ page.url }}:{% for term in taxonomy.terms %} <a href="{{ term.url }}">{{ term.name }}</a>({{ term.count }}){% endfor %}"#,
        ),
        (
            "tags/_term.html",
            r#"{{ page.title }} in {{ taxonomy.name }} at {{ page.url }}:{% for tagged in term.pages %} {{ tagged.title }}{% endfor %}"#,
        ),
        ("index.md", &page("Home", "tags \"meta\"", "")),
        (
            "journal/2024-01-01-old.md",
            &page("Old", "tags \"rust\" \"osdev\"", ""),
        ),
        (
            "journal/2025-01-01-new.md",
            &page("New", "tags \"rust\"", ""),
        ),
        (
            "journal/2025-06-01-draft.md",
            &page("Draft", "tags \"secret\"\ndraft #true", ""),
        ),
    ])
}

#[test]
fn list_and_term_pages_are_rendered_from_templates() {
    let site = tagged_site(TAGS);
    site.build().unwrap();

    assert_eq!(
        site.output("tags/index.html"),
        r#"tags at /tags/: <a href="/tags/meta/">meta</a>(1) <a href="/tags/osdev/">osdev</a>(1) <a href="/tags/rust/">rust</a>(2)"#
    );
    assert_eq!(
        site.output("tags/rust/index.html"),
        "rust in tags at /tags/rust/: New Old"
    );
    // Drafts contribute no terms.
    assert!(!site.has_output("tags/secret/index.html"));
    // Content pages link their tags; every page sees `term`, empty outside term pages.
    assert_eq!(
        site.output("journal/old/index.html"),
        r#"Old|<a href="/tags/rust/">rust</a><a href="/tags/osdev/">osdev</a>"#
    );
    let sitemap = site.output("sitemap.xml");
    assert!(
        sitemap.contains("<loc>https://example.com/tags/</loc>"),
        "{sitemap}"
    );
    assert!(
        sitemap.contains("<loc>https://example.com/tags/rust/</loc>"),
        "{sitemap}"
    );
}

#[test]
fn any_page_can_show_a_tag_cloud() {
    let site = tagged_site(TAGS);
    site.write(
        "content/_layout.html",
        r#"{% for term in taxonomy_by_name("tags").terms %}{{ term.name }}={{ term.count }} {% endfor %}"#,
    );
    site.build().unwrap();
    assert_eq!(site.output("index.html"), "meta=1 osdev=1 rust=2 ");
}

#[test]
fn custom_paths_and_the_base_path_apply() {
    let site = tagged_site(
        "site { title \"Site\"; base-url \"https://example.com/sub/\"; }\ntaxonomy \"tags\" { path \"topics\"; }",
    );
    for template in ["_list.html", "_term.html"] {
        let text =
            std::fs::read_to_string(site.root.path().join("content/tags").join(template)).unwrap();
        site.write(&format!("content/topics/{template}"), &text);
    }
    site.build().unwrap();

    assert!(
        site.output("topics/index.html")
            .contains(r#"<a href="/sub/topics/rust/">rust</a>(2)"#)
    );
    assert!(
        site.output("topics/rust/index.html")
            .starts_with("rust in tags at /sub/topics/rust/:")
    );
}

#[test]
fn missing_templates_are_reported_before_building() {
    let site = tagged_site(TAGS);
    std::fs::remove_file(site.root.path().join("content/tags/_term.html")).unwrap();
    let error = site.build().unwrap_err();
    assert!(
        error.contains("_term.html: is needed to render taxonomy `tags` but does not exist"),
        "{error}"
    );
}

#[test]
fn term_pages_collide_with_content_at_the_same_url() {
    let site = tagged_site(TAGS);
    site.write("content/tags/rust.md", &page("Rust", "", ""));
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`tags/rust/index.html` is produced by both"),
        "{error}"
    );
}

#[test]
fn links_to_unknown_terms_fail() {
    let site = tagged_site(TAGS);
    site.write(
        "content/_layout.html",
        r#"{{ term_url("tags", "secret") }}"#,
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`tags` has no published page for term `secret`"),
        "{error}"
    );
}

/// A taxonomy declared in site.kdl is a frontmatter field of its own and a field of every page
/// summary, empty on pages that list no terms.
#[test]
fn declared_taxonomies_are_first_class_fields() {
    let site = tagged_site(&format!("{TAGS}\ntaxonomy \"category\""));
    site.write(
        "content/category/_list.html",
        "{{ taxonomy.terms | length }} categories",
    );
    site.write(
        "content/category/_term.html",
        "{% for entry in term.pages %}{{ entry.title }}:{{ entry.category | join(',') }} {% endfor %}",
    );
    site.write("content/_layout.html", "[{{ page.category | join(',') }}]");
    site.write(
        "content/journal/2025-02-01-quoted.md",
        &page("Quoted", "category \"quote\" \"link\"", ""),
    );
    site.build().unwrap();

    assert_eq!(site.output("category/index.html"), "2 categories");
    assert_eq!(
        site.output("category/quote/index.html"),
        "Quoted:quote,link "
    );
    assert_eq!(site.output("journal/quoted/index.html"), "[quote,link]");
    assert_eq!(site.output("journal/old/index.html"), "[]");
}

#[test]
fn undeclared_taxonomy_fields_are_errors() {
    let site = tagged_site(TAGS);
    site.write(
        "content/journal/2025-02-01-quoted.md",
        &page("Quoted", "category \"quote\"", ""),
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`category` is not a known field; declare it as a taxonomy in site.kdl"),
        "{error}"
    );
}
