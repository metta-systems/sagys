//! Staged publishing: the output directory changes only when a whole build succeeds.

mod common;

use {
    common::{Site, page},
    std::fs,
};

fn good_site() -> Site {
    Site::new(&[
        ("_layout.html", "{{ page.title }}"),
        ("index.md", &page("Home v1", "", "")),
        ("old.md", &page("Old", "", "")),
    ])
}

#[test]
fn a_failed_check_leaves_the_previous_output_untouched() {
    let site = good_site();
    site.build().unwrap();

    site.write(
        "content/index.md",
        &page("Home v2", "", "[broken](/nowhere/)"),
    );
    site.write("content/_layout.html", "{{ page.title }} {{ content }}");
    site.write("content/new.md", &page("New", "", ""));
    let error = site.build().unwrap_err();

    assert!(error.contains("broken link `/nowhere/`"), "{error}");
    assert!(error.contains("dist is unchanged"), "{error}");
    assert_eq!(site.output("index.html"), "Home v1");
    assert!(!site.has_output("new/index.html"));
    // The failed build stays available for inspection.
    let staged = fs::read_to_string(site.root.path().join("cache/staging/index.html")).unwrap();
    assert!(staged.starts_with("Home v2"), "{staged}");
}

#[test]
fn a_failed_render_leaves_the_previous_output_untouched() {
    let site = good_site();
    site.build().unwrap();

    site.write("content/_layout.html", "{{ page.subtitle }}");
    let error = site.build().unwrap_err();

    assert!(error.contains("undefined"), "{error}");
    assert!(error.contains("dist is unchanged"), "{error}");
    assert_eq!(site.output("index.html"), "Home v1");
}

#[test]
fn a_successful_build_replaces_the_output_and_removes_stale_pages() {
    let site = good_site();
    site.build().unwrap();

    fs::remove_file(site.root.path().join("content/old.md")).unwrap();
    site.write("content/index.md", &page("Home v2", "", ""));
    site.build().unwrap();

    assert_eq!(site.output("index.html"), "Home v2");
    assert!(!site.has_output("old/index.html"));
    assert!(!site.root.path().join("cache/staging").exists());
}

#[test]
fn recovering_after_a_failure_publishes_normally() {
    let site = good_site();
    site.write("content/_layout.html", "{{ page.title }}{{ content }}");
    site.write("content/index.md", &page("Broken", "", "[x](/nowhere/)"));
    assert!(site.build().is_err());
    assert!(!site.has_output("index.html"), "nothing was published yet");

    site.write("content/index.md", &page("Fixed", "", ""));
    site.build().unwrap();
    assert_eq!(site.output("index.html"), "Fixed");
}

#[test]
fn refuses_output_directories_that_would_destroy_sources() {
    let site = good_site();
    let root = site.root.path();
    for output in [
        root.to_owned(),
        root.join("content"),
        root.join("content/out"),
        root.join("static"),
    ] {
        let error = site.build_into(&output).unwrap_err();
        assert!(
            error.contains("cannot be the output directory"),
            "{}: {error}",
            output.display()
        );
    }
    assert!(root.join("content/index.md").exists());
    assert!(root.join("site.kdl").exists());
}
