//! `site.kdl`: site-wide settings and collection definitions.

use {
    crate::{
        assets::is_public,
        content::ContentError,
        kdl_fields::{
            SourceError, integer, line_and_column, node_error, string, syntax_error, value_map,
        },
        validation::percent_decode,
    },
    kdl::{KdlDocument, KdlNode},
    minijinja::Value,
    std::{
        collections::{BTreeMap, HashSet},
        fs,
        path::Path,
    },
    url::Url,
};

#[derive(Debug, Clone, Default)]
pub struct SiteConfig {
    pub title: String,
    pub description: Option<String>,
    /// Absolute `http(s)` URL without a trailing slash, such as `https://example.com/blog`.
    pub base_url: Option<String>,
    /// Arbitrary site data, available to templates as is.
    pub extra: BTreeMap<String, Value>,
    /// In the order they are defined.
    pub collections: Vec<CollectionConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionConfig {
    pub name: String,
    /// Content-relative directory with `/` separators and no surrounding slashes.
    pub path: String,
    pub sort: CollectionSort,
    pub page_size: Option<usize>,
    /// Output-relative path of the feed, such as `blog/rss.xml`.
    pub feed: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollectionSort {
    #[default]
    DateDescending,
    DateAscending,
}

impl SiteConfig {
    /// The decoded path the site is served under, without a trailing slash: `""` for a site at
    /// the root of its domain, `/sub` for `base-url "https://example.com/sub/"`.
    pub fn base_path(&self) -> String {
        let Some(url) = self
            .base_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
        else {
            return String::new();
        };
        let path = url.path().trim_end_matches('/');
        percent_decode(path).unwrap_or_else(|| path.to_owned())
    }
}

/// Read and parse the configuration file.
pub fn load_config(path: &Path) -> Result<SiteConfig, ContentError> {
    let text = fs::read_to_string(path).map_err(|error| ContentError::Read {
        path: path.to_owned(),
        source: error,
    })?;
    parse_config(&text).map_err(|error| {
        let (line, column) = line_and_column(&text, error.offset);
        ContentError::Source {
            path: path.to_owned(),
            line,
            column,
            message: error.message,
        }
    })
}

pub fn parse_config(text: &str) -> Result<SiteConfig, SourceError> {
    let document: KdlDocument = text.parse().map_err(syntax_error)?;

    let mut config = SiteConfig::default();
    let mut site_node = None;
    let mut collection_names = HashSet::new();
    for node in document.nodes() {
        match node.name().value() {
            "site" => {
                if site_node.replace(node).is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                parse_site(node, &mut config)?;
            }
            "collection" => {
                let collection = parse_collection(node)?;
                if !collection_names.insert(collection.name.clone()) {
                    let message = format!("`{}` is defined more than once", collection.name);
                    return Err(node_error(node, &message));
                }
                config.collections.push(collection);
            }
            _ => {
                return Err(node_error(
                    node,
                    "is not a known section; expected `site` or `collection`",
                ));
            }
        }
    }

    if site_node.is_none() {
        return Err(SourceError::new(
            0,
            "a `site` section with a `title` is required",
        ));
    }
    Ok(config)
}

fn parse_site(node: &KdlNode, config: &mut SiteConfig) -> Result<(), SourceError> {
    for field in section_fields(node)? {
        match field.name().value() {
            "title" => config.title = string(field)?,
            "description" => config.description = Some(string(field)?),
            "base-url" => config.base_url = Some(base_url(field)?),
            "extra" => config.extra = value_map(field)?,
            _ => {
                return Err(node_error(
                    field,
                    "is not a known field; put custom data under `extra`",
                ));
            }
        }
    }
    if config.title.trim().is_empty() {
        return Err(node_error(node, "needs a non-empty `title`"));
    }
    Ok(())
}

fn parse_collection(node: &KdlNode) -> Result<CollectionConfig, SourceError> {
    let name = match node.entries() {
        [entry] if entry.name().is_none() => entry.value().as_string(),
        _ => None,
    }
    .ok_or_else(|| {
        node_error(
            node,
            "needs exactly one name, as in `collection \"blog\" { … }`",
        )
    })?;

    let mut path = None;
    let mut sort = CollectionSort::default();
    let mut page_size = None;
    let mut feed = None;
    for field in section_fields(node)? {
        match field.name().value() {
            "path" => path = Some(relative_path(field, false)?),
            "sort" => sort = collection_sort(field)?,
            "page-size" => page_size = Some(positive(field)?),
            "feed" => feed = Some(relative_path(field, true)?),
            _ => return Err(node_error(field, "is not a known collection field")),
        }
    }

    Ok(CollectionConfig {
        name: name.to_owned(),
        path: path.ok_or_else(|| node_error(node, "needs a `path`"))?,
        sort,
        page_size,
        feed,
    })
}

/// The child nodes of a section, each allowed once.
fn section_fields(node: &KdlNode) -> Result<Vec<&KdlNode>, SourceError> {
    let fields = node.children().map(KdlDocument::nodes).unwrap_or_default();
    let mut seen = HashSet::new();
    for field in fields {
        if !seen.insert(field.name().value()) {
            return Err(node_error(field, "is specified more than once"));
        }
    }
    Ok(fields.iter().collect())
}

fn base_url(node: &KdlNode) -> Result<String, SourceError> {
    let text = string(node)?;
    let url = Url::parse(&text).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.query().is_none()
            && url.fragment().is_none()
    });
    let url = url.ok_or_else(|| {
        node_error(
            node,
            "must be an absolute http(s) URL without query or fragment",
        )
    })?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn collection_sort(node: &KdlNode) -> Result<CollectionSort, SourceError> {
    match string(node)?.as_str() {
        "date-desc" => Ok(CollectionSort::DateDescending),
        "date-asc" => Ok(CollectionSort::DateAscending),
        _ => Err(node_error(node, "must be \"date-desc\" or \"date-asc\"")),
    }
}

fn positive(node: &KdlNode) -> Result<usize, SourceError> {
    usize::try_from(integer(node)?)
        .ok()
        .filter(|&number| number > 0)
        .ok_or_else(|| node_error(node, "must be a positive integer"))
}

/// A public relative path; a file path when `is_file`, otherwise a directory.
fn relative_path(node: &KdlNode, is_file: bool) -> Result<String, SourceError> {
    let text = string(node)?;
    let path = if is_file {
        text.as_str()
    } else {
        text.trim_end_matches('/')
    };
    let is_valid = !path.is_empty()
        && !path.starts_with('/')
        && !path.contains("//")
        && is_public(Path::new(path))
        && (!is_file || !text.ends_with('/'));
    if !is_valid {
        let kind = if is_file { "file" } else { "directory" };
        let message = format!(
            "must be a relative {kind} path without `..` or parts starting with `.` or `_`"
        );
        return Err(node_error(node, &message));
    }
    Ok(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> String {
        parse_config(text).unwrap_err().message
    }

    #[test]
    fn parses_the_documented_example() {
        let config = parse_config(
            r#"
site {
    base-url "https://example.com/"
    title "My website"
    description "Notes and products"
    extra author="Ada"
}

collection "blog" {
    path "blog/"
    sort "date-desc"
    page-size 10
    feed "blog/rss.xml"
}

collection "notes" {
    path "notes"
    sort "date-asc"
}
"#,
        )
        .unwrap();

        assert_eq!(config.title, "My website");
        assert_eq!(config.description.as_deref(), Some("Notes and products"));
        assert_eq!(config.base_url.as_deref(), Some("https://example.com"));
        assert_eq!(config.extra["author"].as_str(), Some("Ada"));
        assert_eq!(
            config.collections,
            [
                CollectionConfig {
                    name: "blog".to_owned(),
                    path: "blog".to_owned(),
                    sort: CollectionSort::DateDescending,
                    page_size: Some(10),
                    feed: Some("blog/rss.xml".to_owned()),
                },
                CollectionConfig {
                    name: "notes".to_owned(),
                    path: "notes".to_owned(),
                    sort: CollectionSort::DateAscending,
                    page_size: None,
                    feed: None,
                },
            ]
        );
    }

    #[test]
    fn minimal_config_needs_only_a_title() {
        let config = parse_config("site { title \"Site\"; }").unwrap();
        assert_eq!(config.title, "Site");
        assert!(config.base_url.is_none() && config.collections.is_empty());
    }

    #[test]
    fn keeps_a_base_path() {
        let config =
            parse_config("site { title \"a\"; base-url \"https://example.com/sub/dir/\"; }")
                .unwrap();
        assert_eq!(
            config.base_url.as_deref(),
            Some("https://example.com/sub/dir")
        );
    }

    #[test]
    fn derives_the_base_path() {
        let base_path = |url: &str| {
            parse_config(&format!("site {{ title \"a\"; base-url \"{url}\"; }}"))
                .unwrap()
                .base_path()
        };
        assert_eq!(base_path("https://example.com"), "");
        assert_eq!(base_path("https://example.com/"), "");
        assert_eq!(base_path("https://example.com/sub/"), "/sub");
        assert_eq!(base_path("https://example.com/a/b"), "/a/b");
        assert_eq!(base_path("https://example.com/привет/"), "/привет");
        assert_eq!(
            parse_config("site { title \"a\"; }").unwrap().base_path(),
            ""
        );
    }

    #[test]
    fn rejects_malformed_sections() {
        assert!(message("").contains("`site` section"));
        assert!(message("site { description \"x\"; }").contains("non-empty `title`"));
        assert!(message("site { title \"a\"; }\nsite { title \"b\"; }").contains("more than once"));
        assert!(message("site { title \"a\"; title \"b\"; }").contains("more than once"));
        assert!(
            message("site { title \"a\"; colour \"red\"; }")
                .contains("put custom data under `extra`")
        );
        assert!(message("site { title \"a\"; }\nmenu { }").contains("not a known section"));
    }

    #[test]
    fn rejects_bad_base_urls() {
        for url in [
            "example.com",
            "ftp://example.com",
            "https://example.com/?a=1",
            "https://example.com/#top",
            "/blog",
        ] {
            let error = message(&format!("site {{ title \"a\"; base-url \"{url}\"; }}"));
            assert!(error.contains("absolute http(s) URL"), "{url}: {error}");
        }
    }

    #[test]
    fn rejects_malformed_collections() {
        let site = "site { title \"a\"; }\n";
        let collection_error = |collection: &str| message(&format!("{site}{collection}"));

        assert!(collection_error("collection { path \"blog\"; }").contains("exactly one name"));
        assert!(
            collection_error("collection name=\"blog\" { path \"blog\"; }")
                .contains("exactly one name")
        );
        assert!(
            collection_error("collection \"blog\" { sort \"date-desc\"; }")
                .contains("needs a `path`")
        );
        assert!(
            collection_error(
                "collection \"blog\" { path \"blog\"; }\ncollection \"blog\" { path \"news\"; }"
            )
            .contains("`blog` is defined more than once")
        );
        assert!(
            collection_error("collection \"blog\" { path \"blog\"; sort \"newest\"; }")
                .contains("\"date-desc\"")
        );
        assert!(
            collection_error("collection \"blog\" { path \"blog\"; page-size 0; }")
                .contains("positive")
        );
        assert!(
            collection_error("collection \"blog\" { path \"blog\"; color 1; }")
                .contains("not a known collection field")
        );
        for path in ["", "/blog", "../blog", "_drafts", "blog//posts", ".hidden"] {
            let error = collection_error(&format!("collection \"blog\" {{ path \"{path}\"; }}"));
            assert!(
                error.contains("relative directory path"),
                "{path:?}: {error}"
            );
        }
        for feed in ["/rss.xml", "blog/", "../rss.xml"] {
            let error = collection_error(&format!(
                "collection \"blog\" {{ path \"blog\"; feed \"{feed}\"; }}"
            ));
            assert!(error.contains("relative file path"), "{feed:?}: {error}");
        }
    }
}
