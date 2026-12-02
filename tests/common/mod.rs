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
        // Paths below `static/` go to the static directory, everything else to `content/`.
        for (path, text) in files {
            let path = match path.strip_prefix("static/") {
                Some(static_path) => root.path().join("static").join(static_path),
                None => root.path().join("content").join(path),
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
        build_site(&self.root.path().join("content"), options).map_err(|error| error.to_string())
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
