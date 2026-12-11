//! Layered Sugiyama Graph Layout, Responsive Viewport Reflow, and Orthogonal A* Edge Router.

pub mod router;
pub mod sugiyama;

pub use router::{route_edges_orthogonal, RoutedEdge};
pub use sugiyama::{compute_layered_layout, LayeredLayout, NodeRect};
