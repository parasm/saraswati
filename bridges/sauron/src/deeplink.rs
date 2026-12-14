//! Building `sauron://` links. Nothing here touches the machine.

/// Percent-encodes everything except RFC 3986 unreserved characters, so an id or a query can
/// never add a path segment, a query parameter or a second link.
pub fn encode(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
    out
}

/// Summons the Eye.
pub fn open_url() -> String {
    "sauron://open".to_string()
}

/// Summons the Eye with `query` typed.
pub fn search_url(query: &str) -> String {
    format!("sauron://search?q={}", encode(query))
}

/// Runs the root item `id`.
pub fn run_url(id: &str) -> String {
    format!("sauron://run/{}", encode(id))
}

/// The longest search text the bridge passes on.
pub const MAX_QUERY_CHARS: usize = 500;

/// Checks a search query before it is put in a link.
pub fn check_query(query: &str) -> Result<&str, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Refused: the search text is empty. Use `open` to show the Eye without a query.".into());
    }
    if query.chars().count() > MAX_QUERY_CHARS {
        return Err(format!("Refused: the search text is longer than {MAX_QUERY_CHARS} characters."));
    }
    if query.chars().any(char::is_control) {
        return Err("Refused: the search text contains control characters (such as a line break).".into());
    }
    Ok(query)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::ACTIONS;

    /// What Sauron does with a link's path or query value (`+` is a space, `%XX` is a byte).
    fn decode_like_sauron(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let Some(Ok(byte)) = text.get(i + 1..i + 3).map(|hex| u8::from_str_radix(hex, 16))
            {
                out.push(byte);
                i += 3;
                continue;
            }
            out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn unreserved_characters_are_kept() {
        assert_eq!(encode("AZaz09-._~"), "AZaz09-._~");
        assert_eq!(encode(""), "");
    }

    #[test]
    fn everything_else_is_percent_encoded() {
        assert_eq!(encode("sys:lock"), "sys%3Alock");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("a+b"), "a%2Bb");
        assert_eq!(encode("100%"), "100%25");
        assert_eq!(encode("a/b?c=d&e#f"), "a%2Fb%3Fc%3Dd%26e%23f");
        assert_eq!(encode("\"quoted\" \\ back"), "%22quoted%22%20%5C%20back");
        assert_eq!(encode("é✓"), "%C3%A9%E2%9C%93");
        assert_eq!(encode("line\nbreak"), "line%0Abreak");
    }

    #[test]
    fn run_links_encode_the_id() {
        assert_eq!(run_url("sys:lock"), "sauron://run/sys%3Alock");
        assert_eq!(run_url("sauron:reload"), "sauron://run/sauron%3Areload");
        assert_eq!(run_url("gaming:brightness:50"), "sauron://run/gaming%3Abrightness%3A50");
        assert_eq!(run_url("wm:left-half"), "sauron://run/wm%3Aleft-half");
    }

    #[test]
    fn every_table_id_survives_the_round_trip() {
        for action in ACTIONS {
            let url = run_url(action.id);
            let tail = url.strip_prefix("sauron://run/").unwrap();
            assert!(tail.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~%".contains(&b)), "{url}");
            assert_eq!(decode_like_sauron(tail), action.id);
        }
    }

    #[test]
    fn search_links_encode_the_query() {
        assert_eq!(search_url("lord of the rings"), "sauron://search?q=lord%20of%20the%20rings");
        assert_eq!(search_url("c++ & rust"), "sauron://search?q=c%2B%2B%20%26%20rust");
        assert_eq!(search_url("naïve café"), "sauron://search?q=na%C3%AFve%20caf%C3%A9");
        for query in ["lord of the rings", "c++ & rust", "naïve café", "50% off?", "a=b&q=other#frag"] {
            let url = search_url(query);
            let value = url.strip_prefix("sauron://search?q=").unwrap();
            assert!(!value.contains(['&', '=', '#', '?', '/', ' ', '+']), "{url}");
            assert_eq!(decode_like_sauron(value), query);
        }
    }

    #[test]
    fn a_query_cannot_smuggle_another_link() {
        let url = search_url("x&q=y sauron://run/sys:shutdown");
        assert_eq!(url, "sauron://search?q=x%26q%3Dy%20sauron%3A%2F%2Frun%2Fsys%3Ashutdown");
        assert_eq!(url.matches("://").count(), 1);
    }

    #[test]
    fn open_link_is_fixed() {
        assert_eq!(open_url(), "sauron://open");
    }

    #[test]
    fn queries_are_checked() {
        assert_eq!(check_query("  notes  ").unwrap(), "notes");
        assert!(check_query("").is_err());
        assert!(check_query("   ").is_err());
        assert!(check_query("two\nlines").is_err());
        assert!(check_query(&"x".repeat(MAX_QUERY_CHARS)).is_ok());
        assert!(check_query(&"x".repeat(MAX_QUERY_CHARS + 1)).is_err());
    }
}
