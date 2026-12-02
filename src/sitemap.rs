//! `sitemap.xml`: every published page, with absolute percent-encoded URLs.

use {
    crate::links::escape,
    time::{OffsetDateTime, format_description::well_known::Rfc3339},
};

/// One page in the sitemap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitemapEntry {
    /// Absolute, percent-encoded URL.
    pub location: String,
    pub last_modified: Option<OffsetDateTime>,
}

/// The sitemap document, sorted by URL so builds are deterministic.
pub fn sitemap(entries: &[SitemapEntry]) -> String {
    let mut sorted: Vec<_> = entries.iter().collect();
    sorted.sort_by(|first, second| first.location.cmp(&second.location));

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for entry in sorted {
        xml.push_str(&format!("  <url><loc>{}</loc>", escape(&entry.location)));
        if let Some(last_modified) = entry.last_modified {
            let last_modified = last_modified
                .format(&Rfc3339)
                .expect("dates format as RFC 3339");
            xml.push_str(&format!("<lastmod>{last_modified}</lastmod>"));
        }
        xml.push_str("</url>\n");
    }
    xml.push_str("</urlset>\n");
    xml
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        time::{Date, Month, Time, UtcOffset},
    };

    #[test]
    fn lists_sorted_urls_with_optional_last_modified() {
        let modified = Date::from_calendar_date(2026, Month::December, 1)
            .unwrap()
            .with_time(Time::MIDNIGHT)
            .assume_offset(UtcOffset::UTC);
        let xml = sitemap(&[
            SitemapEntry {
                location: "https://example.com/b/?x=1&y=2".to_owned(),
                last_modified: None,
            },
            SitemapEntry {
                location: "https://example.com/a/".to_owned(),
                last_modified: Some(modified),
            },
        ]);

        assert_eq!(
            xml,
            concat!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
                "<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
                "  <url><loc>https://example.com/a/</loc><lastmod>2026-12-01T00:00:00Z</lastmod></url>\n",
                "  <url><loc>https://example.com/b/?x=1&amp;y=2</loc></url>\n",
                "</urlset>\n",
            )
        );
    }
}
