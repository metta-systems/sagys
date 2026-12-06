//! The immutable site index: published pages, their final URLs and their hierarchy.

use {
    crate::content::{ContentError, ContentPage},
    std::{
        cmp::Ordering,
        collections::HashMap,
        path::{Path, PathBuf},
    },
};

pub type PageId = usize;

const INDEX_PAGE: &str = "index.md";

pub struct SiteIndex {
    /// Published pages in source order, with `slug` applied to their route paths.
    pages: Vec<ContentPage>,
    parents: Vec<Option<PageId>>,
    /// Children of each page, sorted by weight, then title, then URL.
    children: Vec<Vec<PageId>>,
    by_source: HashMap<PathBuf, PageId>,
}

impl SiteIndex {
    /// Publish `pages` (dropping drafts unless `include_drafts`), apply slugs and link each page to
    /// its parent.
    ///
    /// A page's parent is the `index.md` of the nearest ancestor directory that has one, so a
    /// directory without an index page creates no page and is skipped over.
    pub fn build(pages: Vec<ContentPage>, include_drafts: bool) -> Result<Self, Vec<ContentError>> {
        let mut errors = Vec::new();
        let mut published = Vec::new();
        for mut page in pages {
            if page.metadata.draft && !include_drafts {
                continue;
            }
            if let Some(slug) = &page.metadata.slug {
                match apply_slug(page.route_path.as_deref(), slug) {
                    Some(route_path) => page.route_path = Some(route_path),
                    None => errors.push(ContentError::Page {
                        path: page.source.clone(),
                        message: "the site root cannot have a `slug`".to_owned(),
                    }),
                }
            }
            published.push(page);
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let by_source: HashMap<_, _> = published
            .iter()
            .enumerate()
            .map(|(page_id, page)| (page.source.clone(), page_id))
            .collect();
        let parents: Vec<_> = published
            .iter()
            .map(|page| parent_of(&page.source, &by_source))
            .collect();

        let mut children = vec![Vec::new(); published.len()];
        for (page_id, parent) in parents.iter().enumerate() {
            if let Some(parent) = parent {
                children[*parent].push(page_id);
            }
        }
        for siblings in &mut children {
            siblings
                .sort_by(|&first, &second| compare_siblings(&published[first], &published[second]));
        }

        Ok(Self {
            pages: published,
            parents,
            children,
            by_source,
        })
    }

    pub fn pages(&self) -> &[ContentPage] {
        &self.pages
    }

    pub fn page(&self, page_id: PageId) -> &ContentPage {
        &self.pages[page_id]
    }

    pub fn parent(&self, page_id: PageId) -> Option<PageId> {
        self.parents[page_id]
    }

    pub fn children(&self, page_id: PageId) -> &[PageId] {
        &self.children[page_id]
    }

    /// From the root down to the parent, excluding the page itself.
    pub fn ancestors(&self, page_id: PageId) -> Vec<PageId> {
        let mut ancestors: Vec<_> =
            std::iter::successors(self.parent(page_id), |&ancestor| self.parent(ancestor))
                .collect();
        ancestors.reverse();
        ancestors
    }

    /// The parent's other children, in sibling order.
    pub fn siblings(&self, page_id: PageId) -> Vec<PageId> {
        let Some(parent) = self.parent(page_id) else {
            return Vec::new();
        };
        let siblings = self.children(parent).iter().copied();
        siblings.filter(|&sibling| sibling != page_id).collect()
    }

    /// The page published from a content-relative source path.
    pub fn find_by_source(&self, source: &Path) -> Option<PageId> {
        self.by_source.get(source).copied()
    }
}

/// Replace the last segment of a route path; `None` for the root, which has no segment.
fn apply_slug(route_path: Option<&str>, slug: &str) -> Option<String> {
    let route_path = route_path?;
    Some(match route_path.rsplit_once('/') {
        Some((directory, _)) => format!("{directory}/{slug}"),
        None => slug.to_owned(),
    })
}

fn parent_of(source: &Path, by_source: &HashMap<PathBuf, PageId>) -> Option<PageId> {
    let directory = source.parent().unwrap_or(Path::new(""));
    let is_index = source.file_name().is_some_and(|name| name == INDEX_PAGE);
    // An index page belongs to its directory, so its parent lives one level up.
    let search_from = if is_index {
        directory.parent()?
    } else {
        directory
    };
    search_from
        .ancestors()
        .find_map(|ancestor| by_source.get(&ancestor.join(INDEX_PAGE)).copied())
}

/// Weighted pages first by weight, then by case-insensitive title, then by URL.
fn compare_siblings(first: &ContentPage, second: &ContentPage) -> Ordering {
    let key = |page: &ContentPage| {
        let metadata = &page.metadata;
        (
            metadata.weight.is_none(),
            metadata.weight,
            metadata.title.to_lowercase(),
        )
    };
    key(first)
        .cmp(&key(second))
        .then_with(|| first.metadata.title.cmp(&second.metadata.title))
        .then_with(|| first.route_path.cmp(&second.route_path))
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{metadata::Metadata, routing::route_path_for_source},
    };

    struct PageSpec {
        source: &'static str,
        title: &'static str,
        weight: Option<i64>,
        draft: bool,
        slug: Option<&'static str>,
    }

    fn spec(source: &'static str) -> PageSpec {
        PageSpec {
            source,
            title: source,
            weight: None,
            draft: false,
            slug: None,
        }
    }

    fn content_page(spec: PageSpec) -> ContentPage {
        ContentPage {
            source: PathBuf::from(spec.source),
            route_path: route_path_for_source(Path::new(spec.source)).unwrap(),
            metadata: Metadata {
                title: spec.title.to_owned(),
                weight: spec.weight,
                draft: spec.draft,
                slug: spec.slug.map(str::to_owned),
                ..Metadata::default()
            },
            markdown: String::new(),
            markdown_line: 0,
            modified: None,
        }
    }

    fn index(specs: Vec<PageSpec>, include_drafts: bool) -> SiteIndex {
        let pages = specs.into_iter().map(content_page).collect();
        SiteIndex::build(pages, include_drafts).unwrap_or_else(|errors| panic!("{errors:?}"))
    }

    fn sources(index: &SiteIndex, page_ids: &[PageId]) -> Vec<String> {
        page_ids
            .iter()
            .map(|&page_id| index.page(page_id).source.display().to_string())
            .collect()
    }

    fn id(index: &SiteIndex, source: &str) -> PageId {
        index.find_by_source(Path::new(source)).unwrap()
    }

    fn parent(index: &SiteIndex, source: &str) -> Option<String> {
        let parent = index.parent(id(index, source))?;
        Some(index.page(parent).source.display().to_string())
    }

    #[test]
    fn parents_follow_the_directory_tree() {
        let index = index(
            vec![
                spec("index.md"),
                spec("about.md"),
                spec("blog/index.md"),
                spec("blog/hello.md"),
                spec("products/metta/index.md"),
                spec("products/metta/architecture/scheduling.md"),
            ],
            false,
        );

        assert_eq!(parent(&index, "index.md"), None);
        assert_eq!(parent(&index, "about.md").as_deref(), Some("index.md"));
        assert_eq!(parent(&index, "blog/index.md").as_deref(), Some("index.md"));
        assert_eq!(
            parent(&index, "blog/hello.md").as_deref(),
            Some("blog/index.md")
        );
        // `products/` and `architecture/` have no index page, so they are skipped over.
        assert_eq!(
            parent(&index, "products/metta/index.md").as_deref(),
            Some("index.md")
        );
        assert_eq!(
            parent(&index, "products/metta/architecture/scheduling.md").as_deref(),
            Some("products/metta/index.md")
        );
    }

    #[test]
    fn a_site_without_root_index_has_several_roots() {
        let index = index(vec![spec("blog/index.md"), spec("notes/rust.md")], false);
        assert_eq!(parent(&index, "blog/index.md"), None);
        assert_eq!(parent(&index, "notes/rust.md"), None);
    }

    #[test]
    fn children_are_ordered_by_weight_then_title_then_url() {
        let page = |source, title, weight| PageSpec {
            title,
            weight,
            ..spec(source)
        };
        let index = index(
            vec![
                spec("index.md"),
                page("b.md", "same", None),
                page("a.md", "same", None),
                page("heavy.md", "Heavy", Some(5)),
                page("light.md", "Light", Some(-1)),
                page("zebra.md", "Zebra", None),
                page("apple.md", "apple", None),
                page("unweighted.md", "Alpha", None),
            ],
            false,
        );

        assert_eq!(
            sources(&index, index.children(id(&index, "index.md"))),
            [
                "light.md",
                "heavy.md",
                "unweighted.md",
                "apple.md",
                "a.md",
                "b.md",
                "zebra.md"
            ]
        );
    }

    #[test]
    fn ancestors_and_siblings() {
        let index = index(
            vec![
                spec("index.md"),
                spec("products/index.md"),
                spec("products/metta/index.md"),
                spec("products/metta/scheduling.md"),
                spec("products/alpha/index.md"),
                spec("products/beta/index.md"),
            ],
            false,
        );

        let scheduling = id(&index, "products/metta/scheduling.md");
        assert_eq!(
            sources(&index, &index.ancestors(scheduling)),
            ["index.md", "products/index.md", "products/metta/index.md"]
        );
        let metta = id(&index, "products/metta/index.md");
        assert_eq!(
            sources(&index, &index.siblings(metta)),
            ["products/alpha/index.md", "products/beta/index.md"]
        );
        assert!(index.ancestors(id(&index, "index.md")).is_empty());
        assert!(index.siblings(id(&index, "index.md")).is_empty());
    }

    #[test]
    fn drafts_are_dropped_unless_included() {
        let draft = |source| PageSpec {
            draft: true,
            ..spec(source)
        };
        let specs = || {
            vec![
                spec("index.md"),
                draft("blog/index.md"),
                spec("blog/hello.md"),
                draft("blog/unfinished.md"),
            ]
        };

        let published = index(specs(), false);
        assert_eq!(published.pages().len(), 2);
        assert!(
            published
                .find_by_source(Path::new("blog/unfinished.md"))
                .is_none()
        );
        // With the blog hub unpublished, its post falls back to the root.
        assert_eq!(
            parent(&published, "blog/hello.md").as_deref(),
            Some("index.md")
        );

        let with_drafts = index(specs(), true);
        assert_eq!(with_drafts.pages().len(), 4);
        assert_eq!(
            parent(&with_drafts, "blog/hello.md").as_deref(),
            Some("blog/index.md")
        );
    }

    #[test]
    fn slugs_rename_only_their_own_page() {
        let slugged = |source, slug| PageSpec {
            slug: Some(slug),
            ..spec(source)
        };
        let index = index(
            vec![
                spec("index.md"),
                slugged("about.md", "about-me"),
                slugged("products/metta/index.md", "metta-os"),
                spec("products/metta/scheduling.md"),
            ],
            false,
        );
        let route_path = |source| index.page(id(&index, source)).route_path.clone();

        assert_eq!(route_path("about.md").as_deref(), Some("about-me"));
        assert_eq!(
            route_path("products/metta/index.md").as_deref(),
            Some("products/metta-os")
        );
        assert_eq!(
            route_path("products/metta/scheduling.md").as_deref(),
            Some("products/metta/scheduling")
        );
        assert_eq!(
            parent(&index, "products/metta/scheduling.md").as_deref(),
            Some("products/metta/index.md")
        );
    }

    #[test]
    fn the_root_cannot_have_a_slug() {
        let root = content_page(PageSpec {
            slug: Some("home"),
            ..spec("index.md")
        });
        let errors = SiteIndex::build(vec![root], false).err().unwrap();
        assert_eq!(
            errors[0].to_string(),
            "index.md: the site root cannot have a `slug`"
        );
    }
}
