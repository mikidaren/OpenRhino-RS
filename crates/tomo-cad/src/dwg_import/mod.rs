//! Pure-Rust native whole-file `.dwg` importer (R2000–R2026).
//!
//! Unpacks standard DWG containers per the public Open Design Specification,
//! decodes layers, blocks, inserts/minserts, dimensions, lines, polylines, arcs,
//! circles, ellipses, splines, points, 3dfaces, solids/traces, text/mtext/attrib,
//! hatches, and groups, and skips unknown/proxy objects with non-fatal warnings.

mod bits;
mod container;
mod lz;
mod objects;
mod sections;

mod evidence;
mod reference;
pub use evidence::{query_dwg_source_evidence, DwgEvidenceKind, DwgEvidencePage};
#[cfg(test)]
mod tests;
pub use reference::*;

use std::collections::HashMap;

use crate::model::{CadBlock, CadBounds, CadDocument, CadEntity, CadError};

fn transform_pt(p: [f64; 3], m: &[[f64; 4]; 3]) -> [f64; 3] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

fn mul_affine(a: &[[f64; 4]; 3], b: &[[f64; 4]; 3]) -> [[f64; 4]; 3] {
    let mut out = [[0.0; 4]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
        out[r][3] = a[r][0] * b[0][3] + a[r][1] * b[1][3] + a[r][2] * b[2][3] + a[r][3];
    }
    out
}

const IDENTITY_AFFINE: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

fn expand_entity_bounds(
    bounds: &mut CadBounds,
    entity: &CadEntity,
    blocks: &HashMap<String, CadBlock>,
    mat: &[[f64; 4]; 3],
    depth: usize,
) {
    let mut push = |p: [f64; 3]| {
        let t = transform_pt(p, mat);
        if t.iter().all(|v| v.is_finite()) {
            bounds.expand(t);
        }
    };
    match entity {
        CadEntity::Line { start, end, .. } => {
            push(*start);
            push(*end);
        }
        CadEntity::Polyline { points, .. } => {
            for p in points {
                push(*p);
            }
        }
        CadEntity::Circle { center, radius, .. } => {
            push([center[0] - radius, center[1] - radius, center[2]]);
            push([center[0] + radius, center[1] + radius, center[2]]);
        }
        CadEntity::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            // Expand using the actual arc endpoints and any cardinal angle within the CCW sweep,
            // NOT center ± radius (nearly-straight road arcs can have 1,000 km radii!).
            let a0 = start_deg.to_radians();
            let mut sweep = (end_deg - start_deg).to_radians();
            while sweep <= 0.0 {
                sweep += std::f64::consts::TAU;
            }
            if sweep >= std::f64::consts::TAU {
                push([center[0] - radius, center[1] - radius, center[2]]);
                push([center[0] + radius, center[1] + radius, center[2]]);
            } else {
                let mut emit_angle = |a: f64| {
                    push([
                        center[0] + radius * a.cos(),
                        center[1] + radius * a.sin(),
                        center[2],
                    ]);
                };
                emit_angle(a0);
                emit_angle(a0 + sweep);
                for q in 0..4 {
                    let cardinal = (q as f64) * std::f64::consts::FRAC_PI_2;
                    let mut delta = (cardinal - a0).rem_euclid(std::f64::consts::TAU);
                    if delta > 0.0 && delta < sweep {
                        emit_angle(cardinal);
                    } else if delta == 0.0 {
                        delta = 0.0;
                        let _ = delta;
                    }
                }
            }
        }
        CadEntity::Ellipse {
            center, major_axis, ..
        } => {
            let r = (major_axis[0] * major_axis[0]
                + major_axis[1] * major_axis[1]
                + major_axis[2] * major_axis[2])
                .sqrt();
            push([center[0] - r, center[1] - r, center[2] - r]);
            push([center[0] + r, center[1] + r, center[2] + r]);
        }
        CadEntity::Spline {
            control_points,
            fit_points,
            ..
        } => {
            for p in control_points.iter().chain(fit_points.iter()) {
                push(*p);
            }
        }
        CadEntity::Point { position, .. } | CadEntity::Text { position, .. } => {
            push(*position);
        }
        CadEntity::Face3D { vertices, .. } => {
            for v in vertices {
                push(*v);
            }
        }
        CadEntity::Insert {
            block_name,
            insertion,
            scale,
            rotation_deg,
            ..
        } => {
            if depth >= 16 {
                return;
            }
            let Some(blk) = blocks.get(block_name) else {
                return;
            };
            let (s, c) = rotation_deg.to_radians().sin_cos();
            let [sx, sy, sz] = *scale;
            let [bx, by, bz] = blk.base_point;
            let local = [
                [
                    c * sx,
                    -s * sy,
                    0.0,
                    insertion[0] - (c * sx * bx - s * sy * by),
                ],
                [
                    s * sx,
                    c * sy,
                    0.0,
                    insertion[1] - (s * sx * bx + c * sy * by),
                ],
                [0.0, 0.0, sz, insertion[2] - sz * bz],
            ];
            let next_mat = mul_affine(mat, &local);
            for child in &blk.entities {
                expand_entity_bounds(bounds, child, blocks, &next_mat, depth + 1);
            }
        }
        CadEntity::Hatch { loops, .. } => {
            for loop_pts in loops {
                for p in loop_pts {
                    push(*p);
                }
            }
        }
    }
}

/// Parse a binary `.dwg` file directly into a shared [`CadDocument`].
pub fn parse_dwg_bytes(bytes: &[u8]) -> Result<CadDocument, CadError> {
    parse_dwg_internal(bytes, false).map(|(document, _, _)| document)
}
fn parse_dwg_internal(
    bytes: &[u8],
    collect_source_curves: bool,
) -> Result<(CadDocument, Vec<DwgSourceCurveRow>, evidence::SourceGraph), CadError> {
    if bytes.len() < 6 {
        return Err(CadError::InvalidDxf("truncated DWG file".into()));
    }
    let unpacked = container::unpack_dwg(bytes).map_err(CadError::InvalidDxf)?;
    let classes =
        sections::parse_classes(unpacked.release, unpacked.maint_version, &unpacked.classes, unpacked.codepage);
    let header_info = sections::parse_header(
        unpacked.release,
        unpacked.maint_version,
        &unpacked.header,
        &unpacked.template,
        unpacked.codepage,
    );
    let (handle_rows, mut handle_warnings) =
        sections::parse_handles(&unpacked.handles, unpacked.objects.len());

    let decoded = objects::decode_all_objects(
        unpacked.release,
        &classes,
        &handle_rows,
        &unpacked.objects,
        collect_source_curves,
        unpacked.codepage,
    );

    let mut bounds = CadBounds::default();
    for e in &decoded.entities {
        expand_entity_bounds(&mut bounds, e, &decoded.blocks, &IDENTITY_AFFINE, 0);
    }

    let mut warnings = unpacked.warnings;
    warnings.append(&mut handle_warnings);
    warnings.extend(decoded.warnings);

    Ok((
        CadDocument {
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
            dim_scale_factor: header_info.dim_scale_factor,
            dim_post: header_info.dim_post,
            measurement: header_info.measurement,
        },
        decoded.source_curves,
        {
            let mut evidence = decoded.evidence;
            evidence.header_insunits_code = header_info.insunits_code;
            evidence
        },
    ))
}
