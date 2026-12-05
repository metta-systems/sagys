//! Citations: `[@key]` in Markdown cites an entry of the site's BibLaTeX files, and the layout
//! lists the page's cited entries from `page.references`.

mod common;

use common::{Site, page};

const CONFIG: &str = "site { title \"Site\"; }\nbibliography { files \"references.bib\"; }";
const LAYOUT: &str = r#"{{ content }}{% if page.references %}<ol>{% for reference in page.references %}<li id="{{ reference.id }}">{{ reference.label }} {{ reference.html }}</li>{% endfor %}</ol>{% endif %}"#;
const REFERENCES: &str = r"
@article{clark85,
  title = {The Structuring of Systems Using Upcalls},
  author = {Clark, David D.},
  journal = {ACM SIGOPS Operating Systems Review},
  year = {1985},
}
@book{knuth84,
  title = {The TeXbook},
  author = {Knuth, Donald E.},
  publisher = {Addison-Wesley},
  year = {1984},
}
";

fn site(post: &str) -> Site {
    let site = Site::new(&[
        ("site.kdl", CONFIG),
        ("_layout.html", LAYOUT),
        ("index.md", &page("Home", "", "No citations.")),
        ("post.md", &page("Post", "", post)),
    ]);
    site.write("references.bib", REFERENCES);
    site
}

#[test]
fn pages_list_the_entries_they_cite() {
    let site = site("Upcalls [@clark85].\n\nMore [@knuth84; @clark85].");
    site.build().unwrap();

    let post = site.output("post/index.html");
    assert!(
        post.starts_with(
            "<p>Upcalls <span class=\"citation\"><a href=\"#ref-clark85\">[1]</a></span>.</p>"
        ),
        "{post}"
    );
    assert!(
        post.contains("<ol><li id=\"ref-clark85\">[1] D. D. Clark, “The Structuring of Systems Using Upcalls,” <em>ACM SIGOPS Operating Systems Review</em>, 1985.</li><li id=\"ref-knuth84\">[2] D. E. Knuth"),
        "{post}"
    );
    assert_eq!(site.output("index.html"), "<p>No citations.</p>\n");
}

#[test]
fn excerpts_link_citations_into_their_page() {
    let site = site("Upcalls [@clark85].\n\nMore text.");
    site.write(
        "content/_list.html",
        "{% for child in children %}{{ child.summary }}{% endfor %}",
    );
    site.write(
        "content/index.md",
        &page("Home", "layout \"_list.html\"", "No citations."),
    );
    site.build().unwrap();

    let home = site.output("index.html");
    assert!(
        home.contains("<a href=\"/post/#ref-clark85\">[1]</a>"),
        "{home}"
    );
}

#[test]
fn unknown_keys_fail_the_build() {
    let site = site("Nobody [@nobody].");
    let error = site.build().unwrap_err();
    assert!(
        error.contains("no bibliography entry has the citation key `nobody`"),
        "{error}"
    );
}

#[test]
fn broken_bibliographies_fail_the_build() {
    let site = site("Fine.");
    site.write("references.bib", "@article{broken,\n  title = {unclosed\n");
    let error = site.build().unwrap_err();
    assert!(error.contains("references.bib:"), "{error}");
}
