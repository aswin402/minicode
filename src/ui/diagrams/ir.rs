//! Algebraic Intermediate Representation (IR) for native TUI diagrams.
//!
//! All parsers emit typed IR structures so layout engines and terminal/ASCII
//! backends operate purely on structured geometry without string heuristics.

/// Primary flow orientation of a directed graph diagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlowDirection {
    /// Top-Down (`TD` / `TB`).
    #[default]
    TopDown,
    /// Bottom-Top (`BT`).
    BottomTop,
    /// Left-Right (`LR`).
    LeftRight,
    /// Right-Left (`RL`).
    RightLeft,
}

impl FlowDirection {
    #[must_use]
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::LeftRight | Self::RightLeft)
    }

    #[must_use]
    pub fn parse_token(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "TD" | "TB" => Some(Self::TopDown),
            "BT" => Some(Self::BottomTop),
            "LR" => Some(Self::LeftRight),
            "RL" => Some(Self::RightLeft),
            _ => None,
        }
    }
}

/// Visual shape of a flowchart or state diagram node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NodeShape {
    #[default]
    Rect,
    Rounded,
    Stadium,
    Diamond,
    Database,
    Subroutine,
    Circle,
    StartPseudo,
    EndPseudo,
}

/// Visual stroke style of an edge or relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EdgeStyle {
    #[default]
    Solid,
    Dotted,
    Thick,
    Invisible,
}

/// Arrowhead placement along an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EdgeArrow {
    #[default]
    Forward,
    Both,
    None,
}

#[derive(Debug, Clone)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub shape: NodeShape,
    pub subgraph: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub style: EdgeStyle,
    pub arrow: EdgeArrow,
}

#[derive(Debug, Clone)]
pub struct Subgraph {
    pub title: String,
    pub node_indices: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct FlowchartDiagram {
    pub kind_label: &'static str,
    pub direction: FlowDirection,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub subgraphs: Vec<Subgraph>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqArrowKind {
    SolidArrow,
    DashedArrow,
    SolidLine,
    DashedLine,
}

#[derive(Debug, Clone)]
pub enum SeqStep {
    Message {
        from: usize,
        to: usize,
        text: String,
        arrow: SeqArrowKind,
    },
    Note {
        over: Vec<usize>,
        text: String,
    },
    BlockStart {
        kind: String,
        label: String,
    },
    BlockElse {
        label: String,
    },
    BlockEnd,
}

#[derive(Debug, Clone)]
pub struct SequenceDiagram {
    /// `(id, display_label)` in declaration/first-seen order.
    pub participants: Vec<(String, String)>,
    pub steps: Vec<SeqStep>,
}

#[derive(Debug, Clone)]
pub struct CompartmentBox {
    pub id: String,
    pub title: String,
    pub fields: Vec<String>,
    pub methods: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BoxRelation {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    pub style: EdgeStyle,
    pub arrow: EdgeArrow,
}

#[derive(Debug, Clone)]
pub struct CompartmentDiagram {
    pub kind_label: &'static str,
    pub boxes: Vec<CompartmentBox>,
    pub relations: Vec<BoxRelation>,
}

#[derive(Debug, Clone)]
pub struct XyChartDiagram {
    pub title: Option<String>,
    pub x_labels: Vec<String>,
    pub y_label: Option<String>,
    pub bars: Vec<f64>,
    pub lines: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct PieChartDiagram {
    pub title: Option<String>,
    pub slices: Vec<(String, f64)>,
}

#[derive(Debug, Clone)]
pub struct GitCommit {
    pub id: String,
    pub branch: usize,
    pub tag: Option<String>,
    pub merge_from: Option<usize>,
    pub highlight: bool,
}

#[derive(Debug, Clone)]
pub struct GitGraphDiagram {
    pub branches: Vec<String>,
    pub commits: Vec<GitCommit>,
}

#[derive(Debug, Clone)]
pub struct TimelinePeriod {
    pub label: String,
    pub events: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct TimelineDiagram {
    pub title: Option<String>,
    pub sections: Vec<(Option<String>, Vec<TimelinePeriod>)>,
}

/// Unified algebraic IR emitted by all Mermaid diagram parsers.
#[derive(Debug, Clone)]
pub enum DiagramIr {
    Flowchart(FlowchartDiagram),
    Sequence(SequenceDiagram),
    Compartment(CompartmentDiagram),
    XyChart(XyChartDiagram),
    Pie(PieChartDiagram),
    GitGraph(GitGraphDiagram),
    Timeline(TimelineDiagram),
}

impl DiagramIr {
    #[must_use]
    pub fn kind_badge(&self) -> &'static str {
        match self {
            Self::Flowchart(f) => f.kind_label,
            Self::Sequence(_) => "sequence",
            Self::Compartment(c) => c.kind_label,
            Self::XyChart(_) => "xychart",
            Self::Pie(_) => "pie",
            Self::GitGraph(_) => "gitGraph",
            Self::Timeline(_) => "timeline",
        }
    }
}
