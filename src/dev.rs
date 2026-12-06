//! `sagys dev`: build the site, serve it under its base path, and rebuild whenever a source changes.
//!
//! The development build goes to `target/sagys/dev/`, never to `dist/`, so drafts cannot end up in a
//! deployment. Served HTML gets a small script that reloads the page after each successful build
//! and shows the errors of a failed one; the script is added while serving, never written to disk,
//! so built files stay exactly as a production build would write them.

use {
    crate::{BuildOptions, build_site_with_drafts, config},
    chrono::Local,
    notify::{EventKind, RecursiveMode, Watcher},
    percent_encoding::percent_decode_str,
    std::{
        error::Error,
        fs,
        path::{Component, Path, PathBuf},
        sync::{Arc, Mutex, PoisonError, mpsc},
        thread,
        time::Duration,
    },
    tiny_http::{Header, Request, Response, Server},
};

/// How `sagys dev` builds and serves.
#[derive(Debug, Clone)]
pub struct DevOptions {
    /// Publish drafts.
    pub include_drafts: bool,
    /// Address to listen on.
    pub interface: String,
    /// Port to listen on.
    pub port: u16,
}

impl Default for DevOptions {
    fn default() -> Self {
        Self {
            include_drafts: false,
            interface: "127.0.0.1".to_owned(),
            port: 1111,
        }
    }
}

/// Where the live-reload script asks for the build status. Outside any base path, and starting
/// with `__`, so it cannot clash with a published file.
const STATUS_PATH: &str = "/__sagys/status";

/// How long sources must stay unchanged before a rebuild, so that saving several files, or an
/// editor writing a file in steps, causes one build.
const QUIET_PERIOD: Duration = Duration::from_millis(150);

/// What the server knows about the latest build.
#[derive(Debug, Default)]
struct BuildStatus {
    /// Counts successful builds; the live-reload script reloads when it changes.
    generation: u64,
    /// Errors of the latest build, if it failed.
    error: Option<String>,
    /// The site's base path, such as `/docs`, or empty.
    base_path: String,
}

type SharedStatus = Arc<Mutex<BuildStatus>>;

fn lock(status: &SharedStatus) -> std::sync::MutexGuard<'_, BuildStatus> {
    status.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Build, serve and rebuild until interrupted.
pub fn run(project_root: &Path, options: &DevOptions) -> Result<(), Box<dyn Error>> {
    let project_root = fs::canonicalize(project_root)?;
    let dev_dir = project_root.join("target/sagys/dev");
    let output_dir = dev_dir.join("site");
    let status = SharedStatus::default();

    let server = Server::http((options.interface.as_str(), options.port)).map_err(|error| {
        format!(
            "cannot listen on {}:{}: {error}; choose another port with --port",
            options.interface, options.port
        )
    })?;

    let builder = Builder {
        project_root: project_root.clone(),
        output_dir: output_dir.clone(),
        cache_dir: dev_dir.join("cache"),
        include_drafts: options.include_drafts,
        status: Arc::clone(&status),
    };
    builder.build();

    let base_path = lock(&status).base_path.clone();
    println!(
        "Serving {} at http://{}:{}{base_path}/{}",
        project_root.display(),
        options.interface,
        options.port,
        if options.include_drafts {
            " (with drafts)"
        } else {
            ""
        }
    );
    println!("Watching for changes; press Ctrl-C to stop.");

    let server_status = Arc::clone(&status);
    thread::spawn(move || {
        for request in server.incoming_requests() {
            let status = Arc::clone(&server_status);
            let output_dir = output_dir.clone();
            thread::spawn(move || respond(request, &output_dir, &status));
        }
    });

    let (sender, receiver) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(sender)?;
    watcher.watch(&project_root, RecursiveMode::Recursive)?;
    let is_relevant = |event: &notify::Result<notify::Event>| match event {
        Ok(event) => {
            !matches!(event.kind, EventKind::Access(_))
                && event
                    .paths
                    .iter()
                    .any(|path| is_source_path(&project_root, path))
        }
        Err(_) => false,
    };
    loop {
        let event = receiver.recv()?;
        if !is_relevant(&event) {
            continue;
        }
        // Wait for a quiet moment, then build once for everything that changed.
        while receiver.recv_timeout(QUIET_PERIOD).is_ok() {}
        builder.build();
    }
}

/// Rebuilds the development site and records the outcome for the server.
struct Builder {
    project_root: PathBuf,
    output_dir: PathBuf,
    cache_dir: PathBuf,
    include_drafts: bool,
    status: SharedStatus,
}

impl Builder {
    fn build(&self) {
        let options = BuildOptions {
            output_dir: self.output_dir.clone(),
            static_dir: self.project_root.join("static"),
            cache_dir: self.cache_dir.clone(),
        };
        let result = build_site_with_drafts(&self.project_root, &options, self.include_drafts);

        let mut status = lock(&self.status);
        // A broken `site.kdl` keeps the last good base path; the build reports the error.
        if let Ok(config) = config::load_config(&self.project_root.join("site.kdl")) {
            status.base_path = config.base_path();
        }
        match result {
            Ok(summary) => {
                status.generation += 1;
                status.error = None;
                for warning in &summary.warnings {
                    eprintln!("warning: {warning}");
                }
                println!("{summary}");
            }
            Err(error) => {
                let message = error.to_string();
                let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                eprintln!(
                    "========================================================================================\n========================================================================================\nBuild failed @ {timestamp}:\n========================================================================================\n{message}"
                );
                status.error = Some(message);
            }
        }
    }
}

/// Whether a change at `path` can affect the site: anything in the project except build output
/// (`target/`, `dist/`) and hidden files such as `.git/`, `.jj/` or editor swap files.
fn is_source_path(project_root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(project_root) else {
        return false;
    };
    let mut components = relative.components();
    let Some(Component::Normal(first)) = components.next() else {
        return false;
    };
    if first == "target" || first == "dist" {
        return false;
    }
    relative.components().all(|component| match component {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.starts_with('.') && !name.ends_with('~')
        }
        _ => false,
    })
}

/// What the server does with a request path.
#[derive(Debug, PartialEq, Eq)]
enum Resolution {
    /// Serve this file.
    File(PathBuf),
    /// Redirect to this URL.
    Redirect(String),
    NotFound,
}

/// Map a request path (without query) to a file in `output_dir`, as a static host serving the site
/// under `base_path` would: `/base/docs/` is `docs/index.html`, `/base/docs` redirects to
/// `/base/docs/`, and `/` redirects to `/base/`.
fn resolve(output_dir: &Path, base_path: &str, request_path: &str) -> Resolution {
    let Ok(decoded) = percent_decode_str(request_path).decode_utf8() else {
        return Resolution::NotFound;
    };
    let site_path = if base_path.is_empty() {
        decoded.as_ref()
    } else if decoded == base_path || decoded == "/" {
        return Resolution::Redirect(format!("{base_path}/"));
    } else if let Some(rest) = decoded.strip_prefix(base_path)
        && rest.starts_with('/')
    {
        rest
    } else {
        return Resolution::NotFound;
    };

    let relative = Path::new(site_path.trim_start_matches('/'));
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Resolution::NotFound;
    }
    let target = output_dir.join(relative);
    if target.is_dir() {
        if !site_path.ends_with('/') {
            return Resolution::Redirect(format!("{request_path}/"));
        }
        let index = target.join("index.html");
        return if index.is_file() {
            Resolution::File(index)
        } else {
            Resolution::NotFound
        };
    }
    if target.is_file() {
        Resolution::File(target)
    } else {
        Resolution::NotFound
    }
}

fn respond(request: Request, output_dir: &Path, status: &SharedStatus) {
    let path = request
        .url()
        .split(['?', '#'])
        .next()
        .unwrap_or("/")
        .to_owned();
    let header = |name: &str, value: &str| {
        Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
    };
    let no_store = header("Cache-Control", "no-store");

    if path == STATUS_PATH {
        let status = lock(status);
        let body = format!(
            "{}\n{}",
            status.generation,
            status.error.as_deref().unwrap_or("")
        );
        let response = Response::from_string(body)
            .with_header(header("Content-Type", "text/plain; charset=utf-8"))
            .with_header(no_store);
        let _ = request.respond(response);
        return;
    }

    let base_path = lock(status).base_path.clone();
    let response = match resolve(output_dir, &base_path, &path) {
        Resolution::File(file) => match fs::read(&file) {
            Ok(mut bytes) => {
                let content_type = content_type(&file);
                if content_type.starts_with("text/html") {
                    bytes = with_live_reload(bytes);
                }
                Response::from_data(bytes)
                    .with_header(header("Content-Type", content_type))
                    .with_header(no_store)
            }
            Err(_) => not_found(output_dir),
        },
        Resolution::Redirect(location) => Response::from_data(Vec::new())
            .with_status_code(302)
            .with_header(header("Location", &location)),
        Resolution::NotFound => not_found(output_dir),
    };
    let _ = request.respond(response);
}

/// The site's own `404.html`, as static hosts serve it, or a plain page when it has none.
fn not_found(output_dir: &Path) -> Response<std::io::Cursor<Vec<u8>>> {
    let page = fs::read(output_dir.join("404.html"))
        .unwrap_or_else(|_| b"<!doctype html><title>Not found</title><h1>Not found</h1>".to_vec());
    let body = with_live_reload(page);
    Response::from_data(body).with_status_code(404).with_header(
        Header::from_bytes("Content-Type", "text/html; charset=utf-8").expect("valid header"),
    )
}

/// Reloads the page after each successful build, and shows the errors of a failed one.
const LIVE_RELOAD: &str = r#"<script>
(() => {
  let generation = null;
  const banner = document.createElement("pre");
  banner.style.cssText = "position:fixed;left:0;right:0;bottom:0;margin:0;max-height:50vh;overflow:auto;padding:1em;background:#fff0f0;color:#a00;border-top:2px solid #a00;font:13px/1.4 ui-monospace,monospace;white-space:pre-wrap;z-index:2147483647";
  async function poll() {
    try {
      const response = await fetch("/__sagys/status", { cache: "no-store" });
      const [latest, ...error] = (await response.text()).split("\n");
      if (generation !== null && latest !== generation) { location.reload(); return; }
      generation = latest;
      const message = error.join("\n").trim();
      if (message) { banner.textContent = "sagys: build failed\n\n" + message; document.body.append(banner); }
      else banner.remove();
    } catch (_) {}
    setTimeout(poll, 500);
  }
  poll();
})();
</script>"#;

/// `html` with the live-reload script before `</body>`, or at the end without one.
fn with_live_reload(html: Vec<u8>) -> Vec<u8> {
    let text = match String::from_utf8(html) {
        Ok(text) => text,
        Err(error) => return error.into_bytes(),
    };
    let insert_at = text.rfind("</body>").unwrap_or(text.len());
    let mut result = String::with_capacity(text.len() + LIVE_RELOAD.len());
    result.push_str(&text[..insert_at]);
    result.push_str(LIVE_RELOAD);
    result.push_str(&text[insert_at..]);
    result.into_bytes()
}

/// The media type for a file, by extension.
fn content_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "xml" => "application/xml",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use {super::*, tempfile::TempDir};

    fn output() -> TempDir {
        let output = TempDir::new().unwrap();
        fs::create_dir_all(output.path().join("docs/Café")).unwrap();
        fs::write(output.path().join("index.html"), "home").unwrap();
        fs::write(output.path().join("docs/index.html"), "docs").unwrap();
        fs::write(output.path().join("docs/Café/index.html"), "café").unwrap();
        fs::write(output.path().join("style.css"), "css").unwrap();
        output
    }

    fn body(response: Response<std::io::Cursor<Vec<u8>>>) -> String {
        String::from_utf8(response.into_reader().into_inner()).unwrap()
    }

    #[test]
    fn not_found_serves_the_sites_own_404_page() {
        let output = output();
        let plain = not_found(output.path());
        assert_eq!(plain.status_code().0, 404);
        assert!(body(plain).contains("<h1>Not found</h1>"));

        fs::write(output.path().join("404.html"), "<body>lost</body>").unwrap();
        let own = not_found(output.path());
        assert_eq!(own.status_code().0, 404);
        let own = body(own);
        assert!(own.starts_with("<body>lost"), "{own}");
        assert!(own.contains(STATUS_PATH), "live reload is injected: {own}");
    }

    #[test]
    fn paths_resolve_like_a_static_host() {
        let output = output();
        let root = output.path();
        let file = |path: &str| Resolution::File(root.join(path));
        assert_eq!(resolve(root, "", "/"), file("index.html"));
        assert_eq!(resolve(root, "", "/docs/"), file("docs/index.html"));
        assert_eq!(
            resolve(root, "", "/docs"),
            Resolution::Redirect("/docs/".to_owned())
        );
        assert_eq!(resolve(root, "", "/style.css"), file("style.css"));
        assert_eq!(
            resolve(root, "", "/docs/Caf%C3%A9/"),
            file("docs/Café/index.html")
        );
        assert_eq!(resolve(root, "", "/missing/"), Resolution::NotFound);
        assert_eq!(resolve(root, "", "/../etc/passwd"), Resolution::NotFound);
        assert_eq!(
            resolve(root, "", "/docs/%2e%2e/%2e%2e/"),
            Resolution::NotFound
        );
    }

    #[test]
    fn the_site_is_served_under_its_base_path() {
        let output = output();
        let root = output.path();
        let file = |path: &str| Resolution::File(root.join(path));
        assert_eq!(resolve(root, "/sub", "/sub/"), file("index.html"));
        assert_eq!(resolve(root, "/sub", "/sub/docs/"), file("docs/index.html"));
        assert_eq!(resolve(root, "/sub", "/sub/style.css"), file("style.css"));
        for path in ["/", "/sub"] {
            assert_eq!(
                resolve(root, "/sub", path),
                Resolution::Redirect("/sub/".to_owned())
            );
        }
        assert_eq!(
            resolve(root, "/sub", "/sub/docs"),
            Resolution::Redirect("/sub/docs/".to_owned())
        );
        assert_eq!(resolve(root, "/sub", "/docs/"), Resolution::NotFound);
        assert_eq!(resolve(root, "/sub", "/subway/"), Resolution::NotFound);
    }

    #[test]
    fn only_sources_trigger_rebuilds() {
        let root = Path::new("/project");
        for path in [
            "content/index.md",
            "content/_layout.html",
            "static/favicon.ico",
            "site.kdl",
            "themes/custom.json",
        ] {
            assert!(is_source_path(root, &root.join(path)), "{path}");
        }
        for path in [
            "target/sagys/dev/site/index.html",
            "dist/index.html",
            ".git/index",
            ".jj/working_copy",
            "content/.index.md.swp",
            "content/index.md~",
            "",
        ] {
            assert!(!is_source_path(root, &root.join(path)), "{path}");
        }
        assert!(!is_source_path(root, Path::new("/elsewhere/site.kdl")));
    }

    #[test]
    fn the_live_reload_script_goes_before_the_body_end() {
        let html = String::from_utf8(with_live_reload(
            b"<html><body><p>x</p></body></html>".to_vec(),
        ))
        .unwrap();
        assert!(html.starts_with("<html><body><p>x</p><script>"), "{html}");
        assert!(html.ends_with("</script></body></html>"), "{html}");
        assert!(html.contains(STATUS_PATH), "{html}");

        let fragment = String::from_utf8(with_live_reload(b"<p>x</p>".to_vec())).unwrap();
        assert!(fragment.starts_with("<p>x</p><script>"), "{fragment}");
    }

    #[test]
    fn content_types_follow_extensions() {
        assert_eq!(
            content_type(Path::new("a/index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(content_type(Path::new("feed.XML")), "application/xml");
        assert_eq!(content_type(Path::new("logo.svg")), "image/svg+xml");
        assert_eq!(
            content_type(Path::new("archive")),
            "application/octet-stream"
        );
    }
}
