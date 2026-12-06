//! Taxonomies such as tags: published pages grouped by the terms they list.

use {
    crate::{
        assets::is_public_site_path,
        config::SiteConfig,
        content::{ContentError, ContentPage},
        index::{PageId, SiteIndex},
    },
    std::{cmp::Ordering, collections::BTreeMap},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taxonomy {
    pub name: String,
    /// Content-relative directory: the list page's route path and the templates' home.
    pub path: String,
    /// Terms in name order, each with at least one published page.
    pub terms: Vec<Term>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// Used as is in the URL: `rust` is published at `<path>/rust/`.
    pub name: String,
    /// Newest first; undated pages last, by title.
    pub pages: Vec<PageId>,
}

impl Taxonomy {
    /// Template names of the list and term layouts, inside the taxonomy's directory.
    pub fn layouts(&self) -> (String, String) {
        (
            format!("{}/_list.html", self.path),
            format!("{}/_term.html", self.path),
        )
    }

    pub fn term_route_path(&self, term: &Term) -> String {
        format!("{}/{}", self.path, term.name)
    }
}

/// Group published pages by the terms of every configured taxonomy.
pub fn build_taxonomies(
    config: &SiteConfig,
    index: &SiteIndex,
) -> Result<Vec<Taxonomy>, Vec<ContentError>> {
    let mut taxonomies = Vec::new();
    let mut errors = Vec::new();
    for taxonomy in &config.taxonomies {
        let mut terms: BTreeMap<String, Vec<PageId>> = BTreeMap::new();
        for (page_id, page) in index.pages().iter().enumerate() {
            match page_terms(page, &taxonomy.name) {
                Ok(page_terms) => {
                    for term in page_terms {
                        let pages = terms.entry(term).or_default();
                        if !pages.contains(&page_id) {
                            pages.push(page_id);
                        }
                    }
                }
                Err(message) => errors.push(ContentError::Page {
                    path: page.source.clone(),
                    message,
                }),
            }
        }

        let mut terms: Vec<_> = terms
            .into_iter()
            .map(|(name, mut pages)| {
                pages
                    .sort_by(|&first, &second| newest_first(index.page(first), index.page(second)));
                Term { name, pages }
            })
            .collect();
        terms.sort_by(|first, second| {
            let folded = first.name.to_lowercase().cmp(&second.name.to_lowercase());
            folded.then_with(|| first.name.cmp(&second.name))
        });
        // On case-insensitive file systems `Rust/` and `rust/` would be the same directory.
        for pair in terms.windows(2) {
            if pair[0].name.to_lowercase() == pair[1].name.to_lowercase() {
                errors.push(ContentError::Page {
                    path: index.page(pair[1].pages[0]).source.clone(),
                    message: format!(
                        "`{}` terms `{}` and `{}` differ only in case",
                        taxonomy.name, pair[0].name, pair[1].name
                    ),
                });
            }
        }
        taxonomies.push(Taxonomy {
            name: taxonomy.name.clone(),
            path: taxonomy.path.clone(),
            terms,
        });
    }

    if errors.is_empty() {
        Ok(taxonomies)
    } else {
        Err(errors)
    }
}

/// The terms a page lists in the frontmatter field named after the taxonomy.
fn page_terms(page: &ContentPage, taxonomy: &str) -> Result<Vec<String>, String> {
    let terms = if taxonomy == "tags" {
        page.metadata.tags.clone()
    } else {
        page.metadata
            .terms
            .get(taxonomy)
            .cloned()
            .unwrap_or_default()
    };
    for term in &terms {
        let is_segment = !term.contains('/') && is_public_site_path(term) && term.trim() == term;
        if !is_segment {
            return Err(format!(
                "`{taxonomy}` term {term:?} must work as one URL segment: no slashes, no \
                 surrounding spaces, not starting with `.` or `_`, and a name Windows can store \
                 (no `<>:\"|?*`, no trailing `.`, not a device name such as `aux`)"
            ));
        }
    }
    Ok(terms)
}

fn newest_first(first: &ContentPage, second: &ContentPage) -> Ordering {
    match (first.metadata.date, second.metadata.date) {
        (Some(first_date), Some(second_date)) => second_date.cmp(&first_date),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
    .then_with(|| first.metadata.title.cmp(&second.metadata.title))
    .then_with(|| first.route_path.cmp(&second.route_path))
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        crate::{config::TaxonomyConfig, metadata::Metadata, routing::route_path_for_source},
        std::path::{Path, PathBuf},
        time::{Date, Month, Time, UtcOffset},
    };

    fn page(source: &str, tags: &[&str], day: Option<u8>) -> ContentPage {
        ContentPage {
            source: PathBuf::from(source),
            route_path: route_path_for_source(Path::new(source)).unwrap(),
            metadata: Metadata {
                title: source.to_owned(),
                tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
                date: day.map(|day| {
                    Date::from_calendar_date(2026, Month::January, day)
                        .unwrap()
                        .with_time(Time::MIDNIGHT)
                        .assume_offset(UtcOffset::UTC)
                }),
                ..Metadata::default()
            },
            markdown: String::new(),
            markdown_line: 0,
            modified: None,
        }
    }

    fn config(names: &[&str]) -> SiteConfig {
        SiteConfig {
            title: "Site".to_owned(),
            taxonomies: names
                .iter()
                .map(|name| TaxonomyConfig {
                    name: (*name).to_owned(),
                    path: (*name).to_owned(),
                })
                .collect(),
            ..SiteConfig::default()
        }
    }

    fn summary(index: &SiteIndex, taxonomy: &Taxonomy) -> Vec<(String, Vec<String>)> {
        taxonomy
            .terms
            .iter()
            .map(|term| {
                let pages = term
                    .pages
                    .iter()
                    .map(|&page_id| index.page(page_id).source.display().to_string());
                (term.name.clone(), pages.collect())
            })
            .collect()
    }

    #[test]
    fn groups_pages_by_tag_newest_first() {
        let index = SiteIndex::build(
            vec![
                page("index.md", &[], None),
                page("journal/old.md", &["rust", "osdev"], Some(1)),
                page("journal/new.md", &["rust"], Some(9)),
                page("notes/undated.md", &["rust", "Zig"], None),
                page("journal/twice.md", &["osdev", "osdev"], Some(5)),
            ],
            false,
        )
        .unwrap();
        let taxonomies = build_taxonomies(&config(&["tags"]), &index).unwrap();

        assert_eq!(
            summary(&index, &taxonomies[0]),
            [
                (
                    "osdev".to_owned(),
                    vec!["journal/twice.md".to_owned(), "journal/old.md".to_owned()]
                ),
                (
                    "rust".to_owned(),
                    vec![
                        "journal/new.md".to_owned(),
                        "journal/old.md".to_owned(),
                        "notes/undated.md".to_owned()
                    ]
                ),
                ("Zig".to_owned(), vec!["notes/undated.md".to_owned()]),
            ]
        );
        assert_eq!(
            taxonomies[0].layouts(),
            ("tags/_list.html".to_owned(), "tags/_term.html".to_owned())
        );
        assert_eq!(
            taxonomies[0].term_route_path(&taxonomies[0].terms[1]),
            "tags/rust"
        );
    }

    #[test]
    fn drafts_contribute_no_terms() {
        let mut draft = page("journal/draft.md", &["secret"], Some(1));
        draft.metadata.draft = true;
        let index =
            SiteIndex::build(vec![page("index.md", &["public"], None), draft], false).unwrap();
        let taxonomies = build_taxonomies(&config(&["tags"]), &index).unwrap();
        let names: Vec<_> = taxonomies[0]
            .terms
            .iter()
            .map(|term| term.name.as_str())
            .collect();
        assert_eq!(names, ["public"]);
    }

    #[test]
    fn other_taxonomies_read_their_own_field() {
        let mut linked = page("journal/a.md", &[], Some(1));
        linked
            .metadata
            .terms
            .insert("category".to_owned(), vec!["link".to_owned()]);
        let mut quoted = page("journal/b.md", &["rust"], Some(2));
        quoted.metadata.terms.insert(
            "category".to_owned(),
            vec!["quote".to_owned(), "link".to_owned()],
        );

        let index = SiteIndex::build(vec![linked, quoted], false).unwrap();
        let taxonomies = build_taxonomies(&config(&["category", "tags"]), &index).unwrap();
        let names = |taxonomy: &Taxonomy| {
            taxonomy
                .terms
                .iter()
                .map(|term| term.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&taxonomies[0]), ["link", "quote"]);
        assert_eq!(names(&taxonomies[1]), ["rust"]);
    }

    #[test]
    fn rejects_unusable_terms() {
        for term in [
            "", "a/b", ".hidden", "_private", " padded", "a\\b", "aux", "Con", "old*", "c++?",
            "v1.",
        ] {
            let index = SiteIndex::build(vec![page("index.md", &[term], None)], false).unwrap();
            let errors = build_taxonomies(&config(&["tags"]), &index).unwrap_err();
            assert!(
                errors[0]
                    .to_string()
                    .contains("must work as one URL segment"),
                "{term:?}"
            );
        }
        let index = SiteIndex::build(
            vec![page("a.md", &["Rust"], None), page("b.md", &["rust"], None)],
            false,
        )
        .unwrap();
        let errors = build_taxonomies(&config(&["tags"]), &index).unwrap_err();
        assert!(
            errors[0]
                .to_string()
                .contains("terms `Rust` and `rust` differ only in case"),
            "{}",
            errors[0]
        );
    }
}
