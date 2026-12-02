//! Colocated content assets and global static files, copied verbatim with stable URLs.

use {
    crate::content::ContentError,
    std::{
        collections::HashMap,
        fs,
        path::{Component, Path, PathBuf},
    },
    walkdir::WalkDir,
};

/// A file published at the same relative path it has in its source directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetFile {
    pub source: PathBuf,
    /// Output-relative path with `/` separators.
    pub output: String,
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
        let output = relative_path
            .iter()
            .map(|segment| segment.to_str().expect("public paths are UTF-8"))
            .collect::<Vec<_>>()
            .join("/");
        assets.push(AssetFile {
            source: entry.path().to_owned(),
            output,
        });
    }
    Ok(assets)
}

/// Report every pair of sources that would write the same output path, or a file where another
/// output needs a directory.
pub fn find_collisions<'output>(
    outputs: impl IntoIterator<Item = (&'output str, &'output Path)>,
) -> Vec<ContentError> {
    let mut files: HashMap<&str, &Path> = HashMap::new();
    let mut directories: HashMap<&str, &Path> = HashMap::new();
    let mut errors = Vec::new();
    let mut collision = |output: &str, first: &Path, second: &Path| {
        errors.push(ContentError::Collision {
            output: output.to_owned(),
            first: first.to_owned(),
            second: second.to_owned(),
        });
    };

    for (output, source) in outputs {
        if let Some(first) = files.insert(output, source) {
            collision(output, first, source);
        }
        if let Some(first) = directories.get(output) {
            collision(output, first, source);
        }
        for (separator, _) in output.match_indices('/') {
            let directory = &output[..separator];
            directories.entry(directory).or_insert(source);
            if let Some(first) = files.get(directory) {
                collision(directory, first, source);
            }
        }
    }
    errors
}

/// Copy assets by reading and writing their bytes.
///
/// Not `fs::copy`: on macOS it clones the file, and under `maudit dev` the watcher then sees a
/// change to the source of any asset edited since the server started, which reruns the build,
/// which copies again, in an endless loop.
pub fn copy_assets(assets: &[AssetFile], output_dir: &Path) -> Result<(), ContentError> {
    for asset in assets {
        let destination = output_dir.join(&asset.output);
        let copied = fs::create_dir_all(destination.parent().expect("outputs have a parent"))
            .and_then(|()| fs::read(&asset.source))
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
