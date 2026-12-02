pub mod assets;
pub mod collections;
pub mod config;
pub mod content;
pub mod index;
pub mod kdl_fields;
pub mod links;
pub mod metadata;
pub mod rendering;
pub mod routing;
pub mod validation;

use {
    maudit::{BuildOptions, PrefetchOptions, PrefetchStrategy, coronate, routes},
    std::{
        error::Error,
        path::{Path, PathBuf},
    },
};

/// Maudit options this design depends on.
pub fn default_build_options() -> BuildOptions {
    BuildOptions {
        // Maudit cannot see our content and templates, so incremental builds would be stale.
        incremental: false,
        // Keep output exactly as templates render it.
        prefetch: PrefetchOptions {
            strategy: PrefetchStrategy::None,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Build the site in `project_root` (holding `site.kdl` and `content/`) with Maudit, then publish
/// assets.
///
/// `options.static_dir` is copied by us rather than by Maudit, which would also copy hidden files
/// and overwrite pages without warning. Drafts are published only under `maudit dev`. Finally every
/// internal link and fragment in the generated HTML is checked.
pub fn build_site(project_root: &Path, mut options: BuildOptions) -> Result<(), Box<dyn Error>> {
    let config = config::load_config(&project_root.join("site.kdl"))?;
    let content_root = project_root.join("content");
    let site = rendering::Site::load(config, &content_root, &options.static_dir, maudit::is_dev())?;
    let assets = site.assets().to_vec();
    let page_sources = site.page_sources();
    // An empty path never exists, which turns Maudit's own static copying off.
    options.static_dir = PathBuf::new();
    let output_dir = options.output_dir.clone();

    coronate(
        routes![site.into_route()],
        maudit::content_sources![],
        options,
    )?;
    assets::copy_assets(&assets, &output_dir)?;
    validation::check_output(&output_dir, &page_sources)?;
    Ok(())
}
