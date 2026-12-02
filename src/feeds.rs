//! RSS 2.0 and Atom feeds for collections.

use {
    crate::links::escape,
    rss::{ChannelBuilder, GuidBuilder, ItemBuilder},
    time::{
        OffsetDateTime,
        format_description::well_known::{Rfc2822, Rfc3339},
    },
    url::Url,
};

/// A finished generated file, such as a feed or the sitemap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    /// Output-relative path, such as `blog/rss.xml`.
    pub output: String,
    pub contents: String,
}

/// Feed-wide data.
#[derive(Debug, Clone)]
pub struct FeedChannel {
    pub title: String,
    pub description: String,
    pub author: String,
    /// Absolute URL of the page that lists the collection.
    pub link: String,
    /// Absolute URL of the feed itself.
    pub self_url: String,
}

/// One post in a feed.
#[derive(Debug, Clone)]
pub struct FeedEntry {
    pub title: String,
    /// Absolute, percent-encoded URL; also the entry's id.
    pub url: String,
    pub published: OffsetDateTime,
    pub updated: OffsetDateTime,
    pub body: FeedBody,
}

/// The HTML a feed carries for an entry, with absolute URLs (see [`absolute_links`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedBody {
    /// The part before `<!-- more -->`.
    Summary(String),
    /// The whole page, for pages without a summary marker.
    Content(String),
}

impl FeedBody {
    fn html(&self) -> &str {
        match self {
            Self::Summary(html) | Self::Content(html) => html,
        }
    }
}

/// `html` with its site-relative links made absolute, since feed readers show entries away from
/// the site: root-relative URLs (`/journal/jtag/`, already carrying the base path) get the origin of
/// `base_url`, and fragment-only links (`#continue-reading`, footnotes) point into `page_url`.
pub fn absolute_links(html: &str, base_url: &str, page_url: &str) -> String {
    let origin = Url::parse(base_url)
        .expect("base-url is validated with the configuration")
        .origin()
        .ascii_serialization();
    let mut result = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(position) = next_url_attribute(rest) {
        let (before, after) = rest.split_at(position);
        result.push_str(before);
        // Only attributes count, not text such as highlighted HTML source, where `<` is escaped.
        let inside_tag = result.rfind('<') > result.rfind('>');
        if inside_tag && after.starts_with('/') && !after.starts_with("//") {
            result.push_str(&origin);
        } else if inside_tag && after.starts_with('#') {
            result.push_str(page_url);
        }
        // Copy one character so the scan moves past this attribute.
        let first = after.chars().next().map_or(0, char::len_utf8);
        result.push_str(&after[..first]);
        rest = &after[first..];
    }
    result.push_str(rest);
    result
}

/// The byte position of the next `href` or `src` attribute value in `html`.
fn next_url_attribute(html: &str) -> Option<usize> {
    ["href=\"", "href='", "src=\"", "src='"]
        .iter()
        .filter_map(|prefix| html.find(prefix).map(|position| position + prefix.len()))
        .min()
}

/// An absolute, percent-encoded URL for a site path such as `/sub/notes/привет/`.
pub fn absolute_url(base_url: &str, site_path: &str) -> String {
    let base = Url::parse(base_url).expect("base-url is validated with the configuration");
    base.join(site_path)
        .map(String::from)
        .unwrap_or_else(|_| format!("{}{site_path}", base.origin().ascii_serialization()))
}

/// Newest first, whatever the collection's own order; ties by URL.
fn newest_first(entries: &[FeedEntry]) -> Vec<&FeedEntry> {
    let mut sorted: Vec<_> = entries.iter().collect();
    sorted.sort_by(|first, second| {
        second
            .published
            .cmp(&first.published)
            .then_with(|| first.url.cmp(&second.url))
    });
    sorted
}

pub fn rss(channel: &FeedChannel, entries: &[FeedEntry]) -> String {
    let items: Vec<_> = newest_first(entries)
        .into_iter()
        .map(|entry| {
            let guid = GuidBuilder::default()
                .value(entry.url.clone())
                .permalink(true)
                .build();
            ItemBuilder::default()
                .title(Some(entry.title.clone()))
                .link(Some(entry.url.clone()))
                .guid(Some(guid))
                .pub_date(Some(
                    entry
                        .published
                        .format(&Rfc2822)
                        .expect("dates format as RFC 2822"),
                ))
                .description(Some(entry.body.html().to_owned()))
                .build()
        })
        .collect();
    let channel = ChannelBuilder::default()
        .title(channel.title.clone())
        .link(channel.link.clone())
        .description(channel.description.clone())
        .items(items)
        .build();
    // The channel writes its own XML declaration.
    format!("{channel}\n")
}

pub fn atom(channel: &FeedChannel, entries: &[FeedEntry]) -> String {
    let timestamp = |timestamp: OffsetDateTime| {
        timestamp
            .format(&Rfc3339)
            .expect("dates format as RFC 3339")
    };
    // The newest change, so the feed itself is dated deterministically.
    let updated = entries
        .iter()
        .map(|entry| entry.updated.max(entry.published))
        .max()
        .unwrap_or(OffsetDateTime::UNIX_EPOCH);

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str(&format!("  <title>{}</title>\n", escape(&channel.title)));
    xml.push_str(&format!(
        "  <subtitle>{}</subtitle>\n",
        escape(&channel.description)
    ));
    xml.push_str(&format!(
        "  <link href=\"{}\" rel=\"self\" type=\"application/atom+xml\"/>\n",
        escape(&channel.self_url)
    ));
    xml.push_str(&format!("  <link href=\"{}\"/>\n", escape(&channel.link)));
    xml.push_str(&format!("  <id>{}</id>\n", escape(&channel.link)));
    xml.push_str(&format!("  <updated>{}</updated>\n", timestamp(updated)));
    xml.push_str(&format!(
        "  <author><name>{}</name></author>\n",
        escape(&channel.author)
    ));
    for entry in newest_first(entries) {
        xml.push_str("  <entry>\n");
        xml.push_str(&format!("    <title>{}</title>\n", escape(&entry.title)));
        xml.push_str(&format!("    <link href=\"{}\"/>\n", escape(&entry.url)));
        xml.push_str(&format!("    <id>{}</id>\n", escape(&entry.url)));
        xml.push_str(&format!(
            "    <published>{}</published>\n",
            timestamp(entry.published)
        ));
        xml.push_str(&format!(
            "    <updated>{}</updated>\n",
            timestamp(entry.updated.max(entry.published))
        ));
        match &entry.body {
            FeedBody::Summary(html) => {
                xml.push_str(&format!(
                    "    <summary type=\"html\">{}</summary>\n",
                    escape(html)
                ));
            }
            FeedBody::Content(html) => {
                xml.push_str(&format!(
                    "    <content type=\"html\">{}</content>\n",
                    escape(html)
                ));
            }
        }
        xml.push_str("  </entry>\n");
    }
    xml.push_str("</feed>\n");
    xml
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        time::{Date, Month, Time, UtcOffset},
    };

    fn day(day: u8) -> OffsetDateTime {
        Date::from_calendar_date(2026, Month::December, day)
            .unwrap()
            .with_time(Time::MIDNIGHT)
            .assume_offset(UtcOffset::UTC)
    }

    fn channel() -> FeedChannel {
        FeedChannel {
            title: "Notes & <things>".to_owned(),
            description: "About \"stuff\"".to_owned(),
            author: "Ada".to_owned(),
            link: "https://example.com/blog/".to_owned(),
            self_url: "https://example.com/blog/atom.xml".to_owned(),
        }
    }

    fn entries() -> Vec<FeedEntry> {
        vec![
            FeedEntry {
                title: "Older".to_owned(),
                url: "https://example.com/blog/older/".to_owned(),
                published: day(1),
                updated: day(1),
                body: FeedBody::Content("<p>Whole post</p>".to_owned()),
            },
            FeedEntry {
                title: "Newer <b>".to_owned(),
                url: "https://example.com/blog/newer/".to_owned(),
                published: day(2),
                updated: day(3),
                body: FeedBody::Summary("<p>A &amp; B</p>".to_owned()),
            },
        ]
    }

    #[test]
    fn absolute_urls_are_percent_encoded() {
        assert_eq!(
            absolute_url("https://example.com", "/blog/post/"),
            "https://example.com/blog/post/"
        );
        assert_eq!(
            absolute_url("https://example.com/sub", "/sub/notes/привет/"),
            "https://example.com/sub/notes/%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82/"
        );
        assert_eq!(
            absolute_url("https://example.com", "/my file/"),
            "https://example.com/my%20file/"
        );
    }

    #[test]
    fn rss_is_valid_and_newest_first() {
        let xml = rss(&channel(), &entries());
        // Exactly one declaration, at the very start: strict XML parsers reject a second one.
        assert!(xml.starts_with("<?xml version=\"1.0\""), "{xml}");
        assert_eq!(xml.matches("<?xml").count(), 1, "{xml}");
        let parsed = rss::Channel::read_from(xml.as_bytes()).unwrap();

        assert_eq!(parsed.title(), "Notes & <things>");
        assert_eq!(parsed.link(), "https://example.com/blog/");
        let items = parsed.items();
        assert_eq!(items[0].title(), Some("Newer <b>"));
        assert_eq!(items[0].link(), Some("https://example.com/blog/newer/"));
        assert_eq!(
            items[0].guid().unwrap().value(),
            "https://example.com/blog/newer/"
        );
        assert!(items[0].guid().unwrap().is_permalink());
        assert_eq!(items[0].pub_date(), Some("Wed, 02 Dec 2026 00:00:00 +0000"));
        assert_eq!(items[0].description(), Some("<p>A &amp; B</p>"));
        assert_eq!(items[1].title(), Some("Older"));
        assert_eq!(items[1].description(), Some("<p>Whole post</p>"));
    }

    #[test]
    fn atom_has_required_elements_and_escapes_text() {
        let xml = atom(&channel(), &entries());

        assert!(
            xml.contains("<title>Notes &amp; &lt;things&gt;</title>"),
            "{xml}"
        );
        assert!(xml.contains(r#"<link href="https://example.com/blog/atom.xml" rel="self" type="application/atom+xml"/>"#));
        assert!(xml.contains("<id>https://example.com/blog/</id>"));
        assert!(
            xml.contains("<updated>2026-12-03T00:00:00Z</updated>\n  <author>"),
            "feed updated is the newest change: {xml}"
        );
        assert!(xml.contains("<author><name>Ada</name></author>"));
        let newer = xml.find("<title>Newer &lt;b&gt;</title>").unwrap();
        let older = xml.find("<title>Older</title>").unwrap();
        assert!(newer < older, "newest first");
        assert!(xml.contains("<published>2026-12-02T00:00:00Z</published>\n    <updated>2026-12-03T00:00:00Z</updated>"));
        assert!(
            xml.contains(r#"<summary type="html">&lt;p&gt;A &amp;amp; B&lt;/p&gt;</summary>"#),
            "{xml}"
        );
        assert!(
            xml.contains(r#"<content type="html">&lt;p&gt;Whole post&lt;/p&gt;</content>"#),
            "{xml}"
        );
    }

    #[test]
    fn links_in_feed_html_become_absolute() {
        let html = concat!(
            r#"<a href="/sub/journal/jtag/">post</a> <img src="/sub/journal/board.jpg" alt="">"#,
            r##" <sup><a href="#note">1</a></sup> <a href='/sub/x/'>single</a>"##,
            r#" <a href="https://other.org/">ext</a> <a href="//cdn.org/x.js">cdn</a>"#,
            r#" <a href="mailto:a@b.c">mail</a> <p>href="/not-an-attribute-value"</p> привет"#,
        );
        let absolute = absolute_links(
            html,
            "https://example.com/sub",
            "https://example.com/sub/journal/jtag/",
        );
        assert_eq!(
            absolute,
            concat!(
                r#"<a href="https://example.com/sub/journal/jtag/">post</a> <img src="https://example.com/sub/journal/board.jpg" alt="">"#,
                r##" <sup><a href="https://example.com/sub/journal/jtag/#note">1</a></sup> <a href='https://example.com/sub/x/'>single</a>"##,
                r#" <a href="https://other.org/">ext</a> <a href="//cdn.org/x.js">cdn</a>"#,
                r#" <a href="mailto:a@b.c">mail</a> <p>href="/not-an-attribute-value"</p> привет"#,
            )
        );
    }

    #[test]
    fn empty_feeds_are_dated_deterministically() {
        assert!(atom(&channel(), &[]).contains("<updated>1970-01-01T00:00:00Z</updated>"));
        let parsed = rss::Channel::read_from(rss(&channel(), &[]).as_bytes()).unwrap();
        assert!(parsed.items().is_empty());
    }
}
