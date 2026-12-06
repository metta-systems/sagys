//! `site.kdl`: site-wide settings and collection definitions.

use {
    crate::{
        assets::is_public_site_path,
        content::ContentError,
        kdl_fields::{
            SourceError, integer, line_and_column, node_error, string, strings, syntax_error,
            value_map,
        },
        validation::percent_decode,
    },
    kdl::{KdlDocument, KdlNode},
    minijinja::Value,
    std::{
        collections::{BTreeMap, HashSet},
        fs,
        path::{Path, PathBuf},
    },
    url::Url,
};

#[derive(Debug, Clone, Default)]
pub struct SiteConfig {
    pub title: String,
    pub description: Option<String>,
    /// Named as the author of feeds; feeds fall back to the site title.
    pub author: Option<String>,
    /// Absolute `http(s)` URL without a trailing slash, such as `https://example.com/blog`.
    pub base_url: Option<String>,
    /// Arbitrary site data, available to templates as is.
    pub extra: BTreeMap<String, Value>,
    /// In the order they are defined.
    pub collections: Vec<CollectionConfig>,
    /// In the order they are defined.
    pub taxonomies: Vec<TaxonomyConfig>,
    /// Code highlighting; without it, code blocks are plain.
    pub highlight: Option<HighlightConfig>,
    /// Render ```` ```mermaid ```` blocks for `mermaid.js` instead of as code.
    pub mermaid: bool,
    /// A client-side search index; none without a `search` section.
    pub search: Option<SearchConfig>,
    /// BibLaTeX files for `[@key]` citations; without it, citations are errors.
    pub bibliography: Option<BibliographyConfig>,
    /// Project-relative folder of shortcode templates; without it, shortcode calls are errors.
    pub shortcodes: Option<PathBuf>,
}

/// The site's BibLaTeX files and the citation style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibliographyConfig {
    /// Project-relative paths of BibLaTeX files.
    pub files: Vec<PathBuf>,
    /// The name of a CSL style built into `hayagriva`, such as `ieee` or `apa`.
    pub style: String,
}

/// A search index of published pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchConfig {
    /// Output-relative path: a `.json` file gets plain JSON, anything else a script.
    pub output: String,
    /// Content-relative files or directories left out of the index.
    pub exclude: Vec<PathBuf>,
}

/// Class-based code highlighting with one theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightConfig {
    /// A built-in theme, or the name of the theme in `theme_file`.
    pub theme: String,
    /// Project-relative path of a VS Code theme in JSON.
    pub theme_file: Option<PathBuf>,
    /// Output-relative path where the theme's CSS is published.
    pub stylesheet: Option<String>,
}

/// A taxonomy such as tags: pages grouped by the terms they list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxonomyConfig {
    /// The frontmatter field holding the terms: `tags`, or a key of `extra` for other names.
    pub name: String,
    /// Content-relative directory of its pages and templates; the name by default.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionConfig {
    pub name: String,
    /// Content-relative directory, written with `/` separators in `site.kdl`.
    pub path: PathBuf,
    pub sort: CollectionSort,
    pub page_size: Option<usize>,
    /// Output-relative path of the RSS 2.0 feed, such as `blog/rss.xml`.
    pub rss: Option<String>,
    /// Output-relative path of the Atom feed, such as `blog/atom.xml`.
    pub atom: Option<String>,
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
    let mut taxonomy_names = HashSet::new();
    // Where the first feed is declared, to point at it if `base-url` is missing.
    let mut first_feed_offset = None;
    for node in document.nodes() {
        match node.name().value() {
            "site" => {
                if site_node.replace(node).is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                parse_site(node, &mut config)?;
            }
            "collection" => {
                let (collection, feed_offset) = parse_collection(node)?;
                first_feed_offset = first_feed_offset.or(feed_offset);
                if !collection_names.insert(collection.name.clone()) {
                    let message = format!("`{}` is defined more than once", collection.name);
                    return Err(node_error(node, &message));
                }
                config.collections.push(collection);
            }
            "search" => {
                if config.search.is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                config.search = Some(parse_search(node)?);
            }
            "mermaid" => {
                if config.mermaid {
                    return Err(node_error(node, "is specified more than once"));
                }
                if !node.entries().is_empty() || node.children().is_some() {
                    return Err(node_error(node, "takes no values; write just `mermaid`"));
                }
                config.mermaid = true;
            }
            "highlight" => {
                if config.highlight.is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                config.highlight = Some(parse_highlight(node)?);
            }
            "shortcodes" => {
                if config.shortcodes.is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                if node.children().is_some() {
                    return Err(node_error(
                        node,
                        "takes one folder, as in `shortcodes \"shortcodes\"`",
                    ));
                }
                config.shortcodes = Some(project_path(node, &string(node)?)?);
            }
            "bibliography" => {
                if config.bibliography.is_some() {
                    return Err(node_error(node, "is specified more than once"));
                }
                config.bibliography = Some(parse_bibliography(node)?);
            }
            "taxonomy" => {
                let taxonomy = parse_taxonomy(node)?;
                if !taxonomy_names.insert(taxonomy.name.clone()) {
                    let message = format!("`{}` is defined more than once", taxonomy.name);
                    return Err(node_error(node, &message));
                }
                config.taxonomies.push(taxonomy);
            }
            _ => {
                return Err(node_error(
                    node,
                    "is not a known section; expected `site`, `collection`, `taxonomy`, `highlight`, `mermaid`, `search`, `bibliography` or `shortcodes`",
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
    if let Some(offset) = first_feed_offset
        && config.base_url.is_none()
    {
        let message = "feeds need absolute URLs: set `base-url` in the `site` section";
        return Err(SourceError::new(offset, message));
    }
    Ok(config)
}

fn parse_site(node: &KdlNode, config: &mut SiteConfig) -> Result<(), SourceError> {
    for field in section_fields(node)? {
        match field.name().value() {
            "title" => config.title = string(field)?,
            "description" => config.description = Some(string(field)?),
            "author" => config.author = Some(string(field)?),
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

/// A collection, and the offset of its first feed field if it has one.
fn parse_collection(node: &KdlNode) -> Result<(CollectionConfig, Option<usize>), SourceError> {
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
    let mut rss = None;
    let mut atom = None;
    let mut feed_offset = None;
    for field in section_fields(node)? {
        match field.name().value() {
            "path" => path = Some(relative_path(field, false)?),
            "sort" => sort = collection_sort(field)?,
            "page-size" => page_size = Some(positive(field)?),
            "rss" | "atom" => {
                let feed = Some(relative_path(field, true)?);
                feed_offset = feed_offset.or(Some(field.name().span().offset()));
                if field.name().value() == "rss" {
                    rss = feed;
                } else {
                    atom = feed;
                }
            }
            _ => return Err(node_error(field, "is not a known collection field")),
        }
    }

    let collection = CollectionConfig {
        name: name.to_owned(),
        path: path
            .map(PathBuf::from)
            .ok_or_else(|| node_error(node, "needs a `path`"))?,
        sort,
        page_size,
        rss,
        atom,
    };
    Ok((collection, feed_offset))
}

fn parse_search(node: &KdlNode) -> Result<SearchConfig, SourceError> {
    if !node.entries().is_empty() {
        return Err(node_error(
            node,
            "takes its settings as child nodes, as in `search { … }`",
        ));
    }
    let mut output = None;
    let mut exclude = Vec::new();
    for field in section_fields(node)? {
        match field.name().value() {
            "output" => output = Some(relative_path(field, true)?),
            "exclude" => {
                let paths = strings(field)?;
                // `\\` is rejected like in every other `site.kdl` path, so the meaning is the
                // same on Windows.
                let is_valid = |path: &String| {
                    !path.is_empty()
                        && !path.contains('\\')
                        && Path::new(path.trim_end_matches('/'))
                            .components()
                            .all(|component| matches!(component, std::path::Component::Normal(_)))
                };
                if !paths.iter().all(is_valid) {
                    return Err(node_error(
                        field,
                        "must list content-relative paths with `/` separators, without `..`",
                    ));
                }
                exclude = paths
                    .iter()
                    .map(|path| PathBuf::from(path.trim_end_matches('/')))
                    .collect();
            }
            _ => return Err(node_error(field, "is not a known search field")),
        }
    }
    Ok(SearchConfig {
        output: output.unwrap_or_else(|| "search_index.en.js".to_owned()),
        exclude,
    })
}

fn parse_highlight(node: &KdlNode) -> Result<HighlightConfig, SourceError> {
    let mut theme = None;
    let mut theme_file = None;
    let mut stylesheet = None;
    for field in section_fields(node)? {
        match field.name().value() {
            "theme" => theme = Some(string(field)?),
            "theme-file" => theme_file = Some(project_path(field, &string(field)?)?),
            "stylesheet" => stylesheet = Some(relative_path(field, true)?),
            _ => return Err(node_error(field, "is not a known highlight field")),
        }
    }
    Ok(HighlightConfig {
        theme: theme.ok_or_else(|| node_error(node, "needs a `theme`"))?,
        theme_file,
        stylesheet,
    })
}

fn parse_bibliography(node: &KdlNode) -> Result<BibliographyConfig, SourceError> {
    let mut files = Vec::new();
    let mut style = None;
    for field in section_fields(node)? {
        match field.name().value() {
            "files" => {
                files = strings(field)?
                    .iter()
                    .map(|path| project_path(field, path))
                    .collect::<Result<_, _>>()?;
            }
            "style" => {
                let name = string(field)?;
                if hayagriva::archive::ArchivedStyle::by_name(&name).is_none() {
                    let message = format!(
                        "`{name}` is not a citation style built into hayagriva, such as `ieee`, \
                         `apa` or `chicago-author-date`"
                    );
                    return Err(node_error(field, &message));
                }
                style = Some(name);
            }
            _ => return Err(node_error(field, "is not a known bibliography field")),
        }
    }
    if files.is_empty() {
        return Err(node_error(
            node,
            "needs `files` listing at least one BibLaTeX file",
        ));
    }
    Ok(BibliographyConfig {
        files,
        style: style.unwrap_or_else(|| "ieee".to_owned()),
    })
}

/// A path relative to the project, such as a theme or BibLaTeX file.
fn project_path(node: &KdlNode, path: &str) -> Result<PathBuf, SourceError> {
    let is_relative = !path.is_empty()
        && Path::new(path)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)));
    if !is_relative {
        return Err(node_error(
            node,
            "must be a path relative to the project, without `..`",
        ));
    }
    Ok(PathBuf::from(path))
}

fn parse_taxonomy(node: &KdlNode) -> Result<TaxonomyConfig, SourceError> {
    let name = match node.entries() {
        [entry] if entry.name().is_none() => entry.value().as_string(),
        _ => None,
    }
    // One portable segment: the name is the default directory of the taxonomy's pages.
    .filter(|name| !name.contains('/') && is_public_site_path(name))
    .ok_or_else(|| {
        node_error(
            node,
            "needs exactly one name that is a valid directory name, as in `taxonomy \"tags\"`",
        )
    })?;

    // Taxonomies become frontmatter fields and page summary keys, so built-in names are taken.
    const BUILT_IN_FIELDS: &[&str] = &[
        "title",
        "description",
        "date",
        "updated",
        "layout",
        "slug",
        "weight",
        "draft",
        "math",
        "aliases",
        "extra",
        "url",
        "source",
    ];
    if BUILT_IN_FIELDS.contains(&name) {
        let message = format!("cannot be named `{name}`, which is a built-in page field");
        return Err(node_error(node, &message));
    }

    let mut path = None;
    for field in section_fields(node)? {
        match field.name().value() {
            "path" => path = Some(relative_path(field, false)?),
            _ => return Err(node_error(field, "is not a known taxonomy field")),
        }
    }
    Ok(TaxonomyConfig {
        name: name.to_owned(),
        path: path.unwrap_or_else(|| name.to_owned()),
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
    let is_valid = is_public_site_path(path) && (!is_file || !text.ends_with('/'));
    if !is_valid {
        let kind = if is_file { "file" } else { "directory" };
        let message = format!(
            "must be a relative {kind} path with `/` separators, without `..` or parts \
             starting with `.` or `_`"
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
    author "Ada"
    extra theme="dark"
}

collection "blog" {
    path "blog/"
    sort "date-desc"
    page-size 10
    rss "blog/rss.xml"
    atom "blog/atom.xml"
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
        assert_eq!(config.author.as_deref(), Some("Ada"));
        assert_eq!(config.extra["theme"].as_str(), Some("dark"));
        assert_eq!(
            config.collections,
            [
                CollectionConfig {
                    name: "blog".to_owned(),
                    path: PathBuf::from("blog"),
                    sort: CollectionSort::DateDescending,
                    page_size: Some(10),
                    rss: Some("blog/rss.xml".to_owned()),
                    atom: Some("blog/atom.xml".to_owned()),
                },
                CollectionConfig {
                    name: "notes".to_owned(),
                    path: PathBuf::from("notes"),
                    sort: CollectionSort::DateAscending,
                    page_size: None,
                    rss: None,
                    atom: None,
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
    fn parses_taxonomies() {
        let config = parse_config(
            "site { title \"a\"; }\ntaxonomy \"tags\"\ntaxonomy \"topics\" { path \"subjects/all\"; }",
        )
        .unwrap();
        assert_eq!(
            config.taxonomies,
            [
                TaxonomyConfig {
                    name: "tags".to_owned(),
                    path: "tags".to_owned()
                },
                TaxonomyConfig {
                    name: "topics".to_owned(),
                    path: "subjects/all".to_owned()
                },
            ]
        );

        let site = "site { title \"a\"; }\n";
        let message = |taxonomy: &str| {
            parse_config(&format!("{site}{taxonomy}"))
                .unwrap_err()
                .message
        };
        assert!(message("taxonomy").contains("exactly one name"));
        assert!(message("taxonomy \"a/b\"").contains("valid directory name"));
        assert!(message("taxonomy \"_tags\"").contains("valid directory name"));
        for name in ["aux", "NUL", "tags.", "old*", "a:b"] {
            let error = message(&format!("taxonomy \"{name}\""));
            assert!(error.contains("valid directory name"), "{name:?}: {error}");
            let error = message(&format!("taxonomy \"tags\" {{ path \"{name}\"; }}"));
            assert!(
                error.contains("relative directory path"),
                "{name:?}: {error}"
            );
        }
        assert!(
            message("taxonomy \"tags\"\ntaxonomy \"tags\"")
                .contains("`tags` is defined more than once")
        );
        assert!(message("taxonomy \"tags\" { colour 1; }").contains("not a known taxonomy field"));
        assert!(
            message("taxonomy \"title\"")
                .contains("cannot be named `title`, which is a built-in page field")
        );
        assert!(message("taxonomy \"url\"").contains("built-in page field"));
        assert!(
            message("taxonomy \"tags\" { path \"../x\"; }").contains("relative directory path")
        );
    }

    #[test]
    fn parses_search() {
        let config = |text: &str| parse_config(&format!("site {{ title \"a\"; }}\n{text}"));
        assert_eq!(
            config("search").unwrap().search,
            Some(SearchConfig {
                output: "search_index.en.js".to_owned(),
                exclude: Vec::new()
            })
        );
        assert_eq!(
            config("search { output \"search.json\"; exclude \"drafts/\" \"misc/resume.md\"; }")
                .unwrap()
                .search,
            Some(SearchConfig {
                output: "search.json".to_owned(),
                exclude: vec![PathBuf::from("drafts"), PathBuf::from("misc/resume.md")],
            })
        );
        assert_eq!(config("").unwrap().search, None);
        let message = |text: &str| config(text).unwrap_err().message;
        assert!(message("search { exclude \"../x\"; }").contains("without `..`"));
        // Escaped twice: once for Rust and once for KDL, leaving one backslash.
        assert!(message("search { exclude \"drafts\\\\old\"; }").contains("`/` separators"));
        assert!(message("search { output \"/index.js\"; }").contains("relative file path"));
        assert!(message("search { colour 1; }").contains("not a known search field"));
        assert!(message("search \"x\"").contains("child nodes"));
    }

    #[test]
    fn parses_mermaid() {
        assert!(
            parse_config("site { title \"a\"; }\nmermaid")
                .unwrap()
                .mermaid
        );
        assert!(!parse_config("site { title \"a\"; }").unwrap().mermaid);
        let message = |text: &str| parse_config(text).unwrap_err().message;
        assert!(message("site { title \"a\"; }\nmermaid #true").contains("takes no values"));
        assert!(message("site { title \"a\"; }\nmermaid\nmermaid").contains("more than once"));
    }

    #[test]
    fn parses_highlighting() {
        let config = parse_config(
            "site { title \"a\"; }\nhighlight {\n    theme \"Woopwoop\"\n    theme-file \"extra/modernist_theme.json\"\n    stylesheet \"giallo.css\"\n}",
        )
        .unwrap();
        assert_eq!(
            config.highlight,
            Some(HighlightConfig {
                theme: "Woopwoop".to_owned(),
                theme_file: Some(PathBuf::from("extra/modernist_theme.json")),
                stylesheet: Some("giallo.css".to_owned()),
            })
        );
        assert_eq!(
            parse_config("site { title \"a\"; }").unwrap().highlight,
            None
        );

        let site = "site { title \"a\"; }\n";
        let message = |highlight: &str| {
            parse_config(&format!("{site}{highlight}"))
                .unwrap_err()
                .message
        };
        assert!(message("highlight { stylesheet \"a.css\"; }").contains("needs a `theme`"));
        assert!(
            message("highlight { theme \"a\"; theme-file \"../t.json\"; }")
                .contains("without `..`")
        );
        assert!(
            message("highlight { theme \"a\"; theme-file \"/t.json\"; }").contains("without `..`")
        );
        assert!(
            message("highlight { theme \"a\"; colour 1; }").contains("not a known highlight field")
        );
        assert!(
            message("highlight { theme \"a\"; }\nhighlight { theme \"b\"; }")
                .contains("more than once")
        );
    }

    #[test]
    fn parses_bibliography() {
        let config = parse_config(
            "site { title \"a\"; }\nbibliography {\n    files \"refs.bib\" \"more/papers.bib\"\n    style \"apa\"\n}",
        )
        .unwrap();
        assert_eq!(
            config.bibliography,
            Some(BibliographyConfig {
                files: vec![PathBuf::from("refs.bib"), PathBuf::from("more/papers.bib")],
                style: "apa".to_owned(),
            })
        );
        let config =
            parse_config("site { title \"a\"; }\nbibliography { files \"refs.bib\"; }").unwrap();
        assert_eq!(config.bibliography.unwrap().style, "ieee");
        assert_eq!(
            parse_config("site { title \"a\"; }").unwrap().bibliography,
            None
        );

        let message = |bibliography: &str| {
            parse_config(&format!("site {{ title \"a\"; }}\n{bibliography}"))
                .unwrap_err()
                .message
        };
        assert!(message("bibliography { style \"ieee\"; }").contains("needs `files`"));
        assert!(message("bibliography { files \"../refs.bib\"; }").contains("without `..`"));
        assert!(
            message("bibliography { files \"a.bib\"; style \"nope\"; }")
                .contains("not a citation style")
        );
        assert!(
            message("bibliography { files \"a.bib\"; sort 1; }")
                .contains("not a known bibliography field")
        );
        assert!(
            message("bibliography { files \"a.bib\"; }\nbibliography { files \"b.bib\"; }")
                .contains("more than once")
        );
    }

    #[test]
    fn parses_shortcodes() {
        let config =
            parse_config("site { title \"a\"; }\nshortcodes \"templates/shortcodes\"").unwrap();
        assert_eq!(
            config.shortcodes,
            Some(PathBuf::from("templates/shortcodes"))
        );
        assert_eq!(
            parse_config("site { title \"a\"; }").unwrap().shortcodes,
            None
        );

        let message = |shortcodes: &str| {
            parse_config(&format!("site {{ title \"a\"; }}\n{shortcodes}"))
                .unwrap_err()
                .message
        };
        assert!(message("shortcodes \"../outside\"").contains("without `..`"));
        assert!(message("shortcodes \"a\"\nshortcodes \"b\"").contains("more than once"));
        assert!(message("shortcodes { folder \"a\"; }").contains("takes one folder"));
    }

    #[test]
    fn feeds_need_a_base_url() {
        let error = parse_config("site { title \"a\"; }\ncollection \"blog\" {\n    path \"blog\"\n    atom \"blog/atom.xml\"\n}")
            .unwrap_err();
        assert!(
            error.message.contains("set `base-url`"),
            "{}",
            error.message
        );
        assert_eq!(
            error.offset,
            "site { title \"a\"; }\ncollection \"blog\" {\n    path \"blog\"\n    ".len()
        );

        let old_name = parse_config(
            "site { title \"a\"; base-url \"https://e.com\"; }\ncollection \"blog\" { path \"blog\"; feed \"x.xml\"; }",
        );
        assert!(
            old_name
                .unwrap_err()
                .message
                .contains("not a known collection field")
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
        for path in [
            "",
            "/blog",
            "../blog",
            "_drafts",
            "blog//posts",
            ".hidden",
            "./blog",
            "blog/./posts",
            // Escaped twice: once for Rust and once for KDL, leaving one backslash.
            "blog\\\\posts",
        ] {
            let error = collection_error(&format!("collection \"blog\" {{ path \"{path}\"; }}"));
            assert!(
                error.contains("relative directory path"),
                "{path:?}: {error}"
            );
        }
        for feed in [
            "/rss.xml",
            "blog/",
            "../rss.xml",
            "./rss.xml",
            "blog/./rss.xml",
            "blog\\\\rss.xml",
        ] {
            let error = collection_error(&format!(
                "collection \"blog\" {{ path \"blog\"; rss \"{feed}\"; }}"
            ));
            assert!(error.contains("relative file path"), "{feed:?}: {error}");
        }
    }
}
