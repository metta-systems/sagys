<p align="center"><img src="sagys.webp" alt="sagys" width="240"></p>

# sagys

A static site generator where **the file system is the site**. A Markdown file becomes a page at
the URL its path suggests, the nearest `_layout.html` decides how it looks, and the files next to
it are published next to it. No section types, no themes, no content registries. It is written in
Rust on [Maudit](https://maudit.org), with [MiniJinja](https://docs.rs/minijinja) templates.

- **Strict by default**: undefined template variables, broken internal links and missing anchors
  fail the build, and every error of every page is reported at once.
- **Atomic builds**: `dist/` changes only when a whole build succeeds.
- **Batteries**: KDL frontmatter, cascading layouts, dated collections with pagination and
  RSS/Atom feeds, taxonomies, tables of contents and excerpts, BibLaTeX citations, shortcodes,
  class-based syntax highlighting, Mermaid, Sass, sitemap, redirects, an elasticlunr search index,
  and `.shtml` template pages such as `404.shtml`.
- **`sagys dev`**: serves the site under its real base path, rebuilds on every change, reloads the
  browser and shows build errors in the page.
- Familiar to [Zola](https://www.getzola.org) users; see
  [coming from Zola](doc/manual/content/coming-from-zola.md).

## Install

```sh
cargo binstall sagys           # prebuilt binary
cargo install sagys --path .   # or build from source
```

## Minimal site

```text
hello/
├── site.kdl
└── content/
    ├── _layout.html
    └── index.md
```

`site.kdl`:

```kdl
site {
    title "Hello"
}
```

`content/index.md`:

```markdown
+++
title "Welcome"
+++

This is my new site. It is built with **sagys**.
```

`content/_layout.html` (files starting with `_` are never published):

```jinja
<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>{{ page.title }} · {{ site.title }}</title></head>
<body>
  <h1>{{ page.title }}</h1>
  {{ content }}
</body>
</html>
```

Then `sagys` builds the site into `dist/`, and `sagys dev` serves it at <http://127.0.0.1:1111/>
with live reload (`--drafts` to include drafts).

Link pages by their sources (`[about](about.md)`); sagys rewrites them to URLs and fails the build
if a target does not exist.

## Documentation

The [manual](doc/manual/content/index.md) covers content, templates, configuration and building.
It is itself a sagys site: `cd doc/manual && sagys dev`.

## License

[Blue Oak Model License 1.0.0](https://blueoakcouncil.org/license/1.0.0).
