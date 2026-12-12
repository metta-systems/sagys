+++
title "Layouts"
description "Which template renders a page, and how templates share code."
weight 1
+++

Every page is rendered by exactly one template, its layout.

## Choosing a layout

1. If the page's frontmatter has `layout`, that template is used. It is looked up the same way
   as `_layout.html`: first in the page's directory, then in each directory above it up to
   `content/`, and the nearest match wins. With a leading `/` the path is relative to `content/`
   and is not searched for. The file name must start with `_`, so it is never published.
2. Otherwise, the nearest `_layout.html` wins, looking first in the page's directory and then in
   each directory above it up to `content/`.
3. If there is none, the build fails.

So a whole site can share one `content/_layout.html`. A product can bring its own
`products/metta/_layout.html` for every page below it. A single page, such as the product's
landing page, can pick something else:

```text
content/
├── _layout.html                every page, unless something closer exists
├── journal/
│   └── _layout.html            journal entries
└── products/
    ├── index.md                layout "_catalog.html"
    ├── _catalog.html
    └── metta/
        ├── index.md            layout "_landing.html"
        ├── _landing.html
        ├── _layout.html        the rest of Metta's pages
        └── scheduling.md
```

Every layout is loaded and compiled before anything is rendered, and all problems are reported
together: a missing layout, a syntax error, a misplaced `endif`.

## Template names

`extends`, `include` and `import` name templates by their path relative to `content/`, without a
leading slash:

```jinja
{% extends "_base.html" %}
{% extends "products/metta/_layout.html" %}
{% include "_partials/footer.html" %}
{% from "_partials/cards.html" import post_card %}
```

Partials can live anywhere. A directory starting with `_`, such as `content/_partials/`, keeps
them all private.

## Base layouts

A common pattern is one base document with blocks, and small layouts that fill them:

```jinja
{# content/_base.html #}
<!doctype html>
<html lang="en">
<head>
  <title>{{ page.title }} · {{ site.title }}</title>
  <link rel="stylesheet" href="{{ asset("/site.css") }}">
  {% block head %}{% endblock %}
</head>
<body>
  <main>{% block main %}{{ content }}{% endblock %}</main>
</body>
</html>
```

```jinja
{# content/products/metta/_layout.html #}
{% extends "_base.html" %}
{% block head %}<link rel="stylesheet" href="{{ asset("style.css") }}">{% endblock %}
```

`asset("style.css")` resolves against the directory of the template that calls it, which is
`products/metta/`. When a template extends another, relative paths in blocks it inherits resolve
against the extending template's directory.

## Partials as macros

Repeated markup, such as an entry card used by the home page, the journal and tag pages, belongs in
a macro:

```jinja
{# content/_partials/cards.html #}
{% macro post_card(entry) %}
<article class="card">
  <h2><a href="{{ entry.url }}">{{ entry.title }}</a></h2>
  <time>{{ entry.date[:10] }}</time>
  <p>{{ entry.description }}</p>
</article>
{% endmacro %}
```

```jinja
{% from "_partials/cards.html" import post_card %}
{% for entry in paginator.items %}{{ post_card(entry) }}{% endfor %}
```

## Pages that are generated

Later pages of a [collection](../content/collections.md) use the layout of the collection's
`index.md`. [Taxonomy](../content/taxonomies.md) pages use `_list.html` and `_term.html` in the
taxonomy's directory. Both get the same variables as every other page.
