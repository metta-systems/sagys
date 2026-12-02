+++
title "Collections"
description "Dated pages such as a blog, with sorting and pagination."
weight 6
+++

A collection is a named, date-sorted list of the pages in one directory: a blog, a journal, a
changelog, release notes. It is declared in `site.kdl`; directories themselves have no special
types.

```kdl
collection "journal" {
    path "journal"
    sort "date-desc"
    page-size 10
    rss "journal/rss.xml"
    atom "journal/atom.xml"
}
```

| Field | Meaning |
|---|---|
| `path` | **Required.** The directory, relative to `content/`. |
| `sort` | `"date-desc"` (newest first, the default) or `"date-asc"`. |
| `page-size` | Members per page on the collection's index page. Without it, everything is on one page. |
| `rss`, `atom` | Paths of the [feeds](feeds-and-sitemap.md) to write. |

## Members

A collection holds every published page below `path`, at any depth, except `index.md` files.
Directory names match whole: `journal-archive/` is not part of `journal`. Every member needs a
date; an undated member is an error, not silently left out. Pages with the same date are ordered by
URL.

Pages outside collections never need a date. Product pages, documentation and notes can do
without one.

## Dates in file names {#dates-in-file-names}

A file name may start with its date, `YYYY-MM-DD-`:

```text
content/journal/2024-11-08-jtag.md   →  /journal/jtag/
```

- The date is dropped from the URL. `slug` still overrides the rest of the name.
- With no `date` in the frontmatter, the file name supplies it.
- With both, they must be the same day, otherwise the build fails. The frontmatter may add a time
  of day: `date "2024-11-08T18:30:00Z"`.
- A prefix that looks like a date but is not valid, such as `2024-02-30-`, is an error.
- Only file names count. Directory names and `index.md` are never parsed for dates.

## Listing a collection

Any template can read a collection with `collection()`. The home page can show the latest entries
like this:

```jinja
<h2>Latest</h2>
<ul>
{% for entry in collection("journal")[:5] %}
  <li><a href="{{ entry.url }}">{{ entry.title }}</a> <time>{{ entry.date[:10] }}</time></li>
{% endfor %}
</ul>
```

Each entry is a page summary with the same fields as `page`; see
[template variables](../templates/variables.md).

## Pagination

The collection's own page, `<path>/index.md`, lists it page by page. That page is page 1, and pages
2 onwards are rendered with the same layout at `/journal/page/2/`, `/journal/page/3/` and so on.
Its template gets a `paginator`:

```jinja
{% for entry in paginator.items %}
  <article>
    <h2><a href="{{ entry.url }}">{{ entry.title }}</a></h2>
    <p>{{ entry.description }}</p>
  </article>
{% endfor %}

<nav class="pagination">
  {% if paginator.previous_url %}<a href="{{ paginator.previous_url }}">Newer</a>{% endif %}
  Page {{ paginator.number }} of {{ paginator.total_pages }}
  {% if paginator.next_url %}<a href="{{ paginator.next_url }}">Older</a>{% endif %}
</nav>
```

The paginator's fields are listed under [template variables](../templates/variables.md#paginator).
Without `page-size` there is a single page holding every member, and an empty collection still
has page 1, so the template needs no special cases. On later pages `page.url` is that page's own
URL. When the collection's `index.md` does not exist or is a draft, there is no pagination.
