//! The `.avl` configuration file: data model and parser.
//!
//! The model stores values as written in the file (angles in degrees, raw
//! symmetry flags), so a file can be written back unchanged. AVL's own
//! adjustments (for example, a zero reference area meaning 1) are available as
//! methods.

pub mod bind;
mod bodies;
mod header;
mod model;
mod parse;
mod write;

/// The shared reader warning, also available as [`crate::Warning`].
pub use crate::Warning;
pub use bind::{
    is_model_path, key_meaning, model_paths, model_value, path_meant, set_model_value, shape_paths,
};
pub use bodies::{BodyShape, body_shapes, read_body_shapes};
pub use header::{Header, Symmetry, VortexCore};
pub use model::{
    Airfoil, AirfoilSpec, AvlFile, Body, BodyFile, BodySection, CdCl, Control, Design, DroppedBody,
    Section, SpanSpacing, Surface, range_is_full,
};
pub use parse::{
    BODY_LIMIT, BODY_NODE_LIMIT, BODY_NODES_TOTAL_LIMIT, CHORD_VORTEX_LIMIT, NAME_LENGTH,
    NUMBERS_END, SPAN_VORTEX_LIMIT, ShapeKind, ShapePoints, TITLE_LENGTH, VARIABLE_NAME_LENGTH,
    airfoil_points, asked_strips, avl_bytes, bdupl_body_overflow_message, file_name,
    keep_cut_names, makebody_overflow_message, makesurf_overflow_message, names_mut,
    nlmax_overflow_message, parse_avl, parse_avl_bytes_in_checking, parse_avl_bytes_printing,
    parse_avl_bytes_with, parse_avl_in, parse_avl_in_checking, parse_avl_reading, parse_header,
};
pub use write::{WriteError, write_avl, write_body, write_header, write_surface};
