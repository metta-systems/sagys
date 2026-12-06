pub mod aliases;
pub mod assets;
pub mod bibliography;
pub mod collections;
pub mod config;
pub mod content;
pub mod dev;
pub mod feeds;
pub mod index;
pub mod kdl_fields;
pub mod links;
pub mod markdown;
pub mod metadata;
pub mod publish;
pub mod rendering;
pub mod routing;
pub mod search;
pub mod shortcodes;
pub mod sitemap;
pub mod taxonomies;
pub mod terminal;
pub mod validation;

use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// What a successful build published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildSummary {
    /// Rendered pages: content pages, later pages of collections, taxonomy and `.shtml` pages.
    pub pages: usize,
    /// Redirect pages for aliases.
    pub redirects: usize,
    /// Every other file: assets, static files, compiled CSS, feeds, the sitemap, the search index.
    pub files: usize,
    pub duration: Duration,
    /// Problems that did not fail this build, such as published pages linking to drafts, which
    /// would fail a build without drafts.
    pub warnings: Vec<String>,
}

impl fmt::Display for BuildSummary {
    /// `Built 312 pages, 5 redirects and 148 files in 439 ms`; redirects only when there are any.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = |number: usize, noun: &str| {
            format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
        };
        let pages = count(self.pages, "page");
        let files = count(self.files, "file");
        let milliseconds = self.duration.as_millis();
        match self.redirects {
            0 => write!(formatter, "Built {pages} and {files} in {milliseconds} ms"),
            redirects => write!(
                formatter,
                "Built {pages}, {} and {files} in {milliseconds} ms",
                count(redirects, "redirect")
            ),
        }
    }
}

/// Where a build reads static files and writes its output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOptions {
    /// Where the finished site is published.
    pub output_dir: PathBuf,
    /// Site-wide files published at the root of the output.
    pub static_dir: PathBuf,
    /// Working files; builds are staged here before they replace the output.
    pub cache_dir: PathBuf,
}

impl Default for BuildOptions {
    /// `dist/`, `static/` and `target/sagys/`, relative to the working directory.
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("dist"),
            static_dir: PathBuf::from("static"),
            cache_dir: PathBuf::from("target/sagys"),
        }
    }
}

/// Build the site in `project_root` (holding `site.kdl` and `content/`) and publish it to
/// `options.output_dir`, without drafts.
///
/// The build is staged: pages are rendered into a staging directory, assets are copied there and
/// every internal link is checked, and only then does the staging directory replace the output. A
/// failed build leaves the previous output untouched.
pub fn build_site(
    project_root: &Path,
    options: &BuildOptions,
) -> Result<BuildSummary, Box<dyn Error>> {
    build_site_with_drafts(project_root, options, false)
}

/// [`build_site`], publishing drafts if `include_drafts` is set.
pub fn build_site_with_drafts(
    project_root: &Path,
    options: &BuildOptions,
    include_drafts: bool,
) -> Result<BuildSummary, Box<dyn Error>> {
    let started = Instant::now();
    let config = config::load_config(&project_root.join("site.kdl"))?;
    let content_root = project_root.join("content");
    let base_path = config.base_path();
    let output_dir = &options.output_dir;
    publish::check_output_location(
        output_dir,
        &[project_root, &content_root, &options.static_dir],
    )?;

    let site = rendering::Site::load(config, &content_root, &options.static_dir, include_drafts)?;
    let assets = site.assets().to_vec();
    let redirects = site.redirects().to_vec();
    let mut generated_files = site.generated_files().to_vec();
    let template_pages = site.render_template_pages();
    let other_files = assets.len() + generated_files.len();
    let template_page_count = template_pages.len();
    generated_files.extend(template_pages);
    let sources = site.output_sources();
    let warnings = site.warnings().to_vec();
    let render_errors = site.render_errors();
    let staging = publish::staging_dir(&options.cache_dir);

    let unchanged = |error: &dyn std::fmt::Display| {
        format!(
            "{error}\nThe failed build is in {}; {} is unchanged.",
            staging.display(),
            output_dir.display()
        )
    };
    // A failed or copied-over earlier build may have left pages that no longer exist.
    match fs::remove_dir_all(&staging) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            return Err(content::ContentError::Copy {
                path: staging,
                source: error,
            }
            .into());
        }
        _ => {}
    }
    let pages = site.write_pages(&staging)? + template_page_count;
    if let Some(errors) = render_errors.report() {
        return Err(unchanged(&errors).into());
    }
    assets::copy_assets(&assets, &staging)?;
    aliases::write_redirects(&redirects, &staging)?;
    for generated in &generated_files {
        let destination = staging.join(&generated.output);
        let written = fs::create_dir_all(destination.parent().expect("outputs have a parent"))
            .and_then(|()| fs::write(&destination, &generated.contents));
        written.map_err(|error| content::ContentError::Copy {
            path: destination,
            source: error,
        })?;
    }
    validation::check_output(&staging, &sources, &base_path)
        .map_err(|errors| unchanged(&errors))?;
    publish::publish(&staging, output_dir)?;
    Ok(BuildSummary {
        pages,
        redirects: redirects.len(),
        files: other_files,
        duration: started.elapsed(),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries_count_pages_redirects_and_files() {
        let summary = |pages, redirects, files| {
            BuildSummary {
                pages,
                redirects,
                files,
                duration: Duration::from_millis(439),
                warnings: Vec::new(),
            }
            .to_string()
        };
        assert_eq!(
            summary(312, 5, 148),
            "Built 312 pages, 5 redirects and 148 files in 439 ms"
        );
        assert_eq!(summary(1, 0, 1), "Built 1 page and 1 file in 439 ms");
        assert_eq!(
            summary(2, 1, 0),
            "Built 2 pages, 1 redirect and 0 files in 439 ms"
        );
    }
}
