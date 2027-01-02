//! VOLAR geometry: surfaces, bodies, airfoils and the vortex-lattice mesh.

pub mod airfoil;
pub mod apparent;
pub mod assemble;
pub mod bare_sections;
pub mod blend;
pub mod body;
pub mod body_mesh;
pub mod far_center;
pub mod input;
pub mod interp;
#[cfg(feature = "json")]
pub mod json;
pub mod leftover;
pub mod loft;
pub mod lone_halves;
pub mod mesh;
pub mod naca;
pub mod naca_airfoil;
pub mod naca_shape;
pub mod normals;
pub mod outline;
pub mod overlap;
pub mod placement;
pub mod plate;
pub mod quality;
pub mod reference_size;
pub mod section;
pub mod solids;
pub mod spacing;
pub mod span;
pub mod spline;
pub mod split_wings;
pub mod strips;
pub mod turned_fins;
pub mod vec;
pub mod wake_cores;
pub mod watertight;

pub use vec::Vec3;

/// Name of this crate, used to check that the workspace builds.
pub const CRATE_NAME: &str = env!("CARGO_PKG_NAME");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crate_name_is_set() {
        assert_eq!(CRATE_NAME, "volar-geom");
    }
}
