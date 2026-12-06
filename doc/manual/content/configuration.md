+++
title "Configuration"
description "Every section and field of site.kdl."
weight 6
+++

`site.kdl` sits at the root of the project, next to `content/`. It is written in
[KDL](https://kdl.dev). Unknown sections or fields, repeated sections and duplicate names are
errors that point at the offending line.

A complete example:

```kdl
site {
    title "Example"
    description "Notes on operating systems."
    author "Ada"
    base-url "https://example.com/"
    extra {
        github "https://github.com/example"
    }
}

collection "journal" {
    path "journal"
    sort "date-desc"
    page-size 15
    rss "rss.xml"
    atom "atom.xml"
}

taxonomy "tags"

highlight {
    theme "github-light"
    stylesheet "highlight.css"
}

mermaid

search {
    output "search_index.en.js"
    exclude "drafts"
}

bibliography {
    files "references.bib"
    style "ieee"
}

shortcodes "shortcodes"
```

## `site`

Required, once.

| Field | Meaning |
|---|---|
| `title` | **Required.** The site's name: `site.title` in templates, and part of feed titles. |
| `description` | `site.description`. |
| `author` | Author named in feeds; defaults to the title. |
| `base-url` | The absolute `http` or `https` URL the site is served from. Needed by feeds and the sitemap. Its path, if any, becomes the [base path](building.md#base-path). |
| `extra` | Your own data, as `site.extra`; see [frontmatter](content/frontmatter.md). |

## `collection "name"`

Any number, with distinct names. See [collections](content/collections.md).

| Field | Meaning |
|---|---|
| `path` | **Required.** Directory below `content/`. |
| `sort` | `"date-desc"` (default) or `"date-asc"`. |
| `page-size` | Positive number of members per page. |
| `rss` | Output path of an RSS 2.0 feed. Requires `base-url`. |
| `atom` | Output path of an Atom feed. Requires `base-url`. |

## `taxonomy "name"`

Any number, with distinct names. See [taxonomies](content/taxonomies.md).

| Field | Meaning |
|---|---|
| `path` | Directory of the taxonomy's pages and templates; defaults to the name. |

## `highlight`

Optional. See [syntax highlighting](content/markdown.md).

| Field | Meaning |
|---|---|
| `theme` | **Required.** A built-in giallo theme, or the name of the theme in `theme-file`. |
| `theme-file` | A VS Code theme in JSON, relative to the project root. |
| `stylesheet` | Output path for the theme's CSS. |

## `mermaid`

Optional, takes no values. Renders `mermaid` code blocks for mermaid.js; see
[Mermaid diagrams](content/markdown.md).

## `search`

Optional. See [search](content/search.md).

| Field | Meaning |
|---|---|
| `output` | Output path of the index; defaults to `search_index.en.js`. A `.json` path writes plain JSON. |
| `exclude` | Content paths to leave out of the index. |

## `bibliography`

Optional. See [citations](content/markdown.md#citations).

| Field | Meaning |
|---|---|
| `files` | **Required.** One or more BibLaTeX files, relative to the project root. A key defined twice, even in different files, is an error. |
| `style` | A citation style built into [hayagriva](https://github.com/typst/hayagriva), such as `ieee` (default), `apa`, `chicago-author-date` or `alphanumeric`. |

## `shortcodes`

Optional. The folder of [shortcode](content/shortcodes.md) templates, relative to the project root,
as in `shortcodes "shortcodes"`. Without it, a shortcode call in a page fails the build.
