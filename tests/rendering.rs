//! Pages rendered through directory-local layouts by a real Maudit build.

use {
    sagys::{build_site, default_build_options},
    std::{fs, path::Path},
    tempfile::TempDir,
};

struct Site {
    root: TempDir,
}

impl Site {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = TempDir::new().unwrap();
        for (path, text) in files {
            let path = root.path().join("content").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self { root }
    }

    fn build(&self) -> Result<(), String> {
        let mut options = default_build_options();
        options.output_dir = self.root.path().join("dist");
        options.static_dir = self.root.path().join("static");
        options.cache_dir = self.root.path().join("cache");
        build_site(&self.root.path().join("content"), options).map_err(|error| error.to_string())
    }

    fn output(&self, path: &str) -> String {
        fs::read_to_string(self.root.path().join("dist").join(path)).unwrap()
    }

    fn has_output(&self, path: &str) -> bool {
        self.root.path().join("dist").join(path).exists()
    }
}

fn page(title: &str, extra_frontmatter: &str, body: &str) -> String {
    format!("+++\ntitle \"{title}\"\n{extra_frontmatter}\n+++\n{body}\n")
}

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
