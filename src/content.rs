//! Discovery and loading of Markdown pages.

use {
    crate::{
        kdl_fields::line_and_column,
        metadata::{Metadata, parse_source},
        routing::{route_path_for_source, split_date_prefix},
    },
    std::{
        fmt, fs,
        path::{Path, PathBuf},
    },
    thiserror::Error,
    time::OffsetDateTime,
    walkdir::WalkDir,
};

#[derive(Debug, Clone)]
pub struct ContentPage {
    /// Path relative to the content root; the stable page identity.
    pub source: PathBuf,
    /// Path-derived route; `slug` is not applied here.
    pub route_path: Option<String>,
    pub metadata: Metadata,
    /// Markdown without frontmatter.
    pub markdown: String,
    /// Lines of the source file before `markdown`, to turn positions in it into file lines.
    pub markdown_line: usize,
    /// The source file's modification time, to the second, if the platform reports one.
    pub modified: Option<OffsetDateTime>,
}

impl ContentPage {
    /// The frontmatter `updated` value, or else the source file's modification time.
    pub fn updated(&self) -> Option<OffsetDateTime> {
        self.metadata.updated.or(self.modified)
    }
}

#[derive(Debug, Error)]
pub enum ContentError {
    #[error("{}:{line}:{column}: {message}", path.display())]
    Source {
        path: PathBuf,
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{}: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: {message}", path.display())]
    Page { path: PathBuf, message: String },
    #[error("{message}")]
    Template { message: String },
    #[error("`{output}` is produced by both {} and {}", first.display(), second.display())]
    Collision {
        output: String,
        first: PathBuf,
        second: PathBuf,
    },
    #[error(
        "`{output}` cannot be published from {}: Windows cannot store a file named `{segment}` \
         (no `<>:\"|?*` or control characters, no trailing `.` or space, no device names such \
         as `aux`)",
        path.display()
    )]
    NonPortable {
        output: String,
        segment: String,
        path: PathBuf,
    },
    #[error(
        "`{first_output}` and `{second_output}` differ only in letter case or Unicode \
         normalization and are the same file on case-insensitive file systems; produced by {} \
         and {}",
        first.display(),
        second.display()
    )]
    SpellingCollision {
        first_output: String,
        second_output: String,
        first: PathBuf,
        second: PathBuf,
    },
    /// One page's outputs, its own and an alias's redirect, that are one file on such systems.
    #[error(
        "{}: the alias `{second_output}` differs from `{first_output}` only in letter case or \
         Unicode normalization, and both are the same file on case-insensitive file systems; \
         remove the alias",
        path.display()
    )]
    AliasSpellingCollision {
        first_output: String,
        second_output: String,
        path: PathBuf,
    },
    #[error("cannot copy {}: {source}", path.display())]
    Copy {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot list content: {0}")]
    Walk(#[from] walkdir::Error),
    #[error("{}: path is not valid UTF-8", .0.display())]
    NonUtf8Path(PathBuf),
}

/// Every problem found while loading, so that authors can fix them in one go.
#[derive(Debug, Error)]
pub struct ContentErrors(pub Vec<ContentError>);

impl fmt::Display for ContentErrors {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, error) in self.0.iter().enumerate() {
            if index > 0 {
                writeln!(formatter)?;
            }
            write!(formatter, "{error}")?;
        }
        Ok(())
    }
}

/// Load all public pages below `content_root`, in a deterministic order. `taxonomies` are the
/// taxonomy names declared in `site.kdl`, accepted as frontmatter fields.
pub fn load_content(
    content_root: &Path,
    taxonomies: &[String],
) -> Result<Vec<ContentPage>, ContentErrors> {
    let mut pages = Vec::new();
    let mut errors = Vec::new();

    for entry in WalkDir::new(content_root).sort_by_file_name() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                errors.push(error.into());
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }
        match load_page(content_root, entry.path(), taxonomies) {
            Ok(page) => pages.extend(page),
            Err(error) => errors.push(error),
        }
    }

    if errors.is_empty() {
        Ok(pages)
    } else {
        Err(ContentErrors(errors))
    }
}

/// Returns `None` for files that are not public pages.
fn load_page(
    content_root: &Path,
    path: &Path,
    taxonomies: &[String],
) -> Result<Option<ContentPage>, ContentError> {
    let source = path
        .strip_prefix(content_root)
        .expect("walked files are below the content root");
    if source.to_str().is_none() {
        return Err(ContentError::NonUtf8Path(path.to_owned()));
    }
    let Some(route_path) = route_path_for_source(source) else {
        return Ok(None);
    };

    let text = fs::read_to_string(path).map_err(|error| ContentError::Read {
        path: path.to_owned(),
        source: error,
    })?;
    let (mut metadata, markdown) = parse_source(&text, taxonomies).map_err(|error| {
        let (line, column) = line_and_column(&text, error.offset);
        ContentError::Source {
            path: path.to_owned(),
            line,
            column,
            message: error.message,
        }
    })?;

    apply_file_name_date(source, &mut metadata).map_err(|message| ContentError::Page {
        path: path.to_owned(),
        message,
    })?;

    let modified = fs::metadata(path)
        .and_then(|file_metadata| file_metadata.modified())
        .ok()
        .and_then(|modified| OffsetDateTime::from(modified).replace_nanosecond(0).ok());

    Ok(Some(ContentPage {
        source: source.to_owned(),
        route_path,
        metadata,
        markdown: markdown.to_owned(),
        markdown_line: text[..text.len() - markdown.len()].matches('\n').count(),
        modified,
    }))
}

/// A `YYYY-MM-DD-` file name prefix supplies `date` when frontmatter has none. When both exist, the
/// date parts must agree; frontmatter may add a time and an offset.
fn apply_file_name_date(source: &Path, metadata: &mut Metadata) -> Result<(), String> {
    let is_index = source.file_name().is_some_and(|name| name == "index.md");
    let Some(stem) = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|_| !is_index)
    else {
        return Ok(());
    };
    let Some((file_date, _)) = split_date_prefix(stem)? else {
        return Ok(());
    };
    match metadata.date {
        None => {
            let midnight = file_date
                .with_time(time::Time::MIDNIGHT)
                .assume_offset(time::UtcOffset::UTC);
            metadata.date = Some(midnight);
        }
        Some(date) if date.date() != file_date => {
            return Err(format!(
                "the file name date {file_date} does not match `date` {}",
                date.date()
            ));
        }
        Some(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use {super::*, tempfile::TempDir};

    fn content(files: &[(&str, &str)]) -> TempDir {
        let root = TempDir::new().unwrap();
        for (path, text) in files {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn loads_public_pages_with_distinct_sources() {
        let page = "+++\ntitle \"Page\"\n+++\nBody";
        let root = content(&[
            ("index.md", page),
            ("products/index.md", page),
            ("products/metta/index.md", page),
            ("products/metta/logo.svg", "<svg/>"),
            ("products/metta/_layout.html", "layout"),
            ("_drafts/broken.md", "not a page"),
            (".git/broken.md", "not a page"),
        ]);
        let pages = load_content(root.path(), &[]).unwrap();

        let loaded: Vec<_> = pages
            .iter()
            .map(|page| (page.source.as_path(), page.route_path.as_deref()))
            .collect();
        assert_eq!(
            loaded,
            [
                (Path::new("index.md"), None),
                (Path::new("products/index.md"), Some("products")),
                (Path::new("products/metta/index.md"), Some("products/metta")),
            ]
        );
        assert!(pages.iter().all(|page| page.markdown == "Body"));
        // `Body` is on the fourth line: three lines of frontmatter come before it.
        assert!(pages.iter().all(|page| page.markdown_line == 3));
    }

    #[test]
    fn reports_every_error_with_its_position() {
        let root = content(&[
            ("bare.md", "# No frontmatter"),
            ("good.md", "+++\ntitle \"Good\"\n+++\n"),
            ("nested/typo.md", "+++\ntitle \"Typo\"\n  wieght 1\n+++\n"),
        ]);
        let report = load_content(root.path(), &[]).unwrap_err().to_string();

        let lines: Vec<_> = report.lines().collect();
        assert_eq!(lines.len(), 2, "{report}");
        assert!(
            lines[0].starts_with(&format!(
                "{}:1:1: missing frontmatter",
                root.path().join("bare.md").display()
            )),
            "{report}"
        );
        assert!(
            lines[1].starts_with(&format!(
                "{}:3:3: `wieght`",
                root.path().join("nested").join("typo.md").display()
            )),
            "{report}"
        );
    }

    #[test]
    fn file_name_dates_fill_or_must_match_frontmatter() {
        let root = content(&[
            ("journal/2024-11-08-plain.md", "+++\ntitle \"Plain\"\n+++\n"),
            (
                "journal/2024-11-08-timed.md",
                "+++\ntitle \"Timed\"\ndate \"2024-11-08T21:30:00-05:00\"\n+++\n",
            ),
            ("journal/undated.md", "+++\ntitle \"Undated\"\n+++\n"),
        ]);
        let pages = load_content(root.path(), &[]).unwrap();
        let date = |source: &str| {
            let page = pages
                .iter()
                .find(|page| page.source == Path::new(source))
                .unwrap();
            page.metadata.date.map(|date| date.to_string())
        };

        assert_eq!(
            date("journal/2024-11-08-plain.md").as_deref(),
            Some("2024-11-08 0:00:00.0 +00:00:00")
        );
        // Frontmatter wins when the date parts agree, keeping its time and offset.
        assert_eq!(
            date("journal/2024-11-08-timed.md").as_deref(),
            Some("2024-11-08 21:30:00.0 -05:00:00")
        );
        assert_eq!(date("journal/undated.md"), None);
        let route_paths: Vec<_> = pages
            .iter()
            .map(|page| page.route_path.clone().unwrap())
            .collect();
        assert_eq!(
            route_paths,
            ["journal/plain", "journal/timed", "journal/undated"]
        );
    }

    #[test]
    fn file_name_date_problems_are_errors() {
        let root = content(&[
            (
                "journal/2024-11-08-mismatch.md",
                "+++\ntitle \"Mismatch\"\ndate \"2024-11-09\"\n+++\n",
            ),
            ("journal/2024-02-30-typo.md", "+++\ntitle \"Typo\"\n+++\n"),
        ]);
        let report = load_content(root.path(), &[]).unwrap_err().to_string();

        assert!(
            report.contains("2024-11-08-mismatch.md: the file name date 2024-11-08 does not match `date` 2024-11-09"),
            "{report}"
        );
        assert!(
            report.contains("2024-02-30-typo.md: the file name starts with `2024-02-30`, which is not a valid date"),
            "{report}"
        );
    }

    #[test]
    fn index_pages_ignore_dated_directory_names() {
        let root = content(&[("2024-11-08-trip/index.md", "+++\ntitle \"Trip\"\n+++\n")]);
        let pages = load_content(root.path(), &[]).unwrap();
        assert_eq!(pages[0].metadata.date, None);
        assert_eq!(pages[0].route_path.as_deref(), Some("2024-11-08-trip"));
    }

    #[test]
    fn missing_content_root_is_an_error() {
        let root = TempDir::new().unwrap();
        assert!(load_content(&root.path().join("absent"), &[]).is_err());
    }

    #[test]
    fn columns_count_characters() {
        assert_eq!(line_and_column("ab\nпривет x", 16), (2, 8));
        assert_eq!(line_and_column("", 0), (1, 1));
    }
}
