+++
title "Functions"
description "Helpers that resolve URLs, assets, pages, collections and taxonomies."
weight 3
+++

Like Markdown links, the functions take **source paths**, not URLs. A relative path resolves
against the directory of the template that calls it, and a path with a leading `/` resolves against
`content/`. Every function fails the build when its target does not exist, so templates cannot
produce broken links. All returned URLs include the site's base path.

## `url(path)`

The URL of the page in the Markdown file `path`:

```jinja
<a href="{{ url("/") }}">Home</a>
<a href="{{ url("/journal/index.md") }}">Journal</a>
<a href="{{ url("/products/metta/#roadmap") }}">Roadmap</a>
```

A path ending in `/` stands for that directory's `index.md`, so `url("/journal/")` is the same as
`url("/journal/index.md")`. `slug` is applied, and a `#fragment` or `?query` is kept. A missing
file, a directory without `index.md`, or a draft in a production build is an error, and so is a
file that is not a page: use [`asset()`](#asset) for stylesheets, scripts and images.

## `asset(path)` {#asset}

The URL of a published file from `content/` or `static/`:

```jinja
<link rel="stylesheet" href="{{ asset("style.css") }}">
<link rel="icon" href="{{ asset("/favicon.ico") }}">
```

Use the published name for compiled Sass (`asset("style.css")` for `style.scss`). Files sagys
generates are assets too: the highlighting stylesheet, feeds, the sitemap and the search index
(`asset("/rss.xml")`). Missing and private files are errors.

## `page_by_path(path)`

The [summary](variables.md#page-summary) of any page, by its Markdown path or, as with `url()`,
its directory. It is useful for
navigation that does not follow the tree:

```jinja
{% set about = page_by_path("/about.md") %}
<a href="{{ about.url }}">{{ about.title }}</a>
```

## `children_of(page)`

The summaries of the pages directly below a page, in [page order](../content/pages.md), like the
`children` variable but for any page. It takes a path, as `url()` does, or a page summary, which
makes two-level lists simple:

```jinja
{% for product in children_of("/products/") %}
  <h2><a href="{{ product.url }}">{{ product.title }}</a></h2>
  {% for doc in children_of(product) %}
    <a href="{{ doc.url }}">{{ doc.title }}</a>
  {% endfor %}
{% endfor %}
```

## `collection(name)`

The members of a [collection](../content/collections.md), as summaries in the collection's order.
Slice it for the latest entries:

```jinja
{% for entry in collection("journal")[:3] %}
  <a href="{{ entry.url }}">{{ entry.title }}</a>
{% endfor %}
```

An unknown name is an error that lists the defined collections.

## `taxonomy_by_name(name)`

A [taxonomy](../content/taxonomies.md) with its `name`, `url` and `terms`, from any page, for tag
clouds and the like:

```jinja
{% for tag in taxonomy_by_name("tags").terms %}
  <a href="{{ tag.url }}">{{ tag.name }}</a> ({{ tag.count }})
{% endfor %}
```

## `term_url(taxonomy, term)`

The URL of one term's page:

```jinja
{% for tag in page.tags %}<a href="{{ term_url("tags", tag) }}">{{ tag }}</a> {% endfor %}
```

A term without a page, for example one used only by drafts, is an error.

## Filters

sagys adds two filters to [MiniJinja's own](https://docs.rs/minijinja/latest/minijinja/filters/index.html).

### `date(format)` {#date}

Formats a date with a [strftime pattern](https://docs.rs/chrono/latest/chrono/format/strftime/index.html).
It reads the RFC 3339 timestamps of `page.date` and `page.updated`, and plain `YYYY-MM-DD` dates:

```jinja
{{ page.date | date("%b %d, %Y") }}    {# Nov 08, 2024 #}
{{ page.date | date("%-d. %B %Y") }}   {# 8. November 2024 #}
```

`none`, text that is not a date and an invalid pattern are errors. Guard optional dates with
`{% if page.date %}`.

### `slugify` {#slugify}

Turns text into the form sagys uses for heading ids, so links to headings can be built from their
text: `{{ "Getting Started" | slugify }}` is `getting-started`.
