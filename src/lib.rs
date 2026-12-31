//! Describe Kroki images. Only the host can send a request.
//! GET URLs encode the entire source, so errors must never echo URLs or input.
mod alt;
mod encode;
mod endpoint;
pub mod languages;
mod request;
mod settings;

use satz_wit::bindings::diagram::*;

satz_wit::embed_manifest!();

pub struct Kroki;

impl Guest for Kroki {
    fn describe_diagram(block: CodeBlock, settings: Option<Metadata>) -> Result<Delivery, Problem> {
        let settings: settings::Settings =
            satz_wit::diagram::deserialize(settings.ok_or_else(settings::invalid_settings)?)
                .map_err(|_| settings::invalid_settings())?;
        request::describe(
            settings,
            &block.language,
            &block.source,
            block.format.as_deref(),
        )
    }
}
satz_wit::export_capabilities!(@typed Kroki);

fn problem<T>(code: &'static str, message: impl Into<String>) -> Result<T, Problem> {
    Err(Problem {
        code: code.into(),
        message: message.into(),
    })
}

/// Keep the request line within the supported server limit.
const MAX_URL: usize = 4096;

fn bounded(url: String, advice: &str) -> Result<String, Problem> {
    if url.len() > MAX_URL {
        return problem(
            "diagram_url_too_long",
            format!(
                "this diagram needs a {} byte URL and servers commonly stop at {MAX_URL}; {advice}",
                url.len()
            ),
        );
    }
    Ok(url)
}

fn nonempty(source: &str) -> Result<(), Problem> {
    if source.trim().is_empty() {
        return problem("empty_diagram", "the diagram has no source");
    }
    Ok(())
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(mode: &str, lang: &str, format: &str) -> Result<Delivery, Problem> {
        let settings = vec![
            Node::Object(vec![
                "mode".into(),
                "endpoint".into(),
                "diagram_type".into(),
            ]),
            Node::Text(mode.into()),
            Node::Text("https://x.test/tools".into()),
            Node::Text("graphviz".into()),
        ];
        Kroki::describe_diagram(
            CodeBlock {
                source: "// alt: Example\ndigraph {a -> b}".into(),
                language: lang.into(),
                format: Some(format.into()),
            },
            Some(settings),
        )
    }
    #[test]
    fn explicit_and_configured_types() {
        let Delivery::Requested(req) = run("local", "kroki", "png").expect("png") else {
            panic!("request")
        };
        assert!(matches!(req.method, RequestMethod::Post));
        assert!(matches!(req.format, ImageFormat::Png));
        assert_eq!(req.url, "https://x.test/tools/");
        assert_eq!(req.alt, "Example");
        assert!(req.body.expect("body").contains("graphviz"));
        let Delivery::Remote(remote) = run("remote", "kroki-dot", "svg").expect("svg") else {
            panic!("remote")
        };
        assert!(remote.url.starts_with("https://x.test/tools/dot/svg/"));
    }
    #[test]
    fn unsupported_format_and_type() {
        assert_eq!(
            run("remote", "kroki-d2", "png").expect_err("format").code,
            "unsupported_format"
        );
        assert_eq!(
            run("local", "kroki-invalid", "svg").expect_err("type").code,
            "unknown_diagram_type"
        );
    }

    #[test]
    fn wit_options_keep_numbers_and_flags_and_respect_the_block_format() {
        let config = vec![
            Node::Object(vec![
                "mode".into(),
                "endpoint".into(),
                "format".into(),
                "diagram_options".into(),
            ]),
            Node::Text("remote".into()),
            Node::Text("https://x.test".into()),
            Node::Text("png".into()),
            Node::Object(vec!["d2".into()]),
            Node::Object(vec!["scale".into(), "sketch".into(), "label".into()]),
            Node::Real(1.25),
            Node::Boolean(true),
            Node::Text("A & B".into()),
        ];
        let block = CodeBlock {
            language: "kroki-d2".into(),
            source: "a -> b".into(),
            format: Some("svg".into()),
        };
        let Delivery::Remote(image) = Kroki::describe_diagram(block, Some(config)).expect("svg")
        else {
            panic!("remote")
        };
        assert!(image.url.starts_with("https://x.test/d2/svg/"));
        assert!(image.url.ends_with("?label=A%20%26%20B&scale=1.25&sketch="));
    }

    #[rstest::rstest]
    #[case("kroki-plantuml")]
    #[case("kroki-c4plantuml")]
    fn plantuml_includes_are_refused(#[case] language: &str) {
        let block = CodeBlock {
            language: language.into(),
            source: "!include SECRET".into(),
            format: None,
        };
        let config = vec![
            Node::Object(vec!["mode".into(), "endpoint".into()]),
            Node::Text("local".into()),
            Node::Text("https://x.test".into()),
        ];
        let error = Kroki::describe_diagram(block, Some(config)).expect_err("include");
        assert_eq!(error.code, "external_source");
        assert!(!error.message.contains("SECRET"));
    }
}
