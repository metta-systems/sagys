+++
title "Building and deploying"
description "What a build does, how errors are reported, and how to publish the result."
weight 7
+++

Run `sagys` (or `sagys build`) in the project directory. It reads `site.kdl`, `content/` and
`static/` and writes the site to `dist/`. While writing, use the
[development server](#development-server) instead.

## What a build does

```mermaid
flowchart LR
    A[site.kdl] --> B[Load pages<br/>and assets]
    B --> C[Check URLs,<br/>layouts, links]
    C --> D[Render pages<br/>in parallel]
    D --> E[Copy assets, write<br/>feeds and redirects]
    E --> F[Check every link<br/>in the HTML]
    F --> G[Replace dist/]
```

1. **Load.** Configuration, frontmatter, Markdown, layouts and Sass are read and checked. Every
   page's Markdown is rendered and its links resolved. All problems found here are reported
   together, before anything is written.
2. **Render.** Every page is rendered through its layout, on all CPU cores, into a staging
   directory below `target/`. A template error on one page does not stop the others: all of them
   are reported.
3. **Finish.** Assets are copied, compiled CSS, feeds, the sitemap, the search index and redirect
   pages are written, and every link and anchor in the generated HTML is
   [checked](content/links.md).
4. **Publish.** Only when everything above succeeded does the staging directory replace `dist/`.
   Pages whose sources were removed disappear with the old output.

A failed build leaves `dist/` exactly as it was. The error names every problem with its source
file, often with a line:

```text
./content/journal/jtag.md: link `boot.md` points to `journal/boot.md`, which is not a published page
./content/journal/index.md: link `old.md` points to `journal/old.md`, which is not a published page
```

Problems found while rendering or checking also say where the failed build can be inspected:

```text
./content/products/metta/index.md: undefined value (in products/metta/_landing.html:4)
The failed build is in target/sagys/staging; dist is unchanged.
```

A mistake in a layout that many pages share is reported once, with the pages it affects, and an
error inside an included template names the include chain down to the line at fault:

```text
In 150 pages (./content/index.md, ./content/journal/index.md, ./content/misc/about.md and 147 more): could not render include: error in "_header.html" (in _base.html:41)
  caused by: undefined value: `page.menu` is undefined (in _header.html:3)
```

Builds are deterministic: the same sources produce the same files, with no build timestamps in
feeds or the sitemap.

## Development server {#development-server}

While writing, run the development server in the project directory:

```sh
sagys dev
```

```text
Serving /home/ada/site at http://127.0.0.1:1111/docs/
Watching for changes; press Ctrl-C to stop.
```

- It builds the site and serves it the way a static host would, under the site's
  [base path](#base-path): with `base-url "https://example.com/docs/"` the site is at
  `http://127.0.0.1:1111/docs/`, so every URL and asset resolves exactly as it will in production.
  `/docs/guide` redirects to `/docs/guide/`, just as most hosts do.
- It watches the whole project (`content/`, `static/`, `site.kdl`, theme files) and rebuilds after
  every change. Build output, `dist/` and hidden files such as `.git/` are ignored.
- Open pages reload by themselves after each successful build.
- A missing URL gets the site's own `404.html`, such as one made from a
  [template page](content/pages.md#template-pages), with status 404.
- A failed build keeps the last good version online. Its errors are printed in the terminal and
  shown at the bottom of every open page until the next successful build.

| Option | Meaning |
|---|---|
| `--drafts` | Publish [drafts](content/pages.md). |
| `--port <port>` | Port to listen on; default 1111. |
| `--interface <address>` | Address to listen on; default `127.0.0.1`. Use `0.0.0.0` to preview from other devices. |

The development build goes to `target/sagys/dev/`, never to `dist/`, so drafts cannot be deployed
by accident. The reload script is added while serving and never written to disk. Every build is a
full rebuild, and a small site rebuilds in tens of milliseconds.

## Base path {#base-path}

A site can be served from a sub-path, such as `https://example.com/docs/`. Set `base-url`
accordingly:

```kdl
site {
    title "Docs"
    base-url "https://example.com/docs/"
}
```

The files in `dist/` do not move, since `dist/` is what you deploy at `/docs/`. Every URL sagys
produces gets the `/docs` prefix: `page.url`, `url()`, `asset()`, rewritten Markdown links, root
links written in Markdown such as `[Journal](/journal/)`, redirects, feeds and the sitemap.
Templates can read it as `site.base_path`.

The one thing sagys cannot fix is a root URL hard-coded in a template, such as `href="/site.css"`.
The link check reports it as outside the base path. Use `asset()` and `url()` instead.

## Deploying

`dist/` is a plain directory of files. Upload it to any static host: GitHub Pages, Netlify,
Cloudflare Pages, S3, or a web server with `rsync`. A typical CI job installs sagys, runs it and
publishes `dist/`. The build fails on any broken link, so a green build is a site without dead
internal links.

## Output directory safety

Publishing replaces the output directory, so sagys refuses an output directory that is, contains or
lies inside `content/` or `static/`, or that is the project directory itself.
