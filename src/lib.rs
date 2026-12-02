pub mod assets;
pub mod content;
pub mod index;
pub mod metadata;
pub mod rendering;
pub mod routing;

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

/// Build the site under `content_root` with Maudit, then publish assets.
///
/// `options.static_dir` is copied by us rather than by Maudit, which would also copy hidden files
/// and overwrite pages without warning. Drafts are published only under `maudit dev`.
pub fn build_site(content_root: &Path, mut options: BuildOptions) -> Result<(), Box<dyn Error>> {
    let site = rendering::Site::load(content_root, &options.static_dir, maudit::is_dev())?;
    let assets = site.assets().to_vec();
    // An empty path never exists, which turns Maudit's own static copying off.
    options.static_dir = PathBuf::new();
    let output_dir = options.output_dir.clone();

    coronate(
        routes![site.into_route()],
        maudit::content_sources![],
        options,
    )?;
    assets::copy_assets(&assets, &output_dir)?;
    Ok(())
}
