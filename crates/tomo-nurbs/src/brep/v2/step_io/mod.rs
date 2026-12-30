//! ISO 10303-21 exchange for an explicitly bounded subset of AP214/AP242.
//! Exchange a certified open/closed shell or a bounded sealed-cavity solid,
//! optionally instanced by one rigid map in one geometric context.
//! Analytic supports and certified polynomial/rational spline
//! patches use their native STEP entities; no tessellation or private geometry payload.
//! Certified explicit cylindrical side/ring coordinates use radians and metres in v2.
//! Product-occurrence graphs are unsupported even when only one prototype is present.
//! Unsupported placements, trims, derived-curve domains, schemas or representations
//! return errors, rather than flattening or quietly changing a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tomo_geom::{Plane, Vec3};

#[path = "../step_affine_mm.rs"]
mod affine_mm;
#[path = "../step_affine_sheet.rs"]
mod affine_sheet;
#[path = "../step_convex_shell.rs"]
mod convex_void;
#[path = "../step_revolution.rs"]
mod revolution;
#[path = "../step_sealed_box_void_writer.rs"]
mod sealed_box_void_writer;
#[path = "../step_sealed_u_void_writer.rs"]
mod sealed_u_void_writer;
#[path = "../step_nested_line_prism_void.rs"]
mod nested_line_prism_void;

#[path = "../step_charted_solid.rs"]
mod charted_solid;
mod cardinal_portal_mm;

type R<T> = Result<T, BrepV2Error>;
fn err(s: impl Into<String>) -> BrepV2Error {
    BrepV2Error::UnsupportedInterchange(s.into())
}
fn check(b: bool, s: &str) -> R<()> {
    if b {
        Ok(())
    } else {
        Err(err(s))
    }
}
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepSchema {
    Ap214,
    Ap242,
}
impl StepSchema {
    fn name(self) -> &'static str {
        match self {
            Self::Ap214 => "AUTOMOTIVE_DESIGN",
            Self::Ap242 => "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
        }
    }
}

mod analytic;
mod curves;
mod encoding;
mod read_edges;
mod reader;
mod representation;
mod surfaces;
mod syntax;
mod topology;
mod writer;
use analytic::*;
use curves::*;
use encoding::*;
pub use reader::read_step;
use representation::*;
use surfaces::*;
use syntax::*;
use topology::*;
#[cfg(test)]
use writer::encode_step;
use writer::finish_file;
pub use writer::write_step;
mod workbench;
pub use workbench::{read_workbench_step, write_workbench_step};
mod geometry_projection;
pub use geometry_projection::{write_workbench_step_geometry,StepGeometryProjection};
#[cfg(test)]
#[path = "tests.rs"]
mod step_io_tests;

#[path = "../step_capsule_profile.rs"]
pub(super) mod capsule_profile;

#[path = "../step_ruled_strip.rs"]
mod panel_strip;

#[cfg(test)]
#[path = "../step_planar_line_fence_tests.rs"]
mod planar_line_fence_tests;

#[cfg(test)]
#[path = "../step_mixed_line_roof_tests.rs"]
mod mixed_line_roof_tests;

#[cfg(test)]
#[path = "../step_capsule_mixed_reader_tests.rs"]
mod capsule_mixed_reader_tests;

#[cfg(test)]
#[path = "../step_blind_well_mapped_tests.rs"]
mod blind_well_mapped_tests;

#[cfg(test)]
#[path = "../step_apex_cone_seam_tests.rs"]
mod apex_cone_seam_tests;

#[cfg(test)]
#[path = "../step_closed_ridge_reader_tests.rs"]
mod closed_ridge_reader_tests;

#[cfg(test)]
#[path = "../step_closed_rational_ridge_tests.rs"]
mod closed_rational_ridge_tests;

#[cfg(test)]
#[path = "../step_closed_rational_ridge_mutations.rs"]
mod rational_ridge_mutations;

#[test]
fn rational_ridge_public_step_admits_exact_units_but_not_inconsistent_owner_or_weight() {
    for raw in [
        include_str!("../fixtures/closed-ridge-rational-w1p5-214-mm.stp"),
        include_str!("../fixtures/closed-ridge-rational-w1p5-242-mm.stp"),
    ] {
        rational_ridge_mutations::assert_millimetre_centimetre_metre_invariant(raw);
        rational_ridge_mutations::assert_bad_ridge_bindings_refused(raw);
    }
}

#[path = "../step_sealed_box_void.rs"]
mod sealed_box_void_plan;

#[path = "../step_void_orientation.rs"]
mod void_orientation;

#[cfg(test)]
#[path = "../step_sealed_box_public_ray_tests.rs"]
mod sealed_box_public_ray_tests;

#[cfg(test)]
#[path = "../step_sealed_box_void_raw_mutations.rs"]
mod sealed_box_void_raw_mutations;

#[test]
fn sealed_box_public_step_preserves_shape_across_units_and_refuses_malformed_roles() {
    for raw in [
        include_str!("../fixtures/sealed-box-with-void-214-mm.stp"),
        include_str!("../fixtures/sealed-box-with-void-242-mm.stp"),
    ] {
        sealed_box_void_raw_mutations::assert_sealed_box_candidate_mutations(raw, read_step);
    }
}

#[cfg(test)]
#[path = "../step_sealed_u_source_regression.rs"]
mod sealed_u_source_regression;

#[cfg(test)]
#[path = "../step_sealed_u_public_role_tests.rs"]
mod sealed_u_public_role_tests;

#[path = "../step_finite_cylinder.rs"]
mod finite_cylinder;
