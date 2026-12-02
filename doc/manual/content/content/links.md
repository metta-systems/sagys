+++
title "Links"
description "Link to sources, not URLs, and let the build check everything."
weight 4
+++

In sagys you link to **files**, not URLs. sagys knows where every file is published, rewrites
each link to its URL and checks that the target exists. A page can move, get a `slug` or be
deployed under a sub-path without a single link changing.

## Links to pages

Link to a page by the path of its Markdown file, relative to the current file or, with a leading
`/`, to `content/`:

```markdown
[Scheduling](architecture/scheduling.md)
[All products](../index.md)
[The journal](/journal/index.md)
[Boot sequence](boot.md#stage-two)
```

The link becomes the page's URL with `slug` applied. A `#fragment` or `?query` is kept.

A link to a page that does not exist, or to a draft in a production build, fails the build. A
URL-style relative link such as `../journal/` is rejected too, with a hint to link to the `.md`
file instead.

## Images and other files

Any other relative path must be a published file, which becomes its root-relative URL:

```markdown
![Architecture](diagram.svg)
[Download the paper](paper.pdf)
```

On `products/metta/index.md` the image becomes `/products/metta/diagram.svg`, and the same Markdown
works from any page in that directory. A missing file fails the build. In image descriptions,
write a literal `<` as `\<`, because Markdown reads `<y>` as HTML.

## URLs that are left alone

External URLs (`https://…`, `mailto:…`, `//…`), fragment-only links (`#usage`) and root-relative
URLs (`/journal/`) are not rewritten. Root-relative URLs do get the site's
[base path](../building.md#base-path), and the link check below still verifies them.

## The link check

After every build, before anything is published, sagys reads every generated HTML file,
including HTML from `static/`, and checks every internal reference:

- `href` on `a`, `area` and `link`;
- `src` on `img`, `script`, `source`, `iframe`, `video`, `audio` and `embed`;
- every `srcset` candidate.

A target must be a published file or a directory with an `index.html`. A `#fragment` pointing at an
HTML page must match an `id` (or `<a name>`) on that page. Links from templates are checked the
same way as links from Markdown, so a broken navigation menu is caught too.

Every problem is reported at once, naming the source and the output file:

```text
content/index.md: broken link `/blog/`: nothing is published at `/blog/` (in index.html)
```

External links are not fetched.
