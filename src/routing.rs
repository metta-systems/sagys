//! One generic Maudit route that serves every content page at any depth.

use {
    maudit::route::prelude::*,
    std::path::{Component, Path},
};

/// A page ready to be emitted at its route path.
#[derive(Debug, Clone)]
pub struct RoutedPage {
    /// Site-relative path without surrounding slashes, `None` for the site root.
    pub route_path: Option<String>,
    pub html: String,
}

#[derive(Params, Clone)]
pub struct ContentParams {
    /// May contain slashes; `None` makes Maudit emit `/`.
    pub path: Option<String>,
}

/// Owns all pages, so adding a page never requires adding a route.
#[route("/[path]")]
pub struct ContentRoute {
    pages: Vec<RoutedPage>,
}

impl ContentRoute {
    pub fn new(pages: Vec<RoutedPage>) -> Self {
        Self { pages }
    }
}

impl Route<ContentParams, usize> for ContentRoute {
    fn pages(&self, _ctx: &mut DynamicRouteContext) -> Pages<ContentParams, usize> {
        self.pages
            .iter()
            .enumerate()
            .map(|(page_index, page)| {
                let params = ContentParams {
                    path: page.route_path.clone(),
                };
                Page::new(params, page_index)
            })
            .collect()
    }

    fn render(&self, ctx: &mut PageContext) -> impl Into<RenderResult> {
        let page_index = *ctx.props_ref::<usize>();
        self.pages[page_index].html.clone()
    }
}

/// Map a content-relative Markdown path to its route path.
///
/// The outer `Option` is `None` when the file is not a public page; the inner one is `None` for
/// the site root.
pub fn route_path_for_source(source: &Path) -> Option<Option<String>> {
    if source.extension()? != "md" {
        return None;
    }

    let mut segments = Vec::new();
    for component in source.with_extension("").components() {
        let Component::Normal(segment) = component else {
            return None;
        };
        let segment = segment.to_str()?;
        if segment.starts_with(['_', '.']) {
            return None;
        }
        segments.push(segment.to_owned());
    }

    if segments.last().is_some_and(|segment| segment == "index") {
        segments.pop();
    }

    Some((!segments.is_empty()).then(|| segments.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route_path(source: &str) -> Option<Option<String>> {
        route_path_for_source(Path::new(source))
    }

    fn public(path: &str) -> Option<Option<String>> {
        Some(Some(path.to_owned()))
    }

    #[test]
    fn index_maps_to_its_directory() {
        assert_eq!(route_path("index.md"), Some(None));
        assert_eq!(route_path("blog/index.md"), public("blog"));
        assert_eq!(
            route_path("products/metta/index.md"),
            public("products/metta")
        );
    }

    #[test]
    fn other_pages_map_to_child_urls() {
        assert_eq!(route_path("blog/hello.md"), public("blog/hello"));
        assert_eq!(
            route_path("products/metta/architecture/scheduling.md"),
            public("products/metta/architecture/scheduling")
        );
        assert_eq!(route_path("notes/v1.2.md"), public("notes/v1.2"));
    }

    #[test]
    fn private_and_foreign_files_are_not_pages() {
        for source in [
            "_draft.md",
            "blog/_index.md",
            "_private/page.md",
            ".hidden/page.md",
            "style.css",
            "../escape.md",
            "/absolute.md",
        ] {
            assert_eq!(route_path(source), None, "{source}");
        }
    }
}
