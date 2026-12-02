+++
title "Aliases"
description "Redirect old URLs to a page's current one."
weight 8
+++

When a page moves, list its old URLs in `aliases` so links elsewhere keep working:

```kdl
+++
title "Debugging over JTAG"
aliases "/blog/2024-11-08-jtag/" "/2024/jtag.html"
+++
```

Each alias becomes a small HTML page that redirects to the page's current URL, with `slug` and the
base path applied:

- a path ending in `/` is written as `index.html` in that directory;
- a path ending in `.html` or `.htm` is written as that file.

The redirect page carries a `rel="canonical"` link, an immediate `<meta http-equiv="refresh">` and a
plain link for clients that ignore both.

An alias cannot be the root, contain a query, fragment, scheme or `..`, or have parts starting with
`.` or `_`. Aliases take part in the collision check, so an alias can never hide a page, an asset
or another alias. Drafts publish no aliases. The link check verifies every redirect target.
