use crate::{ImageFormat, Problem, problem};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    Remote,
    Local,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub endpoint: String,
    pub mode: Mode,
    #[serde(default, deserialize_with = "optional_text")]
    format: Option<String>,
    #[serde(default, deserialize_with = "optional_text")]
    pub diagram_type: Option<String>,
    #[serde(default)]
    pub diagram_options: Options,
}

// Missing is allowed. Explicit null is a configuration error.
fn optional_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

impl Settings {
    pub fn format(&self, override_format: Option<&str>) -> Result<ImageFormat, Problem> {
        match override_format.or(self.format.as_deref()).unwrap_or("svg") {
            "svg" => Ok(ImageFormat::Svg),
            "png" => Ok(ImageFormat::Png),
            _ => problem("invalid_settings", "`format` must be \"svg\" or \"png\""),
        }
    }
}

pub(crate) fn format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Svg => "svg",
        ImageFormat::Png => "png",
    }
}

pub(crate) fn invalid_settings() -> Problem {
    Problem {
        code: "invalid_settings".into(),
        message: "Set an HTTP(S) endpoint and mode (local or remote). Optional settings are format, diagram_type and diagram_options.".into(),
    }
}
pub(crate) type Options = std::collections::BTreeMap<String, RendererOptions>;
pub(crate) type RendererOptions = std::collections::BTreeMap<String, OptionValue>;

#[derive(Deserialize, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum OptionValue {
    Text(String),
    Number(serde_json::Number),
    Flag(bool),
}
