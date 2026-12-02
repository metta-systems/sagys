//! Loaded content rendered through Maudit's Markdown renderer.

use {
    maudit::content::render_markdown,
    sagys::{content::load_content, metadata::parse_source},
    std::fs,
    tempfile::TempDir,
};

const SOURCE: &str = "+++\ntitle \"Metta\"\n+++\n\n# Heading\n";

#[test]
fn loaded_markdown_renders_without_frontmatter() {
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("index.md"), SOURCE).unwrap();
    let pages = load_content(root.path(), &[]).unwrap();

    let html = render_markdown(&pages[0].markdown, None, None, None);
    assert!(html.contains("Heading</h1>"), "{html}");
    assert!(!html.contains("title"), "{html}");
}

/// Why we split frontmatter ourselves: Maudit treats a `+++` block as text.
#[test]
fn maudit_leaks_unsplit_frontmatter() {
    assert!(parse_source(SOURCE, &[]).is_ok());
    let html = render_markdown(SOURCE, None, None, None);
    assert!(html.contains("+++"), "{html}");
}
