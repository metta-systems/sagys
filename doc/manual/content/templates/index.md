+++
title "Templates"
description "MiniJinja layouts that turn pages into HTML."
weight 5
+++

Pages get their HTML from templates written in [MiniJinja](https://docs.rs/minijinja), a Rust
implementation of the Jinja2 language. If you know Jinja2, Tera or Twig, you already know the
syntax:

```jinja
{% extends "_base.html" %}
{% block main %}
  <h1>{{ page.title }}</h1>
  {{ content }}
  {% for child in children %}
    <a href="{{ child.url }}">{{ child.title }}</a>
  {% endfor %}
{% endblock %}
```

## What comes from MiniJinja

sagys uses MiniJinja as it is. Everything in the language is available and documented there:

- [Template syntax](https://docs.rs/minijinja/latest/minijinja/syntax/index.html): expressions,
  `if`, `for`, `set`, `with`, `filter` blocks, whitespace control and comments.
- Template inheritance with `extends` and `block`, and `include`.
- [Macros](https://docs.rs/minijinja/latest/minijinja/syntax/index.html#macro), with `import` and
  `from … import`, for reusable pieces such as a post card or a breadcrumb trail.
- [Built-in filters](https://docs.rs/minijinja/latest/minijinja/filters/index.html) (`length`,
  `default`, `join`, `upper`, `title`, `sort`, `groupby`, `tojson`, `urlencode`, …) and
  [tests](https://docs.rs/minijinja/latest/minijinja/tests/index.html) (`defined`, `none`,
  `startingwith`, …).

## What sagys adds and changes

- **Strict undefined values.** Using a variable or field that does not exist is an error, so a typo
  such as `{{ page.tilte }}` fails the build. Optional fields always exist, with the value
  `none`; test them with `{% if page.description %}`.
- **`none` prints as nothing,** so `{{ page.description }}` needs no guard.
- **Escaping.** Values are HTML-escaped by default, but only `& < > " '`. URLs keep their slashes
  intact. `content`, the rendered Markdown, is marked safe and printed as it is.
- **Template names** are paths relative to `content/`; see [layouts](layouts.md).
- **The page context**: the same variables on every page, described in
  [variables](variables.md).
- **Functions** that resolve URLs, assets, pages, collections and taxonomies, described in
  [functions](functions.md).

There are no date-formatting filters yet. Dates are RFC 3339 strings, so `{{ page.date[:10] }}`
prints `2024-11-08`.
