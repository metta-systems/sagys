+++
title "Supported functionality"
description "What sagys does, what it inherits from MiniJinja and Maudit, and what it does not do yet."
weight 1
+++

## Content

| Feature | Notes |
|---|---|
| Pages from Markdown files | URL follows the file path; `index.md` is the directory's page. [Pages](content/pages.md) |
| Template pages | `404.shtml` and other `.shtml` templates are published as `.html` pages. [Pages](content/pages.md#template-pages) |
| KDL frontmatter | `title`, `description`, `date`, `updated`, `layout`, `slug`, `weight`, `draft`, `aliases`, `tags`, `extra`, plus declared taxonomies. [Frontmatter](content/frontmatter.md) |
| Page tree | Parent, children, ancestors and siblings, ordered by weight and title. |
| Drafts | Published only by `sagys dev --drafts`. |
| Dates in file names | `2024-11-08-jtag.md` → `/journal/jtag/`, checked against frontmatter. |
| Automatic update dates | `page.updated` falls back to the file's modification time. |
| CommonMark with extensions | Tables, footnotes, strikethrough, task lists, heading attributes. [Markdown](content/markdown.md) |
| Heading anchors | Automatic ids, or explicit `{#id}`. |
| Reading time | `page.word_count` and `page.reading_time` at 200 words a minute, as in Zola. [Variables](templates/variables.md#page-summary) |
| Tables of contents | `page.toc`, the page's headings as a tree, in Zola's shape. [Variables](templates/variables.md#toc) |
| Excerpts | `<!-- more -->`, or the first paragraph by default; `page.summary` and feed entries. [Excerpts](content/markdown.md#excerpts) |
| Syntax highlighting | giallo with CSS classes, 220+ grammars, 60+ built-in themes or a VS Code theme; Zola's fence options. |
| Pluggable code blocks | A registry of renderers by fence language; Mermaid is built in. |
| Shortcodes | Markdown or HTML templates called from pages with KDL arguments and an optional body. [Shortcodes](content/shortcodes.md) |
| Source links | Link to `.md` files and assets; sagys rewrites them to URLs. [Links](content/links.md) |
| Assets | Files next to pages are published next to them; `static/` for site-wide files. [Assets](content/assets.md) |
| Sass | `.scss` compiled to compressed CSS with partials and imports. |

## Site features

| Feature | Notes |
|---|---|
| Collections | Date-sorted lists of a directory's pages, readable from any template. [Collections](content/collections.md) |
| Pagination | `/journal/page/2/` and a `paginator` with numbered navigation. |
| Previous and next | `previous` and `next`: a collection page's neighbours by date. [Variables](templates/variables.md#previous-and-next) |
| Taxonomies | Tags or any other declared grouping, with list and term pages. [Taxonomies](content/taxonomies.md) |
| RSS 2.0 and Atom feeds | Per collection, with excerpts and absolute links. [Feeds](content/feeds-and-sitemap.md) |
| Sitemap | `sitemap.xml` with `lastmod`. |
| Aliases | Redirect pages for old URLs. [Aliases](content/aliases.md) |
| Search index | elasticlunr.js format, compatible with Zola's. [Search](content/search.md) |
| Base path | Deploy under a sub-path without changing content. [Building](building.md#base-path) |
| Development server | `sagys dev`: serves the site under its base path, rebuilds on every change, reloads the browser and shows build errors in the page. [Building](building.md#development-server) |

## Correctness

| Feature | Notes |
|---|---|
| Strict templates | Undefined variables and fields are errors. |
| Link check | Every internal link and anchor in the generated HTML, including links from templates and `static/`. |
| Collision check | Pages, assets, aliases and generated files may never overwrite each other. |
| All errors at once | Every problem is reported in one build, with source file and, where possible, line. |
| Atomic builds | `dist/` changes only when a whole build succeeds. [Building](building.md) |
| Deterministic output | No timestamps that change between identical builds. |

## Inherited from MiniJinja

The template language is [MiniJinja](https://docs.rs/minijinja), used as it is: Jinja2 syntax,
`extends`, `block`, `include`, macros with `import`, and the
[built-in filters](https://docs.rs/minijinja/latest/minijinja/filters/index.html),
[tests](https://docs.rs/minijinja/latest/minijinja/tests/index.html) and
[functions](https://docs.rs/minijinja/latest/minijinja/functions/index.html) such as `range`
and `dict`. Refer to its documentation for the language itself; [templates](templates/index.md)
covers what sagys adds and changes.

## Inherited from Maudit

The build engine is [Maudit](https://maudit.org), which renders the pages into files. sagys keeps
Maudit's incremental builds, image pipeline, prefetching, static-file copying and sitemap turned off and replaces them
with its own, because they cannot see sagys's content and templates. See
[building](building.md).

## Not supported yet

- Image processing: resizing, format conversion, responsive `srcset`.
- Asset fingerprinting and bundling.
- Math rendering.
- Multilingual sites.
- Taxonomy feeds and paginated taxonomy pages.
- Checking external links.
