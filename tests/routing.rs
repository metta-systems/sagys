//! Where pages are written: every Markdown file at any depth becomes `…/index.html`, path
//! characters stay literal, and each build replaces the previous output completely.

mod common;

use {
    common::{Site, page},
    std::collections::BTreeSet,
};

fn html_outputs(site: &Site) -> BTreeSet<String> {
    site.outputs()
        .into_keys()
        .filter(|output| output.ends_with(".html"))
        .collect()
}

#[test]
fn pages_at_any_depth_become_index_files() {
    let mut files = vec![("_layout.html", "{{ page.source }}".to_owned())];
    for source in [
        "index.md",
        "blog/index.md",
        "blog/hello.md",
        "products/metta/index.md",
        "products/metta/architecture/scheduling.md",
        "a/b/c/d/e/f/deep.md",
        "blog/_private.md",
    ] {
        files.push((source, page(source, "", "")));
    }
    let files: Vec<_> = files
        .iter()
        .map(|(path, text)| (*path, text.as_str()))
        .collect();
    let site = Site::new(&files);
    site.build().unwrap();

    assert_eq!(
        html_outputs(&site),
        BTreeSet::from(
            [
                "index.html",
                "blog/index.html",
                "blog/hello/index.html",
                "products/metta/index.html",
                "products/metta/architecture/scheduling/index.html",
                "a/b/c/d/e/f/deep/index.html",
            ]
            .map(str::to_owned)
        )
    );
    assert_eq!(
        site.output("products/metta/architecture/scheduling/index.html"),
        "products/metta/architecture/scheduling.md"
    );
}

#[test]
fn unusual_path_characters_stay_literal() {
    let site = Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home", "", "")),
        ("notes/v1.2.md", &page("dotted", "", "")),
        ("notes/[path].md", &page("brackets", "", "")),
        ("notes/привет.md", &page("unicode", "", "")),
    ]);
    site.build().unwrap();

    assert_eq!(site.output("notes/v1.2/index.html"), "dotted");
    assert_eq!(site.output("notes/[path]/index.html"), "brackets");
    assert_eq!(site.output("notes/привет/index.html"), "unicode");
}

#[test]
fn each_build_replaces_the_previous_output() {
    let site = Site::new(&[
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "old")),
        ("gone.md", &page("Gone", "", "x")),
    ]);
    site.build().unwrap();
    assert!(site.has_output("gone/index.html"));

    std::fs::remove_file(site.root.path().join("content/gone.md")).unwrap();
    site.write("content/index.md", &page("Home", "", "new"));
    site.build().unwrap();

    assert_eq!(
        html_outputs(&site),
        BTreeSet::from(["index.html".to_owned()])
    );
    assert_eq!(site.output("index.html"), "<p>new</p>\n");
}
