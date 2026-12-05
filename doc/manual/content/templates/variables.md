+++
title "Variables"
description "Everything a template can read."
weight 2
+++

Every template receives the same set of variables, whether it renders a Markdown page, a later
page of a collection or a taxonomy page. Variables that do not apply are `none` or empty, so one
base layout works everywhere without `is defined` checks.

| Variable | Contents |
|---|---|
| `page` | The page being rendered: a [page summary](#page-summary). |
| `content` | The page's Markdown as HTML, marked safe. Empty on generated pages. |
| `site` | The [site configuration](#site). |
| `parent` | The parent page's summary, or `none` for top-level pages. |
| `children` | Summaries of the pages directly below this one, in [page order](../content/pages.md). |
| `ancestors` | Summaries from the root down to the parent, for breadcrumbs. |
| `siblings` | Summaries of the other children of this page's parent. |
| `paginator` | On a collection's index page, the [paginator](#paginator); otherwise `none`. |
| `previous`, `next` | For a page in a collection, the summaries of the [neighbouring pages](#previous-and-next) by date; otherwise `none`. |
| `taxonomy` | On taxonomy pages, the [taxonomy](#taxonomy-and-term); otherwise `none`. |
| `term` | On term pages, the [term](#taxonomy-and-term); otherwise `none`. |
| `code_languages` | The languages of the page's code blocks, for loading scripts such as mermaid.js only where needed. |

## Page summary {#page-summary}

`page`, the entries of `children`, `siblings`, `ancestors` and collections, and the results of
`page_by_path()` all have these fields:

| Field | Contents |
|---|---|
| `title` | The title. |
| `description` | The description, or `none`. |
| `date` | Publication date as an RFC 3339 string, or `none`. |
| `updated` | `updated` from frontmatter, otherwise the file's modification time, as RFC 3339. |
| `weight` | The weight, or `none`. |
| `tags` | The `tags` terms, a list. |
| `draft` | `true` for drafts (only seen with `sagys dev --drafts`). |
| `extra` | The frontmatter's `extra` map, empty when absent. |
| `summary` | The page's [excerpt](../content/markdown.md#excerpts) as HTML, or `none`. |
| `word_count` | The number of words in the page's text and code. |
| `reading_time` | Minutes to read it at 200 words a minute, rounded up; 0 only for an empty page. |
| `toc` | The page's headings as a tree, for a [table of contents](#toc); empty without headings. |
| `references` | The entries the page [cites](../content/markdown.md#citations), for a [reference list](#references); empty without citations. |
| `url` | The page's URL, with the base path. |
| `source` | The Markdown file's path relative to `content/`. |

Each declared taxonomy other than `tags` adds a field with the page's terms: `page.topics`.

Summaries hold no `parent` or `children` of their own; use `page_by_path()` and the page's own
variables to move through the tree.

## `toc` {#toc}

`page.toc` lists the page's headings in the shape Zola uses. Each heading has:

| Field | Contents |
|---|---|
| `level` | 1 for `#`, up to 6. |
| `id` | The heading's `id`, as linked by `#id`. |
| `title` | The heading's plain text. |
| `permalink` | The page's URL with the heading's fragment, such as `/guide/#install`. |
| `children` | The headings nested below it, in the same shape. |

A heading belongs under the nearest earlier heading of a higher level, so a page that uses `##`
and `###` gets a two-level tree. A page that starts at `###` simply has those at the top. The list
is empty, and so false in an `if`, on pages without headings. A table of contents is opt-in: a
layout that never mentions `page.toc` shows none.

```jinja
{% if page.toc %}
<nav class="toc">
  <ul>
  {% for heading in page.toc %}
    <li><a href="{{ heading.permalink }}">{{ heading.title }}</a>
      {% if heading.children %}
      <ul>
        {% for sub in heading.children %}
        <li><a href="{{ sub.permalink }}">{{ sub.title }}</a></li>
        {% endfor %}
      </ul>
      {% endif %}
    </li>
  {% endfor %}
  </ul>
</nav>
{% endif %}
```

Pick a layout with a table of contents per page with `layout "/_page-with-toc.html"` in the
frontmatter, or give a whole directory a `_layout.html` that has one.

## `references` {#references}

`page.references` lists the entries the page cites, in the citation style's order: by first
citation in numbered styles, by author in author-date ones. Each entry has:

| Field | Contents |
|---|---|
| `key` | The entry's BibLaTeX key. |
| `id` | `ref-` and the key: the anchor its citations link to. |
| `label` | The entry's label as HTML, such as `[1]` in numbered styles; `none` in author-date ones. |
| `html` | The formatted entry as HTML, with `<em>` for titles and links for DOIs and URLs. |

The list is empty on pages without citations, so the layout decides where references go and how
they are headed:

```jinja
{{ content }}
{% if page.references %}
<section class="references">
  <h2>References</h2>
  <ol>
  {% for reference in page.references %}
    <li id="{{ reference.id }}">{{ reference.label }} {{ reference.html }}</li>
  {% endfor %}
  </ol>
</section>
{% endif %}
```

Entries render with HTML elements rather than inline styles; small caps are
`<span class="small-caps">`.

## `previous` and `next` {#previous-and-next}

On a page that belongs to a [collection](../content/collections.md), `previous` is the summary of
the next earlier page and `next` of the next later one, by date, whichever way the collection
sorts. Both are `none` at either end, on the collection's own `index.md` and on pages outside
collections. A page in nested collections takes its neighbours from the innermost one.

```jinja
<nav>
  {% if previous %}<a href="{{ previous.url }}">← {{ previous.title }}</a>{% endif %}
  {% if next %}<a href="{{ next.url }}">{{ next.title }} →</a>{% endif %}
</nav>
```

## `site` {#site}

| Field | Contents |
|---|---|
| `title` | `site.title` from `site.kdl`. |
| `description` | `site.description`, or `none`. |
| `author` | `site.author`, or `none`. |
| `base_url` | The absolute base URL without a trailing slash, or `none`. |
| `base_path` | The path part of `base_url`, such as `/docs`, or the empty string. |
| `extra` | The `extra` map from the `site` section. |
| `feeds` | Feed URLs by collection: `site.feeds.journal.rss` and `.atom`, each `none` when not configured. |

## `paginator` {#paginator}

| Field | Contents |
|---|---|
| `items` | The summaries of the members on this page. |
| `number` | This page's number, starting at 1. |
| `total_pages` | The number of pages, at least 1. |
| `total_items` | The number of members in the collection. |
| `page_size` | Members per page. |
| `previous_url`, `next_url` | Neighbouring pages, `none` at either end. |
| `first_url`, `last_url` | The first and last pages. |
| `pages` | Every page as `{number, url}`, for numbered navigation. |

## `taxonomy` and `term` {#taxonomy-and-term}

`taxonomy` has `name`, `url` and `terms`. Each term, and `term` on term pages, has:

| Field | Contents |
|---|---|
| `name` | The term as written in frontmatter. |
| `url` | The term page's URL. |
| `count` | The number of pages listing it. |
| `pages` | Their summaries, newest first. |

On taxonomy pages `page.title` is the taxonomy's or term's name and `page.url` its URL. The other
fields are empty.
