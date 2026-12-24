//! Clickable links in terminal output (OSC 8).

/// `text` as a terminal hyperlink to `url` (an OSC 8 escape sequence).
/// The visible text stays, so terminals without OSC 8 support and
/// copy/paste still work.
///
/// Print the result through an `anstream` stream (`anstream::eprintln!`,
/// or [`crate::emit`]'s writer). Those strip escape sequences when the
/// output isn't a terminal or the user turned styling off, so a pipe or
/// a log file gets the plain text.
pub fn hyperlink(url: &str, text: &str) -> String {
    // A control character in the URL would end the sequence early and
    // print the rest as garbage; show the plain text instead.
    if url.chars().any(char::is_control) {
        return text.to_owned();
    }
    format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
}

/// `url` as a terminal hyperlink to itself. See [`hyperlink`].
pub fn link(url: &str) -> String {
    hyperlink(url, url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_the_url_in_osc8() {
        assert_eq!(
            link("https://example.com/a"),
            "\x1b]8;;https://example.com/a\x1b\\https://example.com/a\x1b]8;;\x1b\\"
        );
    }

    #[test]
    fn stripped_output_is_the_plain_text() {
        let s = format!(
            "open {} now",
            hyperlink("https://example.com/?c=1", "example")
        );
        assert_eq!(
            anstream::adapter::strip_str(&s).to_string(),
            "open example now"
        );
    }

    #[test]
    fn control_characters_fall_back_to_text() {
        assert_eq!(hyperlink("https://e.com/\x1b]x", "e.com"), "e.com");
    }
}
