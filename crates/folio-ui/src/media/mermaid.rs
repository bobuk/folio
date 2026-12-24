//! Mermaid diagrams (SPEC §7): read, laid out and drawn in this process by `mermaid-rs-renderer`,
//! then painted by Rune's own SVG code, which opens no file and no address. There is no browser
//! and no JavaScript. Links, scripts and settings of the source (`click`, `%%{init}%%`, `style`,
//! `classDef`) are left out: the colours are the page's.

use std::fmt::Write;
use std::sync::{Arc, OnceLock};

use mermaid_rs_renderer::ir::Graph;
use mermaid_rs_renderer::layout::{DiagramData, Layout, TextBlock};
use mermaid_rs_renderer::{DiagramKind, LayoutConfig, Theme, compute_layout, parse_mermaid_strict, render_svg};
use rune::{Color, ImageLimits, Pixels, SvgRasterOptions, svg_rgba_with_options};

use super::{Picture, Reason};
use crate::look::Look;

/// The largest source, in bytes.
pub const MAX_BYTES: usize = 16 * 1024;
/// The most boxes, participants or states.
pub const MAX_NODES: usize = 120;
/// The most arrows or messages.
pub const MAX_EDGES: usize = 240;
/// The longest side of the picture of a diagram, in pixels, and all its pixels.
pub const MAX_SIDE: u32 = 4096;
pub const MAX_PIXELS: u64 = 8_000_000;

/// The colours of a diagram and the size of its text: a new palette is a new picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    pub ground: [u8; 3],
    pub text: [u8; 3],
    boxes: [u8; 3],
    border: [u8; 3],
    line: [u8; 3],
    group: [u8; 3],
    note: [u8; 3],
    note_border: [u8; 3],
    /// Points.
    size: u16,
}

impl Palette {
    pub fn of(look: Look) -> Palette {
        let c = &look.k.c;
        // Over the ground, as the bytes of a picture (Rune's own numbers are of linear light).
        let on = |c: Color, ground: Color| {
            let (over, under) = (c.premul_srgb(1.0), ground.premul_srgb(1.0));
            [0, 1, 2].map(|i| ((over[i] + under[i] * (1.0 - over[3])).clamp(0.0, 1.0) * 255.0).round() as u8)
        };
        let ground = c.bg_base;
        Palette {
            ground: on(ground, ground),
            text: on(c.text_strong, ground),
            boxes: on(look.t.fg.alpha(if look.dark() { 0.08 } else { 0.05 }), ground),
            border: on(look.accent.alpha(0.7), ground),
            line: on(c.text_muted, ground),
            group: on(look.t.fg.alpha(0.03), ground),
            note: on(look.holds.alpha(0.12), ground),
            note_border: on(look.holds.alpha(0.6), ground),
            size: look.page.text.body.size.round().clamp(8.0, 40.0) as u16,
        }
    }

    fn theme(&self) -> Theme {
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
        Theme {
            font_family: FAMILY.into(),
            font_size: f32::from(self.size),
            primary_color: hex(self.boxes),
            primary_text_color: hex(self.text),
            primary_border_color: hex(self.border),
            line_color: hex(self.line),
            secondary_color: hex(self.group),
            tertiary_color: hex(self.ground),
            edge_label_background: hex(self.ground),
            cluster_background: hex(self.group),
            cluster_border: hex(self.line),
            // The page, or the card of an option, is behind it.
            background: "none".into(),
            sequence_actor_fill: hex(self.boxes),
            sequence_actor_border: hex(self.border),
            sequence_actor_line: hex(self.line),
            sequence_note_fill: hex(self.note),
            sequence_note_border: hex(self.note_border),
            sequence_activation_fill: hex(self.group),
            sequence_activation_border: hex(self.line),
            text_color: hex(self.text),
            ..Theme::modern()
        }
    }
}

/// The only font of the labels; the system's are not read.
pub(super) const FAMILY: &str = "Inter";

pub(super) fn font() -> &'static Arc<[u8]> {
    static FONT: OnceLock<Arc<[u8]>> = OnceLock::new();
    FONT.get_or_init(|| rune_theme_opencode::FONTS[0].into())
}

/// A diagram laid out.
#[derive(Debug)]
pub struct Drawing {
    pub svg: String,
    /// Its own size in points.
    pub size: [f32; 2],
    /// Its labels and arrows in words, for who cannot see it.
    pub said: String,
}

/// Lays `src` out. It takes long: not for the window's thread.
pub fn lay_out(src: &str, palette: &Palette) -> Result<Drawing, Reason> {
    if src.len() > MAX_BYTES {
        return Err(Reason::DiagramLarge);
    }
    let mut graph = read(src)?;
    let nodes = graph.nodes.len().max(graph.sequence_participants.len());
    let notes = graph.sequence_notes.len() + graph.state_notes.len();
    if nodes > MAX_NODES || graph.edges.len() + notes > MAX_EDGES {
        return Err(Reason::DiagramLarge);
    }
    own_colours(&mut graph);
    let theme = palette.theme();
    // The other way of measuring reads the system's fonts and keeps a cache in the home folder.
    let config = LayoutConfig {
        fast_text_metrics: true,
        ..LayoutConfig::default()
    };
    let layout = compute_layout(&graph, &theme, &config);
    let size = [layout.width, layout.height];
    if size.iter().any(|s| !s.is_finite() || *s <= 0.0) {
        return Err(Reason::DiagramWrong);
    }
    let said = say(&layout);
    if !can_write(&said) {
        return Err(Reason::DiagramLetters);
    }
    // The ground under the label of a state's arrow lets the arrow through: it is made whole.
    let svg = render_svg(&layout, &theme, &config).replace("fill-opacity=\"0.70\"", "fill-opacity=\"1.00\"");
    Ok(Drawing { svg, size, said })
}

fn read(src: &str) -> Result<Graph, Reason> {
    let head = src.lines().map(str::trim);
    let mut head = head.filter(|l| !l.is_empty() && !l.starts_with("%%"));
    let kind = head.next().unwrap_or("");
    let kind = kind.split(|c: char| c.is_whitespace() || c == ';').next().unwrap_or("");
    let drawn = [
        "flowchart",
        "graph",
        "sequenceDiagram",
        "stateDiagram-v2",
        "stateDiagram",
    ];
    if !drawn.contains(&kind) {
        return Err(Reason::DiagramKind);
    }
    if matches!(kind, "flowchart" | "graph") && !closed(src) {
        return Err(Reason::DiagramWrong);
    }
    let graph = parse_mermaid_strict(src).map_err(|_| Reason::DiagramWrong)?.graph;
    let known = matches!(
        graph.kind,
        DiagramKind::Flowchart | DiagramKind::Sequence | DiagramKind::State
    );
    if !known || (graph.nodes.is_empty() && graph.sequence_participants.is_empty()) {
        return Err(Reason::DiagramWrong);
    }
    Ok(graph)
}

/// Every line of a flowchart closes the brackets and quotes it opens: the parser goes on past a
/// line that does not and would draw something else than is written.
fn closed(src: &str) -> bool {
    src.lines().filter(|l| !l.trim_start().starts_with("%%")).all(|line| {
        let mut quoted = false;
        let mut open = 0i32;
        for (i, c) in line.char_indices() {
            match c {
                '"' => quoted = !quoted,
                _ if quoted => {}
                '[' | '(' | '{' => open += 1,
                // `A>a flag]`: this shape opens with another mark.
                ']' if open == 0 && line[..i].contains('>') => {}
                ']' | ')' | '}' => open -= 1,
                _ => {}
            }
        }
        open == 0 && !quoted
    })
}

/// Takes away the colours, links and icons of the source.
fn own_colours(g: &mut Graph) {
    g.class_defs.clear();
    g.node_classes.clear();
    g.node_styles.clear();
    g.subgraph_styles.clear();
    g.subgraph_classes.clear();
    g.node_links.clear();
    g.edge_styles.clear();
    g.edge_style_default = None;
    g.nodes.values_mut().for_each(|n| n.icon = None);
    g.subgraphs.iter_mut().for_each(|s| s.icon = None);
    g.sequence_boxes.iter_mut().for_each(|b| b.color = None);
}

fn words(t: &TextBlock) -> String {
    t.lines.join(" ").trim().to_owned()
}

/// The labels and arrows of what is drawn, one in a line: `Read → Is it new?`, `A → B: yes`.
fn say(l: &Layout) -> String {
    let name = |id: &str| match l.nodes.get(id) {
        Some(n) if !words(&n.label).is_empty() => words(&n.label),
        // The start and the end of a state diagram are drawn with no word.
        _ if l.kind == DiagramKind::State => "●".to_owned(),
        _ => id.to_owned(),
    };
    let mut out = String::new();
    for e in &l.edges {
        let (from, to) = (name(&e.from), name(&e.to));
        let arrow = match (e.arrow_start, e.arrow_end) {
            (true, true) => "↔",
            (true, false) => "←",
            (false, true) => "→",
            (false, false) => "—",
        };
        let label = e.label.as_ref().map(words).filter(|w| !w.is_empty());
        let label = label.map_or_else(String::new, |w| format!(": {w}"));
        let _ = writeln!(out, "{from} {arrow} {to}{label}");
    }
    let joined = |id: &String| l.edges.iter().any(|e| e.from == *id || e.to == *id);
    let alone = l.nodes.iter().filter(|(id, n)| !n.hidden && !joined(id));
    let mut rest: Vec<String> = alone.map(|(id, _)| name(id)).collect();
    rest.extend(l.subgraphs.iter().map(|s| s.label.trim().to_owned()));
    match &l.diagram {
        DiagramData::Sequence(s) => {
            rest.extend(s.notes.iter().map(|n| words(&n.label)));
            let sections = s.frames.iter().flat_map(|f| &f.section_labels);
            rest.extend(sections.map(|f| words(&f.text)));
        }
        DiagramData::Graph { state_notes } => rest.extend(state_notes.iter().map(|n| words(&n.label))),
        _ => {}
    }
    for w in rest.iter().filter(|w| !w.is_empty()) {
        let _ = writeln!(out, "{w}");
    }
    out.truncate(out.trim_end().len());
    out
}

/// The font has every letter of the labels; a label with none of its letters would be blank.
fn can_write(said: &str) -> bool {
    let Ok(face) = ttf_parser::Face::parse(font(), 0) else {
        return false;
    };
    let mut letters = said.chars().filter(|c| !c.is_whitespace() && !c.is_control());
    letters.all(|c| "●→←↔—".contains(c) || face.glyph_index(c).is_some())
}

/// The picture of a diagram, `width` pixels wide at most.
pub fn paint(d: &Drawing, width: u32) -> Result<Picture, Reason> {
    let [w, h] = d.size;
    // A small diagram is drawn sharp on a screen with two pixels in a point.
    let wide = (width as f32).min(w * 2.0).max(1.0);
    let long = (wide * (h / w).max(1.0)).ceil();
    let long = long
        .min(MAX_SIDE as f32)
        .min((MAX_PIXELS as f32 * (h / w).max(w / h)).sqrt());
    let limits = ImageLimits::new().with_max_side(MAX_SIDE).with_max_pixels(MAX_PIXELS);
    let options = SvgRasterOptions::new(long as u32)
        .font_bytes(font().clone())
        .fallback_family(FAMILY)
        .limits(limits);
    let (pw, ph, rgba) = svg_rgba_with_options(d.svg.as_bytes(), &options).map_err(|_| Reason::DiagramWrong)?;
    Ok(Picture {
        whole: pw as f32 >= (w * 2.0).floor(),
        bytes: rgba.len(),
        pixels: Pixels::from_rgba(pw, ph, rgba),
        size: d.size,
        said: d.said.clone(),
        made: Arc::default(),
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::texts::Lang;
    use folio_look::ThemeId;

    fn palette(dark: bool) -> Palette {
        Palette::of(Look::new(ThemeId::ALL[0], dark, 13, Lang::En))
    }

    fn said(src: &str) -> Vec<String> {
        let d = lay_out(src, &palette(false)).unwrap();
        d.said.lines().map(str::to_owned).collect()
    }

    fn why(src: &str) -> Reason {
        lay_out(src, &palette(false)).unwrap_err()
    }

    #[rstest]
    #[case(
        "flowchart TD\n  A[Read the file] --> B{Is it new?}\n  B -->|yes| C(Keep it)\n  B -- no --> D[Drop it]",
        &["Read the file \u{2192} Is it new?", "Is it new? \u{2192} Keep it: yes", "Is it new? \u{2192} Drop it: no"],
    )]
    #[case("graph LR\n  a-->b\n  b-->c", &["a \u{2192} b", "b \u{2192} c"])]
    #[case(
        "sequenceDiagram\n  participant W as Window\n  participant H as Host\n  W->>H: apply\n  H-->>W: changes",
        &["Window \u{2192} Host: apply", "Host \u{2192} Window: changes"],
    )]
    #[case(
        "stateDiagram-v2\n  [*] --> Draft\n  Draft --> Ready: all answered\n  Ready --> [*]",
        &["\u{25cf} \u{2192} Draft", "Draft \u{2192} Ready: all answered", "Ready \u{2192} \u{25cf}"],
    )]
    fn each_family_has_its_labels_and_arrows(#[case] src: &str, #[case] want: &[&str]) {
        let got = said(src);
        for w in want {
            assert!(got.iter().any(|l| l == w), "no `{w}` in {got:?}");
        }
        let arrows = got.iter().filter(|l| l.contains('\u{2192}')).count();
        assert_eq!(arrows, want.len(), "{got:?}");
        // The labels are in the drawing too, not only in its words.
        let svg = lay_out(src, &palette(false)).unwrap().svg;
        for label in want.iter().flat_map(|w| w.split([' ', ':'])).filter(|w| w.len() > 2) {
            assert!(!label.is_ascii() || svg.contains(label), "`{label}` is not drawn");
        }
    }

    #[test]
    fn the_drawing_has_ink_and_the_colours_of_its_theme() {
        let src = "flowchart TD\n  A[One] --> B[Two]";
        let pictures = [false, true].map(|dark| {
            let p = palette(dark);
            let d = lay_out(src, &p).unwrap();
            let options = SvgRasterOptions::new(400)
                .font_bytes(font().clone())
                .fallback_family(FAMILY);
            let (w, _, rgba) = svg_rgba_with_options(d.svg.as_bytes(), &options).unwrap();
            assert_eq!(rgba[3], 0, "the page is seen in a corner");
            let page = Look::new(ThemeId::ALL[0], dark, 13, Lang::En).k.c.bg_base.hex();
            let ground = p.ground.map(|b| format!("{b:02x}")).concat();
            assert!(page.contains(&ground), "{page} and {ground}");
            assert!(rgba.chunks(4).any(|px| px[..3] == p.text), "no letters, {w} px");
            rgba
        });
        assert_ne!(pictures[0], pictures[1]);
    }

    #[test]
    fn a_picture_is_as_wide_as_its_place_and_within_the_limits() {
        let long: String = (0..100).map(|i| format!("  a{i} --> a{}\n", i + 1)).collect();
        for src in [format!("flowchart LR\n{long}"), format!("flowchart TD\n{long}")] {
            let d = lay_out(&src, &palette(true)).unwrap();
            let p = paint(&d, 640).unwrap();
            let (w, h) = p.pixels.size();
            assert!(w <= 640 && h <= MAX_SIDE, "{w} x {h}");
            assert!(u64::from(w) * u64::from(h) <= MAX_PIXELS);
            let (is, want) = (w as f32 / h as f32, d.size[0] / d.size[1]);
            assert!((is / want - 1.0).abs() < 0.2 || w.min(h) < 20, "{is} and {want}");
        }
    }

    #[rstest]
    #[case("gantt\n  title A")]
    #[case("classDiagram\n  A <|-- B")]
    #[case("pie\n  \"a\": 1")]
    #[case("words")]
    #[case("")]
    #[case("%% only a note")]
    fn another_kind_is_not_drawn(#[case] src: &str) {
        assert_eq!(why(src), Reason::DiagramKind);
    }

    #[rstest]
    #[case("flowchart TD\n  A[One --> B[Two]")]
    #[case("flowchart TD\n  A[\"One] --> B")]
    #[case("flowchart TD")]
    #[case("sequenceDiagram")]
    fn a_diagram_with_an_error_is_not_drawn(#[case] src: &str) {
        assert_eq!(why(src), Reason::DiagramWrong);
    }

    #[test]
    fn a_diagram_over_the_limits_is_not_drawn() {
        let boxes: String = (0..=MAX_NODES).map(|i| format!("  n{i}[Box {i}]\n")).collect();
        assert_eq!(why(&format!("flowchart TD\n{boxes}")), Reason::DiagramLarge);
        let arrows = "  a --> b\n".repeat(MAX_EDGES + 1);
        assert_eq!(why(&format!("flowchart TD\n{arrows}")), Reason::DiagramLarge);
        let long = format!("flowchart TD\n  a[{}]", "x".repeat(MAX_BYTES));
        assert_eq!(why(&long), Reason::DiagramLarge);
    }

    #[test]
    fn a_label_folio_cannot_write_is_not_drawn_blank() {
        assert_eq!(why("flowchart TD\n  a[\u{8bfb}\u{53d6}] --> b"), Reason::DiagramLetters);
        assert!(
            lay_out(
                "flowchart TD\n  a[\u{427}\u{438}\u{442}\u{430}\u{435}\u{43c}] --> b",
                &palette(false)
            )
            .is_ok()
        );
    }

    #[test]
    fn links_scripts_and_colours_of_the_source_are_left_out() {
        let src = "%%{init: {\"theme\": \"forest\", \"themeCSS\": \"* { fill: url(http://a.test/x) }\"}}%%\nflowchart TD\n\
            A[One] --> B[\"<img src='http://a.test/i.png'>\"]\n  click A \"javascript:alert(1)\"\n\
            click B href \"http://a.test\"\n  style A fill:#123456\n  classDef c fill:#654321\n  class B c";
        let svg = lay_out(src, &palette(false)).unwrap().svg;
        for what in [
            "<script",
            "javascript:",
            "href",
            "<image",
            "<foreignObject",
            "url(http",
            "#123456",
            "#654321",
            "<img",
        ] {
            assert!(!svg.contains(what), "`{what}` is in the drawing");
        }
    }
}
