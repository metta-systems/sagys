//! One generic Maudit route that serves every content page at any depth.

use {
    crate::assets::is_public,
    maudit::route::prelude::*,
    std::{error::Error, path::Path},
    time::{Date, Month},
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
    match route_path {
        Some(path) => format!("{path}/index.html"),
        None => "index.html".to_owned(),
    }
}

/// The URL of a route path, with URL syntax in it escaped.
pub fn route_url(route_path: Option<&str>) -> String {
    match route_path {
        Some(path) => format!("/{}/", escape_url_syntax(path)),
        None => "/".to_owned(),
    }
}

/// A file path as a URL path: `%`, `#` and `?` are escaped, as they would otherwise start an
/// escape, a fragment or a query. Everything else stays literal, as site URLs are kept readable
/// (`/notes/привет/`) and only percent-encoded where a full URL is written, as in feeds.
pub fn escape_url_syntax(path: &str) -> String {
    path.replace('%', "%25")
        .replace('#', "%23")
        .replace('?', "%3F")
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
    } else if let Some(last) = segments.last_mut()
        && let Ok(Some((_, name))) = split_date_prefix(last)
    {
        // `2024-11-08-jtag.md` is published as `jtag/`; the date goes to the metadata.
        *last = name.to_owned();
    }

    Some((!segments.is_empty()).then(|| segments.join("/")))
}

/// Split a `YYYY-MM-DD-` prefix off a file stem: `2024-11-08-jtag` gives the date and `jtag`.
///
/// `Ok(None)` when the stem has no such prefix (or nothing after it); an error when the prefix
/// has the shape of a date but is not a valid one, such as `2024-02-30-`.
pub fn split_date_prefix(stem: &str) -> Result<Option<(Date, &str)>, String> {
    let bytes = stem.as_bytes();
    let is_digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    let has_shape = bytes.len() > "YYYY-MM-DD-".len()
        && is_digits(0..4)
        && bytes[4] == b'-'
        && is_digits(5..7)
        && bytes[7] == b'-'
        && is_digits(8..10)
        && bytes[10] == b'-';
    if !has_shape {
        return Ok(None);
    }
    let number = |range: std::ops::Range<usize>| stem[range].parse::<u16>().expect("digits");
    let date = Month::try_from(number(5..7) as u8)
        .ok()
        .and_then(|month| {
            Date::from_calendar_date(i32::from(number(0..4)), month, number(8..10) as u8).ok()
        })
        .ok_or_else(|| {
            format!(
                "the file name starts with `{}`, which is not a valid date",
                &stem[..10]
            )
        })?;
    Ok(Some((date, &stem[11..])))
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
    fn urls_escape_url_syntax_but_output_files_do_not() {
        assert_eq!(route_url(None), "/");
        assert_eq!(route_output(None), "index.html");
        assert_eq!(route_url(Some("tags/c#")), "/tags/c%23/");
        assert_eq!(route_output(Some("tags/c#")), "tags/c#/index.html");
        assert_eq!(route_url(Some("100%")), "/100%25/");
        assert_eq!(route_url(Some("a?b")), "/a%3Fb/");
        // `%` is escaped first, so the escapes it adds are not escaped again.
        assert_eq!(escape_url_syntax("%23#"), "%2523%23");
        assert_eq!(route_url(Some("notes/привет")), "/notes/привет/");
        assert_eq!(route_url(Some("a b")), "/a b/");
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
    fn date_prefixes_are_dropped_from_urls() {
        assert_eq!(
            route_path("journal/2024-11-08-jtag.md"),
            public("journal/jtag")
        );
        assert_eq!(route_path("2024-11-08-top-level.md"), public("top-level"));
        // Only the file name: dated directories and index pages keep their names.
        assert_eq!(
            route_path("2024-11-08-trip/index.md"),
            public("2024-11-08-trip")
        );
        assert_eq!(
            route_path("2024-11-08-trip/photos.md"),
            public("2024-11-08-trip/photos")
        );
        // Not a prefix: nothing after it, or not the date shape.
        assert_eq!(
            route_path("journal/2024-11-08.md"),
            public("journal/2024-11-08")
        );
        assert_eq!(
            route_path("journal/2024-1-08-x.md"),
            public("journal/2024-1-08-x")
        );
        assert_eq!(
            route_path("journal/2024-02-30-typo.md"),
            public("journal/2024-02-30-typo")
        );
    }

    #[test]
    fn splits_date_prefixes() {
        let date = |year, month, day| Date::from_calendar_date(year, month, day).unwrap();
        assert_eq!(
            split_date_prefix("2024-11-08-jtag"),
            Ok(Some((date(2024, Month::November, 8), "jtag")))
        );
        assert_eq!(
            split_date_prefix("2024-02-29-leap-day"),
            Ok(Some((date(2024, Month::February, 29), "leap-day")))
        );
        for stem in [
            "jtag",
            "2024-11-08",
            "2024-11-08-",
            "2024_11_08-x",
            "20241108-x",
            "v2024-11-08-x",
        ] {
            assert_eq!(split_date_prefix(stem), Ok(None), "{stem}");
        }
        for stem in [
            "2024-02-30-typo",
            "2023-02-29-x",
            "2024-13-01-x",
            "2024-00-10-x",
            "2024-11-00-x",
        ] {
            let error = split_date_prefix(stem).unwrap_err();
            assert!(error.contains("is not a valid date"), "{stem}: {error}");
        }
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
