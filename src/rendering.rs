//! Rendering pages through directory-local MiniJinja layouts.

use {
    crate::{
        aliases::{Redirect, alias_output},
        assets::{AssetFile, compile_sass, discover_assets, find_collisions, find_non_portable},
        bibliography::{Reference, load_bibliography, reference_id},
        collections::{
            Pagination, collection_members, collection_neighbours, paginated_route_path,
            paginations,
        },
        config::SiteConfig,
        content::{ContentError, ContentErrors, ContentPage, load_content},
        feeds::{
            FeedBody, FeedChannel, FeedEntry, GeneratedFile, absolute_links, absolute_url, atom,
            rss,
        },
        index::{PageId, SiteIndex},
        kdl_fields::line_and_column,
        links::{LinkTargets, normalize},
        markdown::{
            CodeBlockRenderers, Highlighter, MermaidRenderer, PageContext, RenderedMarkdown,
            TocEntry, render_markdown, render_markdown_fragment,
        },
        routing::{escape_url_syntax, route_output, route_url},
        search::{SearchDocument, plain_text, search_index},
        shortcodes::{Shortcodes, expand},
        sitemap::{SitemapEntry, sitemap},
        taxonomies::{Taxonomy, build_taxonomies},
    },
    minijinja::{
        AutoEscape, Environment, ErrorKind, Output, State, UndefinedBehavior, Value, context,
        escape_formatter, path_loader,
    },
    std::{
        collections::{BTreeMap, HashMap, HashSet},
        fmt::Write,
        fs,
        path::{Path, PathBuf},
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicUsize, Ordering},
        },
    },
    time::format_description::well_known::Rfc3339,
};

const DEFAULT_LAYOUT: &str = "_layout.html";

/// One output page of the generic route.
#[derive(Debug, Clone, Copy)]
enum RenderTarget {
    /// A content page; for a paginated section page, its first page.
    Page(PageId),
    /// Page `number` (two or more) of a paginated section page.
    LaterPage { pagination: usize, number: usize },
    /// The page listing every term of a taxonomy.
    TaxonomyList { taxonomy: usize },
    /// The page listing the pages of one term.
    TaxonomyTerm { taxonomy: usize, term: usize },
}

/// Loaded pages with their resolved layouts, ready to render.
pub struct Site {
    content_root: PathBuf,
    base_path: String,
    index: SiteIndex,
    /// Every output page, in route order: all content pages, then later pages of collections.
    targets: Vec<RenderTarget>,
    paginations: Vec<Pagination>,
    taxonomies: Vec<Taxonomy>,
    /// Declared taxonomy names, each a field of page summaries.
    taxonomy_names: Vec<String>,
    /// Each taxonomy as a template value, by taxonomy index.
    taxonomy_values: Vec<Value>,
    /// Each term as a template value, by taxonomy and term index.
    term_values: Vec<Vec<Value>>,
    /// Template name of each page's layout, by page id.
    layouts: Vec<String>,
    /// Each page's metadata as a template value, by page id.
    summaries: Vec<Value>,
    /// Each page's earlier and later neighbour in its collection, by page id.
    neighbours: Vec<(Option<PageId>, Option<PageId>)>,
    /// Site configuration as a template value.
    site: Value,
    templates: Environment<'static>,
    /// Content assets followed by static files.
    assets: Vec<AssetFile>,
    /// Redirect pages for every page's aliases.
    redirects: Vec<Redirect>,
    /// RSS and Atom feeds of collections, the sitemap, and rendered `.shtml` pages.
    generated_files: Vec<GeneratedFile>,
    /// The output and source file of each `.shtml` page.
    template_pages: Vec<(String, PathBuf)>,
    /// Each page's Markdown as HTML, by page id.
    rendered_markdown: Vec<RenderedMarkdown>,
    /// Errors of the render pass, collected so that one failing page does not hide the others.
    render_errors: RenderErrors,
    /// Problems that do not fail this build, such as published pages linking to drafts.
    warnings: Vec<String>,
}

/// Errors raised while pages render. Failing pages render as empty, so every page is rendered and
/// the build reports all errors afterwards.
#[derive(Debug, Clone, Default)]
pub struct RenderErrors(Arc<Mutex<Vec<(String, RenderFailure)>>>);

/// How many pages an error shared by several pages names before "and N more".
const PAGES_NAMED_PER_ERROR: usize = 3;

impl RenderErrors {
    fn push(&self, source: String, failure: RenderFailure) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((source, failure));
    }

    /// All errors so far, or `None` if there were none. An error shared by several pages, such
    /// as a mistake in a common layout, is reported once with the pages it affects.
    pub fn report(&self) -> Option<String> {
        let errors = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if errors.is_empty() {
            return None;
        }
        let mut sources_by_message: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
        for (source, failure) in errors.iter() {
            let entry = sources_by_message.entry(&failure.message).or_default();
            entry.push((source, &failure.details));
        }
        let mut groups: Vec<_> = sources_by_message.into_iter().collect();
        for (_, sources) in &mut groups {
            sources.sort_unstable();
        }
        // Pages render in parallel; order the report by page so it is stable.
        groups.sort_unstable_by(|(_, left), (_, right)| left[0].0.cmp(right[0].0));
        let lines: Vec<_> = groups
            .into_iter()
            .map(|(message, sources)| {
                let headline = match sources.as_slice() {
                    [(source, _)] => format!("{source}: {message}"),
                    _ => {
                        let named: Vec<_> = sources
                            .iter()
                            .take(PAGES_NAMED_PER_ERROR)
                            .map(|(source, _)| *source)
                            .collect();
                        let unnamed = sources.len() - named.len();
                        let more = if unnamed > 0 {
                            format!(" and {unnamed} more")
                        } else {
                            String::new()
                        };
                        let count = sources.len();
                        format!("In {count} pages ({}{more}): {message}", named.join(", "))
                    }
                };
                match sources[0].1 {
                    "" => headline,
                    details => format!("{headline}\n{details}"),
                }
            })
            .collect();
        Some(lines.join("\n"))
    }
}

impl Site {
    /// Load content and assets, and check every layout and output path before anything is built.
    pub fn load(
        config: SiteConfig,
        content_root: &Path,
        static_dir: &Path,
        include_drafts: bool,
    ) -> Result<Self, ContentErrors> {
        let base_path = config.base_path();
        let page_url =
            |page: &ContentPage| format!("{base_path}{}", route_url(page.route_path.as_deref()));
        // Index and collection errors name content-relative sources.
        let in_content_root = |errors: Vec<ContentError>| {
            let in_content_root = |error| match error {
                ContentError::Page { path, message } => ContentError::Page {
                    path: content_root.join(path),
                    message,
                },
                other => other,
            };
            ContentErrors(errors.into_iter().map(in_content_root).collect())
        };
        let taxonomy_names: Vec<_> = config
            .taxonomies
            .iter()
            .map(|taxonomy| taxonomy.name.clone())
            .collect();
        let index = SiteIndex::build(load_content(content_root, &taxonomy_names)?, include_drafts)
            .map_err(in_content_root)?;
        let collections = collection_members(&index, &config).map_err(in_content_root)?;
        let paginations = paginations(&index, &config, &collections);
        let neighbours = collection_neighbours(&index, &config, &collections);
        let taxonomies = build_taxonomies(&config, &index).map_err(in_content_root)?;
        let pages = index.pages();
        let mut targets: Vec<_> = (0..pages.len()).map(RenderTarget::Page).collect();
        for (pagination_index, pagination) in paginations.iter().enumerate() {
            let later_pages = (2..=pagination.page_count()).map(|number| RenderTarget::LaterPage {
                pagination: pagination_index,
                number,
            });
            targets.extend(later_pages);
        }
        for (taxonomy_index, taxonomy) in taxonomies.iter().enumerate() {
            targets.push(RenderTarget::TaxonomyList {
                taxonomy: taxonomy_index,
            });
            let terms = (0..taxonomy.terms.len()).map(|term| RenderTarget::TaxonomyTerm {
                taxonomy: taxonomy_index,
                term,
            });
            targets.extend(terms);
        }
        let plan = TargetPlan {
            index: &index,
            paginations: &paginations,
            taxonomies: &taxonomies,
        };
        let site_url = |route_path: Option<&str>| format!("{base_path}{}", route_url(route_path));
        let content_assets = discover_assets(content_root, true);
        let static_assets = discover_assets(static_dir, false);
        let (assets, mut errors) = match (content_assets, static_assets) {
            (Ok(mut content_assets), Ok(mut static_assets)) => {
                let mut errors = compile_sass(&mut content_assets, content_root);
                errors.extend(compile_sass(&mut static_assets, static_dir));
                content_assets.extend(static_assets);
                (content_assets, errors)
            }
            (content_assets, static_assets) => {
                let errors = [content_assets.err(), static_assets.err()];
                return Err(ContentErrors(errors.into_iter().flatten().collect()));
            }
        };

        // `.shtml` files are templates published as `.html` pages, such as `404.shtml`.
        let (template_assets, assets): (Vec<_>, Vec<_>) = assets
            .into_iter()
            .partition(|asset| asset.output.ends_with(TEMPLATE_PAGE_EXTENSION));
        let template_pages: Vec<_> = template_assets
            .into_iter()
            .map(|asset| {
                let stem = &asset.output[..asset.output.len() - TEMPLATE_PAGE_EXTENSION.len()];
                (format!("{stem}.html"), asset.source)
            })
            .collect();

        let page_outputs: Vec<_> = targets
            .iter()
            .map(|&target| {
                let route_path = plan.route_path(target);
                (
                    route_output(route_path.as_deref()),
                    plan.source(content_root, target),
                )
            })
            .collect();
        let project_root = content_root.parent().unwrap_or(Path::new(""));
        let highlighter = match &config.highlight {
            Some(highlight) => {
                let theme_file = highlight
                    .theme_file
                    .as_ref()
                    .map(|file| project_root.join(file));
                Some(
                    Highlighter::new(&highlight.theme, theme_file.as_deref()).map_err(
                        |message| {
                            ContentErrors(vec![ContentError::Page {
                                path: project_root.join("site.kdl"),
                                message,
                            }])
                        },
                    )?,
                )
            }
            None => None,
        };
        let bibliography = match &config.bibliography {
            Some(bibliography) => Some(
                load_bibliography(project_root, &bibliography.files, &bibliography.style)
                    .map_err(ContentErrors)?,
            ),
            None => None,
        };
        // Feeds carry rendered Markdown, so their contents are written after rendering; their
        // outputs are reserved now for the collision check and for links to them.
        let mut generated_files: Vec<_> = config
            .collections
            .iter()
            .flat_map(|collection| [&collection.rss, &collection.atom])
            .flatten()
            .map(|output| GeneratedFile {
                output: output.clone(),
                contents: String::new(),
            })
            .collect();
        if let (Some(highlighter), Some(stylesheet)) = (
            &highlighter,
            config
                .highlight
                .as_ref()
                .and_then(|highlight| highlight.stylesheet.as_ref()),
        ) {
            generated_files.push(GeneratedFile {
                output: stylesheet.clone(),
                contents: highlighter.stylesheet(),
            });
        }
        // The search index holds expanded Markdown, so it is written after rendering; its output
        // is reserved now, like the feeds'.
        if let Some(search) = &config.search {
            generated_files.push(GeneratedFile {
                output: search.output.clone(),
                contents: String::new(),
            });
        }
        let mut code_blocks = CodeBlockRenderers::default();
        if let Some(highlighter) = highlighter {
            code_blocks.set_fallback(highlighter);
        }
        if config.mermaid {
            code_blocks.register("mermaid", MermaidRenderer);
        }
        if let Some(base_url) = config.base_url.as_deref() {
            let entries: Vec<_> = targets
                .iter()
                .map(|&target| {
                    let url = site_url(plan.route_path(target).as_deref());
                    // Frontmatter dates only, for the same reason as in feeds.
                    let last_modified = match target {
                        RenderTarget::Page(page_id) => {
                            let metadata = &pages[page_id].metadata;
                            metadata.updated.or(metadata.date)
                        }
                        _ => None,
                    };
                    SitemapEntry {
                        location: absolute_url(base_url, &url),
                        last_modified,
                    }
                })
                .collect();
            generated_files.push(GeneratedFile {
                output: "sitemap.xml".to_owned(),
                contents: sitemap(&entries),
            });
        }
        let config_path = content_root
            .parent()
            .unwrap_or(Path::new(""))
            .join("site.kdl");
        let redirects: Vec<_> = pages
            .iter()
            .flat_map(|page| {
                page.metadata.aliases.iter().map(|alias| Redirect {
                    output: alias_output(alias).expect("aliases are validated with the metadata"),
                    target_url: page_url(page),
                    source: content_root.join(&page.source),
                })
            })
            .collect();
        let outputs: Vec<_> = page_outputs
            .iter()
            .map(|(output, source)| (output.as_str(), source.as_path()))
            .chain(
                redirects
                    .iter()
                    .map(|redirect| (redirect.output.as_str(), redirect.source.as_path())),
            )
            .chain(
                assets
                    .iter()
                    .map(|asset| (asset.output.as_str(), asset.source.as_path())),
            )
            .chain(
                generated_files
                    .iter()
                    .map(|generated| (generated.output.as_str(), config_path.as_path())),
            )
            .chain(
                template_pages
                    .iter()
                    .map(|(output, source)| (output.as_str(), source.as_path())),
            )
            .collect();
        errors.extend(find_non_portable(outputs.iter().copied()));
        errors.extend(find_collisions(outputs));

        let link_targets = Arc::new(LinkTargets {
            pages: pages
                .iter()
                .map(|page| {
                    let source = slash_separated(&page.source);
                    (source, page_url(page))
                })
                .collect(),
            // Generated files (feeds, the sitemap, the highlighting stylesheet, the search index)
            // are published files too, so `asset()` and Markdown links reach them.
            assets: assets
                .iter()
                .map(|asset| asset.output.clone())
                .chain(
                    generated_files
                        .iter()
                        .map(|generated| generated.output.clone()),
                )
                .chain(template_pages.iter().map(|(output, _)| output.clone()))
                .collect(),
            base_path: base_path.clone(),
            // Only present when drafts are published.
            drafts: pages
                .iter()
                .filter(|page| page.metadata.draft)
                .map(|page| slash_separated(&page.source))
                .collect(),
        });
        let shortcodes = match &config.shortcodes {
            Some(folder) => {
                let folder = project_root.join(folder);
                Some(
                    Shortcodes::load(&folder, site_value(&config), Arc::clone(&link_targets))
                        .map_err(|message| {
                            ContentErrors(vec![ContentError::Page {
                                path: folder,
                                message,
                            }])
                        })?,
                )
            }
            None => None,
        };
        // Render all Markdown now, so every broken link on every page is reported in one go.
        let mut rendered_markdown = Vec::with_capacity(pages.len());
        let mut warnings = Vec::new();
        // Each page's expanded Markdown, with shortcode HTML in place, for the search index.
        let mut expanded_markdown = Vec::with_capacity(pages.len());
        for page in pages {
            let page_directory = page.source.parent().unwrap_or(Path::new(""));
            let path = content_root.join(&page.source);
            let context = PageContext {
                page_directory,
                targets: &link_targets,
                code_blocks: &code_blocks,
                bibliography: bibliography.as_ref(),
                math: page.metadata.math,
            };
            let render = |markdown: &str, shortcode_html: &[String]| {
                render_markdown(markdown, &context, shortcode_html)
            };
            let render_body = |markdown: &str, shortcode_html: &[String]| {
                render_markdown_fragment(markdown, &context, shortcode_html)
                    .map(|rendered| rendered.html)
            };
            let frontmatter = frontmatter_value(page, &page_url(page), &taxonomy_names);
            let expansion = match expand(
                &page.markdown,
                shortcodes.as_ref(),
                &frontmatter,
                &render_body,
            ) {
                Ok(expansion) => expansion,
                Err(problems) => {
                    errors.extend(problems.into_iter().map(|problem| {
                        let (line, column) = line_and_column(&page.markdown, problem.offset);
                        ContentError::Source {
                            path: path.clone(),
                            line: line + page.markdown_line,
                            column,
                            message: problem.message,
                        }
                    }));
                    rendered_markdown.push(RenderedMarkdown::default());
                    expanded_markdown.push(String::new());
                    continue;
                }
            };
            match render(&expansion.markdown, &expansion.html) {
                Ok(rendered) => {
                    // A published page linking to a draft works now, but not without drafts.
                    if !page.metadata.draft {
                        warnings.extend(rendered.draft_links.iter().map(|(link, draft)| {
                            format!(
                                "{}: link `{link}` points to the draft `{draft}`; a build without \
                                 drafts will fail",
                                path.display()
                            )
                        }));
                    }
                    rendered_markdown.push(rendered);
                }
                Err(problems) => {
                    errors.extend(problems.into_iter().map(|message| ContentError::Page {
                        path: path.clone(),
                        message,
                    }));
                    rendered_markdown.push(RenderedMarkdown::default());
                }
            }
            expanded_markdown.push(expansion.markdown_with_html());
        }
        let summaries: Vec<_> = pages
            .iter()
            .zip(&rendered_markdown)
            .map(|(page, rendered)| page_value(page, &page_url(page), &taxonomy_names, rendered))
            .collect();
        let term_values: Vec<Vec<Value>> = taxonomies
            .iter()
            .map(|taxonomy| {
                let terms = taxonomy.terms.iter().map(|term| {
                    let pages: Vec<_> = term
                        .pages
                        .iter()
                        .map(|&page_id| summaries[page_id].clone())
                        .collect();
                    context! {
                        name => term.name.clone(),
                        url => site_url(Some(&taxonomy.term_route_path(term))),
                        count => term.pages.len(),
                        pages,
                    }
                });
                terms.collect()
            })
            .collect();
        let taxonomy_values: Vec<Value> = taxonomies
            .iter()
            .zip(&term_values)
            .map(|(taxonomy, terms)| {
                context! {
                    name => taxonomy.name.clone(),
                    url => site_url(Some(&taxonomy.path)),
                    terms => terms.clone(),
                }
            })
            .collect();
        if let Some(search) = &config.search {
            let documents: Vec<_> = pages
                .iter()
                .zip(&expanded_markdown)
                .filter(|(page, _)| {
                    !search
                        .exclude
                        .iter()
                        .any(|excluded| page.source.starts_with(excluded))
                })
                .map(|(page, markdown)| SearchDocument {
                    url: page_url(page),
                    title: page.metadata.title.clone(),
                    body: plain_text(markdown, page.metadata.math),
                })
                .collect();
            let reserved = generated_files
                .iter_mut()
                .find(|generated| generated.output == search.output)
                .expect("the search index output is reserved before rendering");
            reserved.contents = search_index(&documents, &search.output);
        }
        for feed in collection_feeds(&config, &index, &collections, &page_url, &rendered_markdown) {
            let reserved = generated_files
                .iter_mut()
                .find(|generated| generated.output == feed.output)
                .expect("every feed output is reserved before rendering");
            reserved.contents = feed.contents;
        }
        let lookups = TemplateLookups {
            targets: Arc::clone(&link_targets),
            summaries_by_source: pages
                .iter()
                .zip(&summaries)
                .map(|(page, summary)| (slash_separated(&page.source), summary.clone()))
                .collect(),
            children_by_source: pages
                .iter()
                .enumerate()
                .map(|(page_id, page)| {
                    let children = index.children(page_id).iter();
                    let children = children.map(|&child| summaries[child].clone());
                    let children = Value::from(children.collect::<Vec<_>>());
                    (slash_separated(&page.source), children)
                })
                .collect(),
            collections: collections
                .iter()
                .map(|(name, members)| {
                    let members = members.iter().map(|&page_id| summaries[page_id].clone());
                    (name.clone(), Value::from(members.collect::<Vec<_>>()))
                })
                .collect(),
            taxonomies: taxonomies
                .iter()
                .zip(&taxonomy_values)
                .map(|(taxonomy, value)| (taxonomy.name.clone(), value.clone()))
                .collect(),
            term_urls: taxonomies
                .iter()
                .flat_map(|taxonomy| {
                    taxonomy.terms.iter().map(|term| {
                        let url = site_url(Some(&taxonomy.term_route_path(term)));
                        ((taxonomy.name.clone(), term.name.clone()), url)
                    })
                })
                .collect(),
        };
        let templates = template_environment(content_root, Arc::new(lookups));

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

        for taxonomy in &taxonomies {
            let (list_layout, term_layout) = taxonomy.layouts();
            for layout in [list_layout, term_layout] {
                if !content_root.join(&layout).is_file() {
                    errors.push(ContentError::Page {
                        path: content_root.join(&layout),
                        message: format!(
                            "is needed to render taxonomy `{}` but does not exist",
                            taxonomy.name
                        ),
                    });
                } else if checked_layouts.insert(layout.clone())
                    && let Err(error) = templates.get_template(&layout)
                {
                    errors.push(template_error(&error));
                }
            }
        }

        let site = site_value(&config);
        if !errors.is_empty() {
            return Err(ContentErrors(errors));
        }
        Ok(Self {
            content_root: content_root.to_owned(),
            base_path,
            index,
            targets,
            paginations,
            taxonomies,
            taxonomy_names,
            taxonomy_values,
            term_values,
            layouts,
            summaries,
            site,
            templates,
            template_pages,
            assets,
            redirects,
            generated_files,
            rendered_markdown,
            render_errors: RenderErrors::default(),
            warnings,
            neighbours,
        })
    }

    pub fn assets(&self) -> &[AssetFile] {
        &self.assets
    }

    pub fn redirects(&self) -> &[Redirect] {
        &self.redirects
    }

    /// Feeds and the sitemap.
    pub fn generated_files(&self) -> &[GeneratedFile] {
        &self.generated_files
    }

    /// The source file of every page, redirect and HTML asset, by output path.
    pub fn output_sources(&self) -> HashMap<String, PathBuf> {
        let plan = self.plan();
        let pages = self.targets.iter().map(|&target| {
            let route_path = plan.route_path(target);
            (
                route_output(route_path.as_deref()),
                plan.source(&self.content_root, target),
            )
        });
        let html_assets = self
            .assets
            .iter()
            .filter(|asset| asset.output.ends_with(".html"))
            .map(|asset| (asset.output.clone(), asset.source.clone()));
        let redirects = self
            .redirects
            .iter()
            .map(|redirect| (redirect.output.clone(), redirect.source.clone()));
        let template_pages = self.template_pages.iter().cloned();
        pages
            .chain(redirects)
            .chain(html_assets)
            .chain(template_pages)
            .collect()
    }

    fn plan(&self) -> TargetPlan<'_> {
        TargetPlan {
            index: &self.index,
            paginations: &self.paginations,
            taxonomies: &self.taxonomies,
        }
    }

    /// Render every `.shtml` page into a file to publish. Failures go to [`Site::render_errors`],
    /// so they are reported together with those of the other pages.
    pub fn render_template_pages(&self) -> Vec<GeneratedFile> {
        let mut files = Vec::new();
        for (output, source) in &self.template_pages {
            let name = source
                .strip_prefix(&self.content_root)
                .expect("template pages are below the content root");
            let url = format!("{}/{output}", self.base_path);
            let page_context = context! {
                site => self.site.clone(),
                page => generated_page_value(Value::from(()), Value::from(url), &self.taxonomy_names),
                paginator => Value::from(()),
                content => Value::from_safe_string(String::new()),
                code_languages => Vec::<Value>::new(),
                parent => Value::from(()),
                children => Vec::<Value>::new(),
                ancestors => Vec::<Value>::new(),
                siblings => Vec::<Value>::new(),
                taxonomy => Value::from(()),
                term => Value::from(()),
                previous => Value::from(()),
                next => Value::from(()),
            };
            let rendered = self
                .templates
                .get_template(&slash_separated(name))
                .and_then(|template| template.render(page_context));
            match rendered {
                Ok(contents) => files.push(GeneratedFile {
                    output: output.clone(),
                    contents,
                }),
                Err(error) => {
                    let source = source.display().to_string();
                    self.render_errors.push(source, RenderFailure::from(error));
                }
            }
        }
        files
    }

    /// Problems that do not fail this build but would fail a stricter one.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Where [`Site::write_pages`] collects its render errors; check it after writing.
    pub fn render_errors(&self) -> RenderErrors {
        self.render_errors.clone()
    }

    /// Render every page and write it below `output_dir`, on as many threads as there are cores,
    /// returning how many were written. A page that fails to render is written empty and its
    /// error goes to [`Site::render_errors`], so one build reports every broken page.
    pub fn write_pages(&self, output_dir: &Path) -> Result<usize, ContentError> {
        let plan = self.plan();
        let next = AtomicUsize::new(0);
        let write_error = Mutex::new(None);
        let workers = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            for _ in 0..workers.min(self.targets.len()) {
                scope.spawn(|| {
                    loop {
                        let target_index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&target) = self.targets.get(target_index) else {
                            break;
                        };
                        let html = self.render_target(target).unwrap_or_else(|error| {
                            self.render_errors.push(self.target_source(target), error);
                            String::new()
                        });
                        let path =
                            output_dir.join(route_output(plan.route_path(target).as_deref()));
                        let written =
                            fs::create_dir_all(path.parent().expect("outputs have a parent"))
                                .and_then(|()| fs::write(&path, html));
                        if let Err(source) = written {
                            let mut first =
                                write_error.lock().unwrap_or_else(PoisonError::into_inner);
                            first.get_or_insert(ContentError::Copy { path, source });
                            break;
                        }
                    }
                });
            }
        });
        match write_error
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
        {
            Some(error) => Err(error),
            None => Ok(self.targets.len()),
        }
    }

    fn render_target(&self, target: RenderTarget) -> Result<String, RenderFailure> {
        match target {
            RenderTarget::Page(page_id) => self.render_page(page_id, 1),
            RenderTarget::LaterPage { pagination, number } => {
                self.render_page(self.paginations[pagination].hub, number)
            }
            RenderTarget::TaxonomyList { taxonomy } => self.render_taxonomy(taxonomy, None),
            RenderTarget::TaxonomyTerm { taxonomy, term } => {
                self.render_taxonomy(taxonomy, Some(term))
            }
        }
    }

    /// What a render error is reported against: the page's Markdown file, or a taxonomy page's
    /// layout, with the page number or term that tells the pages it renders apart.
    fn target_source(&self, target: RenderTarget) -> String {
        let in_content = |path: &Path| self.content_root.join(path).display().to_string();
        match target {
            RenderTarget::Page(page_id) => in_content(&self.index.page(page_id).source),
            RenderTarget::LaterPage { pagination, number } => {
                let hub = self.index.page(self.paginations[pagination].hub);
                format!("{} (page {number})", in_content(&hub.source))
            }
            RenderTarget::TaxonomyList { taxonomy } => {
                in_content(Path::new(&self.taxonomies[taxonomy].layouts().0))
            }
            RenderTarget::TaxonomyTerm { taxonomy, term } => {
                let taxonomy = &self.taxonomies[taxonomy];
                let layout = in_content(Path::new(&taxonomy.layouts().1));
                format!("{layout} (term `{}`)", taxonomy.terms[term].name)
            }
        }
    }

    /// A taxonomy's list page (`term` is `None`) or one term's page.
    fn render_taxonomy(
        &self,
        taxonomy_index: usize,
        term: Option<usize>,
    ) -> Result<String, RenderFailure> {
        let taxonomy = &self.taxonomies[taxonomy_index];
        let (list_layout, term_layout) = taxonomy.layouts();
        let layout = if term.is_some() {
            term_layout
        } else {
            list_layout
        };
        let term_value = term.map(|term| self.term_values[taxonomy_index][term].clone());
        let (title, url) = match &term_value {
            Some(term) => (term.get_attr("name")?, term.get_attr("url")?),
            None => (
                Value::from(taxonomy.name.clone()),
                self.taxonomy_values[taxonomy_index].get_attr("url")?,
            ),
        };
        let page_context = context! {
            site => self.site.clone(),
            page => generated_page_value(title, url, &self.taxonomy_names),
            paginator => Value::from(()),
            content => Value::from_safe_string(String::new()),
            code_languages => Vec::<Value>::new(),
            previous => Value::from(()),
            next => Value::from(()),
            parent => Value::from(()),
            children => Vec::<Value>::new(),
            ancestors => Vec::<Value>::new(),
            siblings => Vec::<Value>::new(),
            taxonomy => self.taxonomy_values[taxonomy_index].clone(),
            term => term_value,
        };
        let template = self.templates.get_template(&layout)?;
        Ok(template.render(page_context)?)
    }

    /// The URL of page `number` of a page: its own URL for the first page.
    fn numbered_url(&self, page_id: PageId, number: usize) -> String {
        let route_path = self.index.page(page_id).route_path.as_deref();
        let route_path = if number == 1 {
            route_path.map(str::to_owned)
        } else {
            Some(paginated_route_path(route_path, number))
        };
        format!("{}{}", self.base_path, route_url(route_path.as_deref()))
    }

    /// The `paginator` template value for page `number` of a section page.
    fn paginator(&self, pagination: &Pagination, number: usize) -> Value {
        let page_count = pagination.page_count();
        let url = |number| self.numbered_url(pagination.hub, number);
        let items: Vec<_> = pagination
            .items(number)
            .iter()
            .map(|&page_id| self.summaries[page_id].clone())
            .collect();
        let pages: Vec<_> = (1..=page_count)
            .map(|number| context! { number, url => url(number) })
            .collect();
        context! {
            items,
            number,
            total_pages => page_count,
            total_items => pagination.members.len(),
            page_size => pagination.page_size,
            previous_url => (number > 1).then(|| url(number - 1)),
            next_url => (number < page_count).then(|| url(number + 1)),
            first_url => url(1),
            last_url => url(page_count),
            pages,
        }
    }

    fn render_page(&self, page_id: PageId, number: usize) -> Result<String, RenderFailure> {
        let page = self.index.page(page_id);
        let rendered = &self.rendered_markdown[page_id];
        let template = self.templates.get_template(&self.layouts[page_id])?;
        let summaries = |page_ids: &[PageId]| {
            let summaries = page_ids
                .iter()
                .map(|&page_id| self.summaries[page_id].clone());
            summaries.collect::<Vec<_>>()
        };
        let pagination = self
            .paginations
            .iter()
            .find(|pagination| pagination.hub == page_id);
        // Later pages of a collection carry their own URL, so canonical links stay right.
        let page_summary = if number == 1 {
            self.summaries[page_id].clone()
        } else {
            page_value(
                page,
                &self.numbered_url(page_id, number),
                &self.taxonomy_names,
                &self.rendered_markdown[page_id],
            )
        };
        let (previous, next) = self.neighbours[page_id];
        let neighbour =
            |page_id: Option<PageId>| page_id.map(|page_id| self.summaries[page_id].clone());
        let page_context = context! {
            site => self.site.clone(),
            page => page_summary,
            paginator => pagination.map(|pagination| self.paginator(pagination, number)),
            content => Value::from_safe_string(rendered.html.clone()),
            code_languages => Value::from_iter(rendered.code_languages.iter().cloned()),
            parent => self.index.parent(page_id).map(|parent| self.summaries[parent].clone()),
            children => summaries(self.index.children(page_id)),
            ancestors => summaries(&self.index.ancestors(page_id)),
            siblings => summaries(&self.index.siblings(page_id)),
            // Every page sees the same variables, so shared layouts can test them.
            taxonomy => Value::from(()),
            term => Value::from(()),
            previous => neighbour(previous),
            next => neighbour(next),
        };
        Ok(template.render(page_context)?)
    }
}

/// Files with this extension in `content/` are templates published as `.html` pages.
const TEMPLATE_PAGE_EXTENSION: &str = ".shtml";

/// What the template helpers look up, built once per site.
struct TemplateLookups {
    /// Page URLs and asset paths, shared with Markdown link rewriting.
    targets: Arc<LinkTargets>,
    /// Summary of each published page, by `/`-separated source path.
    summaries_by_source: HashMap<String, Value>,
    /// Summaries of the children of each published page, in page order, by source path.
    children_by_source: HashMap<String, Value>,
    /// Member summaries of each collection, in collection order.
    collections: HashMap<String, Value>,
    /// Each taxonomy as a template value, by name.
    taxonomies: HashMap<String, Value>,
    /// URL of each term page, by taxonomy and term name.
    term_urls: HashMap<(String, String), String>,
}

/// The RSS and Atom files of every collection that asks for them.
///
/// Entries use only frontmatter dates: an entry's updated time is its `updated` field or else its
/// `date`, never the file's modification time, which a fresh checkout would reset.
fn collection_feeds(
    config: &SiteConfig,
    index: &SiteIndex,
    members: &BTreeMap<String, Vec<PageId>>,
    page_url: &dyn Fn(&ContentPage) -> String,
    rendered_markdown: &[RenderedMarkdown],
) -> Vec<GeneratedFile> {
    let mut feeds = Vec::new();
    for collection in &config.collections {
        if collection.rss.is_none() && collection.atom.is_none() {
            continue;
        }
        let base_url = config
            .base_url
            .as_deref()
            .expect("feeds require base-url, checked in site.kdl");
        let base_path = config.base_path();
        let hub = index
            .find_by_source(&collection.path.join("index.md"))
            .map(|hub| index.page(hub));
        let entries: Vec<_> = members[&collection.name]
            .iter()
            .map(|&page_id| {
                let page = index.page(page_id);
                let published = page.metadata.date.expect("collection members have a date");
                let url = absolute_url(base_url, &page_url(page));
                let rendered = &rendered_markdown[page_id];
                let body = match &rendered.summary {
                    Some(summary) => FeedBody::Summary(absolute_links(summary, base_url, &url)),
                    None => FeedBody::Content(absolute_links(&rendered.html, base_url, &url)),
                };
                FeedEntry {
                    title: page.metadata.title.clone(),
                    url,
                    published,
                    updated: page.metadata.updated.unwrap_or(published),
                    body,
                }
            })
            .collect();
        let channel = |output: &str| FeedChannel {
            title: match hub {
                Some(hub) => format!("{} · {}", hub.metadata.title, config.title),
                None => config.title.clone(),
            },
            description: config
                .description
                .clone()
                .unwrap_or_else(|| config.title.clone()),
            author: config
                .author
                .clone()
                .unwrap_or_else(|| config.title.clone()),
            link: absolute_url(
                base_url,
                &hub.map_or_else(|| format!("{base_path}/"), page_url),
            ),
            self_url: absolute_url(
                base_url,
                &format!("{base_path}/{}", escape_url_syntax(output)),
            ),
        };
        if let Some(output) = &collection.rss {
            let contents = rss(&channel(output), &entries);
            feeds.push(GeneratedFile {
                output: output.clone(),
                contents,
            });
        }
        if let Some(output) = &collection.atom {
            let contents = atom(&channel(output), &entries);
            feeds.push(GeneratedFile {
                output: output.clone(),
                contents,
            });
        }
    }
    feeds
}

/// What render targets refer to.
struct TargetPlan<'site> {
    index: &'site SiteIndex,
    paginations: &'site [Pagination],
    taxonomies: &'site [Taxonomy],
}

impl TargetPlan<'_> {
    /// The route path of a render target; `None` for the site root.
    fn route_path(&self, target: RenderTarget) -> Option<String> {
        match target {
            RenderTarget::Page(page_id) => self.index.page(page_id).route_path.clone(),
            RenderTarget::LaterPage { pagination, number } => {
                let hub = self.index.page(self.paginations[pagination].hub);
                Some(paginated_route_path(hub.route_path.as_deref(), number))
            }
            RenderTarget::TaxonomyList { taxonomy } => Some(self.taxonomies[taxonomy].path.clone()),
            RenderTarget::TaxonomyTerm { taxonomy, term } => {
                let taxonomy = &self.taxonomies[taxonomy];
                Some(taxonomy.term_route_path(&taxonomy.terms[term]))
            }
        }
    }

    /// The file to blame for a render target: its content page, or a taxonomy's template.
    fn source(&self, content_root: &Path, target: RenderTarget) -> PathBuf {
        match target {
            RenderTarget::Page(page_id) => content_root.join(&self.index.page(page_id).source),
            RenderTarget::LaterPage { pagination, .. } => {
                content_root.join(&self.index.page(self.paginations[pagination].hub).source)
            }
            RenderTarget::TaxonomyList { taxonomy } => {
                content_root.join(self.taxonomies[taxonomy].layouts().0)
            }
            RenderTarget::TaxonomyTerm { taxonomy, .. } => {
                content_root.join(self.taxonomies[taxonomy].layouts().1)
            }
        }
    }
}

fn template_environment(
    content_root: &Path,
    lookups: Arc<TemplateLookups>,
) -> Environment<'static> {
    let mut templates = Environment::new();
    templates.set_loader(path_loader(content_root));
    templates.set_undefined_behavior(UndefinedBehavior::Strict);
    templates.set_formatter(format_value);
    templates.set_auto_escape_callback(|name| {
        if name.ends_with(TEMPLATE_PAGE_EXTENSION) {
            AutoEscape::Html
        } else {
            minijinja::default_auto_escape_callback(name)
        }
    });

    let asset_lookups = Arc::clone(&lookups);
    templates.add_function("asset", move |state: &State, path: &str| {
        asset_url(&asset_lookups.targets, state.name(), path)
    });

    let url_lookups = Arc::clone(&lookups);
    templates.add_function("url", move |state: &State, reference: &str| {
        page_url_of(&url_lookups.targets, state.name(), reference)
    });

    let page_lookups = Arc::clone(&lookups);
    templates.add_function("page_by_path", move |state: &State, path: &str| {
        let source = find_page(&page_lookups.targets, state.name(), path)?;
        Ok::<_, minijinja::Error>(page_lookups.summaries_by_source[&source].clone())
    });

    let children_lookups = Arc::clone(&lookups);
    // Takes a path, as `url()` does, or a page summary such as an entry of `children`.
    templates.add_function("children_of", move |state: &State, page: &Value| {
        let path = match page.as_str() {
            Some(path) => path.to_owned(),
            None => match page.get_attr("source")?.as_str() {
                Some(source) => format!("/{source}"),
                None => {
                    let problem = format!("`children_of` needs a path or a page, got {page}");
                    return Err(minijinja::Error::new(ErrorKind::InvalidOperation, problem));
                }
            },
        };
        let source = find_page(&children_lookups.targets, state.name(), &path)?;
        Ok(children_lookups.children_by_source[&source].clone())
    });

    templates.add_filter("date", format_date);
    templates.add_filter("slugify", |text: &str| slug::slugify(text));

    let taxonomy_lookups = Arc::clone(&lookups);
    templates.add_function("taxonomy_by_name", move |name: &str| {
        taxonomy_lookups
            .taxonomies
            .get(name)
            .cloned()
            .ok_or_else(|| {
                let message = format!("taxonomy `{name}` is not defined in site.kdl");
                minijinja::Error::new(ErrorKind::InvalidOperation, message)
            })
    });

    let term_lookups = Arc::clone(&lookups);
    templates.add_function("term_url", move |taxonomy: &str, term: &str| {
        let key = (taxonomy.to_owned(), term.to_owned());
        term_lookups.term_urls.get(&key).cloned().ok_or_else(|| {
            let message = format!("`{taxonomy}` has no published page for term `{term}`");
            minijinja::Error::new(ErrorKind::InvalidOperation, message)
        })
    });

    templates.add_function("collection", move |name: &str| {
        lookups.collections.get(name).cloned().ok_or_else(|| {
            let mut known: Vec<_> = lookups.collections.keys().map(String::as_str).collect();
            known.sort_unstable();
            let message = format!(
                "collection `{name}` is not defined in site.kdl (defined: {})",
                if known.is_empty() {
                    "none".to_owned()
                } else {
                    known.join(", ")
                }
            );
            minijinja::Error::new(ErrorKind::InvalidOperation, message)
        })
    });
    templates
}

/// The `/`-separated source path of a published page referenced from a template.
/// The URL of a published file, for `asset()`: `path` is relative to `from`, a content-relative
/// template or page path, or to the content root with a leading `/`.
pub(crate) fn asset_url(
    targets: &LinkTargets,
    from: &str,
    path: &str,
) -> Result<String, minijinja::Error> {
    resolve_reference(from, path)
        .filter(|output| targets.assets.contains(output))
        .map(|output| format!("{}/{}", targets.base_path, escape_url_syntax(&output)))
        .ok_or_else(|| missing("asset", path, from, "is not a published file"))
}

/// The URL of a page, for `url()`, keeping a fragment or query, as in
/// `url("/blog/index.md#latest")`.
pub(crate) fn page_url_of(
    targets: &LinkTargets,
    from: &str,
    reference: &str,
) -> Result<String, minijinja::Error> {
    let suffix_start = reference.find(['#', '?']).unwrap_or(reference.len());
    let (path, suffix) = reference.split_at(suffix_start);
    let source = find_page(targets, from, path)?;
    Ok(format!("{}{suffix}", targets.pages[&source]))
}

fn find_page(
    targets: &LinkTargets,
    template_name: &str,
    path: &str,
) -> Result<String, minijinja::Error> {
    let resolved = resolve_reference(template_name, path);
    // A directory, written with a trailing slash, stands for its `index.md`.
    let source = resolved.as_ref().map(|resolved| match path.ends_with('/') {
        true if resolved.is_empty() => "index.md".to_owned(),
        true => format!("{resolved}/index.md"),
        false => resolved.clone(),
    });
    if let Some(source) = source.filter(|source| targets.pages.contains_key(source)) {
        return Ok(source);
    }
    let is_file = resolved.is_some_and(|resolved| {
        targets.assets.contains(&resolved) || !(resolved.ends_with(".md") || path.ends_with('/'))
    });
    let problem = if is_file {
        "is not a page; use `asset()` for files"
    } else {
        "is not a published page (drafts are published only by `sagys dev --drafts`)"
    };
    Err(missing("page", path, template_name, problem))
}

/// Resolve a path from a template: relative to the template's directory, or to the content root
/// with a leading `/`. `None` if it leaves the content root.
fn resolve_reference(template_name: &str, path: &str) -> Option<String> {
    let (base, relative) = match path.strip_prefix('/') {
        Some(root_relative) => (Path::new(""), root_relative),
        None => (
            Path::new(template_name).parent().unwrap_or(Path::new("")),
            path,
        ),
    };
    normalize(&base.join(relative)).map(|resolved| slash_separated(&resolved))
}

fn missing(kind: &str, path: &str, template_name: &str, problem: &str) -> minijinja::Error {
    let message = format!("{kind} `{path}` (from `{template_name}`) {problem}");
    minijinja::Error::new(ErrorKind::InvalidOperation, message)
}

/// Like MiniJinja's default, but `none` prints nothing and HTML escaping leaves `/` alone, so
/// optional metadata and URLs print naturally.
pub(crate) fn format_value(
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

/// Describes a template error with its whole chain of causes: an error inside an included or
/// imported template arrives wrapped as "could not render include", and the real problem, with
/// its template and line, is only in the innermost cause.
fn template_error(error: &minijinja::Error) -> ContentError {
    let (mut message, details) = describe_template_error(error);
    if !details.is_empty() {
        message = format!("{message}\n{details}");
    }
    ContentError::Template { message }
}

/// A template error's message with its chain of causes, and separately the source snippet of
/// the innermost template, which can show values that differ from page to page.
pub(crate) fn describe_template_error(error: &minijinja::Error) -> (String, String) {
    let mut message = error.to_string();
    let mut innermost = error;
    let mut cause = std::error::Error::source(error);
    while let Some(current) = cause {
        message.push_str(&format!("\n  caused by: {current}"));
        if let Some(template_cause) = current.downcast_ref::<minijinja::Error>() {
            innermost = template_cause;
        }
        cause = current.source();
    }
    (message, innermost.display_debug_info().to_string())
}

/// Why a page failed to render.
#[derive(Debug)]
struct RenderFailure {
    /// The same for every page that a shared layout breaks in the same way.
    message: String,
    /// The template snippet with the page's own values, shown for one page of a group.
    details: String,
}

impl From<minijinja::Error> for RenderFailure {
    fn from(error: minijinja::Error) -> Self {
        let (message, details) = describe_template_error(&error);
        Self { message, details }
    }
}

/// Minutes to read `word_count` words at 200 words a minute, rounded up, as Zola computes it.
fn reading_time(word_count: usize) -> usize {
    word_count.div_ceil(200)
}

/// The `date` filter: an RFC 3339 timestamp, or a `YYYY-MM-DD` date, formatted with a strftime
/// pattern such as `"%b %d, %Y"`.
fn format_date(value: &Value, format: &str) -> Result<String, minijinja::Error> {
    let invalid = |problem: String| minijinja::Error::new(ErrorKind::InvalidOperation, problem);
    let text = value.as_str().ok_or_else(|| {
        invalid(format!(
            "the `date` filter needs a date, got {}",
            value.kind()
        ))
    })?;
    let items: Vec<_> = chrono::format::StrftimeItems::new(format).collect();
    if items.contains(&chrono::format::Item::Error) {
        return Err(invalid(format!("`{format}` is not a valid `date` format")));
    }
    let formatted = if let Ok(timestamp) = chrono::DateTime::parse_from_rfc3339(text) {
        timestamp.format_with_items(items.iter()).to_string()
    } else if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let formatted = date.format_with_items(items.iter());
        let mut output = String::new();
        std::fmt::Write::write_fmt(&mut output, format_args!("{formatted}"))
            .map_err(|_| invalid(format!("`{format}` needs a time, but `{text}` is a date")))?;
        output
    } else {
        return Err(invalid(format!(
            "the `date` filter cannot read `{text}` as a date"
        )));
    };
    Ok(formatted)
}

/// Site configuration as exposed to templates as `site`.
fn site_value(config: &SiteConfig) -> Value {
    let base_path = config.base_path();
    let feed_url = |output: &Option<String>| {
        output
            .as_ref()
            .map(|output| format!("{base_path}/{}", escape_url_syntax(output)))
    };
    let feeds: Vec<_> = config
        .collections
        .iter()
        .map(|collection| {
            let urls =
                context! { rss => feed_url(&collection.rss), atom => feed_url(&collection.atom) };
            (collection.name.clone(), urls)
        })
        .collect();
    context! {
        base_path => base_path.clone(),
        author => config.author.clone(),
        feeds => Value::from_pairs(feeds),
        title => config.title.clone(),
        description => config.description.clone(),
        base_url => config.base_url.clone(),
        extra => Value::from_pairs(config.extra.clone()),
    }
}

/// The `page` value of a generated page such as a taxonomy page: the same fields as a content
/// page's summary, so shared layouts work unchanged.
fn generated_page_value(title: Value, url: Value, taxonomy_names: &[String]) -> Value {
    let fields = vec![
        ("title", title),
        ("description", Value::from(())),
        ("date", Value::from(())),
        ("updated", Value::from(())),
        ("weight", Value::from(())),
        ("tags", Value::from(Vec::<Value>::new())),
        ("draft", Value::from(false)),
        ("math", Value::from(false)),
        ("extra", Value::from_pairs(Vec::<(String, Value)>::new())),
        ("summary", Value::from(())),
        ("word_count", Value::from(0)),
        ("reading_time", Value::from(0)),
        ("toc", Value::from(Vec::<Value>::new())),
        ("references", Value::from(Vec::<Value>::new())),
        ("url", url),
        ("source", Value::from(())),
    ];
    with_taxonomy_fields(fields, taxonomy_names, |_| Vec::new())
}

/// A page's metadata as exposed to templates, as `page` and in page lists. Every declared taxonomy
/// other than `tags` adds a field listing the page's terms, empty when it lists none.
fn page_value(
    page: &ContentPage,
    url: &str,
    taxonomy_names: &[String],
    rendered: &RenderedMarkdown,
) -> Value {
    let mut fields = frontmatter_fields(page, url);
    // Before `url` and `source`, which end the list.
    let rendered_fields = [
        ("summary", summary_value(rendered.summary.as_deref(), url)),
        ("word_count", Value::from(rendered.word_count)),
        (
            "reading_time",
            Value::from(reading_time(rendered.word_count)),
        ),
        ("toc", toc_value(&rendered.toc, url)),
        ("references", references_value(&rendered.references)),
    ];
    let at = fields.len() - 2;
    fields.splice(at..at, rendered_fields);
    with_taxonomy_fields(fields, taxonomy_names, |name| {
        page.metadata.terms.get(name).cloned().unwrap_or_default()
    })
}

/// A page's frontmatter as `page` in shortcode templates, which run before its Markdown is
/// rendered: the fields of [`page_value`] that do not need the rendered page.
fn frontmatter_value(page: &ContentPage, url: &str, taxonomy_names: &[String]) -> Value {
    with_taxonomy_fields(frontmatter_fields(page, url), taxonomy_names, |name| {
        page.metadata.terms.get(name).cloned().unwrap_or_default()
    })
}

fn frontmatter_fields(page: &ContentPage, url: &str) -> Vec<(&'static str, Value)> {
    let metadata = &page.metadata;
    let timestamp = |timestamp: Option<time::OffsetDateTime>| {
        timestamp.map(|timestamp| timestamp.format(&Rfc3339).expect("valid timestamps format"))
    };
    vec![
        ("title", Value::from(metadata.title.clone())),
        ("description", Value::from(metadata.description.clone())),
        ("date", Value::from(timestamp(metadata.date))),
        ("updated", Value::from(timestamp(page.updated()))),
        ("weight", Value::from(metadata.weight)),
        ("tags", Value::from(metadata.tags.clone())),
        ("draft", Value::from(metadata.draft)),
        ("math", Value::from(metadata.math)),
        ("extra", Value::from_pairs(metadata.extra.clone())),
        ("url", Value::from(url)),
        // `/`-separated on every platform, like the template names templates compare it with.
        ("source", Value::from(slash_separated(&page.source))),
    ]
}

fn with_taxonomy_fields(
    fields: Vec<(&str, Value)>,
    taxonomy_names: &[String],
    terms: impl Fn(&str) -> Vec<String>,
) -> Value {
    let taxonomy_fields = taxonomy_names
        .iter()
        .filter(|name| *name != "tags")
        .map(|name| (name.clone(), Value::from(terms(name))));
    let fields = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value));
    Value::from_pairs(fields.chain(taxonomy_fields).collect::<Vec<_>>())
}

/// A table of contents for templates, in Zola's shape: each heading has `level`, `id`, `title`,
/// `permalink` (the page URL with the heading's fragment) and `children`.
fn toc_value(entries: &[TocEntry], page_url: &str) -> Value {
    let entries = entries.iter().map(|entry| {
        context! {
            level => entry.level,
            id => entry.id.clone(),
            title => entry.title.clone(),
            permalink => format!("{page_url}#{}", entry.id),
            children => toc_value(&entry.children, page_url),
        }
    });
    Value::from(entries.collect::<Vec<_>>())
}

/// The entries a page cites, for its layout to list: each has `key`, `id` (the anchor its
/// citations link to), `label` (such as `[1]`, or `none` in author-date styles) and `html`.
fn references_value(references: &[Reference]) -> Value {
    let references = references.iter().map(|reference| {
        context! {
            key => reference.key.clone(),
            id => reference_id(&reference.key),
            label => reference.label.clone().map(Value::from_safe_string),
            html => Value::from_safe_string(reference.html.clone()),
        }
    });
    Value::from(references.collect::<Vec<_>>())
}

/// A page's excerpt for templates, as trusted HTML. It is shown on other pages too, such as a
/// journal's list, so its fragment-only links (footnotes) point into the page itself.
fn summary_value(summary: Option<&str>, page_url: &str) -> Value {
    match summary {
        Some(summary) => Value::from_safe_string(
            summary
                .replace("href=\"#", &format!("href=\"{page_url}#"))
                .replace("href='#", &format!("href='{page_url}#")),
        ),
        None => Value::from(()),
    }
}

/// The content-root-relative template name of a page's layout.
///
/// An explicit layout is looked up like `_layout.html`: in the page's directory, then in each
/// directory above it, and the nearest match wins. With a leading `/` it names one file relative to
/// the content root instead. Without an explicit layout the nearest `_layout.html` wins.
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

    // A root-relative layout names one file; a relative one is searched for upward.
    let (directories, relative, not_found): (Vec<&Path>, _, _) =
        match explicit_layout.strip_prefix('/') {
            Some(root_relative) => (vec![Path::new("")], root_relative, ""),
            None => (
                page_directory.ancestors().collect(),
                explicit_layout,
                " in the page's directory or any parent directory",
            ),
        };
    let is_private = Path::new(relative)
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('_'));
    if !is_private {
        return Err(format!(
            "layout `{explicit_layout}` must have a file name starting with `_`, so it is never published"
        ));
    }
    // Directories higher up only leave the content root further, so the nearest one decides.
    if normalize(&directories[0].join(relative)).is_none() {
        return Err(format!(
            "layout `{explicit_layout}` points outside the content root"
        ));
    }
    directories
        .into_iter()
        .filter_map(|directory| normalize(&directory.join(relative)))
        .find(|candidate| content_root.join(candidate).is_file())
        .map(|layout| slash_separated(&layout))
        .ok_or_else(|| format!("layout `{explicit_layout}` does not exist{not_found}"))
}

/// Template names always use `/`, whatever the platform.
pub(crate) fn slash_separated(path: &Path) -> String {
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
    fn explicit_layout_is_searched_upward() {
        let root = content(&[
            "_layout.html",
            "_wide.html",
            "journal/_page-with-toc.html",
            "products/_catalog.html",
            "products/metta/_catalog.html",
            "partials/_card.html",
        ]);

        let resolved = |source, layout| resolve(&root, source, Some(layout)).unwrap();
        assert_eq!(
            resolved("products/vesper/scheduling/real-time.md", "_wide.html"),
            "_wide.html"
        );
        assert_eq!(
            resolved("products/vesper/index.md", "_catalog.html"),
            "products/_catalog.html"
        );
        assert_eq!(
            resolved("products/metta/architecture/sasos.md", "_catalog.html"),
            "products/metta/_catalog.html",
            "the nearest match wins"
        );
        assert_eq!(
            resolved("products/metta/index.md", "partials/_card.html"),
            "partials/_card.html",
            "a relative path with directories is searched upward too"
        );
        assert!(
            resolve(
                &root,
                "products/metta/index.md",
                Some("_page-with-toc.html")
            )
            .unwrap_err()
            .contains("any parent directory"),
            "sibling directories are not searched"
        );
        assert!(
            resolve(&root, "products/metta/index.md", Some("/_catalog.html"))
                .unwrap_err()
                .contains("does not exist"),
            "a root-relative layout is not searched"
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
