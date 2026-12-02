//! One generic Maudit route that serves every content page at any depth.

use {
    crate::assets::is_public,
    maudit::route::prelude::*,
    std::{error::Error, path::Path},
};

/// Renders the page at an index into HTML.
pub type PageRenderer =
    Box<dyn Fn(usize, &mut PageContext) -> Result<String, Box<dyn Error>> + Send + Sync>;

#[derive(Params, Clone)]
pub struct ContentParams {
    /// May contain slashes; `None` makes Maudit emit `/`.
    pub path: Option<String>,
}

/// Serves every page, so adding a page never requires adding a route.
#[route("/[path]")]
pub struct ContentRoute {
    /// Site-relative paths without surrounding slashes, `None` for the site root.
    route_paths: Vec<Option<String>>,
    render_page: PageRenderer,
}

impl ContentRoute {
    pub fn new(
        route_paths: Vec<Option<String>>,
        render_page: impl Fn(usize, &mut PageContext) -> Result<String, Box<dyn Error>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            route_paths,
            render_page: Box::new(render_page),
        }
    }
}

impl Route<ContentParams, usize> for ContentRoute {
    fn pages(&self, _ctx: &mut DynamicRouteContext) -> Pages<ContentParams, usize> {
        self.route_paths
            .iter()
            .enumerate()
            .map(|(page_index, route_path)| {
                let params = ContentParams {
                    path: route_path.clone(),
                };
                Page::new(params, page_index)
            })
            .collect()
    }

    fn render(&self, ctx: &mut PageContext) -> impl Into<RenderResult> {
        let page_index = *ctx.props_ref::<usize>();
        (self.render_page)(page_index, ctx)
    }
}

/// The output file Maudit writes for a route path, relative to the output directory.
pub fn route_output(route_path: Option<&str>) -> String {
    format!("{}index.html", &route_url(route_path)[1..])
}

/// The URL Maudit emits for a route path.
pub fn route_url(route_path: Option<&str>) -> String {
    match route_path {
        Some(path) => format!("/{path}/"),
        None => "/".to_owned(),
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

    if !is_public(source) {
        return None;
    }
    let mut segments: Vec<_> = source
        .with_extension("")
        .iter()
        .map(|segment| segment.to_string_lossy().into_owned())
        .collect();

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
