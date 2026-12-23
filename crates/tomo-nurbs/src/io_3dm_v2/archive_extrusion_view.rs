//! Read-only archive-local source parameters for one narrow native Extrusion.
use super::*;
use crate::brep::v2::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};

/// Literal archive fields plus a checked single XY profile. No frame is
/// inferred, no path fraction or parameter applied, no world placement,
/// topology, closed-body certificate, mesh, or import capability is returned.
pub struct ArchiveLocal3dmExtrusionView {
    pub object_id: [u8; 16],
    pub layer_index: i32,
    pub layer_id: [u8; 16],
    pub unit_system: u32,
    pub source_settings_unrepresented: usize,
    pub profile_points_xy: Vec<[f64; 2]>,
    pub profile_parameters: Vec<f64>,
    pub path_line_endpoints: [[f64; 3]; 2],
    pub path_fraction: [f64; 2],
    pub path_domain: [f64; 2],
    pub up: [f64; 3],
    pub transposed: bool,
    pub capped_start: bool,
    pub capped_end: bool,
}

impl Native3dmLocalReference {
    /// Distinct from the general Line/Polyline/Surface views and strict import.
    /// Only Extrusion 1.3, one simple 2D Polyline 1.0 profile, double cap,
    /// no miter, no nested profile extension and empty mesh cache.
    pub fn peek_archive_local_extrusion(
        &self,
        object_id: [u8; 16],
    ) -> R<ArchiveLocal3dmExtrusionView> {
        const EXTRUSION: [u8; 16] = [
            0x75, 0x31, 0xf5, 0x36, 0xb8, 0x72, 0x47, 0x4d, 0xbf, 0x1f, 0xb4, 0xe6, 0xfc, 0x24,
            0xf4, 0xb9,
        ];
        let (unit_system, source_settings_unrepresented) =
            self.archive_local_units_and_settings()?;
        let (layer_index, kind, id, data) = self.selected_archive_class(object_id)?;
        if id != EXTRUSION || kind != 1073741824 {
            return Err(unsupported(
                "archive-local raw Extrusion view requires Extrusion class",
            ));
        }
        let layer_id = *self
            .layer_ids
            .get(&layer_index)
            .ok_or_else(|| bad("archive-local raw Extrusion selected layer is missing"))?;
        let mut profile = metadata_inventory::ExtrusionProfile::default();
        let raw = metadata_inventory::decode_archive_extrusion(data, Some(&mut profile))?;
        verify_raw_profile(&profile.points)?;
        verify_raw_path(&raw)?;
        Ok(ArchiveLocal3dmExtrusionView {
            object_id,
            layer_index,
            layer_id,
            unit_system,
            source_settings_unrepresented,
            profile_points_xy: profile.points,
            profile_parameters: profile.parameters,
            path_line_endpoints: raw.path,
            path_fraction: raw.path_fraction,
            path_domain: raw.path_domain,
            up: raw.up,
            transposed: raw.transposed,
            capped_start: true,
            capped_end: true,
        })
    }
}

fn verify_raw_profile(points: &[[f64; 2]]) -> R<()> {
    // Raw archive units. Range/tolerance bounds reject uncertain contact and
    // degenerate rings. They do not snap endpoints or alter the source view.
    if !(4..=257).contains(&points.len())
        || points.first() != points.last()
        || points
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1.0e6)
    {
        return Err(unsupported(
            "archive-local extrusion profile outside bounded range",
        ));
    }
    let distinct: BTreeSet<_> = points[..points.len() - 1]
        .iter()
        .map(|p| p.map(|x| if x == 0. { 0 } else { x.to_bits() }))
        .collect();
    if distinct.len() != points.len() - 1 {
        return Err(unsupported(
            "archive-local extrusion profile repeats a vertex",
        ));
    }
    validate_profile_rings(
        &PlanarProfile {
            frame: tomo_geom::Plane::xy(),
            holes: vec![],
            outer: points
                .windows(2)
                .map(|w| ProfileSegment::Line {
                    start: w[0],
                    end: w[1],
                })
                .collect(),
        },
        1.0e-7,
    )
}

fn verify_raw_path(raw: &metadata_inventory::ExtrusionCarrier) -> R<()> {
    // Bound checks only. Computing a length/tangent witness here does not
    // substitute a synthesized frame for the authored path and up.
    if raw.path.iter().flatten().any(|v| v.abs() > 1.0e6) || raw.up.iter().any(|v| v.abs() > 2.0) {
        return Err(unsupported(
            "archive-local extrusion path outside bounded range",
        ));
    }
    let vector = |[x, y, z]: [f64; 3]| Vec3::new(x, y, z);
    let displacement = vector(raw.path[1]) - vector(raw.path[0]);
    let length = displacement.length();
    let up = vector(raw.up);
    if length * (raw.path_fraction[1] - raw.path_fraction[0]) <= 1.0e-7
        || up.cross(displacement).length() <= 1.0e-7 * length
    {
        return Err(unsupported(
            "degenerate archive-local extrusion path or up direction",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_local_extrusion_view_certifies_profile_and_rejects_degenerate_path() {
        let a = [0., 0.];
        let b = [2., 0.];
        let c = [2., 1.];
        let d = [0., 1.];
        assert!(verify_raw_profile(&[a, b, c, d, a]).is_ok());
        assert!(verify_raw_profile(&[a, c, b, d, a]).is_err()); // bow-tie
        assert!(verify_raw_profile(&[a, b, [1., 0.], a]).is_err()); // collapsed/overlapping
        assert!(verify_raw_profile(&[a, b, c, d, b, a]).is_err()); // repeated interior
        assert!(verify_raw_profile(&[a, b, c, d]).is_err()); // not closed
        let mut raw = metadata_inventory::ExtrusionCarrier {
            path: [[0., 0., 0.], [0., 0., 3.]],
            path_fraction: [0., 1.],
            up: [0., 1., 0.],
            path_domain: [0., 3.],
            transposed: false,
        };
        assert!(verify_raw_path(&raw).is_ok());
        raw.up = [0., 0., 1.];
        assert!(verify_raw_path(&raw).is_err());
        raw.up = [0., 1., 0.];
        raw.path_fraction = [0., 1.0e-9];
        assert!(verify_raw_path(&raw).is_err());
    }

    #[test]
    #[ignore = "requires independently authored public V7/V8 Extrusion fixtures"]
    fn independently_authored_v7_v8_raw_extrusion_keeps_profiles_path_and_context() {
        let base = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR")
                .expect("source fixture directory"),
        );
        let cardinal = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_CARDINAL_X_EXTRUSION_DIR")
                .expect("cardinal fixture directory"),
        );
        for v in [7, 8] {
            for (fixture, alpha, omega, height, unit, up) in [
                (
                    base.join(format!("Extrusion-v{v}-geometry.3dm")),
                    [0., 0., 0.],
                    [0., 0., 3.],
                    3.,
                    4,
                    [0., 1., 0.],
                ),
                (
                    base.join(format!("Extrusion-v{v}-attributes.3dm")),
                    [0., 0., 0.],
                    [0., 0., 3.],
                    3.,
                    4,
                    [0., 1., 0.],
                ),
                (
                    cardinal.join(format!("cardinal-x-v{v}.3dm")),
                    [5., 7., 11.],
                    [9., 7., 11.],
                    4.,
                    2,
                    [0., 0., 1.],
                ),
            ] {
                let source = std::fs::read(fixture).unwrap();
                let reference = open_native_3dm_local_reference(source.clone()).unwrap();
                let (selected, _) = reference.standard_text_owner_counts().next().unwrap();
                let view = reference.peek_archive_local_extrusion(selected.id).unwrap();
                assert_eq!(view.object_id, selected.id);
                assert_eq!(view.layer_index, 0);
                assert_ne!(view.layer_id, [0; 16]);
                assert_eq!(view.unit_system, unit);
                assert!(view.source_settings_unrepresented > 0);
                assert_eq!(
                    view.profile_points_xy,
                    [[0., 0.], [2., 0.], [2., 1.], [0., 1.], [0., 0.]]
                );
                assert_eq!(view.profile_parameters, [0., 1., 2., 3., 4.]);
                assert_eq!(view.path_line_endpoints, [alpha, omega]);
                assert_eq!(view.path_fraction, [0., 1.]);
                assert_eq!(view.path_domain, [0., height]);
                assert_eq!(view.up, up);
                assert!(!view.transposed);
                assert!(view.capped_start && view.capped_end);
                assert!(reference.peek_archive_local_geometry(selected.id).is_err());
                assert!(reference.into_original_archive() == source);
                assert!(prepare_native_3dm_document(&source).is_err());
            }
            let non_extrusion =
                std::fs::read(base.join(format!("NurbsSurface-v{v}-geometry.3dm"))).unwrap();
            let reference = open_native_3dm_local_reference(non_extrusion).unwrap();
            let (owner, _) = reference.standard_text_owner_counts().next().unwrap();
            assert!(reference.peek_archive_local_extrusion(owner.id).is_err());
        }
    }
}
