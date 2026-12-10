//! STEP AP214, IGES 5.3, OBJ, ASCII STL, DXF, PLY, SVG, PDF 1.4,
//! glTF 2.0 / GLB and Rhino `.3dm` interchange.

mod dxf;
mod gltf;
mod iges;
mod obj;
mod open3dm;
mod ply;
mod step;
mod stl;
mod svg_pdf;

pub use dxf::{export_dxf, import_dxf, to_dxf_string};
pub use gltf::{export_glb, export_gltf, import_gltf_or_glb, to_gltf_json};
pub use iges::{export_iges, to_iges_string};
pub use obj::{export_obj, import_obj};
pub use open3dm::{export_3dm, import_3dm};
pub use ply::{export_ply, import_ply, to_ply_ascii};
pub use step::{export_step_ap214, import_step_basic, to_step_ap214_string};
pub use stl::export_stl_ascii;
pub use svg_pdf::{export_pdf_2d, export_svg_2d, to_pdf_2d_bytes};

/// Formats a STEP real number.
fn fmt_real(value: f64) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let text = format!("{value:.6}");
    if text == "-0.000000" {
        "0.000000".to_string()
    } else {
        text
    }
}
