//! Loaded content rendered by sagys's Markdown renderer.

use {
    sagys::{
        content::{ContentPage, load_content},
        links::LinkTargets,
        markdown::{CodeBlockRenderers, PageContext, render_markdown},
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

    assert_eq!(render(&pages[0]), "<h1 id=\"heading\">Heading</h1>\n");
}

#[test]
fn the_math_field_turns_dollars_into_mathml() {
    let root = TempDir::new().unwrap();
    fs::write(
        root.path().join("paper.md"),
        "+++\ntitle \"Paper\"\nmath #true\n+++\n\nMap $g_i$.\n",
    )
    .unwrap();
    fs::write(
        root.path().join("shell.md"),
        "+++\ntitle \"Shell\"\n+++\n\nMap $g_i$.\n",
    )
    .unwrap();
    let pages = load_content(root.path(), &[]).unwrap();
    let html_of = |name: &str| {
        render(
            pages
                .iter()
                .find(|page| page.source == Path::new(name))
                .unwrap(),
        )
    };

    assert_eq!(
        html_of("paper.md"),
        "<p>Map <math><msub><mi>g</mi><mi>i</mi></msub></math>.</p>\n"
    );
    assert_eq!(html_of("shell.md"), "<p>Map $g_i$.</p>\n");
}

fn render(page: &ContentPage) -> String {
    render_markdown(
        &page.markdown,
        &PageContext {
            page_directory: Path::new(""),
            targets: &LinkTargets::default(),
            code_blocks: &CodeBlockRenderers::default(),
            bibliography: None,
            math: page.metadata.math,
        },
        &[],
    )
    .unwrap()
    .html
}
