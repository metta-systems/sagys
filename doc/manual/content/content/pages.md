+++
title "Pages and URLs"
description "From a file path to a URL, and how pages form a tree."
weight 1
+++

Every public Markdown file in `content/` is a page. Its path decides its URL:

| Source | URL | Output file |
|---|---|---|
| `index.md` | `/` | `index.html` |
| `about.md` | `/about/` | `about/index.html` |
| `journal/index.md` | `/journal/` | `journal/index.html` |
| `journal/hello.md` | `/journal/hello/` | `journal/hello/index.html` |
| `journal/2024-11-08-jtag.md` | `/journal/jtag/` | `journal/jtag/index.html` |
| `products/metta/Boot.md` | `/products/metta/Boot/` | `products/metta/Boot/index.html` |

- `index.md` is the page at its directory's URL. It is an ordinary page, not a special "section"
  type: it has the same frontmatter and the same template variables as any other page.
- Every other file becomes a directory with an `index.html`, so URLs end in `/`.
- Names are used as written. sagys does not lowercase or slugify file names, so
  `Boot.md` is published at `Boot/`.
- A leading `YYYY-MM-DD-` date is dropped from the URL and becomes the page's date; see
  [collections](collections.md#dates-in-file-names).
- Files and directories whose names start with `_` or `.` are private and never published.

## Changing the URL with `slug`

The `slug` field renames the page's own last URL segment and nothing else:

```kdl
+++
title "Metta"
slug "metta-os"
+++
```

On `products/metta/index.md` this moves the page to `/products/metta-os/`. Pages below it keep
their directory's name: `products/metta/scheduling.md` stays at `/products/metta/scheduling/`. A
slug must be a single URL segment and is not allowed on the root page. To keep an old URL working
after a move, add an [alias](aliases.md).

## The page tree

Pages form a tree that templates can walk. A page's **parent** is the `index.md` of the nearest
directory above it that has one. A directory without an `index.md` does not create a page of its
own: `products/metta/index.md` belongs directly to the home page when there is no
`products/index.md`.

From the tree, every template gets the page's `parent`, `children`, `ancestors` (from the root to
the parent, for breadcrumbs) and `siblings`; see [template variables](../templates/variables.md).

Children and siblings are ordered by `weight`, lowest first, then pages without a weight. Ties are
broken by title, then URL, so the order never depends on the file system. Date order belongs to
[collections](collections.md).

## Drafts

A page with `draft #true` in its frontmatter is left out of builds. To preview drafts, run
[`sagys dev --drafts`](../building.md#development-server). While a draft is left out:

- links to it from other pages are errors, so a draft never leaves a dead link behind;
- its aliases, terms and feed entries disappear with it;
- **when a draft `index.md` is left out, its children move up to the next ancestor**.

With drafts published, those links work, so `sagys dev --drafts` warns about each link from a
published page to a draft instead: it names the page and the draft, so you can fix the link before
a normal build fails on it. Links between drafts do not warn, as they disappear together.

## Template pages {#template-pages}

Some pages have no Markdown behind them, such as the page a host shows for a missing URL. Write
those as templates with the extension `.shtml`: `content/404.shtml` is rendered and published as
`/404.html`, and `content/docs/offline.shtml` as `/docs/offline.html`. Unlike Markdown pages, they
keep their file name and get no directory of their own.

A template page can extend your base layout and use every [function](../templates/functions.md):

```jinja
{% extends "_base.html" %}
{% block title %}Page not found{% endblock %}
{% block content %}
<h1>Page not found</h1>
<p><a href="{{ url("/") }}">Back to the front page</a></p>
{% endblock %}
```

It receives the same [variables](../templates/variables.md) as every other page. `page.url` is its
own URL and `page.title` is `none`, so set the title in the template. Template pages are not
listed in the sitemap or the search index, and their links are checked like any other page's.
Names starting with `_` stay private, as for layouts.

## Collisions

Two things may never be published at the same path: two pages, a page and an asset, an alias and a
page, a feed and a file in `static/`, a template page and a plain `.html` file. sagys checks every output path before it renders anything
and reports all collisions at once, including a file where another output needs a directory.
