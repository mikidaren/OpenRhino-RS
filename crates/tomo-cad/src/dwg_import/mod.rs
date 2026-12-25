//! Pure-Rust native whole-file `.dwg` importer (R2000–R2026).
//!
//! Unpacks standard DWG containers per the public Open Design Specification,
//! decodes layers, blocks, inserts/minserts, lines, polylines, arcs, circles,
//! ellipses, splines, points, 3dfaces, solids, text/mtext/attrib, hatches, and
//! groups, and skips unknown/proxy objects with non-fatal warnings.

mod bits;
mod container;
mod lz;
mod objects;
mod sections;

#[cfg(test)]
mod tests;

use crate::model::{CadBounds, CadDocument, CadEntity, CadError};

fn expand_bounds(bounds: &mut CadBounds, entity: &CadEntity) {
    match entity {
        CadEntity::Line { start, end, .. } => {
            bounds.expand(*start);
            bounds.expand(*end);
        }
        CadEntity::Polyline { points, .. } => {
            for p in points {
                bounds.expand(*p);
            }
        }
        CadEntity::Circle { center, radius, .. } | CadEntity::Arc { center, radius, .. } => {
            bounds.expand([center[0] - radius, center[1] - radius, center[2]]);
            bounds.expand([center[0] + radius, center[1] + radius, center[2]]);
        }
        CadEntity::Ellipse {
            center, major_axis, ..
        } => {
            let r = (major_axis[0] * major_axis[0]
                + major_axis[1] * major_axis[1]
                + major_axis[2] * major_axis[2])
                .sqrt();
            bounds.expand([center[0] - r, center[1] - r, center[2] - r]);
            bounds.expand([center[0] + r, center[1] + r, center[2] + r]);
        }
        CadEntity::Spline {
            control_points,
            fit_points,
            ..
        } => {
            for p in control_points.iter().chain(fit_points.iter()) {
                bounds.expand(*p);
            }
        }
        CadEntity::Point { position, .. } | CadEntity::Text { position, .. } => {
            bounds.expand(*position);
        }
        CadEntity::Face3D { vertices, .. } => {
            for v in vertices {
                bounds.expand(*v);
            }
        }
        CadEntity::Insert { insertion, .. } => {
            bounds.expand(*insertion);
        }
        CadEntity::Hatch { loops, .. } => {
            for loop_pts in loops {
                for p in loop_pts {
                    bounds.expand(*p);
                }
            }
        }
    }
}

/// Parse a binary `.dwg` file directly into a shared [`CadDocument`].
pub fn parse_dwg_bytes(bytes: &[u8]) -> Result<CadDocument, CadError> {
    if bytes.len() < 6 {
        return Err(CadError::InvalidDxf("truncated DWG file".into()));
    }
    let unpacked = container::unpack_dwg(bytes).map_err(CadError::InvalidDxf)?;
    let classes = sections::parse_classes(unpacked.release, &unpacked.classes);
    let header_info = sections::parse_header(&unpacked.header);
    let (handle_rows, mut handle_warnings) =
        sections::parse_handles(&unpacked.handles, unpacked.objects.len());

    let decoded = objects::decode_all_objects(
        unpacked.release,
        &classes,
        &handle_rows,
        &unpacked.objects,
    );

    let mut bounds = CadBounds::default();
    for e in &decoded.entities {
        expand_bounds(&mut bounds, e);
    }

    let mut warnings = unpacked.warnings;
    warnings.append(&mut handle_warnings);
    warnings.extend(decoded.warnings);

    Ok(CadDocument {
        acad_version: unpacked.version_code.to_string(),
        units: header_info.units,
        layers: decoded.layers,
        blocks: decoded.blocks,
        entities: decoded.entities,
        bounds,
        warnings,
        annotations: Vec::new(),
        groups: decoded.groups,
        codepage: unpacked.codepage,
    })
}
