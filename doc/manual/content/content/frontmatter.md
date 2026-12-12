+++
title "Frontmatter"
description "The KDL block at the top of every page, and every field it accepts."
weight 2
+++

Every page starts with frontmatter: a block of [KDL](https://kdl.dev) between two `+++` lines.
Only `title` is required.

```markdown
+++
title "Metta"
description "An experimental operating system."
layout "_landing.html"
weight 10
tags "os" "rust"
extra logo="logo.svg" status="research"
+++

The page's Markdown starts here.
```

## KDL in thirty seconds

Each line is a node: a name followed by values. Strings are quoted, numbers are not, and booleans
are written `#true` and `#false`. A node can carry several values (`tags "os" "rust"`), named
properties (`logo="logo.svg"`) or child nodes in braces. `//` starts a comment. The
[KDL specification](https://kdl.dev/spec) has the details.

## Fields

| Field | Value | Meaning |
|---|---|---|
| `title` | string | **Required.** The page's title. |
| `description` | string | A short summary for templates, feeds and `<meta>` tags. |
| `date` | string | Publication date: `"2024-11-08"` (midnight UTC) or an RFC 3339 timestamp such as `"2024-11-08T18:30:00+02:00"`. Needed only by [collections](collections.md). |
| `updated` | string | Date of the last significant change, in the same formats. |
| `layout` | string | The template that renders this page instead of the nearest `_layout.html`, found the same way: in the page's directory or the nearest one above it; see [layouts](../templates/layouts.md). |
| `slug` | string | Replaces the last segment of the page's URL; see [pages](pages.md). |
| `weight` | integer | Order among siblings, lowest first. |
| `draft` | `#true` / `#false` | Leaves the page out of production builds. |
| `aliases` | strings | Old URLs that redirect here; see [aliases](aliases.md). |
| `tags` | strings | Terms of the `tags` taxonomy, if it is declared; see [taxonomies](taxonomies.md). |
| `extra` | anything | Your own data, available to templates as `page.extra`. |

Every taxonomy declared in `site.kdl` adds a field of the same name: with `taxonomy "topics"`
declared, pages can say `topics "kernels" "networking"`.

Unknown fields and fields given twice are errors that point at the line, so a typo such as
`tittle` never goes unnoticed.

### `updated` and the file time

Without an `updated` field, `page.updated` in templates is the source file's modification time.
Product pages get a "last updated" date for free. Feeds and the sitemap ignore file times and use
only `updated` or `date`, so a fresh checkout does not make every page look changed.

## `extra`

`extra` holds anything sagys does not know about. KDL values become template values like this:

```kdl
extra logo="logo.svg" status="research"   // page.extra.logo, page.extra.status
```

```kdl
extra {
    logo "logo.svg"                        // one value: a string
    platforms "x86_64" "aarch64"           // several values: a list
    links github="https://github.com/…"    // properties: a map
}
```

The same rules apply to `extra` in `site.kdl`, available as `site.extra`.
