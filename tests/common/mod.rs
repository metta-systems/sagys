//! A temporary site built through the public entry point.

#![allow(dead_code)]

use {
    sagys::{BuildOptions, build_site},
    std::{collections::BTreeMap, fs, path::Path},
    tempfile::TempDir,
    walkdir::WalkDir,
};

pub struct Site {
    pub root: TempDir,
}

impl Site {
    pub fn new(files: &[(&str, &str)]) -> Self {
        let root = TempDir::new().unwrap();
        // `site.kdl` and paths below `static/` go to the project root, everything else to
        // `content/`. A default `site.kdl` is written unless one is given.
        let has_config = files.iter().any(|(path, _)| *path == "site.kdl");
        if !has_config {
            fs::write(
                root.path().join("site.kdl"),
                "site { title \"Test site\"; }",
            )
            .unwrap();
        }
        for (path, text) in files {
            let path = if *path == "site.kdl" || path.starts_with("static/") {
                root.path().join(path)
            } else {
                root.path().join("content").join(path)
            };
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self { root }
    }

    /// A copy of a checked-in fixture project, so tests can change it freely.
    pub fn from_directory(fixture: &Path) -> Self {
        let root = TempDir::new().unwrap();
        for entry in WalkDir::new(fixture) {
            let entry = entry.unwrap();
            let destination = root
                .path()
                .join(entry.path().strip_prefix(fixture).unwrap());
            if entry.file_type().is_dir() {
                fs::create_dir_all(destination).unwrap();
            } else {
                fs::copy(entry.path(), destination).unwrap();
            }
        }
        Self { root }
    }

    /// Write a file relative to the project root.
    pub fn write(&self, path: &str, text: &str) {
        let path = self.root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Every output file, relative to the output directory, with its contents.
    pub fn outputs(&self) -> BTreeMap<String, Vec<u8>> {
        let output_dir = self.root.path().join("dist");
        WalkDir::new(&output_dir)
            .into_iter()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| {
                let relative = entry.path().strip_prefix(&output_dir).unwrap();
                let relative = relative
                    .iter()
                    .map(|segment| segment.to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("/");
                (relative, fs::read(entry.path()).unwrap())
            })
            .collect()
    }

    pub fn build(&self) -> Result<(), String> {
        self.build_into(&self.root.path().join("dist"))
    }

    /// Build into `dist/`, with or without drafts, returning what was published.
    #[allow(dead_code, reason = "used by some test crates only")]
    pub fn build_summary(&self, include_drafts: bool) -> Result<sagys::BuildSummary, String> {
        let options = BuildOptions {
            output_dir: self.root.path().join("dist"),
            static_dir: self.root.path().join("static"),
            cache_dir: self.root.path().join("cache"),
        };
        sagys::build_site_with_drafts(self.root.path(), &options, include_drafts)
            .map_err(|error| error.to_string())
    }

    /// Build with a chosen output directory.
    pub fn build_into(&self, output_dir: &Path) -> Result<(), String> {
        let options = BuildOptions {
            output_dir: output_dir.to_owned(),
            static_dir: self.root.path().join("static"),
            cache_dir: self.root.path().join("cache"),
        };
        build_site(self.root.path(), &options)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn output(&self, path: &str) -> String {
        fs::read_to_string(self.root.path().join("dist").join(path)).unwrap()
    }

    pub fn has_output(&self, path: &str) -> bool {
        self.root.path().join("dist").join(path).exists()
    }
}

pub fn page(title: &str, extra_frontmatter: &str, body: &str) -> String {
    format!("+++\ntitle \"{title}\"\n{extra_frontmatter}\n+++\n{body}\n")
}
