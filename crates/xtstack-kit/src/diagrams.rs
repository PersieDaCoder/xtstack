//! Diagrams from Mermaid text: flowchart, sequence, state, class, entity relationship, Gantt, pie,
//! mind map, timeline, user journey, Git graph, quadrant, XY chart, Sankey, block, requirement and C4.

use rune::El;
use rune_kit::Kit;
use rune_kit::mermaid::{DiagramStyle, Hover, render_drawing};

use crate::theme::tone;
use crate::type_styles::body_small_style;

/// The diagram of a Mermaid text in the colours of the theme, and the size that it takes. It is
/// never wider than `width`. A text that is not a diagram gives nothing.
pub fn diagram(k: &Kit, width: f32, name: &str, source: &str) -> Option<(El, [f32; 2])> {
    let t = tone(k.dark);
    let mut style = DiagramStyle::neutral(k.dark).min_scale(0.0);
    style.text = t.ink;
    style.muted = t.second;
    style.surface = t.panel;
    style.surface_border = t.hairline;
    style.node_fill = t.lift;
    style.node_border = t.outline;
    style.line = t.second;
    style.cluster_fill = t.ink.alpha(0.04);
    style.note_fill = t.lift;
    style.note_border = t.outline;
    style.font = body_small_style();
    style.max_width = width;
    let drawn = render_drawing(source, &style, Hover::Edges, t.marker)?;
    Some((drawn.el.role("img").label(name.to_owned()).description(source.trim().to_owned()), drawn.size))
}
