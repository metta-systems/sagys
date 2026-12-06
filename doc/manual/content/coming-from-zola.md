+++
title "Coming from Zola"
description "How sagys differs from Zola, and how Zola concepts map onto it."
weight 2
+++

sagys covers much of the same ground as [Zola](https://www.getzola.org), and some of its parts are
the same: giallo highlighting, Sass and the elasticlunr search index produce the same output.
The model is simpler, though. There are no sections, no `templates/` directory and no themes: the
content tree is the site, and templates live in it.

## At a glance

| Zola | sagys |
|---|---|
| `config.toml` | `site.kdl`, in KDL |
| TOML frontmatter between `+++` | KDL frontmatter between `+++` |
| `public/` | `dist/`, replaced only by a successful build |
| `_index.md` sections and pages | `index.md` is an ordinary page; any page can have children |
| `templates/` with `index.html`, `section.html`, `page.html` | `_layout.html` files in `content/`, nearest one wins |
| `template` / `page_template` | `layout` on a page; a `_layout.html` in a directory covers every page below it |
| `themes/` | none; layouts are part of the site |
| Tera | MiniJinja (Jinja2 syntax) |
| `[@/blog/post.md](…)` internal links | plain relative links: `[post](post.md)`, or `/journal/post.md` from the root |
| `sort_by`, `paginate_by` on a section | `collection` with `sort` and `page-size` in `site.kdl` |
| `section.pages`, `get_section()` | `children`, `children_of("/….md")`, or `collection("name")` from any page |
| `page.lower`, `page.higher` | `previous`, `next` (earlier and later by date) |
| `get_url(path="@/…")` | `url("/….md")` |
| `get_page(path=…)` | `page_by_path("/….md")` |
| `get_taxonomy()`, `get_taxonomy_url()` | `taxonomy_by_name()`, `term_url()` |
| `[taxonomies] tags = […]` in frontmatter | `tags "…" "…"` at the top level of the frontmatter |
| `templates/tags/list.html`, `single.html` | `content/tags/_list.html`, `_term.html` |
| `templates/404.html` | `content/404.shtml`, or any other `.shtml` template page |
| `{{ name(arg="x") }}` shortcodes in `templates/shortcodes/` | `{{ name "x" key="y" }}` with KDL arguments, templates in the folder `shortcodes` names in `site.kdl`; see [shortcodes](content/shortcodes.md) |
| `sass/` directory | `.scss` files anywhere in `content/` or `static/` |
| `zola serve` | `sagys dev`, with `--drafts` to include drafts |
| `zola check` | always on: every build checks internal links and anchors |

## Behaviour that differs

- **URLs keep their case.** Zola lowercases and slugifies file names, so `Design-Requirements.md`
  becomes `design-requirements/`. sagys publishes it as `Design-Requirements/`. Taxonomy terms are
  not slugified either. When migrating, add [aliases](content/aliases.md) for URLs that change.
- **Dates in file names must agree with frontmatter.** Both drop the date prefix from the URL. In
  sagys a frontmatter `date` on a different day from the file name is an error, not a silent
  override.
- **Dates are only needed in collections.** Product and documentation pages need none, and
  `page.updated` falls back to the file's modification time.
- **Feeds come from collections.** Each feed holds exactly one collection, configured in
  `site.kdl`. There is no site-wide feed mixing every dated page, and no taxonomy feeds.
- **Every post has an excerpt.** Without `<!-- more -->`, `page.summary` is the first paragraph
  rather than nothing, and feeds carry that excerpt rather than the whole post.
- **Templates are strict.** An undefined variable or field is an error. Every page gets the same
  variables, with `none` for those that do not apply, so one base layout serves all pages.
- **Links are checked everywhere.** Zola checks `@/` links in Markdown. sagys also checks relative
  images and files, then every `href` and `src` in the final HTML, including templates, `static/`
  and `#anchors`.
- **No categories of pages.** A collection is a query over one directory, and a landing page is just
  a page with a different `layout`.
- **Builds are atomic.** A failing build leaves the previous `dist/` untouched and reports every
  error at once.

## Template differences

MiniJinja and Tera are both Jinja2 dialects, so most templates translate line by line:

| Tera | MiniJinja |
|---|---|
| `{{ page.date \| date(format="%Y-%m-%d") }}` | `{{ page.date \| date("%Y-%m-%d") }}` |
| `{{ name \| slugify }}` | the same, matching heading ids |
| `page.permalink` | `page.url`, root-relative with the base path |
| `get_section(path=p).pages`, `.subsections` | `children_of(p)`; a page's children include sub-directories' `index.md` |
| `{{ content \| safe }}` | `{{ content }}` (already safe) |
| `{% if page.description %}` | the same; optional fields are `none`, never undefined |
| `{{ get_url(path="@/blog/_index.md") }}` | `{{ url("/journal/index.md") }}` |
| `{{ get_url(path="style.css") }}` | `{{ asset("/style.css") }}` |
| `{% for page in section.pages %}` | `{% for entry in children %}` or `paginator.items` |
| `{{ config.title }}`, `config.extra` | `{{ site.title }}`, `site.extra` |
| `{% import "macros.html" as m %}` | the same, with paths relative to `content/` |
| `{{ page.summary \| safe }}` | `{{ page.summary }}`; without `<!-- more -->` it is the first paragraph |
| `{% for h in page.toc %}…{{ h.permalink \| safe }}` | the same, without `safe`: `level`, `id`, `title`, `permalink`, `children` |
| `page.reading_time`, `page.word_count` | the same |

See [templates](templates/index.md) for everything sagys provides, and the
[MiniJinja documentation](https://docs.rs/minijinja) for the language.

## What Zola has that sagys does not

Image processing, multilingual sites, `load_data`,
and external link checking. The
[list of unsupported functionality](features.md) is kept current.
