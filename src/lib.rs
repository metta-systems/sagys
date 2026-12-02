pub mod content;
pub mod metadata;
pub mod rendering;
pub mod routing;

use {
    maudit::{BuildOptions, PrefetchOptions, PrefetchStrategy, coronate, routes},
    std::{error::Error, path::Path},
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

/// Build the site under `content_root` with Maudit.
pub fn build_site(content_root: &Path, options: BuildOptions) -> Result<(), Box<dyn Error>> {
    let route = rendering::Site::load(content_root)?.into_route();
    coronate(routes![route], maudit::content_sources![], options)?;
    Ok(())
}
