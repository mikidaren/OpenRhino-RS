//! Certified circular cross-sections of existing analytic solids. Never fit
//! the cut or infer a halfspace from sampled source points.
use super::ops::{finish_with_splits, preserve_all, unused_prefix, BooleanOpV2, BooleanResultV2};
use crate::brep::v2::*;
use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, TAU};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const OP: &str = "boolean axial slice";

fn error() -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: OP,
        reason: "missing certified circular section topology".into(),
    }
}

fn reference(b: &BrepBodyV2, entity: TopologyId) -> TopologyRef {
    TopologyRef {
        body: b.id.clone(),
        entity,
    }
}

fn copied(b: &BrepBodyV2, entity: TopologyId) -> PreservedTopology {
    let r = reference(b, entity);
    PreservedTopology {
        from: r.clone(),
        to: r,
    }
}

#[derive(Copy, Clone)]
struct SliceBox {
    lo: [f64; 3],
    hi: [f64; 3],
    // Box's local station = stock station minus this exact offset.
    offset_z: f64,
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn cutter_extent(stock: &BrepBodyV2, cutter: &BrepBodyV2, tol: f64) -> Option<SliceBox> {
    let a = stock.placement.frame();
    let b = cutter.placement.frame();
    let axes = [a.x_axis, a.y_axis, a.normal].map(xyz);
    if axes != [b.x_axis, b.y_axis, b.normal].map(xyz) {
        return None;
    }
    let [mut lo, mut hi] = edit::certified_box_local_extents(cutter, tol).ok()?;
    let mut offset = [0.; 3];
    if a.origin != b.origin {
        // Exact relative cardinal translation; oblique objects may author
        // these box endpoints directly in the shared body-local frame.
        let orig_a = xyz(a.origin);
        let orig_b = xyz(b.origin);
        for (j, axis) in axes.iter().enumerate() {
            let k = axis.iter().position(|v| v.abs() == 1.)?;
            if axis.iter().enumerate().any(|(i, v)| i != k && *v != 0.) {
                return None;
            }
            offset[j] = section_sweep::exact_sum(orig_b[k], -orig_a[k])? * axis[k];
            lo[j] = section_sweep::exact_sum(lo[j], offset[j])?;
            hi[j] = section_sweep::exact_sum(hi[j], offset[j])?;
        }
    }
    Some(SliceBox {
        lo,
        hi,
        offset_z: offset[2],
    })
}

fn cutter_face(cutter: &BrepBodyV2, z: f64, positive: bool) -> R<&Face> {
    let axis = if positive {
        Vec3::unit_z()
    } else {
        -Vec3::unit_z()
    };
    let mut supports = cutter.faces.iter().filter(|f| match f.surface {
        Surface3D::Plane { frame } => {
            frame.origin.z == z
                && (if f.orientation == Orientation::Forward {
                    frame.normal
                } else {
                    -frame.normal
                }) == axis
        }
        _ => false,
    });
    let face = supports.next().ok_or_else(error)?;
    if supports.next().is_some() {
        return Err(error());
    }
    Ok(face)
}

fn sphere_radius(b: &BrepBodyV2) -> Option<f64> {
    let [s] = b.shells.as_slice() else {
        return None;
    };
    if s.kind != ShellKind::Outer || b.faces.len() != 2 || b.schema != BrepSchemaV2::V2 {
        return None;
    }
    let Surface3D::Sphere { frame, radius } = b.faces.first()?.surface else {
        return None;
    };
    if frame != Plane::xy() {
        return None;
    }
    let reference = primitives::create_sphere(b.id.clone(), b.placement, radius).ok()?;
    // Analytic validator alone accepts certain toleranced two-hemisphere
    // shells. Require the same exact authored surface/latitude/edge law,
    // regardless of ordering or persistent identity names.
    section_sweep::equivalent_shell(&reference, b, OP).ok()?;
    Some(radius)
}

fn north_hemisphere(
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    from_cutter: &Face,
    radius: f64,
    op: BooleanOpV2,
    tol: f64,
) -> R<BooleanResultV2> {
    let mut out = stock.clone();
    let expected_u = ParameterRange { min: 0., max: TAU };
    let expected_v = ParameterRange {
        min: 0.,
        max: FRAC_PI_2,
    };
    let upper = stock
        .faces
        .iter()
        .find(|f| f.domain.u == expected_u && f.domain.v == expected_v)
        .ok_or_else(error)?;
    let old_ring = upper.outer_loop.as_ref().ok_or_else(error)?;
    let src_ring = stock
        .loops
        .iter()
        .find(|l| &l.id == old_ring)
        .ok_or_else(error)?;
    let [keep_co] = src_ring.coedges.as_slice() else {
        return Err(error());
    };
    let master = stock
        .coedges
        .iter()
        .find(|c| &c.id == keep_co)
        .ok_or_else(error)?;
    let prefix = unused_prefix(stock, "equator-cap", &cutter.id.0);
    let cap_id = FaceId(format!("{prefix}face"));
    let cap_loop = LoopId(format!("{prefix}loop"));
    let cap_coedge = CoedgeId(format!("{prefix}use"));
    let radius_span = ParameterRange {
        min: -radius,
        max: radius,
    };

    // Keep the literal author-owned northern support, equator, anchor and
    // existing directed shell use. Only the opposite use changes owner.
    out.faces.retain(|f| f.id == upper.id);
    out.loops.retain(|l| l.id == *old_ring);
    out.coedges.retain_mut(|c| {
        if c.id != *keep_co {
            return false;
        }
        c.twin = Some(cap_coedge.clone());
        true
    });
    out.faces.push(Face {
        id: cap_id.clone(),
        surface: Surface3D::Plane { frame: Plane::xy() },
        domain: SurfaceDomain {
            u: radius_span,
            v: radius_span,
        },
        orientation: Orientation::Reversed,
        outer_loop: Some(cap_loop.clone()),
        inner_loops: vec![],
    });
    out.loops.push(Loop {
        id: cap_loop,
        coedges: vec![cap_coedge.clone()],
    });
    out.coedges.push(Coedge {
        id: cap_coedge,
        edge: master.edge.clone(),
        twin: Some(keep_co.clone()),
        orientation: Orientation::Reversed,
        pcurve: PCurve2D::Arc {
            center: [0., 0.],
            radius,
            angles: expected_u,
            reversed: true,
        },
    });
    let [shell] = out.shells.as_mut_slice() else {
        return Err(error());
    };
    shell.faces = vec![upper.id.clone(), cap_id.clone()];

    let mut preserved = vec![
        copied(stock, TopologyId::Shell(shell.id.clone())),
        copied(stock, TopologyId::Face(upper.id.clone())),
        copied(stock, TopologyId::Loop(old_ring.clone())),
        copied(stock, TopologyId::Coedge(keep_co.clone())),
        copied(stock, TopologyId::Edge(master.edge.clone())),
        PreservedTopology {
            from: reference(cutter, TopologyId::Face(from_cutter.id.clone())),
            to: reference(stock, TopologyId::Face(cap_id)),
        },
    ];
    preserved.extend(
        stock
            .vertices
            .iter()
            .map(|v| copied(stock, TopologyId::Vertex(v.id.clone()))),
    );
    let mut merged = Vec::new();
    if op == BooleanOpV2::Intersection {
        merged.push(MergedTopology {
            from: vec![
                reference(stock, TopologyId::Body(stock.id.clone())),
                reference(cutter, TopologyId::Body(cutter.id.clone())),
            ],
            into: reference(stock, TopologyId::Body(stock.id.clone())),
        });
    } else {
        preserved.push(copied(stock, TopologyId::Body(stock.id.clone())));
    }
    finish_with_splits(stock, cutter, vec![out], preserved, vec![], merged, tol)
}

/// Rule in the new circular cap and its exact rim uses as fresh output
/// topology, rather than keeping the consumed cap IDs at a changed station.
/// The other cap, sleeves, retained seam rails and aperture IDs stay owned.
fn fresh_annular_cap(
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    out: &mut BrepBodyV2,
    z: f64,
) -> R<FaceId> {
    let cap = out
        .faces
        .iter()
        .find(|f| {
            f.inner_loops.len() == 1
                && matches!(f.surface, Surface3D::Plane { frame } if frame.origin.z == z)
        })
        .ok_or_else(error)?;
    let old = cap.id.clone();
    let loops: BTreeSet<_> = cap
        .outer_loop
        .iter()
        .chain(&cap.inner_loops)
        .cloned()
        .collect();
    let cap_uses: BTreeSet<_> = out
        .loops
        .iter()
        .filter(|l| loops.contains(&l.id))
        .flat_map(|l| l.coedges.iter().cloned())
        .collect();
    let edges: BTreeSet<_> = out
        .coedges
        .iter()
        .filter(|c| cap_uses.contains(&c.id))
        .map(|c| c.edge.clone())
        .collect();
    let uses: BTreeSet<_> = out
        .coedges
        .iter()
        .filter(|c| edges.contains(&c.edge))
        .map(|c| c.id.clone())
        .collect();
    let vertices: BTreeSet<_> = out
        .edges
        .iter()
        .filter(|e| edges.contains(&e.id))
        .flat_map(|e| [e.start.clone(), e.end.clone()])
        .collect();
    if loops.len() != 2
        || cap_uses.len() != 4
        || edges.len() != 4
        || uses.len() != 8
        || vertices.len() != 4
    {
        return Err(error());
    }
    let prefix = unused_prefix(stock, "annular-cap", &cutter.id.0);
    let rename = |s: &mut String| s.insert_str(0, &prefix);
    for shell in &mut out.shells {
        for id in &mut shell.faces {
            if *id == old {
                rename(&mut id.0);
            }
        }
    }
    for face in &mut out.faces {
        if face.id == old {
            rename(&mut face.id.0);
        }
        for lid in face.outer_loop.iter_mut().chain(&mut face.inner_loops) {
            if loops.contains(lid) {
                rename(&mut lid.0);
            }
        }
    }
    for l in &mut out.loops {
        if loops.contains(&l.id) {
            rename(&mut l.id.0);
        }
        for c in &mut l.coedges {
            if uses.contains(c) {
                rename(&mut c.0);
            }
        }
    }
    for c in &mut out.coedges {
        if uses.contains(&c.id) {
            rename(&mut c.id.0);
        }
        if edges.contains(&c.edge) {
            rename(&mut c.edge.0);
        }
        if let Some(twin) = &mut c.twin {
            if uses.contains(twin) {
                rename(&mut twin.0);
            }
        }
    }
    for e in &mut out.edges {
        if edges.contains(&e.id) {
            rename(&mut e.id.0);
        }
        if vertices.contains(&e.start) {
            rename(&mut e.start.0);
        }
        if vertices.contains(&e.end) {
            rename(&mut e.end.0);
        }
    }
    for v in &mut out.vertices {
        if vertices.contains(&v.id) {
            rename(&mut v.id.0);
        }
    }
    Ok(FaceId(format!("{prefix}{}", old.0)))
}

fn tube_boolean(
    stock: &BrepBodyV2,
    cutter: &BrepBodyV2,
    op: BooleanOpV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if !super::curved_opening::seam_candidate(stock) {
        return None;
    }
    let (r, active, aperture) = super::curved_opening::tube_span(stock, tol).ok()?;
    let b = cutter_extent(stock, cutter, tol)?;
    if b.lo[0] > -r || b.lo[1] > -r || b.hi[0] < r || b.hi[1] < r {
        return None;
    }
    let interior =
        |z| active.min < z && z < active.max && !(aperture.min..=aperture.max).contains(&z);
    let (z, keep_lower, curtail_upper) = if b.lo[2] <= active.min && interior(b.hi[2]) {
        (b.hi[2], op == BooleanOpV2::Intersection, true)
    } else if b.hi[2] >= active.max && interior(b.lo[2]) {
        (b.lo[2], op == BooleanOpV2::Difference, false)
    } else {
        return None;
    };
    // A proof of this offset also binds the new disk to the actual tool
    // face. Do not attribute a coincident but unrelated parallel support.
    Some((|| {
        let local = section_sweep::exact_sum(z, -b.offset_z).ok_or_else(error)?;
        let owner = cutter_face(cutter, local, curtail_upper)?;
        let mut out = super::curved_opening::sliced_tube(stock, z, keep_lower, tol)?;
        let cap = fresh_annular_cap(stock, cutter, &mut out, z)?;
        let retained: BTreeSet<_> = preserve_all(&out)
            .into_iter()
            .map(|p| p.to.entity)
            .collect();
        let mut preserved = preserve_all(stock);
        preserved.retain(|p| {
            retained.contains(&p.from.entity)
                && (op != BooleanOpV2::Intersection
                    || !matches!(p.from.entity, TopologyId::Body(_)))
        });
        preserved.push(PreservedTopology {
            from: reference(cutter, TopologyId::Face(owner.id.clone())),
            to: reference(&out, TopologyId::Face(cap)),
        });
        let merged = if op == BooleanOpV2::Intersection {
            vec![MergedTopology {
                from: vec![
                    reference(stock, TopologyId::Body(stock.id.clone())),
                    reference(cutter, TopologyId::Body(cutter.id.clone())),
                ],
                into: reference(&out, TopologyId::Body(out.id.clone())),
            }]
        } else {
            Vec::new()
        };
        finish_with_splits(stock, cutter, vec![out], preserved, vec![], merged, tol)
    })())
}

/// Certified material intersection with the northern closed halfspace, or
/// subtraction of the southern halfspace. The tool's other five supports
/// must provably contain the relevant hemisphere; no axis-aligned envelope
/// of a merely arbitrary convex cutter can stand in for its true faces.
pub(super) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if op == BooleanOpV2::Union || left.id == right.id {
        return None;
    }
    if let Some(result) = tube_boolean(left, right, op, tol) {
        return Some(result);
    }
    if op == BooleanOpV2::Intersection {
        if let Some(result) = tube_boolean(right, left, op, tol) {
            return Some(result);
        }
    }
    let (stock, cutter, r) = if let Some(r) = sphere_radius(left) {
        (left, right, r)
    } else if op == BooleanOpV2::Intersection {
        (right, left, sphere_radius(right)?)
    } else {
        return None;
    };
    let b = cutter_extent(stock, cutter, tol)?;
    if b.lo[0] > -r || b.lo[1] > -r || b.hi[0] < r || b.hi[1] < r {
        return None;
    }
    let cut = match op {
        BooleanOpV2::Intersection if b.lo[2] == 0. && b.hi[2] >= r => {
            cutter_face(cutter, -b.offset_z, false)
        }
        BooleanOpV2::Difference if b.hi[2] == 0. && b.lo[2] <= -r => {
            cutter_face(cutter, -b.offset_z, true)
        }
        _ => return None,
    };
    Some(cut.and_then(|face| {
        validate::validate(stock, tol)?;
        north_hemisphere(stock, cutter, face, r, op, tol)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2};
    use crate::brep::v2::session::KernelSessionV2;

    fn source() -> KernelSessionV2 {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../../corpus/failures/kernel/offset-srf-sphere.json"
        ))
        .unwrap();
        let commands: Vec<Cmd> = serde_json::from_value(fixture["commands"].clone()).unwrap();
        let mut live = KernelSessionV2::new("axial-sphere").unwrap();
        for cmd in commands {
            live.execute(cmd).unwrap();
        }
        live
    }
    fn put_tool(live: &mut KernelSessionV2, max_x: i64) {
        let placement = live
            .body(&EntityIdV2("offset-sphere".into()))
            .unwrap()
            .placement;
        live.execute(Cmd::BoxBoundsMm {
            id: BodyId("box".into()),
            min_mm: [-500, -500, 0],
            max_mm: [max_x, 500, 500],
        })
        .unwrap();
        live.execute(Cmd::SetPlacement {
            entity: EntityIdV2("box".into()),
            placement,
        })
        .unwrap();
    }

    #[test]
    fn oblique_offset_sphere_equator_halfspace_keeps_analytic_material_and_history() {
        let mut live = source();
        put_tool(&mut live, 500);
        let id = EntityIdV2("offset-sphere".into());
        let source = live.body(&id).unwrap().clone();
        let before = live.export_checkpoint_json().unwrap();
        let revision = live.revision();
        let cut = Cmd::Boolean {
            left: source.id.clone(),
            right: BodyId("box".into()),
            operation: BooleanOpV2::Intersection,
        };
        let KernelOutputV2::Preview { lease, .. } = live
            .execute(Cmd::Preview {
                owner: "sphere-equator-halfspace".into(),
                base_revision: revision,
                edit: Box::new(cut),
            })
            .unwrap()
            .output
        else {
            panic!("expected native Boolean preview");
        };
        assert_eq!(live.export_checkpoint_json().unwrap(), before);
        let body = live
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        assert_eq!(body.id, source.id);
        assert_eq!(body.placement, source.placement);
        assert_eq!(body.edges, source.edges);
        assert_eq!(body.vertices, source.vertices);
        let upper = source.faces.iter().find(|f| f.domain.v.min == 0.).unwrap();
        assert!(body.faces.contains(upper));
        assert_eq!(body.faces.len(), 2);
        assert!(body
            .faces
            .iter()
            .any(|f| matches!(f.surface, Surface3D::Plane{frame} if frame == Plane::xy())));
        validate::validate(&body, 1e-9).unwrap();
        let m = measure::measure(&body).unwrap();
        let r = 0.25_f64;
        assert!((m.volume - 2. * std::f64::consts::PI * r.powi(3) / 3.).abs() < 1e-13);
        assert!((m.area - 3. * std::f64::consts::PI * r.powi(2)).abs() < 1e-13);
        assert!(m.centroid.distance(Vec3::new(0.192, -0.69725, 12.40567)) < 1e-12);
        let display = tessellate::tessellate(&body, 0.001).unwrap();
        assert!(body
            .faces
            .iter()
            .all(|f| display.triangle_face_ids.contains(&f.id)));
        assert!(display
            .edge_segment_ids
            .iter()
            .all(|e| *e == body.edges[0].id));
        assert_eq!(
            live.execute(Cmd::CommitPreview { lease }).unwrap().revision,
            revision + 1
        );
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "sphere-slice-cold",
            &live.export_checkpoint_json().unwrap(),
        )
        .unwrap();
        assert_eq!(cold.body(&id).unwrap(), &body);
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &source);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &body);

        let mut clipped = self::source();
        put_tool(&mut clipped, 125);
        let a = clipped.body(&id).unwrap();
        let b = clipped.body(&EntityIdV2("box".into())).unwrap();
        // This adjacent case cuts a second real surface; it must not be
        // falsely promoted to the one-circle whole hemisphere constructor.
        assert!(try_boolean(a, b, BooleanOpV2::Intersection, 1e-9).is_none());
    }
    #[test]
    fn opened_tube_axial_cuts_keep_circle_masters_and_untrimmed_support() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../../corpus/failures/kernel/tube-radial-opening-across-authored-seam.json"
        ))
        .unwrap();
        for (op, expected, center, kept_v) in [
            (
                BooleanOpV2::Intersection,
                (28.274333882308138, 113.09733552923255),
                Vec3::new(0., 0., 0.5),
                ParameterRange {
                    min: 0.,
                    max: 0.125,
                },
            ),
            (
                BooleanOpV2::Difference,
                (186.67033717615698, 443.5143421169302),
                Vec3::new(
                    -0.2673823551190771,
                    -0.016733190879972937,
                    4.530133336046272,
                ),
                ParameterRange {
                    min: 0.125,
                    max: 1.,
                },
            ),
        ] {
            let mut live = KernelSessionV2::new("axis-window-tube").unwrap();
            let commands: Vec<Cmd> = serde_json::from_value(fixture["commands"].clone()).unwrap();
            for cmd in commands {
                live.execute(cmd).unwrap();
            }
            live.execute(Cmd::BoxBoundsMm {
                id: BodyId("box".into()),
                min_mm: [-6000, -6000, -1000],
                max_mm: [6000, 6000, 1000],
            })
            .unwrap();
            let id = EntityIdV2("stock".into());
            let original = live.body(&id).unwrap().clone();
            let before = live.export_checkpoint_json().unwrap();
            let revision = live.revision();
            let boolean = Cmd::Boolean {
                left: original.id.clone(),
                right: BodyId("box".into()),
                operation: op,
            };
            let KernelOutputV2::Preview { lease, .. } = live
                .execute(Cmd::Preview {
                    owner: "true-axis-section".into(),
                    base_revision: revision,
                    edit: Box::new(boolean),
                })
                .unwrap()
                .output
            else {
                panic!("missing native preview");
            };
            assert_eq!(live.export_checkpoint_json().unwrap(), before);
            let body = live
                .preview_entity(&lease, &id)
                .unwrap()
                .unwrap()
                .body()
                .unwrap()
                .clone();
            assert_eq!(body.placement, original.placement);
            validate::validate(&body, 1e-9).unwrap();
            let c = body.vertices.len() as isize - body.edges.len() as isize
                + body
                    .faces
                    .iter()
                    .map(|f| 1 - f.inner_loops.len() as isize)
                    .sum::<isize>();
            assert_eq!(c, if op == BooleanOpV2::Difference { -2 } else { 0 });
            for wall in body
                .faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            {
                let old = original.faces.iter().find(|f| f.id == wall.id).unwrap();
                assert_eq!(wall.surface, old.surface);
                assert_eq!(wall.domain.v, kept_v);
            }
            let cap = body
                .faces
                .iter()
                .find(|f| matches!(f.surface, Surface3D::Plane { frame } if frame.origin.z == 1.))
                .unwrap();
            assert_eq!(cap.inner_loops.len(), 1);
            assert!(!original.faces.iter().any(|f| f.id == cap.id));
            let m = measure::measure(&body).unwrap();
            assert!((m.volume - expected.0).abs() < 1e-10);
            assert!((m.area - expected.1).abs() < 1e-10);
            assert!(m.centroid.distance(center) < 1e-11);
            let reveal = |f: &&Face| f.id.0.starts_with("radial-cut/reveal");
            if op == BooleanOpV2::Difference {
                assert!(original
                    .faces
                    .iter()
                    .filter(reveal)
                    .all(|f| body.faces.contains(f)));
                assert!(original
                    .edges
                    .iter()
                    .filter(|e| e.id.0.starts_with("radial-cut/"))
                    .all(|e| body.edges.contains(e)));
            } else {
                assert!(body.faces.iter().all(|f| !reveal(&f)));
            }
            let display = tessellate::tessellate(&body, 0.004).unwrap();
            assert!(body
                .faces
                .iter()
                .all(|f| display.triangle_face_ids.contains(&f.id)));
            assert!(body
                .edges
                .iter()
                .all(|e| display.edge_segment_ids.contains(&e.id)));
            assert_eq!(
                live.execute(Cmd::CommitPreview { lease }).unwrap().revision,
                revision + 1
            );
            let after = live.export_checkpoint_json().unwrap();
            let mut cold =
                KernelSessionV2::import_checkpoint_json("axis-window-cold", &after).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &body);
            cold.execute(Cmd::Undo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &original);
            cold.execute(Cmd::Redo {}).unwrap();
            assert_eq!(cold.body(&id).unwrap(), &body);
        }
    }
}
