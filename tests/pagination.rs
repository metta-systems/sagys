//! Pagination of collections on their section page: `/blog/`, `/blog/page/2/`, …

mod common;

use common::{Site, page};

const LAYOUT: &str = concat!(
    "{{ page.url }}|",
    "{% if paginator %}{{ paginator.number }}/{{ paginator.total_pages }} of {{ paginator.total_items }}:",
    "{% for post in paginator.items %}{{ post.title }},{% endfor %}",
    "|prev={{ paginator.previous_url }}|next={{ paginator.next_url }}",
    "|{% for numbered in paginator.pages %}<a href=\"{{ numbered.url }}\">{{ numbered.number }}</a>{% endfor %}",
    "{% else %}no paginator{% endif %}",
);

fn blog(config: &str, posts: usize) -> Site {
    let mut files = vec![
        ("site.kdl".to_owned(), config.to_owned()),
        ("_layout.html".to_owned(), LAYOUT.to_owned()),
        ("index.md".to_owned(), page("Home", "", "")),
        ("blog/index.md".to_owned(), page("Blog", "", "")),
    ];
    for day in 1..=posts {
        files.push((
            format!("blog/post-{day}.md"),
            page(
                &format!("Post {day}"),
                &format!("date \"2026-01-{day:02}\""),
                "",
            ),
        ));
    }
    let borrowed: Vec<_> = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    Site::new(&borrowed)
}

const PAGED: &str = "site { title \"Site\"; }\ncollection \"blog\" { path \"blog\"; page-size 2; }";

#[test]
fn collections_are_split_into_numbered_pages() {
    let site = blog(PAGED, 5);
    site.build().unwrap();

    let numbers =
        r#"<a href="/blog/">1</a><a href="/blog/page/2/">2</a><a href="/blog/page/3/">3</a>"#;
    assert_eq!(
        site.output("blog/index.html"),
        format!("/blog/|1/3 of 5:Post 5,Post 4,|prev=|next=/blog/page/2/|{numbers}")
    );
    assert_eq!(
        site.output("blog/page/2/index.html"),
        format!("/blog/page/2/|2/3 of 5:Post 3,Post 2,|prev=/blog/|next=/blog/page/3/|{numbers}")
    );
    assert_eq!(
        site.output("blog/page/3/index.html"),
        format!("/blog/page/3/|3/3 of 5:Post 1,|prev=/blog/page/2/|next=|{numbers}")
    );
    assert!(!site.has_output("blog/page/1/index.html"));
    assert!(!site.has_output("blog/page/4/index.html"));
    assert_eq!(
        site.output("blog/post-1/index.html"),
        "/blog/post-1/|no paginator"
    );
}

#[test]
fn without_page_size_everything_is_one_page() {
    let site = blog(
        "site { title \"Site\"; }\ncollection \"blog\" { path \"blog\"; }",
        3,
    );
    site.build().unwrap();

    assert_eq!(
        site.output("blog/index.html"),
        r#"/blog/|1/1 of 3:Post 3,Post 2,Post 1,|prev=|next=|<a href="/blog/">1</a>"#
    );
    assert!(!site.has_output("blog/page/2/index.html"));
}

#[test]
fn an_empty_collection_still_has_its_first_page() {
    let site = blog(PAGED, 0);
    site.build().unwrap();
    assert_eq!(
        site.output("blog/index.html"),
        r#"/blog/|1/1 of 0:|prev=|next=|<a href="/blog/">1</a>"#
    );
}

#[test]
fn paginator_urls_carry_the_base_path_and_slug() {
    let site = blog(
        "site { title \"Site\"; base-url \"https://example.com/sub/\"; }\ncollection \"blog\" { path \"blog\"; page-size 2; }",
        3,
    );
    site.write("content/blog/index.md", &page("Blog", "slug \"news\"", ""));
    site.build().unwrap();

    let second = site.output("news/page/2/index.html");
    assert!(
        second.starts_with("/sub/news/page/2/|2/2 of 3:Post 1,|prev=/sub/news/|next=|"),
        "{second}"
    );
}

#[test]
fn later_pages_collide_with_content_at_the_same_path() {
    let site = blog(PAGED, 3);
    site.write(
        "content/blog/page/2.md",
        &page("Clash", "date \"2026-02-01\"", ""),
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("`blog/page/2/index.html` is produced by both"),
        "{error}"
    );
}
