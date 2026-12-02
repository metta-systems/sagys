//! A temporary site built through the public entry point.

#![allow(dead_code)]

use {
    sagys::{build_site, default_build_options},
    std::fs,
    tempfile::TempDir,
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

    pub fn build(&self) -> Result<(), String> {
        let mut options = default_build_options();
        options.output_dir = self.root.path().join("dist");
        options.static_dir = self.root.path().join("static");
        options.cache_dir = self.root.path().join("cache");
        build_site(self.root.path(), options).map_err(|error| error.to_string())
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
