+++
title "Quick start"
description "A working site from three small files."
weight 2
+++

A sagys site needs only three files: a configuration file, a page and a layout.

## Create the project

Make a directory with a `content` directory inside:

```sh
mkdir -p hello/content
cd hello
```

## Configure the site

`site.kdl` sits at the root of the project. Only the title is required:

```kdl
site {
    title "Hello"
}
```

## Write a page

Every page is a Markdown file that starts with frontmatter between `+++` lines. Save this as
`content/index.md`; it becomes the home page, `/`:

```markdown
+++
title "Welcome"
+++

This is my new site. It is built with **sagys**.
```

## Add a layout

sagys does not ship themes. A page is rendered by the nearest file named `_layout.html`, a
MiniJinja template. Save this as `content/_layout.html`:

```jinja
<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>{{ page.title }} · {{ site.title }}</title>
</head>
<body>
  <h1>{{ page.title }}</h1>
  {{ content }}
</body>
</html>
```

`page` holds the frontmatter, `site` the configuration and `content` the page's Markdown as
HTML. Files whose names start with `_` are never published, so the layout stays private.

## Build

Run `sagys` in the project directory:

```sh
sagys
```

The site is written to `dist/`; `dist/index.html` is your page. While writing, use the
development server instead:

```sh
sagys dev
```

It serves the site at <http://127.0.0.1:1111/>, rebuilds whenever you save a file and reloads the
page in your browser.

## Grow it

Add a second page as `content/about.md`:

```markdown
+++
title "About"
+++

Back to the [home page](index.md).
```

It appears at `/about/`, rendered by the same layout. Notice the link: you write the
path of the Markdown file and sagys turns it into the page's URL. If you misspell it, the build
fails and tells you where.

From here, read how [the project is laid out](directory-structure.md), then the
[content](../content/index.md) and [templates](../templates/index.md) chapters.
