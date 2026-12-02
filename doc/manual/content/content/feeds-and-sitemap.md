+++
title "Feeds and sitemap"
description "RSS, Atom and sitemap.xml."
weight 9
+++

Feeds and the sitemap need absolute URLs, so they require `base-url` in the `site` section of
`site.kdl`.

## Feeds

Each [collection](collections.md) can have an RSS 2.0 feed, an Atom feed, or both:

```kdl
site {
    title "Example"
    base-url "https://example.com/"
    author "Ada"
}

collection "journal" {
    path "journal"
    rss "journal/rss.xml"
    atom "journal/atom.xml"
}
```

A feed holds exactly its collection's published members, newest first whatever the collection's
`sort`. Each entry has the page's title, absolute URL (also its id), publication date, updated
date and the page's [excerpt](markdown.md#excerpts) as HTML. A page without an excerpt is included
whole. Links and images in that HTML are made absolute, so they work in feed readers. In Atom the
excerpt is the entry's `<summary type="html">` and a whole page its `<content type="html">`; in RSS
either one is the `<description>`. The channel is titled "*section title* · *site title*" and links
to the collection's `index.md`. `site.author` names the author and defaults to the site title.

An entry's publication date is the page's `date`, from its frontmatter or from a
[date in its file name](collections.md#dates-in-file-names), so posts named
`2024-11-08-jtag.md` need no `date` field. Its updated date is the `updated` field, otherwise that
same date. The feed's own date is that of its newest entry. File modification times are never
used, so a fresh checkout or a rebuild of unchanged content gives an identical feed.

Link feeds from your layouts through `site.feeds`:

```jinja
{% if site.feeds.journal.rss %}
<link rel="alternate" type="application/rss+xml" title="{{ site.title }}" href="{{ site.feeds.journal.rss }}">
{% endif %}
```

## Sitemap

With `base-url` set, sagys writes `sitemap.xml` listing every published page, including later
pages of collections, sorted by URL. `lastmod` comes from `updated`, otherwise `date`, and is left
out otherwise. Redirects and drafts are not listed. URLs are absolute and percent-encoded.

A `sitemap.xml` of your own in `content/` or `static/` collides with the generated one and fails
the build.
