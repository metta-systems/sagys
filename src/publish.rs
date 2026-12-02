//! Staged publishing: build into a staging directory, then replace the output directory only after
//! the build and its checks succeed.

use {
    crate::content::ContentError,
    std::{
        fs, io,
        path::{Component, Path, PathBuf},
    },
    walkdir::WalkDir,
};

/// Refuse output directories that publishing would wreck: replacing the output deletes it first.
///
/// The output may not be, contain, or lie inside any of the protected directories (the project
/// root, `content/`, `static/`).
pub fn check_output_location(output_dir: &Path, protected: &[&Path]) -> Result<(), ContentError> {
    let output = absolute(output_dir);
    for directory in protected {
        let directory = absolute(directory);
        let problem = if output == directory {
            Some("is the same directory as")
        } else if directory.starts_with(&output) {
            Some("contains")
        } else if output.starts_with(&directory) && directory != absolute(protected[0]) {
            // Inside the project root is normal (`dist/`); inside `content/` or `static/` is not.
            Some("is inside")
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(ContentError::Page {
                path: output_dir.to_owned(),
                message: format!(
                    "cannot be the output directory: it {problem} {}, and publishing replaces \
                     the output directory",
                    directory.display()
                ),
            });
        }
    }
    Ok(())
}

/// The directory a build is staged in before it replaces the output.
///
/// It lives in the cache directory (below `target/` by default), which `maudit dev` does not
/// watch; a staging directory next to the output would make the watcher rebuild endlessly.
pub fn staging_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("staging")
}

/// Replace `output_dir` with the finished `staging` directory.
///
/// The old output is removed first, so there is a short moment without output; the staging
/// directory is moved into place, or copied when it is on another file system.
pub fn publish(staging: &Path, output_dir: &Path) -> Result<(), ContentError> {
    let failed = |path: &Path| {
        let path = path.to_owned();
        move |error| ContentError::Copy {
            path,
            source: error,
        }
    };
    match fs::remove_dir_all(output_dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(failed(output_dir)(error));
        }
        _ => {}
    }
    if let Some(parent) = output_dir.parent() {
        fs::create_dir_all(parent).map_err(failed(parent))?;
    }
    match fs::rename(staging, output_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_tree(staging, output_dir).map_err(failed(staging))?;
            fs::remove_dir_all(staging).map_err(failed(staging))
        }
        Err(error) => Err(failed(staging)(error)),
    }
}

/// Copy a directory tree by reading and writing bytes (see `copy_assets` for why not `fs::copy`).
fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    for entry in WalkDir::new(source) {
        let entry = entry.map_err(io::Error::other)?;
        let target = destination.join(
            entry
                .path()
                .strip_prefix(source)
                .expect("walked below the source"),
        );
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else if entry.file_type().is_file() {
            fs::write(&target, fs::read(entry.path())?)?;
        }
    }
    Ok(())
}

/// A comparable absolute path: `..` resolved lexically, then symbolic links resolved through the
/// longest existing ancestor. Paths that do not exist yet (such as a first `dist/`) must compare
/// equal to their existing parents' canonical form; on macOS `/var` is a link to `/private/var`.
fn absolute(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::CurDir => {}
            other => normalized.push(other),
        }
    }
    for ancestor in normalized.ancestors() {
        if let Ok(canonical) = fs::canonicalize(ancestor) {
            let rest = normalized
                .strip_prefix(ancestor)
                .expect("an ancestor is a prefix");
            return canonical.join(rest);
        }
    }
    normalized
}

#[cfg(test)]
mod tests {
    use {super::*, tempfile::TempDir};

    #[test]
    fn publishing_replaces_the_output_entirely() {
        let root = TempDir::new().unwrap();
        let (staging, output) = (root.path().join("cache/staging"), root.path().join("dist"));
        fs::create_dir_all(staging.join("blog")).unwrap();
        fs::write(staging.join("blog/index.html"), "new").unwrap();
        fs::create_dir_all(output.join("stale")).unwrap();
        fs::write(output.join("stale/index.html"), "old").unwrap();

        publish(&staging, &output).unwrap();

        assert_eq!(
            fs::read_to_string(output.join("blog/index.html")).unwrap(),
            "new"
        );
        assert!(!output.join("stale").exists());
        assert!(!staging.exists());
    }

    #[test]
    fn publishing_creates_a_missing_output() {
        let root = TempDir::new().unwrap();
        let (staging, output) = (root.path().join("staging"), root.path().join("public/site"));
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("index.html"), "first").unwrap();

        publish(&staging, &output).unwrap();
        assert_eq!(
            fs::read_to_string(output.join("index.html")).unwrap(),
            "first"
        );
    }

    #[test]
    fn copy_tree_copies_nested_files() {
        let root = TempDir::new().unwrap();
        let source = root.path().join("source");
        fs::create_dir_all(source.join("a/b")).unwrap();
        fs::write(source.join("a/b/file.txt"), "nested").unwrap();

        copy_tree(&source, &root.path().join("copy")).unwrap();
        assert_eq!(
            fs::read_to_string(root.path().join("copy/a/b/file.txt")).unwrap(),
            "nested"
        );
    }

    #[test]
    fn rejects_output_directories_that_would_destroy_sources() {
        let root = TempDir::new().unwrap();
        let project = root.path().join("site");
        let (content, static_dir) = (project.join("content"), project.join("static"));
        fs::create_dir_all(&content).unwrap();
        fs::create_dir_all(&static_dir).unwrap();
        let protected = [project.as_path(), content.as_path(), static_dir.as_path()];
        let message = |output: &Path| {
            check_output_location(output, &protected)
                .unwrap_err()
                .to_string()
        };

        assert!(check_output_location(&project.join("dist"), &protected).is_ok());
        assert!(check_output_location(&root.path().join("elsewhere"), &protected).is_ok());
        assert!(message(&project).contains("is the same directory as"));
        assert!(message(root.path()).contains("contains"));
        assert!(message(&content).contains("is the same directory as"));
        assert!(message(&content.join("dist")).contains("is inside"));
        assert!(message(&static_dir.join("out")).contains("is inside"));
        assert!(message(&project.join("dist/..")).contains("is the same directory as"));
    }
}
