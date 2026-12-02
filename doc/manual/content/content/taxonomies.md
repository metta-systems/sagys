+++
title "Taxonomies"
description "Tags and other ways of grouping pages, with list and term pages."
weight 7
+++

A taxonomy groups pages by terms they list in their frontmatter. Tags are the usual example.
Declare each taxonomy in `site.kdl`:

```kdl
taxonomy "tags"
taxonomy "topics" {
    path "subjects"
}
```

The declared name becomes a frontmatter field:

```kdl
+++
title "Debugging over JTAG"
tags "hardware" "debugging"
topics "boards"
+++
```

`tags` is a built-in field; any other name, such as `topics`, becomes a field of its own. Names
of built-in page fields (`title`, `date`, `url`, …) cannot be taxonomies.

## Pages

Each taxonomy publishes a list page and one page per term, rendered by two templates you provide
in the taxonomy's directory:

| Page | URL | Template |
|---|---|---|
| All terms | `/tags/` | `content/tags/_list.html` |
| One term | `/tags/hardware/` | `content/tags/_term.html` |

`path` changes the directory, and with it the URLs and the template location:
`taxonomy "topics" { path "subjects"; }` publishes `/subjects/` from `content/subjects/_list.html`.
Both templates must exist.

Terms are used in URLs as written, without slugifying. A term must be a single URL segment, and two
terms of one taxonomy may not differ only in case: `Rust/` and `rust/` would collide on
case-insensitive file systems. Drafts contribute no terms.

## Templates

The list template gets `taxonomy`, and the term template gets `term` as well:

```jinja
{# tags/_list.html #}
<h1>All tags</h1>
<ul>
{% for term in taxonomy.terms %}
  <li><a href="{{ term.url }}">{{ term.name }}</a> ({{ term.count }})</li>
{% endfor %}
</ul>
```

```jinja
{# tags/_term.html #}
<h1>Tagged “{{ term.name }}”</h1>
<ul>
{% for entry in term.pages %}
  <li><a href="{{ entry.url }}">{{ entry.title }}</a></li>
{% endfor %}
</ul>
```

Term pages list pages newest first, with undated pages last, ordered by title. On every other page
`taxonomy` and `term` are `none`, so one shared base layout can serve all pages.

Any template can reach a taxonomy, for example to draw a tag cloud, and link to a term:

```jinja
{% for tag in page.tags %}
  <a href="{{ term_url("tags", tag) }}">#{{ tag }}</a>
{% endfor %}
```

See [`taxonomy_by_name` and `term_url`](../templates/functions.md).
