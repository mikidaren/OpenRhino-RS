//! STEP AP214, IGES 5.3, OBJ and ASCII STL interchange.

mod iges;
mod obj;
mod step;
mod stl;

pub use iges::{export_iges, to_iges_string};
pub use obj::{export_obj, import_obj};
pub use step::{export_step_ap214, import_step_basic, to_step_ap214_string};
pub use stl::export_stl_ascii;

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
