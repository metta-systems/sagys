//! Loaded content rendered by sagys's Markdown renderer.

use {
    sagys::{
        content::load_content,
        links::LinkTargets,
        markdown::{CodeBlockRenderers, render_markdown},
    },
    std::{fs, path::Path},
    tempfile::TempDir,
};

#[test]
fn loaded_markdown_renders_without_frontmatter() {
    let root = TempDir::new().unwrap();
    fs::write(
        root.path().join("index.md"),
        "+++\ntitle \"Metta\"\n+++\n\n# Heading\n",
    )
    .unwrap();
    let pages = load_content(root.path(), &[]).unwrap();

    let rendered = render_markdown(
        &pages[0].markdown,
        Path::new(""),
        &LinkTargets::default(),
        &CodeBlockRenderers::default(),
        None,
        &[],
    )
    .unwrap();
    assert_eq!(rendered.html, "<h1 id=\"heading\">Heading</h1>\n");
}
