+++
title "Shortcodes"
description "Templates called from Markdown, with arguments and an optional body."
weight 3
+++

A shortcode is a small template that a page calls from its Markdown, for things Markdown cannot
say on its own: a badge, an embedded video, a styled note. sagys has no built-in shortcodes; you
write the ones your site needs.

## Enabling shortcodes

Name the folder of shortcode templates in [`site.kdl`](../configuration.md#shortcodes), relative to
the project root:

```kdl
shortcodes "shortcodes"
```

Each shortcode is one file in that folder, `name.md` or `name.html`. Without the `shortcodes` line,
a shortcode call in any page fails the build.

## Calling a shortcode

A call is a [KDL](https://kdl.dev) node between `{{` and `}}`: the shortcode's name, then
positional and keyword arguments.

```markdown
{{ crate "cargo-aoc" gh="gobanos/cargo-aoc" }} - Advent of Code helper.
```

A shortcode can also wrap part of the page, its body, between `{% name … %}` and `{% end %}`:

```markdown
{% note "warning" %}
Flash **only** with the [debug probe](probes.md) attached.
{% end %}
```

Bodies may contain other shortcodes, including other bodies.

- Values are KDL values: strings (`"…"`, or a bare word such as `serde`), numbers, `#true`,
  `#false` and `#null`.
- A call may span lines, but not a blank line.
- Calls inside code blocks and inline code are text, so documentation can show them.
- To show a call as text anywhere else, put it in a comment: `{{/* crate "serde" */}}` prints
  `{{ crate "serde" }}`, and `{%/* note */%}` prints `{% note %}`.

## Markdown and HTML shortcodes

The template's extension decides what its output is.

- `name.md` writes **Markdown**, which replaces the call before the page is parsed. Links in it are
  [checked and rewritten](links.md) like the page's own, relative to the page.
- `name.html` writes **HTML**, inserted into the page as is, after the Markdown is parsed. Arguments
  are HTML-escaped when printed. A call alone in its paragraph replaces the whole paragraph, so a
  block such as an `<iframe>` or `<figure>` is not wrapped in `<p>`.

A shortcode has one template: having both `name.md` and `name.html` is an error.

## Template variables

Shortcode templates are [MiniJinja](https://docs.rs/minijinja) templates, with undefined
variables treated as errors, as in layouts.

| Variable | Contents |
|---|---|
| `args` | The positional arguments, as a list: `args[0]` is the first. |
| keyword arguments | Each as a variable of its own name: `gh` above. |
| `body` | Block calls only. In `.html` shortcodes, the body rendered to HTML; in `.md` shortcodes, the body's Markdown, parsed with the page. |
| `raw_body` | Block calls only: the body exactly as written. |
| `nth` | How many times this shortcode has been called on the page so far, from 1: useful for unique `id`s. |
| `page` | The calling page's frontmatter: `title`, `description`, `date`, `updated`, `weight`, `tags`, `draft`, `extra`, `url`, `source` and taxonomy fields. |
| `site` | The same `site` as in [layouts](../templates/variables.md#site). |

The functions `asset()` and `url()` work as in layouts, with relative paths resolved from the
calling page. Keyword arguments cannot be named `args`, `nth`, `page`, `site`, `body` or
`raw_body`.

Test whether an optional argument was given with `is defined`:

```jinja
{% if gh is defined %}<a href="https://github.com/{{ gh }}">GitHub</a>{% endif %}
```

## Errors

A shortcode call that sagys cannot expand fails the build, reported at its line and column in the
page: an unknown shortcode, an invalid KDL call, a `{% … %}` without its `{% end %}`, or an error
in the template. As with broken links, every problem of every page is reported at once.

## Limits

Shortcodes run before their page's Markdown is rendered, so the rendered parts of a page, such as
`page.toc`, `page.summary` and `page.references`, are not available to them, and neither are
`page_by_path()`, `children_of()` and `collection()`, which depend on every page being rendered.
[Citations](markdown.md#citations) belong outside the body of an `.html` shortcode, which is
rendered on its own, so its citations are not listed in the page's references.

## Examples

### A crate badge

`shortcodes/crate.md`, Markdown with a link and a badge image:

```jinja
📦 [{{ args[0] }}](https://lib.rs/crates/{{ args[0] }}) [![crates.io](https://img.shields.io/crates/v/{{ args[0] }})](https://crates.io/crates/{{ args[0] }}){% if gh is defined %} [GitHub](https://github.com/{{ gh }}){% endif %}
```

```markdown
{{ crate "cargo-aoc" gh="gobanos/cargo-aoc" }} - Advent of Code helper.
```

### An embedded video

`shortcodes/youtube.html`; on a line of its own, the `<iframe>` replaces the paragraph:

```jinja
<iframe id="video-{{ nth }}" class="video" src="https://www.youtube-nocookie.com/embed/{{ args[0] }}"
  title="{{ title | default(page.title) }}" allowfullscreen></iframe>
```

```markdown
{{ youtube "dQw4w9WgXcQ" title="Launch talk" }}
```

### A note with a body

`shortcodes/note.html`; the body arrives rendered, links checked:

```jinja
<aside class="note note-{{ args[0] | default("info") }}">
  {% if title is defined %}<p class="note-title">{{ title }}</p>{% endif %}
  {{ body }}
</aside>
```

```markdown
{% note "warning" title="Careful" %}
Flash **only** with the [debug probe](probes.md) attached.
{% end %}
```
