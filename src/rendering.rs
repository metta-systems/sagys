//! Rendering pages through directory-local MiniJinja layouts.

use {
    crate::{
        assets::{AssetFile, discover_assets, find_collisions},
        config::SiteConfig,
        content::{ContentError, ContentErrors, ContentPage, load_content},
        index::{PageId, SiteIndex},
        routing::{ContentRoute, route_output, route_url},
    },
    maudit::{content::render_markdown, route::PageContext},
    minijinja::{
        AutoEscape, Environment, ErrorKind, Output, State, UndefinedBehavior, Value, context,
        escape_formatter, path_loader,
    },
    std::{
        collections::HashSet,
        error::Error,
        fmt::Write,
        path::{Component, Path, PathBuf},
        sync::Arc,
    },
    time::format_description::well_known::Rfc3339,
};

const DEFAULT_LAYOUT: &str = "_layout.html";

/// Loaded pages with their resolved layouts, ready to render.
pub struct Site {
    content_root: PathBuf,
    index: SiteIndex,
    /// Template name of each page's layout, by page id.
    layouts: Vec<String>,
    /// Each page's metadata as a template value, by page id.
    summaries: Vec<Value>,
    /// Site configuration as a template value.
    site: Value,
    templates: Environment<'static>,
    /// Content assets followed by static files.
    assets: Vec<AssetFile>,
}

impl Site {
    /// Load content and assets, and check every layout and output path before anything is built.
    pub fn load(
        config: SiteConfig,
        content_root: &Path,
        static_dir: &Path,
        include_drafts: bool,
    ) -> Result<Self, ContentErrors> {
        let index =
            SiteIndex::build(load_content(content_root)?, include_drafts).map_err(|errors| {
                let in_content_root = |error| match error {
                    ContentError::Page { path, message } => ContentError::Page {
                        path: content_root.join(path),
                        message,
                    },
                    other => other,
                };
                ContentErrors(errors.into_iter().map(in_content_root).collect())
            })?;
        let pages = index.pages();
        let content_assets = discover_assets(content_root, true);
        let static_assets = discover_assets(static_dir, false);
        let (assets, mut errors) = match (content_assets, static_assets) {
            (Ok(mut content_assets), Ok(static_assets)) => {
                content_assets.extend(static_assets);
                (content_assets, Vec::new())
            }
            (content_assets, static_assets) => {
                let errors = [content_assets.err(), static_assets.err()];
                return Err(ContentErrors(errors.into_iter().flatten().collect()));
            }
        };

        let page_outputs: Vec<_> = pages
            .iter()
            .map(|page| {
                (
                    route_output(page.route_path.as_deref()),
                    content_root.join(&page.source),
                )
            })
            .collect();
        let outputs = page_outputs
            .iter()
            .map(|(output, source)| (output.as_str(), source.as_path()))
            .chain(
                assets
                    .iter()
                    .map(|asset| (asset.output.as_str(), asset.source.as_path())),
            );
        errors.extend(find_collisions(outputs));

        let published_assets = assets.iter().map(|asset| asset.output.clone()).collect();
        let templates = template_environment(content_root, Arc::new(published_assets));

        let mut layouts = Vec::new();
        let mut checked_layouts = HashSet::new();
        for page in pages {
            let layout = page.metadata.layout.as_deref();
            match resolve_layout(content_root, &page.source, layout) {
                Ok(layout) => {
                    if checked_layouts.insert(layout.clone())
                        && let Err(error) = templates.get_template(&layout)
                    {
                        errors.push(template_error(&error));
                    }
                    layouts.push(layout);
                }
                Err(message) => errors.push(ContentError::Page {
                    path: content_root.join(&page.source),
                    message,
                }),
            }
        }

        if !errors.is_empty() {
            return Err(ContentErrors(errors));
        }
        let summaries = pages.iter().map(page_value).collect();
        Ok(Self {
            content_root: content_root.to_owned(),
            index,
            layouts,
            summaries,
            site: site_value(&config),
            templates,
            assets,
        })
    }

    pub fn assets(&self) -> &[AssetFile] {
        &self.assets
    }

    pub fn into_route(self) -> ContentRoute {
        let route_paths = self
            .index
            .pages()
            .iter()
            .map(|page| page.route_path.clone())
            .collect();
        ContentRoute::new(route_paths, move |page_index, ctx| {
            self.render_page(page_index, ctx)
        })
    }

    fn render_page(
        &self,
        page_id: PageId,
        ctx: &mut PageContext,
    ) -> Result<String, Box<dyn Error>> {
        let page = self.index.page(page_id);
        let source_path = self.content_root.join(&page.source);
        // Rendered here, with the page context, so Maudit can resolve relative images.
        let content = render_markdown(&page.markdown, None, Some(&source_path), Some(ctx));

        let template = self.templates.get_template(&self.layouts[page_id])?;
        let summaries = |page_ids: &[PageId]| {
            let summaries = page_ids
                .iter()
                .map(|&page_id| self.summaries[page_id].clone());
            summaries.collect::<Vec<_>>()
        };
        let page_context = context! {
            site => self.site.clone(),
            page => self.summaries[page_id].clone(),
            content => Value::from_safe_string(content),
            parent => self.index.parent(page_id).map(|parent| self.summaries[parent].clone()),
            children => summaries(self.index.children(page_id)),
            ancestors => summaries(&self.index.ancestors(page_id)),
            siblings => summaries(&self.index.siblings(page_id)),
        };
        template.render(page_context).map_err(|error| {
            let message = format!("{}: {}", source_path.display(), template_error(&error));
            message.into()
        })
    }
}

fn template_environment(
    content_root: &Path,
    published_assets: Arc<HashSet<String>>,
) -> Environment<'static> {
    let mut templates = Environment::new();
    templates.set_loader(path_loader(content_root));
    templates.set_undefined_behavior(UndefinedBehavior::Strict);
    templates.set_formatter(format_value);
    templates.add_function("asset", move |state: &State, path: &str| {
        asset_url(&published_assets, state.name(), path)
    });
    templates
}

/// The URL of a published asset. A relative path is resolved against the directory of the
/// template that calls `asset()`, a leading `/` against the content root or static directory.
fn asset_url(
    published_assets: &HashSet<String>,
    template_name: &str,
    path: &str,
) -> Result<String, minijinja::Error> {
    let (base, relative) = match path.strip_prefix('/') {
        Some(root_relative) => (Path::new(""), root_relative),
        None => (
            Path::new(template_name).parent().unwrap_or(Path::new("")),
            path,
        ),
    };
    let output = normalize(&base.join(relative))
        .map(|resolved| slash_separated(&resolved))
        .filter(|output| published_assets.contains(output))
        .ok_or_else(|| {
            let message =
                format!("asset `{path}` (from `{template_name}`) is not a published file");
            minijinja::Error::new(ErrorKind::InvalidOperation, message)
        })?;
    Ok(format!("/{output}"))
}

/// Like MiniJinja's default, but `none` prints nothing and HTML escaping leaves `/` alone, so
/// optional metadata and URLs print naturally.
fn format_value(
    output: &mut Output,
    state: &mut State,
    value: &Value,
) -> Result<(), minijinja::Error> {
    if value.is_none() {
        return Ok(());
    }
    if !matches!(state.auto_escape(), AutoEscape::Html) || value.is_safe() {
        return escape_formatter(output, state, value);
    }
    for character in value.to_string().chars() {
        let written = match character {
            '&' => output.write_str("&amp;"),
            '<' => output.write_str("&lt;"),
            '>' => output.write_str("&gt;"),
            '"' => output.write_str("&quot;"),
            '\'' => output.write_str("&#39;"),
            _ => output.write_char(character),
        };
        written.map_err(minijinja::Error::from)?;
    }
    Ok(())
}

fn template_error(error: &minijinja::Error) -> ContentError {
    let mut message = error.to_string();
    let debug_info = error.display_debug_info().to_string();
    if !debug_info.is_empty() {
        message = format!("{message}\n{debug_info}");
    }
    ContentError::Template { message }
}

/// Site configuration as exposed to templates as `site`.
fn site_value(config: &SiteConfig) -> Value {
    context! {
        title => config.title.clone(),
        description => config.description.clone(),
        base_url => config.base_url.clone(),
        extra => Value::from_pairs(config.extra.clone()),
    }
}

/// A page's metadata as exposed to templates, as `page` and in page lists.
fn page_value(page: &ContentPage) -> Value {
    let metadata = &page.metadata;
    let timestamp = |timestamp: Option<time::OffsetDateTime>| {
        timestamp.map(|timestamp| timestamp.format(&Rfc3339).expect("valid timestamps format"))
    };
    context! {
        title => metadata.title.clone(),
        description => metadata.description.clone(),
        date => timestamp(metadata.date),
        updated => timestamp(metadata.updated),
        weight => metadata.weight,
        tags => metadata.tags.clone(),
        draft => metadata.draft,
        extra => Value::from_pairs(metadata.extra.clone()),
        url => route_url(page.route_path.as_deref()),
        source => page.source.to_string_lossy(),
    }
}

/// The content-root-relative template name of a page's layout.
///
/// An explicit layout is relative to the page's directory, or to the content root when it starts
/// with `/`. Otherwise the nearest `_layout.html` in the page's directory or an ancestor wins.
pub fn resolve_layout(
    content_root: &Path,
    source: &Path,
    explicit_layout: Option<&str>,
) -> Result<String, String> {
    let page_directory = source.parent().unwrap_or(Path::new(""));

    let Some(explicit_layout) = explicit_layout else {
        return page_directory
            .ancestors()
            .map(|directory| directory.join(DEFAULT_LAYOUT))
            .find(|candidate| content_root.join(candidate).is_file())
            .map(|layout| slash_separated(&layout))
            .ok_or_else(|| {
                format!("no `{DEFAULT_LAYOUT}` in the page's directory or any parent directory")
            });
    };

    let (base, relative) = match explicit_layout.strip_prefix('/') {
        Some(root_relative) => (Path::new(""), root_relative),
        None => (page_directory, explicit_layout),
    };
    let layout = normalize(&base.join(relative))
        .ok_or_else(|| format!("layout `{explicit_layout}` points outside the content root"))?;
    let is_private = layout
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('_'));
    if !is_private {
        return Err(format!(
            "layout `{explicit_layout}` must have a file name starting with `_`, so it is never published"
        ));
    }
    if !content_root.join(&layout).is_file() {
        return Err(format!("layout `{explicit_layout}` does not exist"));
    }
    Ok(slash_separated(&layout))
}

/// Resolve `.` and `..` lexically; `None` if the path leaves its root.
fn normalize(path: &Path) -> Option<PathBuf> {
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

/// Template names always use `/`, whatever the platform.
fn slash_separated(path: &Path) -> String {
    let segments: Vec<_> = path
        .iter()
        .map(|segment| segment.to_string_lossy())
        .collect();
    segments.join("/")
}

#[cfg(test)]
mod tests {
    use {super::*, std::fs, tempfile::TempDir};

    fn content(files: &[&str]) -> TempDir {
        let root = TempDir::new().unwrap();
        for path in files {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        root
    }

    fn resolve(
        root: &TempDir,
        source: &str,
        explicit_layout: Option<&str>,
    ) -> Result<String, String> {
        resolve_layout(root.path(), Path::new(source), explicit_layout)
    }

    #[test]
    fn nearest_default_layout_wins() {
        let root = content(&["_layout.html", "products/metta/_layout.html"]);

        assert_eq!(resolve(&root, "index.md", None).unwrap(), "_layout.html");
        assert_eq!(
            resolve(&root, "products/index.md", None).unwrap(),
            "_layout.html"
        );
        assert_eq!(
            resolve(&root, "products/metta/index.md", None).unwrap(),
            "products/metta/_layout.html"
        );
        assert_eq!(
            resolve(&root, "products/metta/architecture/scheduling.md", None).unwrap(),
            "products/metta/_layout.html"
        );
    }

    #[test]
    fn explicit_layout_overrides_inheritance() {
        let root = content(&[
            "_layout.html",
            "_wide.html",
            "products/_catalog.html",
            "products/metta/_landing.html",
        ]);

        let resolved = |source, layout| resolve(&root, source, Some(layout)).unwrap();
        assert_eq!(
            resolved("products/metta/index.md", "_landing.html"),
            "products/metta/_landing.html"
        );
        assert_eq!(
            resolved("products/metta/index.md", "../_catalog.html"),
            "products/_catalog.html"
        );
        assert_eq!(
            resolved("products/metta/index.md", "./_landing.html"),
            "products/metta/_landing.html"
        );
        assert_eq!(
            resolved("products/metta/index.md", "/_wide.html"),
            "_wide.html"
        );
    }

    #[test]
    fn rejects_unusable_layouts() {
        let root = content(&["_layout.html", "public.html", "products/_catalog.html"]);
        let message = |source, layout| resolve(&root, source, Some(layout)).unwrap_err();

        assert!(message("index.md", "_missing.html").contains("does not exist"));
        assert!(message("products/index.md", "/_catalog.html").contains("does not exist"));
        assert!(message("index.md", "../_layout.html").contains("outside the content root"));
        assert!(message("index.md", "public.html").contains("starting with `_`"));
    }

    #[test]
    fn missing_default_layout_is_an_error() {
        let root = content(&["products/_layout.html"]);
        assert!(
            resolve(&root, "notes/rust.md", None)
                .unwrap_err()
                .contains("no `_layout.html`")
        );
    }
}
