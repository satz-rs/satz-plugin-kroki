use crate::{
    alt, bounded, encode, endpoint,
    languages::KINDS,
    nonempty, plain_name, problem,
    settings::{Mode, OptionValue, Options, RendererOptions, Settings, format_name},
};
use satz_wit::bindings::diagram::{
    Delivery, ImageFormat, ImageRequest, Problem, RemoteImage, RequestMethod,
};
use std::fmt::Write;

fn kind(name: &str) -> Option<&'static (&'static str, &'static str, bool)> {
    KINDS.iter().find(|(known, ..)| *known == name)
}

pub(crate) fn describe(
    mut settings: Settings,
    language: &str,
    source: &str,
    override_format: Option<&str>,
) -> Result<Delivery, Problem> {
    let endpoint = endpoint::parse(&settings.endpoint)?;
    let format = settings.format(override_format)?;
    let default = settings.diagram_type.as_deref();
    if default.is_some_and(|name| kind(name).is_none()) {
        return problem(
            "invalid_settings",
            "`diagram_type` is not a type this plugin supports",
        );
    }
    validate_options(&mut settings.diagram_options)?;
    // The host matches claims without regard to case.
    let language = language.to_ascii_lowercase();
    let requested = match language.strip_prefix("kroki-") {
        Some(name) => Some(name),
        None if language == "kroki" => default,
        None => None,
    };
    let Some(&(name, label, png)) = requested.and_then(kind) else {
        return problem(
            "unknown_diagram_type",
            "use a `kroki-<type>` code block, or set `diagram_type` for plain `kroki` blocks",
        );
    };
    if format == ImageFormat::Png && !png {
        return problem(
            "unsupported_format",
            format!("Kroki makes {name} diagrams as SVG only"),
        );
    }
    nonempty(source)?;

    let titled = matches!(name, "plantuml" | "c4plantuml");
    if titled {
        check_directives(source)?;
    }
    let alt = alt::describe(source, titled, &format!("{label} diagram"));
    let empty = RendererOptions::new();
    let options = settings.diagram_options.get(name).unwrap_or(&empty);
    let output_format = format_name(format);
    Ok(match settings.mode {
        Mode::Remote => {
            let mut url = format!(
                "{endpoint}/{name}/{output_format}/{}",
                encode::kroki(source)
            );
            append_query(&mut url, options);
            Delivery::Remote(RemoteImage {
                url: bounded(url, "set `mode` to \"local\" or split the diagram")?,
                alt,
            })
        }
        Mode::Local => Delivery::Requested(ImageRequest {
            method: RequestMethod::Post,
            url: bounded(format!("{endpoint}/"), "shorten the endpoint")?,
            content_type: Some("application/json".into()),
            body: Some(
                serde_json::to_string(&Post {
                    diagram_options: options,
                    diagram_source: source,
                    diagram_type: name,
                    output_format,
                })
                .map_err(|_| Problem {
                    code: "invalid_settings".into(),
                    message: "Cannot serialize Kroki options".into(),
                })?,
            ),
            format,
            alt,
        }),
    })
}

// Keep the wire order stable so previously prepared images retain their keys.
#[derive(serde::Serialize)]
struct Post<'a> {
    diagram_options: &'a RendererOptions,
    diagram_source: &'a str,
    diagram_type: &'a str,
    output_format: &'a str,
}

fn append_query(url: &mut String, options: &RendererOptions) {
    for (i, (key, value)) in options.iter().enumerate() {
        url.push(if i == 0 { '?' } else { '&' });
        url.push_str(key);
        url.push('=');
        match value {
            OptionValue::Text(text) => {
                for b in text.bytes() {
                    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                        url.push(b.into());
                    } else {
                        write!(url, "%{b:02X}").expect("write to string");
                    }
                }
            }
            OptionValue::Flag(flag) => url.push_str(if *flag { "true" } else { "false" }),
            OptionValue::Number(n) => write!(url, "{n}").expect("write to string"),
        }
    }
}

/// Validate every configured renderer, even those unused by this block.
/// Kroki treats presence flags as enabled whenever a key is present.
fn validate_options(options: &mut Options) -> Result<(), Problem> {
    for (name, values) in options {
        if kind(name).is_none() {
            return problem(
                "invalid_settings",
                "`diagram_options` must hold one table per supported diagram type",
            );
        }
        for (key, value) in values.iter_mut() {
            if !plain_name(key) {
                return problem(
                    "invalid_settings",
                    format!("`diagram_options.{name}` has an invalid option name"),
                );
            }
            if presence_flag(name, key) {
                match value {
                    OptionValue::Flag(true) => *value = OptionValue::Text(String::new()),
                    OptionValue::Flag(false) => (),
                    OptionValue::Text(s) if s.is_empty() => (),
                    _ => {
                        return problem(
                            "invalid_settings",
                            "presence flags require a boolean or empty string",
                        );
                    }
                }
            }
        }
        values.retain(|key, value| {
            !matches!(value, OptionValue::Flag(false)) || !presence_flag(name, key)
        });
    }
    Ok(())
}

fn presence_flag(kind: &str, key: &str) -> bool {
    matches!(
        (kind, key),
        ("plantuml" | "c4plantuml", "no-metadata")
            | (
                "actdiag" | "blockdiag" | "nwdiag" | "packetdiag" | "rackdiag" | "seqdiag",
                "antialias" | "no-transparency" | "no-doctype"
            )
            | ("d2", "sketch")
            | ("goat", "utf8")
            | ("lini", "static")
            | ("symbolator", "transparent" | "title" | "no-type")
    )
}

fn check_directives(source: &str) -> Result<(), Problem> {
    if source.lines().any(|line| {
        let line = line.trim_start();
        let Some(command) = line.strip_prefix('!') else {
            return false;
        };
        let command = command.trim_start().to_ascii_lowercase();
        command.starts_with("include")
            || command.starts_with("import")
            || (command.starts_with("theme")
                && command.split_whitespace().any(|word| word == "from"))
    }) {
        return problem(
            "external_source",
            "External includes, imports and remote themes are unsupported",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::claims;
    use rstest::rstest;
    use serde::Deserialize;
    use serde_json::{Value, json};

    fn diagram(settings: &Value, language: &str, source: &str) -> Result<Delivery, Problem> {
        let config =
            Settings::deserialize(settings).map_err(|_| crate::settings::invalid_settings())?;
        describe(config, language, source, None)
    }

    #[test]
    fn disabled_presence_flags_are_absent_in_both_modes() {
        for mode in ["local", "remote"] {
            let mut s = settings(mode);
            s["diagram_options"]["plantuml"]["no-metadata"] = json!(false);
            let result = diagram(&s, "kroki-plantuml", "Bob -> Alice").expect("disabled");
            assert!(!format!("{result:?}").contains("no-metadata"));
        }
    }

    #[test]
    fn false_valued_options_differ_from_presence_flags() {
        let mut s = settings("remote");
        s["diagram_options"]["graphviz"]["flag"] = json!(false);
        let Delivery::Remote(RemoteImage { url, .. }) =
            diagram(&s, "kroki-graphviz", "a").expect("value")
        else {
            panic!("url")
        };
        assert!(url.contains("flag=false"));
        s["diagram_options"]["plantuml"]["no-metadata"] = json!("false");
        assert!(diagram(&s, "kroki-plantuml", "a").is_err());
    }
    #[rstest]
    #[case("blockdiag", "antialias")]
    #[case("blockdiag", "no-transparency")]
    #[case("blockdiag", "no-doctype")]
    #[case("d2", "sketch")]
    #[case("goat", "utf8")]
    #[case("lini", "static")]
    #[case("symbolator", "transparent")]
    #[case("symbolator", "title")]
    #[case("symbolator", "no-type")]
    fn renderer_flags(#[case] kind: &str, #[case] key: &str) {
        for enabled in [true, false] {
            for mode in ["local", "remote"] {
                let mut s = settings(mode);
                s["diagram_options"][kind] = json!({(key):enabled});
                let image = diagram(&s, &format!("kroki-{kind}"), "a").expect("image");
                let present = match image {
                    Delivery::Remote(RemoteImage { url, .. }) => url.ends_with(&format!("?{key}=")),
                    Delivery::Requested(r) => serde_json::from_str::<Value>(&r.body.expect("json"))
                        .expect("json")["diagram_options"]
                        .get(key)
                        .is_some(),
                };
                assert_eq!(present, enabled);
            }
        }
    }

    fn settings(mode: &str) -> Value {
        json!({
            "endpoint": "https://kroki.example.org/tools/",
            "mode": mode,
            "diagram_options": {
                "plantuml": {"theme": "sketchy-outline", "no-metadata": ""},
                "graphviz": {"layout": "neato", "scale": 2, "label": "a b&c=é"}
            }
        })
    }

    #[rstest]
    #[case::plantuml(
        "kroki-plantuml",
        "@startuml\ntitle Checkout\nCustomer -> Shop : pagar 10 €\n@enduml\n",
        "plantuml",
        "?no-metadata=&theme=sketchy-outline",
        "Checkout"
    )]
    #[case::graphviz_any_case(
        "Kroki-GraphViz",
        "digraph G {\r\n  // alt: Build order\r\n  \"parse\" -> \"render\"\r\n}",
        "graphviz",
        "?label=a%20b%26c%3D%C3%A9&layout=neato&scale=2",
        "Build order"
    )]
    #[case::vegalite(
        "kroki-vegalite",
        "{\"mark\": \"bar\", \"data\": {\"values\": [{\"a\": \"A\", \"b\": 28}]}}",
        "vegalite",
        "",
        "Vega-Lite diagram"
    )]
    fn each_mode_carries_the_exact_source_once(
        #[case] language: &str,
        #[case] source: &str,
        #[case] name: &str,
        #[case] query: &str,
        #[case] alt: &str,
    ) {
        let base = format!("https://kroki.example.org/tools/{name}/svg");
        let remote = diagram(&settings("remote"), language, source).expect("remote");
        let Delivery::Remote(RemoteImage {
            url,
            alt: remote_alt,
        }) = remote
        else {
            panic!("expected a remote image")
        };
        let payload = url
            .strip_prefix(&format!("{base}/"))
            .and_then(|rest| rest.strip_suffix(query))
            .expect("server, type, format, payload, options");
        assert_eq!(encode::tests::decode_kroki(payload), source);
        let local = diagram(&settings("local"), language, source).expect("local");
        let Delivery::Requested(ref request) = local else {
            panic!("request")
        };
        let payload: Value =
            serde_json::from_str(request.body.as_deref().expect("body")).expect("json");
        let mut config = settings("local");
        let expected = config["diagram_options"]
            .as_object_mut()
            .expect("table")
            .remove(name)
            .unwrap_or_else(|| json!({}));
        assert_eq!(
            payload,
            json!({"diagram_type":name,"diagram_source":source,"output_format":"svg","diagram_options":expected})
        );
        assert_eq!(request.alt, alt);
        assert_eq!(remote_alt, alt);
        assert_eq!(request.method, RequestMethod::Post);
        assert_eq!(request.url, "https://kroki.example.org/tools/");
        assert_eq!(request.content_type.as_deref(), Some("application/json"));
        assert_eq!(request.body.as_deref(), Some(payload.to_string().as_str()));
        assert_eq!(request.format, ImageFormat::Svg);
    }

    #[test]
    fn plain_kroki_blocks_use_the_configured_type() {
        let mut settings = settings("local");
        let missing = diagram(&settings, "kroki", "a -> b").expect_err("no type");
        assert_eq!(missing.code, "unknown_diagram_type");
        settings["diagram_type"] = json!("d2");
        let Delivery::Requested(request) = diagram(&settings, "kroki", "a -> b").expect("d2")
        else {
            panic!("expected a request")
        };
        assert_eq!(request.url, "https://kroki.example.org/tools/");
    }

    #[test]
    fn a_long_diagram_fails_remotely_and_works_locally() {
        // Numbers barely compress, so the URL really is long.
        let source: String = (0u32..4000)
            .map(|n| n.wrapping_mul(2_654_435_761).to_string())
            .collect();
        let remote = diagram(&settings("remote"), "kroki-d2", &source).expect_err("too long");
        assert_eq!(remote.code, "diagram_url_too_long");
        assert!(diagram(&settings("local"), "kroki-d2", &source).is_ok());
    }

    #[test]
    fn claims_are_exact_unique_and_leave_other_plugins_alone() {
        let claims: Vec<_> = claims().collect();
        let unique: std::collections::BTreeSet<_> = claims.iter().collect();
        assert_eq!(unique.len(), claims.len());
        assert!(
            claims
                .iter()
                .all(|c| c == "kroki" || c.starts_with("kroki-"))
        );
        for other in ["plantuml", "puml", "mermaid"] {
            assert!(!claims.iter().any(|c| c == other), "{other}");
        }
    }

    #[rstest]
    #[case::type_from_block("kroki-SECRET", json!({}), "unknown_diagram_type")]
    #[case::type_with_path("kroki-../admin", json!({}), "unknown_diagram_type")]
    #[case::someone_elses_block("mermaid", json!({}), "unknown_diagram_type")]
    #[case::type_from_settings("kroki", json!({"diagram_type": "SECRET"}), "invalid_settings")]
    #[case::png("kroki-d2", json!({"format": "png"}), "unsupported_format")]
    #[case::format("kroki-d2", json!({"format": "SECRET"}), "invalid_settings")]
    #[case::mode("kroki-d2", json!({"mode": "SECRET"}), "invalid_settings")]
    #[case::mode_missing("kroki-d2", json!({"mode": null}), "invalid_settings")]
    #[case::endpoint_type("kroki-d2", json!({"endpoint": 5}), "invalid_settings")]
    #[case::endpoint_login("kroki-d2", json!({"endpoint": "https://me:SECRET@e.org"}), "invalid_endpoint")]
    #[case::unknown_setting("kroki-d2", json!({"SECRET": 1}), "invalid_settings")]
    #[case::options_shape("kroki-d2", json!({"diagram_options": {"theme": "SECRET"}}), "invalid_settings")]
    #[case::options_type("kroki-d2", json!({"diagram_options": {"SECRET": {}}}), "invalid_settings")]
    #[case::option_name("kroki-d2", json!({"diagram_options": {"d2": {"SECRET&x": "1"}}}), "invalid_settings")]
    #[case::option_value("kroki-d2", json!({"diagram_options": {"d2": {"a": ["SECRET"]}}}), "invalid_settings")]
    fn refusals_have_a_code_and_never_repeat_what_was_written(
        #[case] language: &str,
        #[case] change: Value,
        #[case] code: &str,
    ) {
        let mut settings = settings("remote");
        let Value::Object(changes) = change else {
            panic!("table")
        };
        settings.as_object_mut().expect("settings").extend(changes);
        let refused = diagram(&settings, language, "SECRET -> b").expect_err("refused");
        assert_eq!(refused.code, code);
        assert!(!format!("{refused:?}").contains("SECRET"), "{refused:?}");
    }

    #[rstest]
    #[case(json!(null))]
    #[case(json!({}))]
    #[case(json!({"endpoint": "https://e.org"}))]
    #[case(json!({"mode": "local"}))]
    fn there_is_no_default_server_or_mode(#[case] settings: Value) {
        let refused = diagram(&settings, "kroki-d2", "a -> b").expect_err("refused");
        assert_eq!(refused.code, "invalid_settings");
    }

    #[test]
    fn an_empty_diagram_is_refused() {
        let refused = diagram(&settings("local"), "kroki-d2", " \n").expect_err("refused");
        assert_eq!(refused.code, "empty_diagram");
    }
}
