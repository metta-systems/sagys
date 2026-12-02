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
    pub description: Option<String>,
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
                .description(entry.description.clone())
                .build()
        })
        .collect();
    let channel = ChannelBuilder::default()
        .title(channel.title.clone())
        .link(channel.link.clone())
        .description(channel.description.clone())
        .items(items)
        .build();
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{channel}\n")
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
        if let Some(description) = &entry.description {
            xml.push_str(&format!("    <summary>{}</summary>\n", escape(description)));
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
                description: None,
            },
            FeedEntry {
                title: "Newer <b>".to_owned(),
                url: "https://example.com/blog/newer/".to_owned(),
                published: day(2),
                updated: day(3),
                description: Some("A & B".to_owned()),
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
        assert_eq!(items[0].description(), Some("A & B"));
        assert_eq!(items[1].title(), Some("Older"));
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
        assert!(xml.contains("<summary>A &amp; B</summary>"));
    }

    #[test]
    fn empty_feeds_are_dated_deterministically() {
        assert!(atom(&channel(), &[]).contains("<updated>1970-01-01T00:00:00Z</updated>"));
        let parsed = rss::Channel::read_from(rss(&channel(), &[]).as_bytes()).unwrap();
        assert!(parsed.items().is_empty());
    }
}
