//! Log lines for the terminal: `03:02:02 build Built 239 pages and 12 files in 72 ms`, with the
//! time dimmed, the category in a soft colour and the message bold, as long as the stream is a
//! terminal and `NO_COLOR` is unset.

use {
    crate::BuildSummary,
    chrono::Local,
    std::io::{self, IsTerminal},
};

/// A category's colour, as a 256-colour palette index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Soft orange, for ordinary progress.
    Progress = 173,
    /// Soft yellow, for warnings.
    Warning = 179,
}

/// One log line, stamped with the current local time.
pub fn log_line(category: &str, tone: Tone, message: &str, colored: bool) -> String {
    let time = Local::now().format("%H:%M:%S");
    if colored {
        let colour = tone as u8;
        format!(
            "\x1b[2m{time}\x1b[0m \x1b[1;38;5;{colour}m{category}\x1b[0m \x1b[1m{message}\x1b[0m"
        )
    } else {
        format!("{time} {category} {message}")
    }
}

/// Whether to colour what is written to `stream`.
fn colored(stream: &impl IsTerminal) -> bool {
    stream.is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

/// Print a finished build: its warnings to standard error, then the summary.
pub fn print_summary(summary: &BuildSummary) {
    let stderr_colored = colored(&io::stderr());
    for warning in &summary.warnings {
        eprintln!(
            "{}",
            log_line("warning", Tone::Warning, warning, stderr_colored)
        );
    }
    println!(
        "{}",
        log_line(
            "build",
            Tone::Progress,
            &summary.to_string(),
            colored(&io::stdout())
        )
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_carry_the_time_and_colour_only_when_asked() {
        let plain = log_line("build", Tone::Progress, "Built 3 pages", false);
        let (time, rest) = plain.split_once(' ').unwrap();
        assert_eq!(rest, "build Built 3 pages");
        assert!(
            time.len() == 8 && time.chars().filter(|&character| character == ':').count() == 2,
            "{time}"
        );

        let colored = log_line("warning", Tone::Warning, "careful", true);
        assert!(
            colored.contains("\x1b[1;38;5;179mwarning\x1b[0m"),
            "{colored:?}"
        );
        assert!(colored.ends_with("\x1b[1mcareful\x1b[0m"), "{colored:?}");
        assert!(colored.starts_with("\x1b[2m"), "{colored:?}");
    }
}
