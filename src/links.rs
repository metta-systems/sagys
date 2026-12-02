//! Rewriting links and images in Markdown to the URLs of the pages and assets they point to.

use {
    maudit::content::{
        MarkdownComponents, MarkdownOptions,
        components::{ImageComponent, LinkComponent, LinkType},
    },
    std::{
        collections::{HashMap, HashSet},
        path::{Component, Path, PathBuf},
        sync::{Arc, Mutex},
    },
};

/// Everything a link can point to inside the site.
#[derive(Debug, Default)]
pub struct LinkTargets {
    /// URL of each published page, by `/`-separated content-relative source path.
    pub pages: HashMap<String, String>,
    /// Output paths of published assets.
    pub assets: HashSet<String>,
    /// The decoded path the site is served under (`""` or `/sub`), prefixed to generated URLs.
    pub base_path: String,
}

/// Where a Markdown link or image should point.
///
/// - External URLs and fragment-only links are left alone (`Ok(None)`). Root-relative URLs get the
///   base path in front, and are checked later, against the generated HTML.
/// - A path to a `.md` file becomes that page's URL, relative to the page's directory, or to the
///   content root with a leading `/`.
/// - Any other relative path must be a published asset and becomes its root-relative URL.
///
/// A `#fragment` or `?query` is kept.
pub fn resolve_link(
    targets: &LinkTargets,
    page_directory: &Path,
    url: &str,
) -> Result<Option<String>, String> {
    let suffix_start = url.find(['#', '?']).unwrap_or(url.len());
    let (path, suffix) = url.split_at(suffix_start);
    let is_markdown = path.ends_with(".md");
    if path.is_empty() || is_external(path) {
        return Ok(None);
    }
    if path.starts_with('/') && !is_markdown {
        let with_base =
            (!targets.base_path.is_empty()).then(|| format!("{}{url}", targets.base_path));
        return Ok(with_base);
    }

    let (base, relative) = match path.strip_prefix('/') {
        Some(root_relative) => (Path::new(""), root_relative),
        None => (page_directory, path),
    };
    let target = normalize(&base.join(relative))
        .map(|resolved| {
            let segments: Vec<_> = resolved
                .iter()
                .map(|segment| segment.to_string_lossy())
                .collect();
            segments.join("/")
        })
        .ok_or_else(|| format!("link `{url}` points outside the content root"))?;

    if is_markdown {
        let page_url = targets.pages.get(&target).ok_or_else(|| {
            format!("link `{url}` points to `{target}`, which is not a published page")
        })?;
        return Ok(Some(format!("{page_url}{suffix}")));
    }
    if targets.assets.contains(&target) {
        return Ok(Some(format!("{}/{target}{suffix}", targets.base_path)));
    }
    Err(format!(
        "link `{url}` points to `{target}`, which is not a published file; link to pages by their \
         `.md` source"
    ))
}

/// Whether a URL has a scheme (`https:`, `mailto:`) or is protocol-relative (`//cdn…`).
fn is_external(path: &str) -> bool {
    if path.starts_with("//") {
        return true;
    }
    let scheme_end = path.find(':');
    let first_separator = path.find(['/', '?', '#']);
    match (scheme_end, first_separator) {
        (Some(colon), Some(separator)) => colon < separator,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Resolve `.` and `..` lexically; `None` if the path leaves its root.
pub(crate) fn normalize(path: &Path) -> Option<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(segment) => normalized.push(segment),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return None;
                }
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(normalized)
}

/// Markdown options that rewrite one page's links, plus the problems found while rendering.
pub fn markdown_options(
    targets: Arc<LinkTargets>,
    source: &Path,
) -> (MarkdownOptions, Arc<Mutex<Vec<String>>>) {
    let problems = Arc::new(Mutex::new(Vec::new()));
    let rewriter = Arc::new(LinkRewriter {
        targets,
        page_directory: source.parent().unwrap_or(Path::new("")).to_owned(),
        problems: Arc::clone(&problems),
    });
    let components = MarkdownComponents::new()
        .link(PageLinks(Arc::clone(&rewriter)))
        .image(PageImages(rewriter));
    let options = MarkdownOptions {
        components,
        ..MarkdownOptions::default()
    };
    (options, problems)
}

struct LinkRewriter {
    targets: Arc<LinkTargets>,
    page_directory: PathBuf,
    problems: Arc<Mutex<Vec<String>>>,
}

impl LinkRewriter {
    /// The rewritten URL, or the original one after recording the problem.
    fn rewrite(&self, url: &str) -> String {
        match resolve_link(&self.targets, &self.page_directory, url) {
            Ok(Some(rewritten)) => rewritten,
            Ok(None) => url.to_owned(),
            Err(problem) => {
                self.problems.lock().expect("not poisoned").push(problem);
                url.to_owned()
            }
        }
    }
}

struct PageLinks(Arc<LinkRewriter>);

impl LinkComponent for PageLinks {
    fn render_start(&self, url: &str, title: Option<&str>, link_type: LinkType) -> String {
        let href = match link_type {
            LinkType::Email => format!("mailto:{url}"),
            LinkType::Autolink => url.to_owned(),
            _ => self.0.rewrite(url),
        };
        let title = title
            .map(|title| format!(r#" title="{}""#, escape(title)))
            .unwrap_or_default();
        format!(r#"<a href="{}"{title}>"#, escape(&href))
    }
}

struct PageImages(Arc<LinkRewriter>);

impl ImageComponent for PageImages {
    fn render(&self, url: &str, alt: &str, title: Option<&str>) -> String {
        let src = self.0.rewrite(url);
        let title = title
            .map(|title| format!(r#" title="{}""#, escape(title)))
            .unwrap_or_default();
        format!(
            r#"<img src="{}" alt="{}"{title}>"#,
            escape(&src),
            escape(alt)
        )
    }
}

/// Escape text for an HTML attribute value.
pub(crate) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets() -> LinkTargets {
        let pages = [
            ("index.md", "/"),
            ("products/index.md", "/products/"),
            ("products/metta/index.md", "/products/metta-os/"),
            (
                "products/metta/architecture/scheduling.md",
                "/products/metta/architecture/scheduling/",
            ),
            ("blog/index.md", "/blog/"),
        ];
        LinkTargets {
            pages: pages
                .into_iter()
                .map(|(source, url)| (source.to_owned(), url.to_owned()))
                .collect(),
            assets: ["products/metta/logo.svg", "site.css"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            base_path: String::new(),
        }
    }

    fn resolve(page_directory: &str, url: &str) -> Result<Option<String>, String> {
        resolve_link(&targets(), Path::new(page_directory), url)
    }

    fn rewritten(page_directory: &str, url: &str) -> String {
        resolve(page_directory, url).unwrap().unwrap()
    }

    #[test]
    fn leaves_external_fragment_and_root_relative_urls_alone() {
        for url in [
            "https://example.com/a.md",
            "mailto:someone@example.com",
            "//cdn.example.com/lib.js",
            "#section",
            "?page=2",
            "/blog/",
            "/feed.xml",
            "",
        ] {
            assert_eq!(resolve("products/metta", url), Ok(None), "{url}");
        }
    }

    #[test]
    fn rewrites_markdown_links_to_page_urls() {
        assert_eq!(
            rewritten("products/metta", "architecture/scheduling.md"),
            "/products/metta/architecture/scheduling/"
        );
        assert_eq!(
            rewritten("products/metta/architecture", "../index.md"),
            "/products/metta-os/"
        );
        assert_eq!(
            rewritten("products/metta", "../index.md#catalog"),
            "/products/#catalog"
        );
        assert_eq!(
            rewritten("products/metta", "./index.md?ref=docs"),
            "/products/metta-os/?ref=docs"
        );
        assert_eq!(rewritten("products/metta", "/blog/index.md"), "/blog/");
        assert_eq!(rewritten("", "products/index.md"), "/products/");
    }

    #[test]
    fn rewrites_relative_files_to_asset_urls() {
        assert_eq!(
            rewritten("products/metta", "logo.svg"),
            "/products/metta/logo.svg"
        );
        assert_eq!(
            rewritten("products/metta/architecture", "../logo.svg"),
            "/products/metta/logo.svg"
        );
        assert_eq!(
            rewritten("products/metta", "../../site.css#v2"),
            "/site.css#v2"
        );
    }

    #[test]
    fn prefixes_the_base_path() {
        let mut targets = targets();
        targets.base_path = "/sub".to_owned();
        targets
            .pages
            .insert("blog/index.md".to_owned(), "/sub/blog/".to_owned());
        let resolve = |url| resolve_link(&targets, Path::new("products/metta"), url).unwrap();

        assert_eq!(resolve("/blog/").as_deref(), Some("/sub/blog/"));
        assert_eq!(
            resolve("/blog/#latest").as_deref(),
            Some("/sub/blog/#latest")
        );
        assert_eq!(
            resolve("logo.svg").as_deref(),
            Some("/sub/products/metta/logo.svg")
        );
        // Page URLs already carry the prefix in the targets.
        assert_eq!(resolve("/blog/index.md").as_deref(), Some("/sub/blog/"));
        assert_eq!(resolve("https://example.com/"), None);
        assert_eq!(resolve("#top"), None);
    }

    #[test]
    fn reports_unresolvable_links() {
        let problem = |page_directory, url| resolve(page_directory, url).unwrap_err();

        assert!(
            problem("products", "missing.md")
                .contains("`products/missing.md`, which is not a published page")
        );
        assert!(problem("", "../outside.md").contains("outside the content root"));
        assert!(
            problem("products/metta", "architecture/")
                .contains("link to pages by their `.md` source")
        );
        assert!(problem("products/metta", "_layout.html").contains("not a published file"));
        assert!(
            problem("products/metta", "/missing.md")
                .contains("`missing.md`, which is not a published page")
        );
    }

    #[test]
    fn detects_schemes() {
        assert!(is_external("https://example.com"));
        assert!(is_external("mailto:a@b.c"));
        assert!(is_external("tel:+123"));
        assert!(!is_external("notes/a:b.md"));
        assert!(!is_external("page.md"));
    }
}
