//! URL helpers shared by the preview and the PDF export.

/// Case-insensitive prefix test that never splits a UTF-8 character.
pub(crate) fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// True for `http://` and `https://` URLs.
pub(crate) fn is_remote_url(url: &str) -> bool {
    starts_with_ignore_case(url, "http://") || starts_with_ignore_case(url, "https://")
}

/// Decodes `%20`-style escapes in local link paths.
pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// True for URLs that name a file on another computer: `\\server\share\x`,
/// `//server/share/x` and `file://server/share/x`, percent-encoded or not.
///
/// Windows authenticates to such a server as soon as the path is touched, so a
/// document must not be able to trigger that just by being displayed.
pub(crate) fn is_network_path(url: &str) -> bool {
    let decoded = percent_decode(url.trim());
    let path = if starts_with_ignore_case(&decoded, "file://") {
        let rest = &decoded["file://".len()..];
        // `file://host/…`; only `localhost` is this computer.
        if !rest.starts_with('/') {
            return !starts_with_ignore_case(rest, "localhost/");
        }
        rest
    } else {
        decoded.as_str()
    };
    let mut chars = path.chars();
    let is_slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
    is_slash(chars.next()) && is_slash(chars.next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_paths_are_recognized_in_every_spelling() {
        for url in [
            r"\\server\share\a.png",
            "//server/share/a.png",
            r"/\server\a.png",
            "file://server/share/a.png",
            "FILE:////server/share/a.png",
            "file:///%5C%5Cserver/share/a.png",
            "%5C%5Cserver/a.png",
        ] {
            assert!(is_network_path(url), "{url}");
        }
        for url in [
            "a.png",
            "/assets/a.png",
            "../a//b.png",
            r"C:\docs\a.png",
            "file:///Users/me/a.png",
            "file:///C:/docs/a.png",
            "https://example.com//a.png",
        ] {
            assert!(!is_network_path(url), "{url}");
        }
    }
}
