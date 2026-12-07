//! Shortcodes: `{{ name args… }}` and `{% name args… %} body {% end %}` in Markdown call the
//! templates of the folder `shortcodes` names in site.kdl.

mod common;

use common::{Site, page};

const CONFIG: &str =
    "site { title \"Site\"; }\nshortcodes \"shortcodes\"\nsearch { output \"search.json\"; }";

fn site(post: &str) -> Site {
    let site = Site::new(&[
        ("site.kdl", CONFIG),
        ("_layout.html", "{{ content }}"),
        ("index.md", &page("Home", "", "Home.")),
        ("docs/guide.md", &page("Guide", "", "Guide.")),
        ("journal/post.md", &page("Post", "", post)),
        ("journal/diagram.png", "png"),
    ]);
    site.write(
        "shortcodes/crate.md",
        "📦 [{{ args[0] }}](https://lib.rs/crates/{{ args[0] }}){% if gh is defined %} [GitHub](https://github.com/{{ gh }}){% endif %}",
    );
    site.write("shortcodes/guide.md", "see [the guide](../docs/guide.md)");
    site.write(
        "shortcodes/video.html",
        "<iframe id=\"video-{{ nth }}\" title=\"{{ page.title }}\" src=\"https://video.example/{{ args[0] }}\"></iframe>",
    );
    site.write(
        "shortcodes/note.html",
        "<aside class=\"note {{ kind }}\">{{ body }}</aside>",
    );
    site.write(
        "shortcodes/figure.html",
        "<img src=\"{{ asset(args[0]) }}\" alt=\"{{ alt }}\"> <a href=\"{{ url(\"/docs/guide.md\") }}\">guide</a>",
    );
    site
}

#[test]
fn shortcodes_expand_in_place() {
    let site = site(concat!(
        "Tools: {{ crate \"cargo-aoc\" gh=\"gobanos/cargo-aoc\" }}, {{ guide }}.\n\n",
        "{{ video \"abc\" }}\n\n",
        "{% note kind=\"warning\" %}\nRead [the guide](../docs/guide.md) **first**.\n{% end %}\n\n",
        "{{ figure \"diagram.png\" alt=\"A diagram\" }}\n\n",
        "`{{ crate \"not-a-call\" }}` and {{/* crate \"escaped\" */}}\n",
    ));
    site.build().unwrap();

    let post = site.output("journal/post/index.html");
    // Markdown output is parsed with the page, so its links are checked and rewritten.
    assert!(
        post.starts_with(concat!(
            "<p>Tools: 📦 <a href=\"https://lib.rs/crates/cargo-aoc\">cargo-aoc</a> ",
            "<a href=\"https://github.com/gobanos/cargo-aoc\">GitHub</a>, ",
            "see <a href=\"/docs/guide/\">the guide</a>.</p>\n",
        )),
        "{post}"
    );
    // HTML output alone in a paragraph is not wrapped in `<p>`.
    assert!(
        post.contains(
            "\n<iframe id=\"video-1\" title=\"Post\" src=\"https://video.example/abc\"></iframe>\n"
        ),
        "{post}"
    );
    // The body of an HTML shortcode is rendered Markdown.
    assert!(
        post.contains("<aside class=\"note warning\"><p>Read <a href=\"/docs/guide/\">the guide</a> <strong>first</strong>.</p>\n</aside>"),
        "{post}"
    );
    assert!(
        post.contains("<img src=\"/journal/diagram.png\" alt=\"A diagram\"> <a href=\"/docs/guide/\">guide</a>"),
        "{post}"
    );
    assert!(
        post.contains("<code>{{ crate \"not-a-call\" }}</code> and {{ crate \"escaped\" }}"),
        "{post}"
    );

    // The search index holds what readers see, not the calls.
    let search = site.output("search.json");
    assert!(search.contains("cargo-aoc GitHub"), "{search}");
    assert!(!search.contains("cargo-aoc\\\" gh="), "{search}");
    // Code and escaped calls are text readers see, so they are indexed as written.
    assert!(search.contains("{{ crate \\\"escaped\\\" }}"), "{search}");
}

#[test]
fn problems_point_at_their_line_in_the_file() {
    let site = site("Fine.\n\nThen {{ nope }} and {{ crate }}.");
    let error = site.build().unwrap_err();
    // Four frontmatter lines come before the body, whose third line holds both calls.
    let post = format!("journal{}post.md", std::path::MAIN_SEPARATOR);
    assert!(
        error.contains(&format!("{post}:7:6: no shortcode `nope`")),
        "{error}"
    );
    assert!(
        error.contains(&format!("{post}:7:21: shortcode `crate`:")),
        "{error}"
    );
}

#[test]
fn without_a_shortcodes_folder_calls_fail_the_build() {
    let site = site("{{ crate \"serde\" }}");
    site.write("site.kdl", "site { title \"Site\"; }");
    let error = site.build().unwrap_err();
    assert!(
        error.contains(&format!(
            "journal{}post.md:5:1: shortcode call, but `site.kdl` names no `shortcodes` folder",
            std::path::MAIN_SEPARATOR
        )),
        "{error}"
    );
}

#[test]
fn a_missing_shortcodes_folder_fails_the_build() {
    let site = site("Fine.");
    site.write(
        "site.kdl",
        "site { title \"Site\"; }\nshortcodes \"missing\"",
    );
    let error = site.build().unwrap_err();
    assert!(
        error.contains("cannot read the shortcodes folder"),
        "{error}"
    );
}

/// A body is part of its page: the page's excerpt anchor appears once, never inside a body.
#[test]
fn bodies_have_no_excerpt_anchor() {
    let site = site(concat!(
        "Intro.\n\nMore intro.\n\n",
        "{% note kind=\"info\" %}\nFirst.\n\nSecond.\n{% end %}\n",
    ));
    site.build().unwrap();

    let post = site.output("journal/post/index.html");
    assert_eq!(post.matches("id=\"continue-reading\"").count(), 1, "{post}");
    assert!(
        post.contains("<aside class=\"note info\"><p>First.</p>\n<p>Second.</p>\n</aside>"),
        "{post}"
    );
}
