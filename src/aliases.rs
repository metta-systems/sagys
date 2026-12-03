//! Aliases: redirect pages published at a page's old URLs.

use {
    crate::{assets::is_public_site_path, content::ContentError, links::escape},
    std::{
        fs,
        path::{Path, PathBuf},
    },
};

/// A redirect page to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// Output-relative file path, such as `old-path/index.html`.
    pub output: String,
    /// Root-relative URL of the page redirected to.
    pub target_url: String,
    /// The page whose frontmatter declared the alias.
    pub source: PathBuf,
}

/// The output file for an alias: a directory URL (`/old/`, `old`) gets an `index.html`, while a
/// path ending in `.html` or `.htm` is used as is.
pub fn alias_output(alias: &str) -> Result<String, String> {
    let path = alias.strip_prefix('/').unwrap_or(alias);
    let is_file = path.ends_with(".html") || path.ends_with(".htm");
    let directory = path.strip_suffix('/').unwrap_or(path);

    let is_valid = !alias.contains(['?', '#', ':', '\\']) && is_public_site_path(directory);
    if !is_valid {
        return Err(
            "must be a site path such as \"/old-path/\" or \"/2019/post.html\": not the root, \
             no query, fragment, scheme or `..`, no parts starting with `.` or `_`, \
             and only names Windows can store (no `<>:\"|*`, no trailing `.`, no device \
             names such as `aux`)"
                .to_owned(),
        );
    }
    Ok(if is_file {
        directory.to_owned()
    } else {
        format!("{directory}/index.html")
    })
}

/// A minimal page that sends browsers and crawlers to `target_url`.
pub fn redirect_html(target_url: &str) -> String {
    let url = escape(target_url);
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>Redirecting…</title>\n\
         <link rel=\"canonical\" href=\"{url}\">\n<meta http-equiv=\"refresh\" content=\"0; url={url}\">\n\
         </head>\n<body>\n<p>This page has moved to <a href=\"{url}\">{url}</a>.</p>\n</body>\n</html>\n"
    )
}

pub fn write_redirects(redirects: &[Redirect], output_dir: &Path) -> Result<(), ContentError> {
    for redirect in redirects {
        let destination = output_dir.join(&redirect.output);
        let written = fs::create_dir_all(destination.parent().expect("outputs have a parent"))
            .and_then(|()| fs::write(&destination, redirect_html(&redirect.target_url)));
        written.map_err(|error| ContentError::Copy {
            path: destination,
            source: error,
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_aliases_get_an_index_page() {
        assert_eq!(alias_output("/old-path/").unwrap(), "old-path/index.html");
        assert_eq!(alias_output("/old-path").unwrap(), "old-path/index.html");
        assert_eq!(
            alias_output("blog/2019/post/").unwrap(),
            "blog/2019/post/index.html"
        );
        assert_eq!(
            alias_output("/notes/привет/").unwrap(),
            "notes/привет/index.html"
        );
    }

    #[test]
    fn html_aliases_are_used_as_files() {
        assert_eq!(alias_output("/2019/post.html").unwrap(), "2019/post.html");
        assert_eq!(alias_output("old.htm").unwrap(), "old.htm");
    }

    #[test]
    fn rejects_paths_that_are_not_site_paths() {
        for alias in [
            "",
            "/",
            "//",
            "../escape/",
            "/a/../b/",
            "/a/./b/",
            "/about/./",
            "/./",
            "./about/",
            "/a//b/",
            "/_private/",
            "/.hidden/",
            "/old/?page=2",
            "/old/#top",
            "https://example.com/old/",
            "a\\b",
            "/aux/",
            "/old*/",
            "/name./",
            "/blog/con.html",
        ] {
            assert!(alias_output(alias).is_err(), "{alias:?}");
        }
    }

    #[test]
    fn redirect_pages_point_everywhere_at_the_target() {
        let html = redirect_html("/products/metta-os/");
        assert!(html.contains(r#"<link rel="canonical" href="/products/metta-os/">"#));
        assert!(
            html.contains(r#"<meta http-equiv="refresh" content="0; url=/products/metta-os/">"#)
        );
        assert!(html.contains(r#"<a href="/products/metta-os/">"#));
        assert!(redirect_html("/a\"b/").contains("/a&quot;b/"));
    }
}
