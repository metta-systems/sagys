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

/// Build the site in `project_root` (holding `site.kdl` and `content/`) and publish it to
/// `options.output_dir`.
///
/// The build is staged: Maudit renders into a staging directory, assets are copied there and every
/// internal link is checked, and only then does the staging directory replace the output. A failed
/// build leaves the previous output untouched.
///
/// `options.static_dir` is copied by us rather than by Maudit, which would also copy hidden files
/// and overwrite pages without warning. Drafts are published only when `MAUDIT_DEV` is `true`, as
/// under `maudit dev`; [`build_site_with_drafts`] chooses explicitly.
pub fn build_site(project_root: &Path, options: BuildOptions) -> Result<(), Box<dyn Error>> {
    build_site_with_drafts(project_root, options, maudit::is_dev())
}

/// [`build_site`], publishing drafts if `include_drafts` is set.
pub fn build_site_with_drafts(
    project_root: &Path,
    mut options: BuildOptions,
    include_drafts: bool,
) -> Result<(), Box<dyn Error>> {
    let config = config::load_config(&project_root.join("site.kdl"))?;
    let content_root = project_root.join("content");
    let base_path = config.base_path();
    let output_dir = options.output_dir.clone();
    publish::check_output_location(
        &output_dir,
        &[project_root, &content_root, &options.static_dir],
    )?;

    let site = rendering::Site::load(config, &content_root, &options.static_dir, include_drafts)?;
    let assets = site.assets().to_vec();
    let redirects = site.redirects().to_vec();
    let mut generated_files = site.generated_files().to_vec();
    generated_files.extend(site.render_template_pages());
    let sources = site.output_sources();
    let render_errors = site.render_errors();
    let staging = publish::staging_dir(&options.cache_dir);
    // An empty path never exists, which turns Maudit's own static copying off.
    options.static_dir = PathBuf::new();
    options.output_dir = staging.clone();

    let unchanged = |error: &dyn std::fmt::Display| {
        format!(
            "{error}\nThe failed build is in {}; {} is unchanged.",
            staging.display(),
            output_dir.display()
        )
    };
    coronate(
        routes![site.into_route()],
        maudit::content_sources![],
        options,
    )
    .map_err(|error| unchanged(&error))?;
    if let Some(errors) = render_errors.report() {
        return Err(unchanged(&errors).into());
    }
    assets::copy_assets(&assets, &staging)?;
    aliases::write_redirects(&redirects, &staging)?;
    for generated in &generated_files {
        let destination = staging.join(&generated.output);
        let written = std::fs::create_dir_all(destination.parent().expect("outputs have a parent"))
            .and_then(|()| std::fs::write(&destination, &generated.contents));
        written.map_err(|error| content::ContentError::Copy {
            path: destination,
            source: error,
        })?;
    }
    validation::check_output(&staging, &sources, &base_path)
        .map_err(|errors| unchanged(&errors))?;
    publish::publish(&staging, &output_dir)?;
    Ok(())
}
