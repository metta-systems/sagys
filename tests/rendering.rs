//! Pages rendered through directory-local layouts by a real Maudit build.

mod common;

use {
    common::{Site, page},
    std::path::Path,
};

#[test]
fn pages_render_through_their_nearest_or_chosen_layout() {
    let site = Site::new(&[
        (
            "_layout.html",
            "site|{{ page.title }}|{{ page.url }}|{{ content }}",
        ),
        (
            "products/metta/_base.html",
            "metta[{% block body %}{% endblock %}]",
        ),
        (
            "products/metta/_layout.html",
            r#"{% extends "products/metta/_base.html" %}{% block body %}doc|{{ page.title }}|{{ content }}{% endblock %}"#,
        ),
        (
            "products/metta/_landing.html",
            "landing|{{ page.title }}|{{ page.extra.logo }}|{{ page.description }}",
        ),
        ("index.md", &page("Home", "", "Hello")),
        (
            "products/metta/index.md",
            &page(
                "Metta",
                "layout \"_landing.html\"\nextra logo=\"logo.svg\"",
                "",
            ),
        ),
        (
            "products/metta/architecture/scheduling.md",
            &page("Scheduling", "", "*Fair*"),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "site|Home|/|<p>Hello</p>\n");
    assert_eq!(
        site.output("products/metta/index.html"),
        "landing|Metta|logo.svg|"
    );
    assert_eq!(
        site.output("products/metta/architecture/scheduling/index.html"),
        "metta[doc|Scheduling|<p><em>Fair</em></p>\n]"
    );
    assert!(!site.has_output("_layout.html"));
    assert!(!site.has_output("products/metta/_landing.html"));
}

/// `page.source` uses `/` on every platform, so templates can compare and split it portably; CI
/// runs this on Windows, where the native separator is `\`.
#[test]
fn page_source_is_slash_separated() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.source }}"),
        ("index.md", &page("Home", "", "")),
        ("blog/2024/post.md", &page("Post", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "index.md");
    assert_eq!(
        site.output("blog/2024/post/index.html"),
        "blog/2024/post.md"
    );
}

#[test]
fn metadata_is_escaped_but_content_is_not() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}|{{ content }}"),
        (
            "index.md",
            &page(r#"<a href='x' title=\"y\">&"#, "", "<b>trusted</b>"),
        ),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "&lt;a href=&#39;x&#39; title=&quot;y&quot;&gt;&amp;|<p><b>trusted</b></p>\n"
    );
}

#[test]
fn undefined_template_values_fail_the_build() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.subtitle }}"),
        ("blog/post.md", &page("Post", "", "")),
    ]);
    let error = site.build().unwrap_err();

    assert!(
        error.contains(&format!("blog{}post.md", std::path::MAIN_SEPARATOR)),
        "{error}"
    );
    assert!(error.contains("undefined"), "{error}");
}

#[test]
fn template_errors_of_every_page_are_reported_together() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("a/_layout.html", "{{ page.subtitle }}"),
        ("a/one.md", &page("One", "", "")),
        ("b/_layout.html", "{{ page.tagline }}"),
        ("b/two.md", &page("Two", "", "")),
    ]);
    let error = site.build().unwrap_err();

    let separator = std::path::MAIN_SEPARATOR;
    for (page, value) in [
        ("a{separator}one.md", "subtitle"),
        ("b{separator}two.md", "tagline"),
    ] {
        let page = page.replace("{separator}", &separator.to_string());
        assert!(error.contains(&page), "{page}\n{error}");
        assert!(error.contains(value), "{value}\n{error}");
    }
    assert!(error.contains("dist is unchanged"), "{error}");
    assert!(!site.has_output("index.html"), "{error}");
}

#[test]
fn an_error_shared_by_many_pages_is_reported_once() {
    let mut files = vec![
        ("_layout.html".to_owned(), "{{ page.subtitle }}".to_owned()),
        ("index.md".to_owned(), page("Home", "", "")),
        (
            "other/_layout.html".to_owned(),
            "{{ page.tagline }}".to_owned(),
        ),
        ("other/page.md".to_owned(), page("Other", "", "")),
    ];
    for number in 1..=6 {
        files.push((format!("notes/{number}.md"), page("Note", "", "")));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(path, contents)| (path.as_str(), contents.as_str()))
        .collect();
    let site = Site::new(&files);
    let error = site.build().unwrap_err();

    let separator = std::path::MAIN_SEPARATOR;
    assert_eq!(error.matches("In 7 pages (").count(), 1, "{error}");
    assert!(error.contains(" and 4 more): undefined value"), "{error}");
    for number in 1..=6 {
        let alone = format!("notes{separator}{number}.md: ");
        assert!(!error.contains(&alone), "{error}");
    }
    // A page with an error of its own is reported as before.
    assert!(
        error.contains(&format!("other{separator}page.md: ")),
        "{error}"
    );
}

#[test]
fn errors_on_term_pages_name_the_term() {
    let site = Site::new(&[
        ("site.kdl", "site { title \"Site\"; }\ntaxonomy \"tags\""),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "tags \"rust\" \"kdl\"", "")),
        ("tags/_list.html", "tags"),
        ("tags/_term.html", "{{ term.missing.field }}"),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("In 2 pages ("), "{error}");
    assert!(error.contains("_term.html (term `kdl`)"), "{error}");
    assert!(error.contains("_term.html (term `rust`)"), "{error}");
}

#[test]
fn errors_inside_included_templates_name_the_cause() {
    let site = Site::new(&[
        (
            "_layout.html",
            "{% include \"_header.html\" %}{{ content }}",
        ),
        (
            "_header.html",
            "<header>\n{% include \"_nav.html\" %}</header>",
        ),
        ("_nav.html", "<nav>\n{{ page.menu }}</nav>"),
        ("index.md", &page("Home", "", "")),
        (
            "broken/_layout.html",
            "{% include \"/broken/_footer.html\" %}",
        ),
        ("broken/_footer.html", "<footer>\n{% if %}</footer>"),
        ("broken/page.md", &page("Broken", "", "")),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("_header.html"), "{error}");
    assert!(error.contains("menu"), "{error}");
    assert!(error.contains("_nav.html:2"), "{error}");
    assert!(error.contains("_footer.html:2"), "{error}");
    assert!(error.contains("syntax error"), "{error}");
}

#[test]
fn layout_problems_are_reported_before_building() {
    let site = Site::new(&[
        ("_layout.html", "line one\n{% if %}"),
        ("index.md", &page("Home", "", "")),
        (
            "notes/index.md",
            &page("Notes", "layout \"_missing.html\"", ""),
        ),
    ]);
    let error = site.build().unwrap_err();

    assert!(error.contains("(in _layout.html:2)"), "{error}");
    assert!(
        error.contains("layout `_missing.html` does not exist"),
        "{error}"
    );
    assert!(!Path::new(&site.root.path().join("dist")).exists());
}

#[test]
fn catalog_lists_child_products_in_order() {
    let catalog = r#"{{ page.title }}:{% for product in children %}[{{ product.title }} {{ product.url }} {{ product.description }}]{% endfor %}"#;
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("products/_catalog.html", catalog),
        (
            "products/index.md",
            &page("Products", "layout \"_catalog.html\"", ""),
        ),
        (
            "products/metta/index.md",
            &page("Metta", "weight 1\ndescription \"OS\"", ""),
        ),
        ("products/metta/scheduling.md", &page("Scheduling", "", "")),
        ("products/alpha/index.md", &page("Alpha", "weight 2", "")),
        ("products/beta/index.md", &page("Beta", "draft #true", "")),
        ("products/gamma/index.md", &page("Gamma", "", "")),
    ]);
    site.build().unwrap();

    // Weighted first, then by title; drafts and grandchildren are not listed.
    assert_eq!(
        site.output("products/index.html"),
        "Products:[Metta /products/metta/ OS][Alpha /products/alpha/ ][Gamma /products/gamma/ ]"
    );
    assert!(!site.has_output("products/beta/index.html"));
}

#[test]
fn templates_see_ancestors_parent_and_siblings() {
    let layout = r#"{% for crumb in ancestors %}{{ crumb.title }}/{% endfor %}{{ page.title }} up={{ parent.title if parent else "-" }} next={% for other in siblings %}{{ other.title }},{% endfor %}"#;
    let site = Site::new(&[
        ("_layout.html", layout),
        ("index.md", &page("Home", "", "")),
        ("docs/index.md", &page("Docs", "", "")),
        ("docs/install.md", &page("Install", "weight 1", "")),
        ("docs/usage.md", &page("Usage", "weight 2", "")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "Home up=- next=");
    assert_eq!(
        site.output("docs/install/index.html"),
        "Home/Docs/Install up=Docs next=Usage,"
    );
}

#[test]
fn slugs_change_urls_and_collisions_are_reported() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.url }}"),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "slug \"about-me\"", "")),
    ]);
    site.build().unwrap();
    assert_eq!(site.output("about-me/index.html"), "/about-me/");
    assert!(!site.has_output("about/index.html"));

    let colliding = Site::new(&[
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
        ("about.md", &page("About", "slug \"team\"", "")),
        ("team.md", &page("Team", "", "")),
    ]);
    let error = colliding.build().unwrap_err();
    assert!(
        error.contains("`team/index.html` is produced by both"),
        "{error}"
    );
}

#[test]
fn templates_see_the_site_configuration() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site {\n    title \"My website\"\n    base-url \"https://example.com/\"\n    extra author=\"Ada\"\n}",
        ),
        (
            "_layout.html",
            "{{ page.title }} | {{ site.title }} | {{ site.base_url }}{{ page.url }} | {{ site.extra.author }} | {{ site.description }}",
        ),
        ("index.md", &page("Home", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(
        site.output("index.html"),
        "Home | My website | https://example.com/ | Ada | "
    );
}

#[test]
fn configuration_errors_point_into_site_kdl() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site {\n    title \"Site\"\n    colour \"red\"\n}",
        ),
        ("_layout.html", ""),
        ("index.md", &page("Home", "", "")),
    ]);
    let error = site.build().unwrap_err();
    assert!(
        error.contains("site.kdl:3:5: `colour` is not a known field"),
        "{error}"
    );

    let missing = Site::new(&[("_layout.html", ""), ("index.md", &page("Home", "", ""))]);
    std::fs::remove_file(missing.root.path().join("site.kdl")).unwrap();
    let error = missing.build().unwrap_err();
    assert!(error.contains("site.kdl"), "{error}");
}

/// Page URLs stay literal (decided in section 15 of the plan); only RSS and sitemap URLs will be
/// percent-encoded.
#[test]
fn non_ascii_page_urls_stay_literal() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.url }}"),
        ("index.md", &page("Home", "", "")),
        ("notes/привет.md", &page("Hello", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("notes/привет/index.html"), "/notes/привет/");
}

#[test]
fn page_summaries_are_excerpts_for_listings() {
    let site = Site::new(&[
        (
            "site.kdl",
            "site { title \"Site\"; }\ncollection \"blog\" { path \"blog\"; }",
        ),
        ("_layout.html", "{{ content }}"),
        (
            "blog/_list.html",
            "{% for post in collection(\"blog\") %}[{{ post.title }}: {% if post.summary %}{{ post.summary }}<a href=\"{{ post.url }}#continue-reading\">more</a>{% else %}none{% endif %}]{% endfor %}",
        ),
        ("blog/index.md", &page("Blog", "layout \"_list.html\"", "")),
        (
            "blog/2026-01-02-noted.md",
            &page("Noted", "", "A claim[^1].\n\nMore.\n\n[^1]: Source."),
        ),
        ("blog/2026-01-01-short.md", &page("Short", "", "Just this.")),
    ]);
    site.build().unwrap();

    let listing = site.output("blog/index.html");
    assert!(listing.starts_with("[Noted: <p>A claim<sup"), "{listing}");
    assert!(
        listing.contains(r##"href="/blog/noted/#"##),
        "footnote links in summaries point into the post: {listing}"
    );
    assert!(!listing.contains("More."), "{listing}");
    assert!(listing.ends_with("[Short: none]"), "{listing}");
}

#[test]
fn layouts_can_render_a_table_of_contents() {
    let site = Site::new(&[
        (
            "_layout.html",
            concat!(
                "{% if page.toc %}<nav>{% for h in page.toc %}<a href=\"{{ h.permalink }}\">{{ h.title }}</a>",
                "{% for sub in h.children %}[<a href=\"{{ sub.permalink }}\">{{ sub.level }}:{{ sub.title }}</a>]{% endfor %}",
                "{% endfor %}</nav>{% endif %}{{ content }}"
            ),
        ),
        ("index.md", &page("Home", "", "No headings here.")),
        (
            "docs/guide.md",
            &page(
                "Guide",
                "",
                "## Install\n\nText.\n\n### From *source*\n\nMore.\n\n## Use",
            ),
        ),
    ]);
    site.build().unwrap();

    let guide = site.output("docs/guide/index.html");
    assert!(
        guide.starts_with(concat!(
            r#"<nav><a href="/docs/guide/#install">Install</a>"#,
            r#"[<a href="/docs/guide/#from-source">3:From source</a>]"#,
            r#"<a href="/docs/guide/#use">Use</a></nav>"#,
        )),
        "{guide}"
    );
    assert!(
        !site.output("index.html").contains("<nav>"),
        "an empty toc is falsy"
    );
}
