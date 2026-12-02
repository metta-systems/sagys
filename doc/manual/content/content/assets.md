+++
title "Assets"
description "Images, stylesheets and other files, and Sass."
weight 5
+++

Every file in `content/` that is not Markdown is an asset. It is published at the same path:
`products/metta/logo.svg` becomes `/products/metta/logo.svg`. Keep a page's images, styles and
downloads next to the page that uses them.

Files in `static/` are published at the site's root under the same rules: `static/favicon.ico`
becomes `/favicon.ico`.

## What is not published

- Markdown files and [`.shtml` templates](pages.md#template-pages), which become pages instead.
- Anything whose name, or any directory above it, starts with `_` or `.`: layouts, partials, Sass
  partials, `.DS_Store`, `.git`.
- Symbolic links.

Files are copied byte for byte. Images are not resized and file names are not fingerprinted.

## Referring to assets

In Markdown, use a relative path, as described in [links](links.md). In templates, use `asset()`:

```jinja
<link rel="stylesheet" href="{{ asset("style.css") }}">
<img src="{{ asset(page.extra.logo) }}" alt="">
<link rel="icon" href="{{ asset("/favicon.ico") }}">
```

A relative path resolves against the template's own directory. A leading `/` resolves against
`content/` or `static/`. A missing or private file fails the build. See
[functions](../templates/functions.md).

## Sass

A `.scss` file is compiled to CSS and published under the same name with `.css`:
`style.scss` becomes `style.css`. The compiler is [grass](https://github.com/connorskees/grass),
written in pure Rust and compatible with Dart Sass. Output is compressed.

```text
content/
├── style.scss          →  /style.css
├── _colors.scss           (a partial: importable, never published)
└── products/metta/
    └── metta.scss      →  /products/metta/metta.css
```

Partials whose names start with `_` can be imported but are not published. Imports resolve
relative to the importing file and from the root of its tree (`content/` or `static/`). Sass errors
fail the build before anything is rendered, naming the file. Templates refer to the compiled name:
`asset("style.css")`.

A `style.scss` next to a `style.css` is an error, since both would be published as `style.css`.
