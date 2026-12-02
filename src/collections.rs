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

/// Whether a content-relative source path lies inside a collection directory.
pub fn is_below(source: &Path, collection_path: &str) -> bool {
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
            modified: None,
        }
    }

    fn config(sort: CollectionSort) -> SiteConfig {
        SiteConfig {
            title: "Site".to_owned(),
            collections: vec![CollectionConfig {
                name: "blog".to_owned(),
                path: "blog".to_owned(),
                sort,
                page_size: None,
                feed: None,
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

    #[test]
    fn directory_prefixes_match_whole_names() {
        assert!(is_below(Path::new("blog/post.md"), "blog"));
        assert!(is_below(Path::new("blog/2026/post.md"), "blog"));
        assert!(!is_below(Path::new("blogroll.md"), "blog"));
        assert!(!is_below(Path::new("blogs/post.md"), "blog"));
    }
}
