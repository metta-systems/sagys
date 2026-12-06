//! Collections: date-ordered queries over the site index, defined in `site.kdl`.

use {
    crate::{
        config::{CollectionConfig, CollectionSort, SiteConfig},
        content::ContentError,
        index::{PageId, SiteIndex},
    },
    std::{collections::BTreeMap, path::Path},
};

/// The member pages of every configured collection, by collection name, in collection order.
///
/// Members are the pages below the collection's directory, at any depth, except section
/// `index.md` pages. Every member needs a `date`.
pub fn collection_members(
    index: &SiteIndex,
    config: &SiteConfig,
) -> Result<BTreeMap<String, Vec<PageId>>, Vec<ContentError>> {
    let mut collections = BTreeMap::new();
    let mut errors = Vec::new();
    for collection in &config.collections {
        let mut members = Vec::new();
        for (page_id, page) in index.pages().iter().enumerate() {
            let is_member = is_below(&page.source, &collection.path)
                && page
                    .source
                    .file_name()
                    .is_some_and(|name| name != "index.md");
            if !is_member {
                continue;
            }
            if page.metadata.date.is_none() {
                errors.push(ContentError::Page {
                    path: page.source.clone(),
                    message: format!("is in collection `{}` and needs a `date`", collection.name),
                });
                continue;
            }
            members.push(page_id);
        }
        sort_members(index, collection, &mut members);
        collections.insert(collection.name.clone(), members);
    }

    if errors.is_empty() {
        Ok(collections)
    } else {
        Err(errors)
    }
}

/// Each page's chronological neighbours in its collection, by page id: the next earlier and the
/// next later member, whichever way the collection sorts. A page in nested collections takes
/// its neighbours from the innermost one; pages outside collections have none.
pub fn collection_neighbours(
    index: &SiteIndex,
    config: &SiteConfig,
    collections: &BTreeMap<String, Vec<PageId>>,
) -> Vec<(Option<PageId>, Option<PageId>)> {
    let page_count = index.pages().len();
    let mut neighbours = vec![(None, None); page_count];
    let mut chosen_depth: Vec<Option<usize>> = vec![None; page_count];
    for collection in &config.collections {
        let members = &collections[&collection.name];
        let depth = collection.path.components().count();
        for (position, &page_id) in members.iter().enumerate() {
            if chosen_depth[page_id].is_some_and(|chosen| chosen >= depth) {
                continue;
            }
            chosen_depth[page_id] = Some(depth);
            let before = position.checked_sub(1).map(|before| members[before]);
            let after = members.get(position + 1).copied();
            neighbours[page_id] = match collection.sort {
                CollectionSort::DateDescending => (after, before),
                CollectionSort::DateAscending => (before, after),
            };
        }
    }
    neighbours
}

/// By date in the configured direction; pages with the same date by URL.
fn sort_members(index: &SiteIndex, collection: &CollectionConfig, members: &mut [PageId]) {
    members.sort_by(|&first, &second| {
        let (first, second) = (index.page(first), index.page(second));
        let by_date = first.metadata.date.cmp(&second.metadata.date);
        let by_date = match collection.sort {
            CollectionSort::DateAscending => by_date,
            CollectionSort::DateDescending => by_date.reverse(),
        };
        by_date.then_with(|| first.route_path.cmp(&second.route_path))
    });
}

/// A collection listed on its section page (`blog/index.md`), split into pages of `page_size`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pagination {
    /// The section page that lists the collection and becomes page 1.
    pub hub: PageId,
    /// Member pages in collection order.
    pub members: Vec<PageId>,
    /// `None` puts every member on a single page.
    pub page_size: Option<usize>,
}

impl Pagination {
    /// At least one, so an empty collection still has its first page.
    pub fn page_count(&self) -> usize {
        match self.page_size {
            Some(page_size) => self.members.len().div_ceil(page_size).max(1),
            None => 1,
        }
    }

    /// The members on a one-based page number.
    pub fn items(&self, number: usize) -> &[PageId] {
        let Some(page_size) = self.page_size else {
            return &self.members;
        };
        let start = ((number - 1) * page_size).min(self.members.len());
        let end = (start + page_size).min(self.members.len());
        &self.members[start..end]
    }
}

/// One pagination per collection whose section page (`<path>/index.md`) is published.
///
/// When several collections share a directory, the first one defined paginates its section page.
pub fn paginations(
    index: &SiteIndex,
    config: &SiteConfig,
    members: &BTreeMap<String, Vec<PageId>>,
) -> Vec<Pagination> {
    let mut paginations: Vec<Pagination> = Vec::new();
    for collection in &config.collections {
        let hub_source = collection.path.join("index.md");
        let Some(hub) = index.find_by_source(&hub_source) else {
            continue;
        };
        if paginations.iter().any(|pagination| pagination.hub == hub) {
            continue;
        }
        paginations.push(Pagination {
            hub,
            members: members[&collection.name].clone(),
            page_size: collection.page_size,
        });
    }
    paginations
}

/// The route path of page `number` (two or more) of a section page.
pub fn paginated_route_path(hub_route_path: Option<&str>, number: usize) -> String {
    match hub_route_path {
        Some(hub) => format!("{hub}/page/{number}"),
        None => format!("page/{number}"),
    }
}

/// Whether a content-relative source path lies inside a collection directory.
pub fn is_below(source: &Path, collection_path: &Path) -> bool {
    source.starts_with(collection_path)
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{content::ContentPage, metadata::Metadata, routing::route_path_for_source},
        std::path::PathBuf,
        time::{Date, Month, Time, UtcOffset},
    };

    fn page(source: &str, day: Option<u8>) -> ContentPage {
        let date = day.map(|day| {
            Date::from_calendar_date(2026, Month::December, day)
                .unwrap()
                .with_time(Time::MIDNIGHT)
                .assume_offset(UtcOffset::UTC)
        });
        ContentPage {
            source: PathBuf::from(source),
            route_path: route_path_for_source(Path::new(source)).unwrap(),
            metadata: Metadata {
                title: source.to_owned(),
                date,
                ..Metadata::default()
            },
            markdown: String::new(),
            markdown_line: 0,
            modified: None,
        }
    }

    fn config(sort: CollectionSort) -> SiteConfig {
        SiteConfig {
            title: "Site".to_owned(),
            collections: vec![CollectionConfig {
                name: "blog".to_owned(),
                path: PathBuf::from("blog"),
                sort,
                page_size: None,
                rss: None,
                atom: None,
            }],
            ..SiteConfig::default()
        }
    }

    fn members(pages: Vec<ContentPage>, sort: CollectionSort) -> Result<Vec<String>, Vec<String>> {
        let index = SiteIndex::build(pages, false).unwrap();
        match collection_members(&index, &config(sort)) {
            Ok(collections) => Ok(collections["blog"]
                .iter()
                .map(|&page_id| index.page(page_id).source.display().to_string())
                .collect()),
            Err(errors) => Err(errors.iter().map(ToString::to_string).collect()),
        }
    }

    fn blog() -> Vec<ContentPage> {
        vec![
            page("index.md", None),
            page("blog/index.md", None),
            page("blog/older.md", Some(1)),
            page("blog/2026/newest.md", Some(3)),
            page("blog/b-same-day.md", Some(2)),
            page("blog/a-same-day.md", Some(2)),
            page("blog/2026/index.md", None),
            page("blogroll.md", None),
            page("notes/dated.md", Some(5)),
        ]
    }

    #[test]
    fn newest_first_with_url_tie_break() {
        assert_eq!(
            members(blog(), CollectionSort::DateDescending).unwrap(),
            [
                "blog/2026/newest.md",
                "blog/a-same-day.md",
                "blog/b-same-day.md",
                "blog/older.md"
            ]
        );
    }

    #[test]
    fn oldest_first() {
        assert_eq!(
            members(blog(), CollectionSort::DateAscending).unwrap(),
            [
                "blog/older.md",
                "blog/a-same-day.md",
                "blog/b-same-day.md",
                "blog/2026/newest.md"
            ]
        );
    }

    #[test]
    fn undated_members_are_errors() {
        let mut pages = blog();
        pages.push(page("blog/forgot-the-date.md", None));
        assert_eq!(
            members(pages, CollectionSort::DateDescending).unwrap_err(),
            ["blog/forgot-the-date.md: is in collection `blog` and needs a `date`"]
        );
    }

    fn pagination(members: usize, page_size: Option<usize>) -> Pagination {
        Pagination {
            hub: 0,
            members: (1..=members).collect(),
            page_size,
        }
    }

    #[test]
    fn splits_members_into_pages() {
        let five_by_two = pagination(5, Some(2));
        assert_eq!(five_by_two.page_count(), 3);
        assert_eq!(five_by_two.items(1), [1, 2]);
        assert_eq!(five_by_two.items(2), [3, 4]);
        assert_eq!(five_by_two.items(3), [5]);

        assert_eq!(pagination(4, Some(2)).page_count(), 2);
        assert_eq!(pagination(0, Some(2)).page_count(), 1);
        assert!(pagination(0, Some(2)).items(1).is_empty());

        let unpaginated = pagination(5, None);
        assert_eq!(unpaginated.page_count(), 1);
        assert_eq!(unpaginated.items(1), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn paginates_published_section_pages() {
        let mut pages = blog();
        pages.push(page("notes/index.md", None));
        let index = SiteIndex::build(pages, false).unwrap();
        let mut config = config(CollectionSort::DateDescending);
        config.collections[0].page_size = Some(2);
        config.collections.push(CollectionConfig {
            name: "blog-oldest".to_owned(),
            ..config.collections[0].clone()
        });
        config.collections.push(CollectionConfig {
            name: "no-hub".to_owned(),
            path: PathBuf::from("missing"),
            ..config.collections[0].clone()
        });
        let members = collection_members(&index, &config).unwrap();

        let paginations = paginations(&index, &config, &members);
        assert_eq!(paginations.len(), 1, "one per published section page");
        let blog = &paginations[0];
        assert_eq!(index.page(blog.hub).source, Path::new("blog/index.md"));
        assert_eq!(blog.members, members["blog"]);
        assert_eq!(blog.page_count(), 2);
    }

    #[test]
    fn paginated_route_paths() {
        assert_eq!(paginated_route_path(Some("blog"), 2), "blog/page/2");
        assert_eq!(
            paginated_route_path(Some("news/all"), 10),
            "news/all/page/10"
        );
        assert_eq!(paginated_route_path(None, 3), "page/3");
    }

    #[test]
    fn directory_prefixes_match_whole_names() {
        let blog = Path::new("blog");
        assert!(is_below(Path::new("blog/post.md"), blog));
        assert!(is_below(Path::new("blog/2026/post.md"), blog));
        assert!(!is_below(Path::new("blogroll.md"), blog));
        assert!(!is_below(Path::new("blogs/post.md"), blog));
    }
}
