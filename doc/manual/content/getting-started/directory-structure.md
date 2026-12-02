+++
title "Directory structure"
description "What lives where in a sagys project."
weight 3
+++

A sagys project looks like this:

```text
.
├── site.kdl        configuration
├── content/        pages, layouts and the files next to them
├── static/         files published as they are
├── dist/           the built site (generated)
└── target/         build cache and staging (generated)
```

Run `sagys` from this directory. `dist/` and `target/` are generated; keep them out of version
control.

## `site.kdl`

The site's configuration: title, base URL, collections, taxonomies, highlighting and search. See
the [configuration reference](../configuration.md).

## `content/`

Everything that makes up the site's pages:

- **Markdown files** (`.md`) are pages. Their path decides their URL, as described in
  [pages](../content/pages.md).
- **Templates** (`_layout.html` and other files starting with `_`) render the pages. See
  [layouts](../templates/layouts.md).
- **Every other file** is an asset, published at the same path. An image next to a page is
  published next to it, and a `.scss` file is compiled to CSS. See [assets](../content/assets.md).

Any file or directory whose name starts with `_` or `.` is private: it can be used by templates
and imported by Sass, but it is never published.

## `static/`

Files that belong to no page in particular, such as `favicon.ico` or `robots.txt`. They are
published at the root of the site under the same rules as assets in `content/`. A file in
`static/` and a file in `content/` that would be published at the same path are an error, not a
silent override.

## `dist/`

The output: plain files, ready to upload to any web server. Each build replaces it completely, but
only once the whole build has succeeded; see [building](../building.md).
