//! Colocated content assets and global static files, copied verbatim with stable URLs.

use {
    crate::content::ContentError,
    std::{
        collections::HashMap,
        fs,
        path::{Component, Path, PathBuf},
    },
    unicode_normalization::UnicodeNormalization,
    walkdir::WalkDir,
};

/// A file published at the same relative path it has in its source directory; a Sass stylesheet
/// is published as the `.css` file it compiles to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFile {
    pub source: PathBuf,
    /// Output-relative path with `/` separators.
    pub output: String,
    /// What to publish instead of the source bytes: compiled CSS for Sass stylesheets.
    pub compiled: Option<String>,
}

impl AssetFile {
    fn is_sass(&self) -> bool {
        self.source
            .extension()
            .is_some_and(|extension| extension == "scss")
    }
}

/// Whether a source-relative path may be published: no part may start with `_` or `.`.
pub fn is_public(relative_path: &Path) -> bool {
    relative_path.components().all(|component| match component {
        Component::Normal(segment) => segment
            .to_str()
            .is_some_and(|segment| !segment.starts_with(['_', '.'])),
        _ => false,
    })
}

/// Public files below `root`, excluding Markdown when `skip_markdown` is set.
///
/// A missing `root` has no assets. Symbolic links are not followed or published.
pub fn discover_assets(root: &Path, skip_markdown: bool) -> Result<Vec<AssetFile>, ContentError> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut assets = Vec::new();
    let walker = WalkDir::new(root).sort_by_file_name().into_iter();
    // Prune private directories instead of walking into them.
    let walker = walker.filter_entry(|entry| {
        entry.depth() == 0
            || entry
                .file_name()
                .to_str()
                .is_none_or(|name| !name.starts_with(['_', '.']))
    });
    for entry in walker {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative_path = entry
            .path()
            .strip_prefix(root)
            .expect("walked files are below the root");
        let is_markdown = relative_path
            .extension()
            .is_some_and(|extension| extension == "md");
        if !is_public(relative_path) || (skip_markdown && is_markdown) {
            continue;
        }
        let is_sass = relative_path
            .extension()
            .is_some_and(|extension| extension == "scss");
        let published_path = if is_sass {
            relative_path.with_extension("css")
        } else {
            relative_path.to_owned()
        };
        let output = published_path
            .iter()
            .map(|segment| segment.to_str().expect("public paths are UTF-8"))
            .collect::<Vec<_>>()
            .join("/");
        assets.push(AssetFile {
            source: entry.path().to_owned(),
            output,
            compiled: None,
        });
    }
    Ok(assets)
}

/// Whether a `/`-separated site path is canonical and public: every segment is non-empty and
/// none starts with `_` or `.`, which also rules out `.` and `..`. A `\` is rejected because
/// Windows reads it as a separator, so the path would have different segments there.
///
/// Unlike [`is_public`] this looks at the text itself: `Path::components` silently drops `.`
/// segments, so `about/./index.html` would otherwise pass as a second spelling of
/// `about/index.html`.
///
/// Every segment must also be [portable](is_portable_segment), so the site builds on Windows too.
pub fn is_public_site_path(path: &str) -> bool {
    !path.contains('\\')
        && path.split('/').all(|segment| {
            !segment.is_empty() && !segment.starts_with(['_', '.']) && is_portable_segment(segment)
        })
}

/// Whether Windows can store a file or directory with this name: no reserved characters or
/// control characters, no trailing `.` or space, and not a device name such as `aux` or
/// `con.html`, which Windows reserves whatever the extension.
pub fn is_portable_segment(segment: &str) -> bool {
    const RESERVED_NAMES: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let stem = segment.split('.').next().unwrap_or(segment);
    !segment.contains(['<', '>', ':', '"', '|', '?', '*'])
        && !segment.chars().any(char::is_control)
        && !segment.ends_with(['.', ' '])
        && !RESERVED_NAMES.contains(&stem.to_ascii_lowercase().as_str())
}

/// Report every pair of sources that would write the same output path, or a file where another
/// output needs a directory.
///
/// Outputs are compared ignoring letter case and Unicode normalization (`é` composed or as `e`
/// plus a combining accent), so a site that builds on Linux cannot silently overwrite its own
/// files when built on macOS or Windows, whose file systems treat such names as one.
pub fn find_collisions<'output>(
    outputs: impl IntoIterator<Item = (&'output str, &'output Path)>,
) -> Vec<ContentError> {
    // Keyed by the case-folded path; values keep the spelling and source seen first.
    let mut files: HashMap<String, (&str, &Path)> = HashMap::new();
    let mut directories: HashMap<String, (&str, &Path)> = HashMap::new();
    let mut errors = Vec::new();
    let mut collision = |first_output: &str, second_output: &str, first: &Path, second: &Path| {
        errors.push(if first_output == second_output {
            ContentError::Collision {
                output: first_output.to_owned(),
                first: first.to_owned(),
                second: second.to_owned(),
            }
        } else if first == second {
            // Only aliases give one source several outputs that can differ just in spelling.
            ContentError::AliasSpellingCollision {
                first_output: first_output.to_owned(),
                second_output: second_output.to_owned(),
                path: first.to_owned(),
            }
        } else {
            ContentError::SpellingCollision {
                first_output: first_output.to_owned(),
                second_output: second_output.to_owned(),
                first: first.to_owned(),
                second: second.to_owned(),
            }
        });
    };

    for (output, source) in outputs {
        let folded_output = folded(output);
        if let Some(&(first_output, first)) = files.get(&folded_output) {
            collision(first_output, output, first, source);
        } else {
            files.insert(folded_output.clone(), (output, source));
        }
        if let Some(&(first_output, first)) = directories.get(&folded_output) {
            collision(first_output, output, first, source);
        }
        for (separator, _) in output.match_indices('/') {
            let directory = &output[..separator];
            let folded_directory = folded(directory);
            if let Some(&(first_output, first)) = files.get(&folded_directory) {
                collision(first_output, directory, first, source);
            }
            directories
                .entry(folded_directory)
                .or_insert((directory, source));
        }
    }
    errors
}

/// Report every output path with a part Windows cannot store, such as a page `aux.md` or a
/// static file `old*.png`, so a site that builds on Unix builds everywhere.
pub fn find_non_portable<'output>(
    outputs: impl IntoIterator<Item = (&'output str, &'output Path)>,
) -> Vec<ContentError> {
    outputs
        .into_iter()
        .filter_map(|(output, source)| {
            let segment = output
                .split('/')
                .find(|segment| !is_portable_segment(segment))?;
            Some(ContentError::NonPortable {
                output: output.to_owned(),
                segment: segment.to_owned(),
                path: source.to_owned(),
            })
        })
        .collect()
}

/// The spelling file systems that ignore case and normalization see: lowercase, then NFC, since
/// lowercasing can leave a decomposed sequence behind.
fn folded(path: &str) -> String {
    path.to_lowercase().nfc().collect()
}

/// Copy assets by reading and writing their bytes.
///
/// Not `fs::copy`: on macOS it clones the file, and under `maudit dev` the watcher then sees a
/// change to the source of any asset edited since the server started, which reruns the build,
/// which copies again, in an endless loop.
/// Compile every Sass stylesheet among `assets` to compressed CSS, reporting every failure.
///
/// Imports resolve relative to the importing file and from `load_path`, the root of the tree the
/// stylesheets come from, so `@use "shared"` finds `_shared.scss` at the root from anywhere.
pub fn compile_sass(assets: &mut [AssetFile], load_path: &Path) -> Vec<ContentError> {
    let options = grass::Options::default()
        .style(grass::OutputStyle::Compressed)
        .load_path(load_path);
    let mut errors = Vec::new();
    for asset in assets.iter_mut().filter(|asset| asset.is_sass()) {
        match grass::from_path(&asset.source, &options) {
            Ok(css) => asset.compiled = Some(css),
            Err(error) => errors.push(ContentError::Page {
                path: asset.source.clone(),
                message: format!("cannot compile Sass: {error}"),
            }),
        }
    }
    errors
}

pub fn copy_assets(assets: &[AssetFile], output_dir: &Path) -> Result<(), ContentError> {
    for asset in assets {
        let destination = output_dir.join(&asset.output);
        let copied = fs::create_dir_all(destination.parent().expect("outputs have a parent"))
            .and_then(|()| match &asset.compiled {
                Some(compiled) => Ok(compiled.clone().into_bytes()),
                None => fs::read(&asset.source),
            })
            .and_then(|bytes| fs::write(&destination, bytes));
        copied.map_err(|error| ContentError::Copy {
            path: asset.source.clone(),
            source: error,
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use {super::*, tempfile::TempDir};

    fn tree(files: &[&str]) -> TempDir {
        let root = TempDir::new().unwrap();
        for path in files {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        root
    }

    fn outputs(assets: &[AssetFile]) -> Vec<&str> {
        assets.iter().map(|asset| asset.output.as_str()).collect()
    }

    #[test]
    fn discovers_only_public_files() {
        let root = tree(&[
            "index.md",
            "_layout.html",
            "products/metta/style.css",
            "products/metta/logo.svg",
            "products/metta/_landing.html",
            "products/metta/.DS_Store",
            "_drafts/image.png",
            ".git/config",
            "notes/page.html",
        ]);

        let assets = discover_assets(root.path(), true).unwrap();
        assert_eq!(
            outputs(&assets),
            [
                "notes/page.html",
                "products/metta/logo.svg",
                "products/metta/style.css"
            ]
        );
        let with_markdown = discover_assets(root.path(), false).unwrap();
        assert!(outputs(&with_markdown).contains(&"index.md"));
    }

    #[test]
    fn sass_compiles_to_css_at_the_same_path() {
        let root = tree(&[]);
        let write = |path: &str, text: &str| {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("_shared.scss", "$accent: #ff6600;");
        write("products/metta/_local.scss", "$size: 2px;");
        write(
            "products/metta/style.scss",
            "@use \"shared\";\n@use \"local\";\nh1 { color: shared.$accent; border: local.$size solid; }\n",
        );
        write("plain.css", "p{}");

        let mut assets = discover_assets(root.path(), true).unwrap();
        assert_eq!(outputs(&assets), ["plain.css", "products/metta/style.css"]);
        assert!(compile_sass(&mut assets, root.path()).is_empty());
        assert_eq!(assets[0].compiled, None);
        assert_eq!(
            assets[1].compiled.as_deref(),
            Some("h1{color:#f60;border:2px solid}")
        );

        let output = TempDir::new().unwrap();
        copy_assets(&assets, output.path()).unwrap();
        let css = fs::read_to_string(output.path().join("products/metta/style.css")).unwrap();
        assert_eq!(css, "h1{color:#f60;border:2px solid}");
        assert!(!output.path().join("products/metta/style.scss").exists());
    }

    #[test]
    fn sass_errors_name_the_file() {
        let root = tree(&[]);
        fs::write(root.path().join("broken.scss"), "h1 { color: $missing; }").unwrap();
        let mut assets = discover_assets(root.path(), true).unwrap();
        let errors = compile_sass(&mut assets, root.path());
        let message = errors[0].to_string();
        assert!(
            message.contains("broken.scss: cannot compile Sass"),
            "{message}"
        );
        assert!(message.contains("Undefined variable"), "{message}");
    }

    #[test]
    fn missing_root_has_no_assets() {
        let root = TempDir::new().unwrap();
        assert_eq!(
            discover_assets(&root.path().join("static"), false).unwrap(),
            []
        );
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_are_not_published() {
        let root = tree(&["real.css"]);
        std::os::unix::fs::symlink("/etc/hosts", root.path().join("link.css")).unwrap();
        assert_eq!(
            outputs(&discover_assets(root.path(), false).unwrap()),
            ["real.css"]
        );
    }

    #[test]
    fn detects_file_and_directory_collisions() {
        let (first, second) = (Path::new("first"), Path::new("second"));
        let collided = |outputs: &[(&str, &Path)]| {
            find_collisions(outputs.iter().copied())
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };

        assert!(collided(&[("a/index.html", first), ("a/style.css", second)]).is_empty());
        assert_eq!(
            collided(&[("a/index.html", first), ("a/index.html", second)]),
            ["`a/index.html` is produced by both first and second"]
        );
        assert_eq!(
            collided(&[("blog/hello/index.html", first), ("blog/hello", second)]),
            ["`blog/hello` is produced by both first and second"]
        );
        assert_eq!(
            collided(&[("blog/hello", first), ("blog/hello/index.html", second)]),
            ["`blog/hello` is produced by both first and second"]
        );
    }

    #[test]
    fn outputs_differing_only_in_case_collide() {
        let (first, second) = (Path::new("first"), Path::new("second"));
        let collided = |outputs: &[(&str, &Path)]| {
            find_collisions(outputs.iter().copied())
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            collided(&[("About/index.html", first), ("about/index.html", second)]),
            [
                "`About/index.html` and `about/index.html` differ only in letter case or \
                 Unicode normalization and are the same file on case-insensitive file systems; \
                 produced by first and second"
            ]
        );
        assert_eq!(
            collided(&[("Привет.html", first), ("привет.html", second)]).len(),
            1
        );
        // A file and a directory that differ only in case.
        assert_eq!(
            collided(&[("Blog", first), ("blog/index.html", second)]).len(),
            1
        );
        assert_eq!(
            collided(&[("blog/index.html", first), ("BLOG", second)]).len(),
            1
        );
        // Composed `é` (U+00E9) and `e` plus a combining acute accent (U+0301), also with case.
        assert_eq!(
            collided(&[("caf\u{e9}.html", first), ("cafe\u{301}.html", second)]).len(),
            1
        );
        assert_eq!(
            collided(&[
                ("CAFE\u{301}/index.html", first),
                ("caf\u{e9}/index.html", second)
            ])
            .len(),
            1
        );
        assert_eq!(
            collided(&[("caf\u{e9}", first), ("cafe\u{301}/index.html", second)]).len(),
            1
        );
        // Directories that differ in case merge into one, which is no collision.
        assert!(collided(&[("Blog/a.html", first), ("blog/b.html", second)]).is_empty());
    }

    #[test]
    fn non_portable_outputs_are_reported_with_their_part() {
        let source = Path::new("source");
        let reported: Vec<_> = find_non_portable([
            ("aux/index.html", source),
            ("blog/old*.png", source),
            ("notes./index.html", source),
            ("con.css", source),
            ("auxiliary/index.html", source),
            ("blog/caf\u{e9}/index.html", source),
        ])
        .iter()
        .map(|error| match error {
            ContentError::NonPortable { segment, .. } => segment.clone(),
            other => panic!("unexpected {other}"),
        })
        .collect();
        assert_eq!(reported, ["aux", "old*.png", "notes.", "con.css"]);

        let message = find_non_portable([("aux/index.html", source)])[0].to_string();
        assert!(
            message.starts_with(
                "`aux/index.html` cannot be published from source: Windows cannot store a file \
                 named `aux`"
            ),
            "{message}"
        );
    }

    #[test]
    fn a_third_duplicate_is_reported_against_the_first() {
        let (first, second, third) = (Path::new("first"), Path::new("second"), Path::new("third"));
        let errors: Vec<_> =
            find_collisions([("a.html", first), ("a.html", second), ("a.html", third)])
                .iter()
                .map(ToString::to_string)
                .collect();
        assert_eq!(
            errors,
            [
                "`a.html` is produced by both first and second",
                "`a.html` is produced by both first and third"
            ]
        );
    }

    #[test]
    fn site_paths_must_be_canonical() {
        for path in ["about/index.html", "a", "notes/привет/index.html", "a.b/c"] {
            assert!(is_public_site_path(path), "{path}");
        }
        for path in [
            "",
            "/",
            "/abs",
            "trailing/",
            "a//b",
            ".",
            "./a",
            "a/.",
            "about/./index.html",
            "a/../b",
            "_private",
            "a/.hidden",
            "blog\\posts",
            "a\\b.txt",
        ] {
            assert!(!is_public_site_path(path), "{path:?}");
        }
        // Names Windows cannot store.
        for path in [
            "aux",
            "AUX/index.html",
            "blog/con.html",
            "nul.tar.gz",
            "com1",
            "lpt9/x",
            "old*",
            "a?b",
            "a:b",
            "a<b>",
            "a|b",
            "a\"b",
            "tab\there",
            "name.",
            "trailing ",
            "dir./index.html",
        ] {
            assert!(!is_public_site_path(path), "{path:?}");
        }
        for path in [
            "auxiliary",
            "console/index.html",
            "com10",
            "lpt",
            "a.b.c",
            "a b",
        ] {
            assert!(is_public_site_path(path), "{path:?}");
        }
        // `Path::components` drops `.` segments, which is why `is_public` cannot catch them.
        assert!(is_public(Path::new("about/./index.html")));
    }

    #[test]
    fn public_paths() {
        assert!(is_public(Path::new("products/metta/style.css")));
        for path in [
            "_layout.html",
            "a/_b/c.css",
            ".hidden",
            "a/.DS_Store",
            "../x",
            "/abs",
        ] {
            assert!(!is_public(Path::new(path)), "{path}");
        }
    }
}
