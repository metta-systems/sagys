+++
title "Overview"
description "What sagys is and how it thinks about a website."
+++

sagys is a static site generator built in Rust on top of [Maudit](https://maudit.org). Its
central idea is that **the file system is the site**: a Markdown file becomes a page at the URL
its path suggests, a template next to it decides how it looks, and an image next to it is
published next to it. There are no section types, no theme packages and no content registries to
learn.

```text
content/
├── index.md                    →  /
├── _layout.html                   (the default layout, never published)
├── journal/
│   ├── index.md                →  /journal/
│   └── 2024-11-08-jtag.md      →  /journal/jtag/
└── products/
    └── metta/
        ├── index.md            →  /products/metta/
        ├── _landing.html          (a layout only this product uses)
        ├── logo.svg            →  /products/metta/logo.svg
        └── scheduling.md       →  /products/metta/scheduling/
```

## What you get

- **Pages from Markdown** with [KDL](https://kdl.dev) frontmatter, rendered by `pulldown-cmark`
  with tables, footnotes, task lists and strikethrough.
- **Layouts that cascade**: the nearest `_layout.html` renders a page, so a product can look
  completely different from the blog without any configuration.
- **[MiniJinja](https://docs.rs/minijinja) templates** with strict checking: a misspelt variable
  fails the build instead of printing nothing.
- **Links that cannot break**: you link to Markdown sources, sagys rewrites them to URLs, and
  after every build it checks every link and anchor in the generated HTML.
- **Collections** of dated pages with pagination, RSS and Atom feeds.
- **Taxonomies** such as tags, with list and term pages.
- **Syntax highlighting** with CSS classes and any of 60 built-in themes or your own, plus
  **Mermaid** diagrams.
- **Sass** compilation, a **sitemap**, **redirects** for moved pages and a client-side **search
  index**.
- **Atomic builds**: the output directory changes only when a whole build succeeds, so a mistake
  never half-publishes a site.

## Where to go next

Start with [installation](getting-started/installation.md) and
the [quick start](getting-started/quick-start.md). [Content](content/index.md) explains how files
become pages, [templates](templates/index.md) how pages get their HTML, and the
[configuration reference](configuration.md) lists everything `site.kdl` accepts.
