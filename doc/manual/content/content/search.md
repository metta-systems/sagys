+++
title "Search"
description "A client-side search index in elasticlunr.js format."
weight 10
+++

sagys can write a search index for the browser, in the format of
[elasticlunr.js](http://elasticlunr.com), the same one Zola produces. Enable it in `site.kdl`:

```kdl
search {
    output "search_index.en.js"
    exclude "drafts" "legal"
}
```

| Field | Meaning |
|---|---|
| `output` | Where to write the index. Defaults to `search_index.en.js`. |
| `exclude` | Content directories or files to leave out of the index. |

Every published page is indexed with two fields, `title` and `body`; the body is the page's plain
text, without markup. Each document's id is the page's URL, including the base path. Generated
pages (taxonomy pages and later pages of a collection) are not indexed.

A `.js` output is a script that sets `window.searchIndex`, ready to load with a `<script>` tag. A
`.json` output is the bare index, for loading with `fetch`.

## Searching in the browser

sagys writes only the index. The search box is yours: copy `elasticlunr.min.js` into `static/` and
load both scripts:

```jinja
<script src="{{ asset("/elasticlunr.min.js") }}"></script>
<script src="{{ asset("/search_index.en.js") }}"></script>
<script>
  const index = elasticlunr.Index.load(window.searchIndex);
  const results = index.search("kernel", { bool: "OR", expand: true });
  // Each result's `ref` is a page URL; `index.documentStore.getDoc(ref)` has its title.
</script>
```

Search scripts written for Zola's index work unchanged.
