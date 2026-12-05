//! Citations: BibLaTeX files shared by the whole site, cited from Markdown as `[@key]` and
//! formatted with a CSL style by `hayagriva`.

use {
    crate::{content::ContentError, kdl_fields::line_and_column, links::escape},
    hayagriva::{
        BibliographyDriver, BibliographyRequest, CitationItem, CitationRequest, ElemChild,
        ElemMeta, Entry, Formatting, Library, SpecificLocator,
        archive::{ArchivedStyle, locales},
        citationberg::{
            FontStyle, FontVariant, FontWeight, IndependentStyle, Locale, Style, TextDecoration,
            VerticalAlign, taxonomy::Locator,
        },
        io::{BibLaTeXError, from_biblatex_str},
        types::{EntryType, Publisher},
    },
    std::{
        collections::HashMap,
        fs,
        path::{Path, PathBuf},
    },
};

/// The `id` of a reference list entry, which citations link to.
pub fn reference_id(key: &str) -> String {
    format!("ref-{key}")
}

/// One entry of a page's reference list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The entry's key in the BibLaTeX file.
    pub key: String,
    /// The entry's label, such as `[1]`, for numbered styles; `None` for author-date styles.
    pub label: Option<String>,
    /// The formatted entry.
    pub html: String,
}

/// A page's citations, formatted.
#[derive(Debug, Default)]
pub struct FormattedCitations {
    /// The HTML of each citation, in the order they were given.
    pub citations: Vec<String>,
    /// Every cited entry, in the style's order.
    pub references: Vec<Reference>,
}

/// Every entry of the site's BibLaTeX files and the style to cite them in.
pub struct Bibliography {
    library: Library,
    style: IndependentStyle,
    locales: Vec<Locale>,
}

impl Bibliography {
    /// Load BibLaTeX files, given as (path, contents). A key defined twice, even in different
    /// files, is an error.
    pub fn new(files: &[(&Path, &str)], style_name: &str) -> Result<Self, Vec<ContentError>> {
        let mut library = Library::new();
        let mut errors = Vec::new();
        let mut first_definition: HashMap<String, &Path> = HashMap::new();
        for &(path, text) in files {
            let source_error = |offset: usize, message: String| {
                let (line, column) = line_and_column(text, offset);
                ContentError::Source {
                    path: path.to_owned(),
                    line,
                    column,
                    message,
                }
            };
            match from_biblatex_str(text) {
                Ok(file_library) => {
                    for entry in file_library.iter() {
                        let key = entry.key();
                        match first_definition.get(key) {
                            Some(first_path) => errors.push(ContentError::Page {
                                path: path.to_owned(),
                                message: format!(
                                    "the citation key `{key}` is also defined in {}",
                                    first_path.display()
                                ),
                            }),
                            None => {
                                first_definition.insert(key.to_owned(), path);
                                library.push(&with_institution_as_publisher(entry));
                            }
                        }
                    }
                }
                Err(file_errors) => errors.extend(file_errors.into_iter().map(|error| {
                    let offset = match &error {
                        BibLaTeXError::Parse(parse_error) => parse_error.span.start,
                        BibLaTeXError::Type(type_error) => type_error.span.start,
                    };
                    source_error(offset, error.to_string())
                })),
            }
        }
        let style = match ArchivedStyle::by_name(style_name).map(ArchivedStyle::get) {
            Some(Style::Independent(style)) => style,
            _ => {
                errors.push(ContentError::Template {
                    message: format!("`{style_name}` is not a known citation style"),
                });
                return Err(errors);
            }
        };
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(Self {
            library,
            style,
            locales: locales(),
        })
    }

    /// Format one page's citations. Each is the label of a `[@key]` link, such as
    /// `@knuth84; @lamport94, p. 12`.
    pub fn cite(&self, citations: &[String]) -> Result<FormattedCitations, Vec<String>> {
        let mut problems = Vec::new();
        let mut keys_per_citation = Vec::with_capacity(citations.len());
        let mut driver = BibliographyDriver::new();
        for citation in citations {
            let mut keys = Vec::new();
            let mut items = Vec::new();
            for part in citation.split(';') {
                match self.citation_item(part.trim()) {
                    Ok((key, item)) => {
                        keys.push(key);
                        items.push(item);
                    }
                    Err(problem) => problems.push(problem),
                }
            }
            driver.citation(CitationRequest::from_items(
                items,
                &self.style,
                &self.locales,
            ));
            keys_per_citation.push(keys);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let rendered = driver.finish(BibliographyRequest {
            style: &self.style,
            locale: None,
            locale_files: &self.locales,
        });
        let citations = rendered
            .citations
            .iter()
            .zip(&keys_per_citation)
            .map(|(citation, keys)| {
                let mut html = String::new();
                write_html(&citation.citation.0, &mut html, &|item_index| {
                    keys.get(item_index).map(|key| reference_id(key))
                });
                format!("<span class=\"citation\">{html}</span>")
            })
            .collect();
        let references = rendered
            .bibliography
            .map(|bibliography| bibliography.items)
            .unwrap_or_default()
            .into_iter()
            .map(|item| {
                let render = |children: &[ElemChild]| {
                    let mut html = String::new();
                    write_html(children, &mut html, &|_| None);
                    html
                };
                Reference {
                    label: item
                        .first_field
                        .map(|first_field| render(std::slice::from_ref(&first_field))),
                    html: render(&item.content.0),
                    key: item.key,
                }
            })
            .collect();
        Ok(FormattedCitations {
            citations,
            references,
        })
    }

    /// One cited entry, `@key` with an optional locator after a comma: `@key, p. 12`.
    fn citation_item<'a>(
        &'a self,
        part: &'a str,
    ) -> Result<(&'a str, CitationItem<'a, hayagriva::Entry>), String> {
        let Some(part) = part.strip_prefix('@') else {
            return Err(format!(
                "`{part}` in a citation is not a key; cite as `[@key]` or `[@a; @b, p. 12]`"
            ));
        };
        let (key, locator) = match part.split_once(',') {
            Some((key, locator)) => (key.trim(), Some(parse_locator(locator.trim())?)),
            None => (part.trim(), None),
        };
        let entry = self
            .library
            .get(key)
            .ok_or_else(|| format!("no bibliography entry has the citation key `{key}`"))?;
        Ok((key, CitationItem::with_locator(entry, locator)))
    }
}

/// A report or thesis whose institution is its publisher, as citeproc and Zotero treat them.
///
/// `hayagriva` imports BibLaTeX's `institution` as the CSL `authority`, which styles such as IEEE do
/// not print for reports and theses, so the institution would be missing from their references.
fn with_institution_as_publisher(entry: &Entry) -> Entry {
    let mut entry = entry.clone();
    let has_publisher_name = entry
        .publisher()
        .is_some_and(|publisher| publisher.name().is_some());
    if matches!(entry.entry_type(), EntryType::Report | EntryType::Thesis)
        && !has_publisher_name
        && let Some(institution) = entry.organization().cloned()
    {
        let location = entry
            .publisher()
            .and_then(|publisher| publisher.location().cloned());
        entry.set_publisher(Publisher::new(Some(institution), location));
    }
    entry
}

/// Locator terms as Pandoc writes them, longest first where one is a prefix of another.
const LOCATOR_TERMS: &[(&str, Locator)] = &[
    ("pages", Locator::Page),
    ("page", Locator::Page),
    ("pp.", Locator::Page),
    ("p.", Locator::Page),
    ("chapter", Locator::Chapter),
    ("chap.", Locator::Chapter),
    ("ch.", Locator::Chapter),
    ("section", Locator::Section),
    ("sec.", Locator::Section),
    ("§§", Locator::Section),
    ("§", Locator::Section),
    ("figure", Locator::Figure),
    ("fig.", Locator::Figure),
    ("volume", Locator::Volume),
    ("vol.", Locator::Volume),
    ("paragraph", Locator::Paragraph),
    ("para.", Locator::Paragraph),
    ("line", Locator::Line),
    ("l.", Locator::Line),
];

/// `p. 12` or `sec. 3`; a bare number is a page, as in Pandoc.
fn parse_locator(text: &str) -> Result<SpecificLocator<'_>, String> {
    if text.starts_with(|character: char| character.is_ascii_digit()) {
        return Ok(SpecificLocator(
            Locator::Page,
            hayagriva::LocatorPayload::Str(text),
        ));
    }
    LOCATOR_TERMS
        .iter()
        .find_map(|&(term, locator)| {
            let value = text.strip_prefix(term)?.trim_start();
            (!value.is_empty()).then_some(SpecificLocator(
                locator,
                hayagriva::LocatorPayload::Str(value),
            ))
        })
        .ok_or_else(|| {
            format!(
                "`{text}` is not a known locator; write a number, or a term such as `p. 12`, \
                 `ch. 3` or `sec. 2.1`"
            )
        })
}

/// Formatted text as HTML elements rather than `hayagriva`'s inline styles, with every text
/// escaped. Elements of a cited entry are linked to `entry_link(item index)` when it gives one.
// shortcut: block displays (`display="block"` and friends) are written inline; no built-in
// numeric style needs them for HTML, revisit if one does.
fn write_html(
    children: &[ElemChild],
    html: &mut String,
    entry_link: &dyn Fn(usize) -> Option<String>,
) {
    for child in children {
        match child {
            ElemChild::Text(formatted) => {
                write_formatted(&formatted.text, &formatted.formatting, html);
            }
            ElemChild::Elem(element) => match element.meta {
                Some(ElemMeta::Entry(item_index)) if let Some(id) = entry_link(item_index) => {
                    html.push_str(&format!("<a href=\"#{}\">", escape(&id)));
                    write_html(&element.children.0, html, entry_link);
                    html.push_str("</a>");
                }
                _ => write_html(&element.children.0, html, entry_link),
            },
            ElemChild::Markup(text) => html.push_str(&escape(text)),
            ElemChild::Link { text, url } => {
                html.push_str(&format!("<a href=\"{}\">", escape(url)));
                write_formatted(&text.text, &text.formatting, html);
                html.push_str("</a>");
            }
            ElemChild::Transparent { .. } => {}
        }
    }
}

fn write_formatted(text: &str, formatting: &Formatting, html: &mut String) {
    let mut closing_tags = Vec::new();
    let mut open = |opening: &str, closing: &'static str| {
        html.push_str(opening);
        closing_tags.push(closing);
    };
    if formatting.font_style == FontStyle::Italic {
        open("<em>", "</em>");
    }
    if formatting.font_weight == FontWeight::Bold {
        open("<strong>", "</strong>");
    }
    if formatting.font_variant == FontVariant::SmallCaps {
        open("<span class=\"small-caps\">", "</span>");
    }
    if formatting.text_decoration == TextDecoration::Underline {
        open("<u>", "</u>");
    }
    match formatting.vertical_align {
        VerticalAlign::Sup => open("<sup>", "</sup>"),
        VerticalAlign::Sub => open("<sub>", "</sub>"),
        VerticalAlign::None | VerticalAlign::Baseline => {}
    }
    html.push_str(&escape(text));
    for closing in closing_tags.into_iter().rev() {
        html.push_str(closing);
    }
}

/// Read the BibLaTeX files of `bibliography` in `site.kdl`, relative to the project root.
pub fn load_bibliography(
    project_root: &Path,
    files: &[PathBuf],
    style_name: &str,
) -> Result<Bibliography, Vec<ContentError>> {
    let mut texts = Vec::with_capacity(files.len());
    let mut errors = Vec::new();
    for file in files {
        let path = project_root.join(file);
        match fs::read_to_string(&path) {
            Ok(text) => texts.push((path, text)),
            Err(source) => errors.push(ContentError::Read { path, source }),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let files: Vec<_> = texts
        .iter()
        .map(|(path, text)| (path.as_path(), text.as_str()))
        .collect();
    Bibliography::new(&files, style_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFERENCES: &str = r"
@article{clark1985upcalls,
  title = {The Structuring of Systems Using Upcalls},
  author = {Clark, David D.},
  journal = {ACM SIGOPS Operating Systems Review},
  volume = {19}, number = {5}, pages = {171--180}, year = {1985},
  doi = {10.1145/323627.323645}
}
@inproceedings{goyal1996,
  title = {A Hierarchial {{CPU}} Scheduler for Multimedia <Operating> Systems},
  booktitle = {Proceedings of the Second {{USENIX}} Symposium on {{Operating}} Systems Design and Implementation},
  author = {Goyal, Pawan and Guo, Xingang and Vin, Harrick M.},
  date = {1996-10-28},
  pages = {107--121},
}
";

    fn bibliography(style: &str) -> Bibliography {
        Bibliography::new(&[(Path::new("refs.bib"), REFERENCES)], style).unwrap()
    }

    fn cite(citations: &[&str]) -> FormattedCitations {
        let citations: Vec<_> = citations
            .iter()
            .map(|&citation| citation.to_owned())
            .collect();
        bibliography("ieee").cite(&citations).unwrap()
    }

    #[test]
    fn numbers_entries_in_citation_order_and_links_them() {
        let formatted = cite(&["@goyal1996", "@clark1985upcalls; @goyal1996, p. 110"]);
        assert_eq!(
            formatted.citations[0],
            "<span class=\"citation\"><a href=\"#ref-goyal1996\">[1]</a></span>"
        );
        assert_eq!(
            formatted.citations[1],
            concat!(
                "<span class=\"citation\"><a href=\"#ref-goyal1996\">[1, p. 110]</a>, ",
                "<a href=\"#ref-clark1985upcalls\">[2]</a></span>"
            )
        );

        let keys: Vec<_> = formatted
            .references
            .iter()
            .map(|reference| reference.key.as_str())
            .collect();
        assert_eq!(keys, ["goyal1996", "clark1985upcalls"]);
        assert_eq!(formatted.references[0].label.as_deref(), Some("[1]"));
        assert_eq!(formatted.references[1].label.as_deref(), Some("[2]"));
    }

    #[test]
    fn entries_use_elements_and_escape_text() {
        let formatted = cite(&["@clark1985upcalls", "@goyal1996"]);
        let clark = &formatted.references[0].html;
        assert!(
            clark.contains("<em>ACM SIGOPS Operating Systems Review</em>"),
            "{clark}"
        );
        assert!(
            clark.contains("<a href=\"https://doi.org/10.1145/323627.323645\">"),
            "{clark}"
        );
        assert!(!clark.contains("style="), "{clark}");
        let goyal = &formatted.references[1].html;
        assert!(
            goyal.contains("Multimedia &lt;Operating&gt; Systems"),
            "{goyal}"
        );
    }

    #[test]
    fn author_date_styles_have_no_labels() {
        let formatted = bibliography("apa")
            .cite(&["@clark1985upcalls".to_owned()])
            .unwrap();
        assert!(
            formatted.citations[0].contains("Clark"),
            "{}",
            formatted.citations[0]
        );
        assert_eq!(formatted.references[0].label, None);
    }

    #[test]
    fn bad_citations_are_reported() {
        let problems = bibliography("ieee")
            .cite(&[
                "@missing; clark1985upcalls".to_owned(),
                "@goyal1996, frobnicate 3".to_owned(),
            ])
            .unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("`missing`"), "{}", problems[0]);
        assert!(problems[1].contains("is not a key"), "{}", problems[1]);
        assert!(
            problems[2].contains("not a known locator"),
            "{}",
            problems[2]
        );
    }

    #[test]
    fn reports_and_theses_name_their_institution() {
        let bibliography = Bibliography::new(
            &[(
                Path::new("refs.bib"),
                r"
@techreport{ra1988,
  title = {The Architecture of the Ra Kernel},
  author = {Bernabeu-Auban, J. M.},
  institution = {Georgia Institute of Technology},
  location = {Atlanta, GA},
  number = {GIT-ICS-87/35},
  date = {1988-01},
}
@phdthesis{wilkinson1993,
  title = {Implementing Fault Tolerance},
  author = {Wilkinson, T.},
  institution = {City University},
  date = {1993-07},
}
@techreport{published1990,
  title = {Already Has a Publisher},
  author = {Doe, J.},
  institution = {Some Lab},
  publisher = {Real Press},
  date = {1990},
}",
            )],
            "ieee",
        )
        .unwrap();
        let formatted = bibliography
            .cite(&["@ra1988; @wilkinson1993; @published1990".to_owned()])
            .unwrap();
        let html = |key: &str| {
            formatted
                .references
                .iter()
                .find(|reference| reference.key == key)
                .unwrap()
                .html
                .clone()
        };
        let report = html("ra1988");
        assert!(
            report.contains("Georgia Institute of Technology, Atlanta, GA"),
            "{report}"
        );
        let thesis = html("wilkinson1993");
        assert!(thesis.contains("City University"), "{thesis}");
        let published = html("published1990");
        assert!(published.contains("Real Press"), "{published}");
        assert!(!published.contains("Some Lab"), "{published}");
    }

    #[test]
    fn locators() {
        let locator = |text| parse_locator(text).map(|SpecificLocator(locator, _)| locator);
        assert_eq!(locator("12"), Ok(Locator::Page));
        assert_eq!(locator("pp. 3-4"), Ok(Locator::Page));
        assert_eq!(locator("ch. 3"), Ok(Locator::Chapter));
        assert_eq!(locator("§ 2.1"), Ok(Locator::Section));
        assert!(locator("p.").is_err());
    }

    #[test]
    fn duplicate_keys_and_unknown_styles_are_errors() {
        let errors = Bibliography::new(
            &[
                (Path::new("a.bib"), REFERENCES),
                (Path::new("b.bib"), REFERENCES),
            ],
            "ieee",
        )
        .err()
        .unwrap();
        assert_eq!(errors.len(), 2);
        assert!(
            errors[0]
                .to_string()
                .starts_with("b.bib: the citation key `clark1985upcalls` is also defined in a.bib"),
            "{}",
            errors[0]
        );

        let errors = Bibliography::new(&[(Path::new("a.bib"), "")], "no-such-style")
            .err()
            .unwrap();
        assert!(errors[0].to_string().contains("not a known citation style"));
    }

    #[test]
    fn syntax_errors_point_into_the_file() {
        let errors = Bibliography::new(
            &[(Path::new("a.bib"), "@article{x,\n  title = {unclosed\n")],
            "ieee",
        )
        .err()
        .unwrap();
        assert!(errors[0].to_string().starts_with("a.bib:"), "{}", errors[0]);
    }
}
