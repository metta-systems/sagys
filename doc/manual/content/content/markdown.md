+++
title "Markdown"
description "The Markdown dialect, citations, syntax highlighting and Mermaid diagrams."
weight 3
+++

Pages are written in [CommonMark](https://commonmark.org), rendered by
[`pulldown-cmark`](https://docs.rs/pulldown-cmark) with these extensions:

- tables,
- footnotes,
- strikethrough (`~~gone~~`),
- task lists (`- [x] done`),
- heading attributes (`## Install {#install .wide}`).

Raw HTML passes through unchanged. Markdown is not run through the template engine: `{{ … }}` and
`{% … %}` in a page are [shortcode](shortcodes.md) calls, and nothing else.

## Heading anchors

Every heading gets an `id` made from its text, so `## Getting started` can be linked as
`#getting-started`. Give a heading an explicit id with `{#name}` when the text is likely to
change. [Links](links.md) to anchors are checked after every build. Layouts can turn the headings
into a [table of contents](../templates/variables.md#toc).

## Links and images

Links to other pages are written as paths to their Markdown files, and images as paths to the
files next to the page. sagys rewrites both to URLs; see [links](links.md).

## Excerpts {#excerpts}

A page's excerpt is the part a journal's list page and feeds show. By default it is everything up to
the end of the first paragraph. To choose the cut yourself, put `<!-- more -->` on a line of its
own:

```markdown
+++
title "Debugging over JTAG"
+++

Connecting a debugger to a board takes three wires and some patience.

The rest of the introduction, still part of the excerpt.

<!-- more -->

## Wiring
…
```

- Only the first `<!-- more -->` counts, and only on a line of its own. Spacing inside the comment
  does not matter.
- Without a marker, the excerpt is everything up to the end of the first paragraph that is not
  inside a list or quote. A page that ends with that paragraph has nothing more to read and gets no
  excerpt.
- Where the excerpt ends, the page gets an empty `<span id="continue-reading"></span>`, so "read
  more" links can jump to it: `{{ post.url }}#continue-reading`.
- Templates read the excerpt as `page.summary`, HTML ready to print, or `none`. Footnote links in it
  point into the page, so it works on list pages. [Feeds](feeds-and-sitemap.md) carry it too.

```jinja
{% for post in paginator.items %}
  <h2><a href="{{ post.url }}">{{ post.title }}</a></h2>
  {% if post.summary %}
    {{ post.summary }}
    <a href="{{ post.url }}#continue-reading">Read more</a>
  {% else %}
    <p>{{ post.description }}</p>
  {% endif %}
{% endfor %}
```

The rules match Zola's `<!-- more -->`, plus the first-paragraph default.

## Syntax highlighting

Add a `highlight` section to `site.kdl` to highlight fenced code blocks:

```kdl
highlight {
    theme "github-light"
    stylesheet "highlight.css"
}
```

Highlighting uses [giallo](https://github.com/getzola/giallo), the highlighter Zola uses, with
over 220 TextMate grammars, the same ones VS Code uses. Code is marked up with CSS classes
(prefixed `z-`), and the theme's colours go into a stylesheet that sagys writes to the path given
as `stylesheet`. Link it from your layout like any other file:

```jinja
<link rel="stylesheet" href="{{ asset("/highlight.css") }}">
```

Any of giallo's 60-odd built-in themes works as `theme`: `github-light`, `github-dark`,
`catppuccin-mocha`, `dracula`, `nord`, `one-dark-pro`, `solarized-light`, `tokyo-night` and many
more. To use your own, point `theme-file` at a VS Code theme in JSON and name it in `theme`:

```kdl
highlight {
    theme "Woopwoop"
    theme-file "themes/woopwoop.json"
    stylesheet "highlight.css"
}
```

Without `stylesheet`, no CSS is written and you style the classes yourself. Without a `highlight`
section, code blocks are plain `<pre><code class="language-…">` elements.

### Fence options

The fence line takes the language and, separated by commas, options that work as they do in Zola:

````markdown
```rust,linenos,hl_lines=2 4-5
fn main() {
    let answer = 42;
    println!("{answer}");
}
```
````

| Option | Effect |
|---|---|
| `linenos` | Show line numbers. |
| `linenostart=10` | Start numbering at 10. |
| `hl_lines=2 4-5` | Highlight lines 2, 4 and 5. |
| `hide_lines=1-3` | Leave lines 1 to 3 out of the output. |

A block in an unknown language is rendered as plain text.

## Mermaid diagrams

Add `mermaid` on a line of its own to `site.kdl`, and code blocks fenced as `mermaid` are written
as `<pre class="mermaid">` for [mermaid.js](https://mermaid.js.org) to draw in the browser:

````markdown
```mermaid
flowchart LR
    Markdown --> sagys --> HTML
```
````

renders as:

```mermaid
flowchart LR
    Markdown --> sagys --> HTML
```

sagys does not bundle mermaid.js. Every page's template gets `code_languages`, the languages of
its code blocks, so the script can be loaded only where it is needed:

```jinja
{% if "mermaid" in code_languages %}
<script type="module">
  import mermaid from "https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs";
  mermaid.initialize({ startOnLoad: true });
</script>
{% endif %}
```

## Citations {#citations}

Cite entries of the site's BibLaTeX files, listed in the [`bibliography`](../configuration.md#bibliography)
section of `site.kdl`, by key in square brackets, as in Pandoc:

```markdown
Upcalls structure a system from the bottom up [@clark85]. Schedulers use them
too [@goyal96; @clark85, p. 174].
```

- `[@key]` cites one entry; `[@a; @b]` cites several in one citation.
- A locator follows a comma: `p. 12`, `pp. 3-4`, `ch. 3`, `sec. 2.1`, `§ 2`, `fig. 4`, `vol. 2`,
  `para. 5` or `l. 7`. A bare number is a page.
- `@key` outside brackets, `[@key](url)` links and `` `[@key]` `` code stay as written, so
  handles and email addresses are never citations.

The style formats the citation, such as `[1]` or `[2, p. 174]` in `ieee`, and links it to the
entry's `#ref-key` anchor. Numbered styles number entries in the order the page first cites them.
An unknown key, an unknown locator or a citation without a `bibliography` fails the build.

The page's cited entries are `page.references`, for the layout to list; see
[references](../templates/variables.md#references).

## Not supported

Math is not available yet. Anything Markdown cannot express can be raw HTML in the page, a
[shortcode](shortcodes.md), or live in a layout.
