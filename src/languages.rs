/// A diagram type: its Kroki name, its label, and whether it can be a PNG.
/// Every type supports SVG. Taken from the services registered by the Kroki
/// server at commit a44017677ba0cda568f5c2b24e60ea4c968bc907.
pub const KINDS: &[(&str, &str, bool)] = &[
    ("actdiag", "Activity", true),
    ("blockdiag", "Block", true),
    ("bpmn", "BPMN", false),
    ("bytefield", "Bytefield", false),
    ("c4plantuml", "C4", true),
    ("d2", "D2", false),
    ("dbml", "Database", false),
    ("diagramsnet", "diagrams.net", true),
    ("ditaa", "Ditaa", true),
    ("dot", "Graphviz", true),
    ("erd", "Entity relationship", true),
    ("excalidraw", "Excalidraw", false),
    ("goat", "GoAT", false),
    ("graphviz", "Graphviz", true),
    ("lini", "Lini", false),
    ("mermaid", "Mermaid", true),
    ("nomnoml", "Nomnoml", false),
    ("nwdiag", "Network", true),
    ("packetdiag", "Packet", true),
    ("pikchr", "Pikchr", false),
    ("plantuml", "PlantUML", true),
    ("rackdiag", "Rack", true),
    ("seqdiag", "Sequence", true),
    ("structurizr", "Structurizr", true),
    ("svgbob", "Svgbob", false),
    ("symbolator", "Symbolator", true),
    ("tikz", "TikZ", true),
    ("umlet", "UMLet", true),
    ("vega", "Vega", true),
    ("vegalite", "Vega-Lite", true),
    ("wavedrom", "WaveDrom", false),
    ("wireviz", "WireViz", true),
];

/// The code block languages the plugin claims: `kroki`, whose type comes from
/// the settings, and `kroki-<type>`. It never claims a bare name such as
/// `mermaid`, so it installs beside the dedicated plugins.
pub fn claims() -> impl Iterator<Item = String> {
    std::iter::once("kroki".into()).chain(KINDS.iter().map(|(name, ..)| format!("kroki-{name}")))
}
