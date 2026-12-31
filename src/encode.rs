//! Kroki uses zlib and URL-safe Base64 with padding.
use base64::{Engine as _, engine::general_purpose::URL_SAFE};

pub fn kroki(source: &str) -> String {
    URL_SAFE.encode(miniz_oxide::deflate::compress_to_vec_zlib(
        source.as_bytes(),
        9,
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rstest::rstest;
    pub fn decode_kroki(payload: &str) -> String {
        let compressed = URL_SAFE.decode(payload).expect("base64");
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(&compressed).expect("zlib");
        String::from_utf8(bytes).expect("UTF-8")
    }
    #[test]
    fn published_vector() {
        assert_eq!(
            decode_kroki("eNpLyUwvSizIUHBXqPZIzcnJ17ULzy_KSanlAgB1EAjQ"),
            "digraph G {Hello->World}\n"
        );
    }
    /// This is also the privacy fact: anyone holding the URL can do it.
    #[rstest]
    #[case("a")]
    #[case("ab")]
    #[case("abc")]
    #[case("Bob -> Alice : olá 😀\r\n")]
    #[case("{\"a\": [1, 2, 3]}")]
    fn every_payload_is_url_safe_and_reversible(#[case] source: &str) {
        let payload = kroki(source);
        assert!(
            payload
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
        );
        assert_eq!(payload.len() % 4, 0);
        assert_eq!(decode_kroki(&payload), source);
    }
}
