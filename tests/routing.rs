//! Pins the Maudit routing behavior the design depends on.

use {
    maudit::{BuildOptions, BuildOutput, PrefetchOptions, PrefetchStrategy, coronate, routes},
    sagys::routing::{ContentRoute, route_path_for_source},
    std::{
        collections::BTreeSet,
        fs,
        path::{Path, PathBuf},
    },
    tempfile::TempDir,
    walkdir::WalkDir,
};

struct RoutedPage {
    route_path: Option<String>,
    html: String,
}

fn page(route_path: &str, html: &str) -> RoutedPage {
    RoutedPage {
        route_path: (!route_path.is_empty()).then(|| route_path.to_owned()),
        html: html.to_owned(),
    }
}

fn build(site: &Path, pages: Vec<RoutedPage>, incremental: bool) -> BuildOutput {
    let route_paths = pages.iter().map(|page| page.route_path.clone()).collect();
    let route = ContentRoute::new(route_paths, move |page_index, _ctx| {
        Ok(pages[page_index].html.clone())
    });
    coronate(
        routes![route],
        maudit::content_sources![],
        BuildOptions {
            output_dir: site.join("dist"),
            static_dir: site.join("static"),
            cache_dir: site.join("cache"),
            incremental,
            prefetch: PrefetchOptions {
                strategy: PrefetchStrategy::None,
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .expect("site should build")
}

fn html_files(root: &Path) -> BTreeSet<PathBuf> {
    WalkDir::new(root)
        .into_iter()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.path().strip_prefix(root).unwrap().to_owned())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "html")
        })
        .collect()
}

fn paths<const COUNT: usize>(expected: [&str; COUNT]) -> BTreeSet<PathBuf> {
    expected.into_iter().map(PathBuf::from).collect()
}

fn output(site: &Path, path: &str) -> String {
    fs::read_to_string(site.join("dist").join(path)).unwrap()
}

#[test]
fn one_route_serves_a_content_tree_at_any_depth() {
    let site = TempDir::new().unwrap();
    let content = site.path().join("content");
    for source in [
        "index.md",
        "blog/index.md",
        "blog/hello.md",
        "products/metta/index.md",
        "products/metta/architecture/scheduling.md",
        "a/b/c/d/e/f/deep.md",
        "blog/_private.md",
    ] {
        let path = content.join(source);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }

    let pages = WalkDir::new(&content)
        .into_iter()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            let source = entry.path().strip_prefix(&content).unwrap();
            Some(RoutedPage {
                route_path: route_path_for_source(source)?,
                html: fs::read_to_string(entry.path()).unwrap(),
            })
        })
        .collect();
    build(site.path(), pages, false);

    assert_eq!(
        html_files(&site.path().join("dist")),
        paths([
            "index.html",
            "blog/index.html",
            "blog/hello/index.html",
            "products/metta/index.html",
            "products/metta/architecture/scheduling/index.html",
            "a/b/c/d/e/f/deep/index.html",
        ])
    );
    assert_eq!(output(site.path(), "index.html"), "index.md");
    assert_eq!(
        output(
            site.path(),
            "products/metta/architecture/scheduling/index.html"
        ),
        "products/metta/architecture/scheduling.md"
    );
}

#[test]
fn unusual_path_characters_stay_literal() {
    let site = TempDir::new().unwrap();
    build(
        site.path(),
        vec![
            page("notes/v1.2", "dotted"),
            page("notes/[path]", "brackets"),
            page("notes/привет", "unicode"),
        ],
        false,
    );

    assert_eq!(output(site.path(), "notes/v1.2/index.html"), "dotted");
    assert_eq!(output(site.path(), "notes/[path]/index.html"), "brackets");
    assert_eq!(output(site.path(), "notes/привет/index.html"), "unicode");
}

#[test]
fn full_build_removes_stale_pages() {
    let site = TempDir::new().unwrap();
    build(
        site.path(),
        vec![page("", "root"), page("gone", "x")],
        false,
    );
    build(site.path(), vec![page("", "root")], false);

    assert_eq!(html_files(&site.path().join("dist")), paths(["index.html"]));
}

#[test]
fn full_build_picks_up_changed_html() {
    let site = TempDir::new().unwrap();
    build(site.path(), vec![page("", "old")], false);
    build(site.path(), vec![page("", "new")], false);

    assert_eq!(output(site.path(), "index.html"), "new");
}

/// Maudit cannot see content owned by the route, so its default incremental mode is unusable.
#[test]
fn maudit_incremental_build_serves_stale_html() {
    let site = TempDir::new().unwrap();
    build(site.path(), vec![page("", "old")], true);
    let rebuilt = build(site.path(), vec![page("", "new")], true);

    assert!(rebuilt.pages[0].cached);
    assert_eq!(output(site.path(), "index.html"), "old");
}

/// The site index must reject collisions: Maudit silently lets the last page win.
#[test]
fn maudit_does_not_reject_duplicate_urls() {
    let site = TempDir::new().unwrap();
    build(
        site.path(),
        vec![page("same", "first"), page("same", "second")],
        false,
    );

    assert_eq!(output(site.path(), "same/index.html"), "second");
}

/// The site index must reject traversal: Maudit writes outside the output directory.
#[test]
fn maudit_does_not_reject_traversal() {
    let site = TempDir::new().unwrap();
    build(site.path(), vec![page("../escaped", "outside")], false);

    assert!(site.path().join("escaped/index.html").exists());
}
