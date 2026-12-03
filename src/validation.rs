//! Checking the generated HTML: every internal link must reach a file, and every fragment an `id`.

use {
    crate::{
        content::{ContentError, ContentErrors},
        rendering::slash_separated,
    },
    scraper::{Html, Selector},
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        fs,
        path::{Path, PathBuf},
    },
    url::Url,
    walkdir::WalkDir,
};

/// Elements and the attributes on them that reference other files.
const REFERENCES: &[(&str, &str)] = &[
    ("a", "href"),
    ("area", "href"),
    ("link", "href"),
    ("img", "src"),
    ("script", "src"),
    ("source", "src"),
    ("iframe", "src"),
    ("video", "src"),
    ("audio", "src"),
    ("embed", "src"),
    ("img", "srcset"),
    ("source", "srcset"),
];

/// A stand-in origin for resolving references; only the path and fragment are used.
const BASE: &str = "http://site.invalid/";

/// One HTML file's anchors and outgoing references.
#[derive(Debug, Default)]
struct PageScan {
    ids: HashSet<String>,
    references: Vec<String>,
}

/// Check every HTML file below `output_dir`.
///
/// `sources` maps output paths of pages to their source files, so problems name the file to fix.
/// `base_path` is the decoded path the site is served under (`""` or `/sub`): the output directory
/// is published at that path, so every internal reference must start with it.
pub fn check_output(
    output_dir: &Path,
    sources: &HashMap<String, PathBuf>,
    base_path: &str,
) -> Result<(), ContentErrors> {
    let mut files = HashSet::new();
    let mut scans = BTreeMap::new();
    for entry in WalkDir::new(output_dir).sort_by_file_name() {
        let entry = entry.map_err(|error| ContentErrors(vec![error.into()]))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(output_dir)
            .expect("walked below the output");
        // By components, not by replacing `\`: on Unix it is an ordinary file name character.
        let output = slash_separated(relative);
        if output.ends_with(".html") {
            let html = fs::read_to_string(entry.path()).map_err(|error| {
                ContentErrors(vec![ContentError::Read {
                    path: entry.path().to_owned(),
                    source: error,
                }])
            })?;
            scans.insert(output.clone(), scan(&html));
        }
        files.insert(output);
    }

    let mut errors = Vec::new();
    for (page, scan) in &scans {
        for reference in &scan.references {
            if let Err(problem) = check_reference(page, reference, base_path, &files, &scans) {
                let path = sources
                    .get(page)
                    .cloned()
                    .unwrap_or_else(|| output_dir.join(page));
                errors.push(ContentError::Page {
                    path,
                    message: format!("{problem} (in {page})"),
                });
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ContentErrors(errors))
    }
}

fn scan(html: &str) -> PageScan {
    let document = Html::parse_document(html);
    let mut page = PageScan::default();

    let anchors = Selector::parse("[id], a[name]").expect("valid selector");
    for element in document.select(&anchors) {
        let element = element.value();
        page.ids.extend(element.attr("id").map(str::to_owned));
        if element.name() == "a" {
            page.ids.extend(element.attr("name").map(str::to_owned));
        }
    }

    for (element_name, attribute) in REFERENCES {
        let selector =
            Selector::parse(&format!("{element_name}[{attribute}]")).expect("valid selector");
        for element in document.select(&selector) {
            let value = element
                .value()
                .attr(attribute)
                .expect("selected by attribute");
            if *attribute == "srcset" {
                // `image.png 2x, large.png 800w`: the URL is the first word of each candidate.
                let candidates = value
                    .split(',')
                    .filter_map(|candidate| candidate.split_whitespace().next());
                page.references.extend(candidates.map(str::to_owned));
            } else {
                page.references.push(value.to_owned());
            }
        }
    }
    page
}

/// Whether a reference from `page` reaches an output file and, for HTML targets, its fragment.
fn check_reference(
    page: &str,
    reference: &str,
    base_path: &str,
    files: &HashSet<String>,
    scans: &BTreeMap<String, PageScan>,
) -> Result<(), String> {
    let Some((site_path, fragment)) = resolve(&format!("{base_path}/{page}"), reference) else {
        return Ok(());
    };
    let target_path = strip_base_path(&site_path, base_path).ok_or_else(|| {
        format!(
            "broken link `{reference}`: `/{site_path}` is outside the site's base path `{base_path}/`; \
             use `url()` and `asset()` in templates"
        )
    })?;
    let target = output_file(&target_path, files).ok_or_else(|| {
        format!("broken link `{reference}`: nothing is published at `/{target_path}`")
    })?;

    let Some(fragment) = fragment.filter(|fragment| !fragment.is_empty()) else {
        return Ok(());
    };
    match scans.get(target) {
        Some(target_scan) if !target_scan.ids.contains(&fragment) => Err(format!(
            "broken link `{reference}`: `/{target_path}` has no element with id `{fragment}`"
        )),
        _ => Ok(()),
    }
}

/// The decoded output-relative path and fragment a reference points to; `None` for references
/// that leave the site (other origins, `mailto:`, `data:` and so on).
///
/// `page` is a decoded `/`-separated path. Its segments are percent-encoded into the base URL, so
/// file names containing `#`, `?` or `%` stay literal instead of being read as URL syntax.
fn resolve(page: &str, reference: &str) -> Option<(String, Option<String>)> {
    let mut base = Url::parse(BASE).expect("valid base");
    base.path_segments_mut()
        .expect("http URLs have a path")
        .clear()
        .extend(page.trim_start_matches('/').split('/'));
    let target = base.join(reference.trim()).ok()?;
    if target.origin() != base.origin() {
        return None;
    }
    let path = decode(target.path().trim_start_matches('/'));
    let fragment = target.fragment().map(decode);
    Some((path, fragment))
}

fn decode(text: &str) -> String {
    percent_decode(text).unwrap_or_else(|| text.to_owned())
}

/// Percent-decode UTF-8; `None` if the result is not valid UTF-8.
pub(crate) fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

/// The output-relative path of a site path below the base path; `None` outside it.
fn strip_base_path(site_path: &str, base_path: &str) -> Option<String> {
    let base_directory = base_path.trim_start_matches('/');
    if base_directory.is_empty() {
        return Some(site_path.to_owned());
    }
    if site_path == base_directory {
        return Some(String::new());
    }
    site_path
        .strip_prefix(base_directory)
        .and_then(|rest| rest.strip_prefix('/'))
        .map(str::to_owned)
}

/// The output file a path refers to: the file itself, or a directory's `index.html`.
fn output_file<'files>(path: &str, files: &'files HashSet<String>) -> Option<&'files String> {
    let directory_index = if path.is_empty() || path.ends_with('/') {
        format!("{path}index.html")
    } else {
        format!("{path}/index.html")
    };
    files.get(path).or_else(|| files.get(&directory_index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(page: &str, reference: &str) -> Option<(String, Option<String>)> {
        resolve(page, reference)
    }

    fn path(page: &str, reference: &str) -> String {
        resolved(page, reference).unwrap().0
    }

    #[test]
    fn url_syntax_in_page_paths_is_literal() {
        assert_eq!(path("a#b/index.html", "image.png"), "a#b/image.png");
        assert_eq!(path("a%20b/index.html", "image.png"), "a%20b/image.png");
        assert_eq!(path("a b/index.html", "image.png"), "a b/image.png");
        assert_eq!(path("a?b/index.html", "../x/"), "x/");
        assert_eq!(
            resolved("a#b/index.html", "#top"),
            Some(("a#b/index.html".to_owned(), Some("top".to_owned())))
        );
        // Under a base path, the leading `/` of `{base_path}/{page}` adds no empty segment.
        assert_eq!(path("/sub/a#b/index.html", "x.png"), "sub/a#b/x.png");
    }

    #[test]
    fn resolves_against_the_page_url() {
        assert_eq!(path("blog/post/index.html", "/products/"), "products/");
        assert_eq!(path("blog/post/index.html", "../"), "blog/");
        assert_eq!(
            path("blog/post/index.html", "image.png"),
            "blog/post/image.png"
        );
        assert_eq!(path("404.html", "style.css"), "style.css");
        assert_eq!(path("index.html", "?page=2"), "index.html");
        assert_eq!(
            resolved("blog/index.html", "/docs/#install"),
            Some(("docs/".to_owned(), Some("install".to_owned())))
        );
        assert_eq!(
            resolved("blog/index.html", "#top"),
            Some(("blog/index.html".to_owned(), Some("top".to_owned())))
        );
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(
            path("index.html", "/notes/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82/"),
            "notes/привет/"
        );
        assert_eq!(path("index.html", "/notes/привет/"), "notes/привет/");
        assert_eq!(path("index.html", "/my%20file.pdf"), "my file.pdf");
        assert_eq!(
            resolved("index.html", "/#caf%C3%A9").unwrap().1.as_deref(),
            Some("café")
        );
    }

    #[test]
    fn skips_references_that_leave_the_site() {
        for reference in [
            "https://example.com/",
            "//cdn.example.com/lib.js",
            "mailto:someone@example.com",
            "data:image/png;base64,AAAA",
            "javascript:void(0)",
            "tel:+123",
        ] {
            assert_eq!(resolved("index.html", reference), None, "{reference}");
        }
    }

    #[test]
    fn strips_the_base_path() {
        assert_eq!(strip_base_path("blog/", "").as_deref(), Some("blog/"));
        assert_eq!(
            strip_base_path("sub/blog/", "/sub").as_deref(),
            Some("blog/")
        );
        assert_eq!(strip_base_path("sub/", "/sub").as_deref(), Some(""));
        assert_eq!(strip_base_path("sub", "/sub").as_deref(), Some(""));
        assert_eq!(
            strip_base_path("a/b/page/", "/a/b").as_deref(),
            Some("page/")
        );
        assert_eq!(strip_base_path("blog/", "/sub"), None);
        assert_eq!(strip_base_path("subway/", "/sub"), None);
    }

    #[test]
    fn finds_files_and_directory_indexes() {
        let files: HashSet<String> = ["index.html", "blog/index.html", "site.css"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            output_file("", &files).map(String::as_str),
            Some("index.html")
        );
        assert_eq!(
            output_file("blog/", &files).map(String::as_str),
            Some("blog/index.html")
        );
        assert_eq!(
            output_file("blog", &files).map(String::as_str),
            Some("blog/index.html")
        );
        assert_eq!(
            output_file("site.css", &files).map(String::as_str),
            Some("site.css")
        );
        assert_eq!(output_file("missing/", &files), None);
    }

    #[test]
    fn scans_ids_and_references() {
        let page = scan(
            r#"<html><head><link rel="stylesheet" href="/a.css"><script src="/b.js"></script></head>
            <body><h2 id="install">Install</h2><a name="legacy"></a><a href="/c/#install">c</a>
            <img src="/d.png" srcset="/d-2x.png 2x, /d-wide.png 800w"><a>no href</a></body></html>"#,
        );
        let mut ids: Vec<_> = page.ids.iter().map(String::as_str).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["install", "legacy"]);
        assert_eq!(
            page.references,
            [
                "/c/#install",
                "/a.css",
                "/d.png",
                "/b.js",
                "/d-2x.png",
                "/d-wide.png"
            ]
        );
    }
}
