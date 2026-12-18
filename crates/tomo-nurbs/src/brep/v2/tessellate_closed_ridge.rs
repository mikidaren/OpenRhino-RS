//! Bounded closed ridge: one canonical packed chain per EdgeId.
//! Roof triangles and exact planar complements consume the same chains.
use super::*;
use crate::brep::v2::validate::BoundedRationalClosedRidgeProof;
use crate::brep::v2::validate::ClosedRidgeProof;

type Packed = [f32; 3];

fn stable_packed(p: Vec3, t: f64) -> Result<Packed, BrepV2Error> {
    Ok(packed(p, t)?.map(|x| if x == 0. { 0. } else { x }))
}

fn uses<'a>(b: &'a BrepBodyV2, f: &Face) -> Result<Vec<&'a Coedge>, BrepV2Error> {
    let ring = b
        .loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
        .ok_or_else(|| deg("closed ridge face has no owned rim"))?;
    ring.coedges
        .iter()
        .map(|id| {
            b.coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| deg("closed ridge coedge missing"))
        })
        .collect()
}

fn edge_index(b: &BrepBodyV2, id: &EdgeId) -> Result<usize, BrepV2Error> {
    b.edges
        .iter()
        .position(|e| &e.id == id)
        .ok_or_else(|| deg("closed ridge edge missing"))
}

fn line_samples(e: &Edge, grid: &[f64], t: f64) -> Result<Vec<Packed>, BrepV2Error> {
    let Curve3D::Line { start, end } = e.curve else {
        return Err(deg("closed ridge eave is not a certified line"));
    };
    grid.iter()
        .map(|&u| {
            stable_packed(
                if u == 0. {
                    start
                } else if u == 1. {
                    end
                } else {
                    start.lerp(end, u)
                },
                t,
            )
        })
        .collect()
}

fn budget(u: usize, v_sum: usize) -> Result<(), BrepV2Error> {
    // Three U chains (ridge once + two straight eaves); four V chains
    // (two per panel); four bottom edges and four posts exactly one segment.
    let wires = u
        .checked_mul(3)
        .zip(v_sum.checked_mul(2))
        .and_then(|(u, v)| u.checked_add(v))
        .and_then(|n| n.checked_add(8));
    let roof = u.checked_mul(v_sum).and_then(|n| n.checked_mul(2));
    // Each planar fan has one triangle per own boundary segment. All eaves
    // have one planar owner; floor edges and posts have two planar owners.
    let planar = u
        .checked_add(v_sum)
        .and_then(|n| n.checked_mul(2))
        .and_then(|n| n.checked_add(16));
    let tris = roof.zip(planar).and_then(|(a, b)| a.checked_add(b));
    if wires.is_none_or(|n| n > MAX_SEGMENTS) || tris.is_none_or(|n| n > MAX_TRIANGLES) {
        return Err(deg("closed ridge combined draw or wire budget exceeded"));
    }
    Ok(())
}

fn append(mesh: &mut TriMesh, ids: &mut Vec<FaceId>, part: TriMesh, id: &FaceId) {
    let base = mesh.positions.len() as u32;
    ids.extend(std::iter::repeat_n(id.clone(), part.triangle_count()));
    mesh.positions.extend(part.positions);
    mesh.normals.extend(part.normals);
    mesh.indices
        .extend(part.indices.into_iter().map(|i| i + base));
}

fn stitch_roof_boundary(
    body: &BrepBodyV2,
    proof: &ClosedRidgeProof,
    f: &Face,
    part: &mut TriMesh,
    samples: &mut [Option<Vec<Packed>>],
    u: &[f64],
    v: &[f64],
    t: f64,
) -> Result<(), BrepV2Error> {
    let nv = v.len();
    for c in uses(body, f)? {
        let ei = edge_index(body, &c.edge)?;
        let PCurve2D::Line { start, end, .. } = c.pcurve else {
            return Err(deg(
                "closed ridge boundary is not a natural line in the chart",
            ));
        };
        let (grid, stride, offset, ascending) = if start[1] == end[1] {
            let row = if start[1] == f.domain.v.min {
                0
            } else {
                nv - 1
            };
            (u, nv, row, start[0] < end[0])
        } else {
            let col = if start[0] == f.domain.u.min {
                0
            } else {
                u.len() - 1
            };
            (v, 1, col * nv, start[1] < end[1])
        };
        // Mesh row indices ascend in the UV chart regardless of face winding.
        let flip = ascending != (c.orientation == Orientation::Forward);
        if ei != proof.ridge_edge {
            if !proof.eaves.contains(&ei) || samples[ei].is_some() {
                return Err(deg("unexpected or duplicate closed ridge eave owner"));
            }
            let ascending_chain = if flip {
                // Reflect the actual authored parameter values, not their
                // array indices: the subdivision may round asymmetrically.
                let reverse = grid.iter().rev().map(|&q| 1. - q).collect::<Vec<_>>();
                line_samples(&body.edges[ei], &reverse, t)?
            } else {
                line_samples(&body.edges[ei], grid, t)?
            };
            samples[ei] = Some(ascending_chain);
        }
        let chain = samples[ei]
            .as_ref()
            .ok_or_else(|| deg("closed ridge master samples missing"))?;
        if chain.len() != grid.len() {
            return Err(deg(
                "closed ridge sample count does not match its natural side",
            ));
        }
        for i in 0..grid.len() {
            let k = if flip { grid.len() - 1 - i } else { i };
            let source = &mut part.positions[i * stride + offset];
            let common = chain[k];
            // Only a proven exact line or the proven master is snapped to
            // its identical analytic point. Do not warp an unproven patch.
            let gap = Vec3::from_f32(*source).distance(Vec3::from_f32(common));
            if !gap.is_finite() || gap > t * 0.5 {
                return Err(deg(
                    "closed ridge boundary differs from its certified master sample",
                ));
            }
            *source = common;
        }
    }
    Ok(())
}

fn planar_fan(
    b: &BrepBodyV2,
    f: &Face,
    center: Vec3,
    samples: &[Option<Vec<Packed>>],
    t: f64,
) -> Result<TriMesh, BrepV2Error> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(deg("certified ridge complement is not planar"));
    };
    // The certificate proves an axis-aligned rectangular convex region;
    // this affine face-center fan keeps every actual oriented boundary
    // segment, including collinear seam vertices, without moving a point.
    let mut points = Vec::new();
    let mut tail: Option<Packed> = None;
    for c in uses(b, f)? {
        let e = edge_index(b, &c.edge)?;
        let chain = samples[e]
            .as_ref()
            .ok_or_else(|| deg("closed ridge wall samples missing"))?;
        if chain.len() < 2 {
            return Err(deg("closed ridge trim chain collapsed"));
        }
        let forward = c.orientation == Orientation::Forward;
        let at = |i| chain[if forward { i } else { chain.len() - 1 - i }];
        if tail.is_some_and(|p| p != at(0)) {
            return Err(deg("closed ridge packed planar perimeter has a gap"));
        }
        for i in 0..chain.len() - 1 {
            points.push(at(i));
        }
        tail = Some(at(chain.len() - 1));
    }
    if points.len() < 4 || tail.as_ref() != points.first() {
        return Err(deg("closed ridge planar perimeter does not close"));
    }
    let n = points.len();
    let normal = if f.orientation == Orientation::Forward {
        frame.normal
    } else {
        -frame.normal
    };
    let mut part = display_mesh(&b.id);
    part.positions = points;
    part.positions.push(stable_packed(center, t)?);
    part.normals.resize(n + 1, normal.to_f32());
    for i in 0..n {
        part.indices
            .extend([n as u32, i as u32, ((i + 1) % n) as u32]);
    }
    check_draw_triangles(&part)?;
    Ok(part)
}

enum DisplayProof {
    Unit(ClosedRidgeProof),
    Weighted(BoundedRationalClosedRidgeProof),
}

pub(super) fn display(
    b: &BrepBodyV2,
    t: f64,
    proof: ClosedRidgeProof,
) -> Result<BodyDisplay, BrepV2Error> {
    display_proved(b, t, DisplayProof::Unit(proof))
}

// The dispatch receives this receipt from the same borrowed native body.
pub(super) fn display_weighted(
    b: &BrepBodyV2,
    t: f64,
    proof: BoundedRationalClosedRidgeProof,
) -> Result<BodyDisplay, BrepV2Error> {
    display_proved(b, t, DisplayProof::Weighted(proof))
}

fn display_proved(b: &BrepBodyV2, t: f64, mode: DisplayProof) -> Result<BodyDisplay, BrepV2Error> {
    let proof = match &mode {
        DisplayProof::Unit(proof) => *proof,
        DisplayProof::Weighted(proof) => *proof.geometry(),
    };
    let roof = [&b.faces[proof.south_face], &b.faces[proof.north_face]];
    let plan = |f: &Face| {
        let Surface3D::NurbsSurface { surface } = &f.surface else {
            return Err(deg("closed ridge roof support missing"));
        };
        spline_grid_plan(surface, t * 0.875)
    };
    let plans = match &mode {
        DisplayProof::Unit(_) => [plan(roof[0])?, plan(roof[1])?],
        DisplayProof::Weighted(proof) => {
            let (u, v) = closed_ridge_weighted_sampling::common_grids(proof, t)?;
            let plan = |f: &Face| {
                let Surface3D::NurbsSurface { surface } = &f.surface else {
                    return Err(deg("weighted closed ridge roof support missing"));
                };
                // The typed proof already has actual normalized knots.
                // Retain the original weights and local control positions.
                // The analytic interval audit checks the final packed values.
                Ok((surface.clone(), Vec3::zero(), u.clone(), v.clone()))
            };
            [plan(roof[0])?, plan(roof[1])?]
        }
    };
    // Both panels have the same one clamped U span. Using the larger count
    // preserves each plan's chord step bound; do not generalize this to
    // different or multispan knot grids by comparing lengths.
    let common = if plans[0].2.len() >= plans[1].2.len() {
        &plans[0].2
    } else {
        &plans[1].2
    };
    budget(
        common.len() - 1,
        (plans[0].3.len() - 1) + (plans[1].3.len() - 1),
    )?;
    if matches!(&mode, DisplayProof::Unit(_)) {
        // For the unit graph, the only nonzero second derivatives are
        // |S_uu| <= 4*rise and |S_uv| <= 2*rise. The barycentric Taylor
        // remainder is bounded by rise*(3*du^2 + dv^2), outward rounded.
        let max_step = |grid: &[f64]| {
            grid.windows(2)
                .map(|pair| (pair[1] - pair[0]).next_up())
                .fold(0., f64::max)
        };
        let du = max_step(common);
        let rise = (proof.ridge_middle_control_z - proof.eave_z).next_up();
        for (_, _, _, v) in &plans {
            let dv = max_step(v);
            let u_term = (3. * (du * du).next_up()).next_up();
            let v_term = (dv * dv).next_up();
            let error = (rise * (u_term + v_term).next_up()).next_up();
            if !error.is_finite() || error > t * 0.5 {
                return Err(deg("closed ridge chord bound exceeds interpolation budget"));
            }
        }
    }
    let ridge_edge = &b.edges[proof.ridge_edge];
    let master = polar_normalized_curve(ridge_edge)?
        .ok_or_else(|| deg("closed ridge lacks its bounded quadratic master"))?;
    let ridge = common
        .iter()
        .map(|&u| {
            // Authoritative clamped endpoints also anchor the incident
            // eave chains, so corners cannot differ even by a packed bit.
            let p = if u == 0. || u == 1. {
                let vertex = if u == 0. {
                    &ridge_edge.start
                } else {
                    &ridge_edge.end
                };
                b.vertices
                    .iter()
                    .find(|v| &v.id == vertex)
                    .ok_or_else(|| deg("closed ridge master endpoint missing"))?
                    .position
            } else {
                master.evaluate(u)
            };
            stable_packed(p, t)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let ridge_y = stable_packed(Vec3::new(0., proof.split_y, proof.eave_z), t)?[1];
    if ridge.iter().any(|p| p[1] != ridge_y) {
        return Err(deg("closed ridge master leaves its packed shared row"));
    }
    let mut samples = vec![None; b.edges.len()];
    samples[proof.ridge_edge] = Some(ridge.clone());
    let mut mesh = display_mesh(&b.id);
    let mut triangles = Vec::new();
    for (index, (f, (local, origin, _, vs))) in roof.into_iter().zip(&plans).enumerate() {
        let side = if index == 0 { vs.len() - 1 } else { 0 };
        let mut part = draw_spline_grid(
            local,
            *origin,
            &b.id,
            f.orientation,
            t,
            common,
            vs,
            Some((side, &ridge)),
        )?;
        stitch_roof_boundary(b, &proof, f, &mut part, &mut samples, common, vs, t)?;
        match &mode {
            DisplayProof::Unit(_) => {
                super::ruled_strip_display::check_packed_projection(&part, common.len(), vs.len())?;
            }
            DisplayProof::Weighted(receipt) => {
                let x_max = stable_packed(Vec3::new(proof.width, 0., 0.), t)?[0];
                let y_max = stable_packed(Vec3::new(0., proof.length, 0.), t)?[1];
                let yb = if index == 0 {
                    [0., ridge_y]
                } else {
                    [ridge_y, y_max]
                };
                weighted_ridge_packed_xy::certify_weighted_xy(
                    &part,
                    common.len(),
                    vs.len(),
                    [0., x_max],
                    yb,
                )?;
                closed_ridge_weighted_sampling::verify_packed_vertices(
                    &part,
                    receipt,
                    common,
                    vs,
                    index == 0,
                    t,
                )?;
            }
        }
        append(&mut mesh, &mut triangles, part, &f.id);
    }
    for &i in &proof.eaves {
        if samples[i].is_none() {
            return Err(deg("closed ridge eave was not sampled by its roof"));
        }
    }
    let mut wires = Vec::new();
    for (i, e) in b.edges.iter().enumerate() {
        if samples[i].is_none() {
            samples[i] = Some(line_samples(e, &[0., 1.], t)?);
        }
        let chain = samples[i]
            .as_ref()
            .ok_or_else(|| deg("missing closed ridge wire samples"))?;
        for pair in chain.windows(2) {
            if pair[0] == pair[1] || wires.len() >= MAX_SEGMENTS {
                return Err(deg("closed ridge wire collapses or exceeds display budget"));
            }
            mesh.edges.extend_from_slice(pair);
            wires.push(e.id.clone());
        }
    }
    let (x, y, z) = (proof.width, proof.length, proof.eave_z);
    for (i, c) in [
        (proof.floor_face, Vec3::new(x * 0.5, y * 0.5, 0.)),
        (proof.walls[0], Vec3::new(x * 0.5, 0., z * 0.5)),
        (proof.walls[1], Vec3::new(x, y * 0.5, z * 0.5)),
        (proof.walls[2], Vec3::new(x * 0.5, y, z * 0.5)),
        (proof.walls[3], Vec3::new(0., y * 0.5, z * 0.5)),
    ] {
        let f = &b.faces[i];
        append(
            &mut mesh,
            &mut triangles,
            planar_fan(b, f, c, &samples, t)?,
            &f.id,
        );
    }
    if triangles.len() > MAX_TRIANGLES {
        return Err(deg("closed ridge triangle budget exceeded"));
    }
    check_draw_triangles(&mesh)?;
    Ok(BodyDisplay {
        placement: b.placement,
        mesh,
        triangle_face_ids: triangles,
        edge_segment_ids: wires,
    })
}

#[path = "weighted_ridge_packed_xy.rs"]
mod weighted_ridge_packed_xy;

#[cfg(test)]
#[path = "weighted_ridge_xy_oracle_tests.rs"]
mod weighted_ridge_xy_oracle_tests;

#[path = "closed_ridge_weighted_sampling.rs"]
mod closed_ridge_weighted_sampling;

#[cfg(test)]
#[test]
fn weighted_closed_ridge_display_keeps_exact_owned_seams() {
    use crate::brep::v2::{
        step_io::{write_step, StepSchema},
        validate::closed_ridge_cert_tests::{fixture, require_actual_ridge_samples},
    };
    let b = fixture(1.5);
    let coarse = super::tessellate(&b, 0.08).unwrap();
    let fine = super::tessellate(&b, 0.02).unwrap();
    for mesh in [&coarse, &fine] {
        require_actual_ridge_samples(mesh);
        assert!(b
            .faces
            .iter()
            .all(|f| mesh.triangle_face_ids.contains(&f.id)));
        assert!(b
            .edges
            .iter()
            .all(|e| mesh.edge_segment_ids.contains(&e.id)));
    }
    assert!(fine.mesh.indices.len() > coarse.mesh.indices.len());
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&b, schema).unwrap();
        assert_eq!(crate::brep::v2::step_io::read_step(&step).unwrap(), b);
    }
}

#[cfg(test)]
#[test]
fn weighted_ridge_crest_bits_and_sharp_normals_are_not_smoothed_or_reused() {
    use crate::brep::v2::validate::closed_ridge_cert_tests::{
        fixture, require_actual_ridge_samples, six_eaves_tests::require_all_six_eave_chains,
    };
    for (height, crest_bits) in [
        (2.4995, 0x40132e49),
        (2.5, 0x40133333),
        (2.5005, 0x4013381d),
    ] {
        let mut b = fixture(1.5);
        for (id, index) in [("roof:s", 3), ("roof:n", 2)] {
            let face = b.faces.iter_mut().find(|f| f.id.0 == id).unwrap();
            let Surface3D::NurbsSurface { surface } = &mut face.surface else {
                panic!("expected roof");
            };
            surface.control_points[index].pos.z = height;
        }
        let shared = b
            .edges
            .iter_mut()
            .find(|e| e.id.0 == "ridge:shared-master")
            .unwrap();
        let Curve3D::NurbsCurve { curve } = &mut shared.curve else {
            panic!("expected ridge");
        };
        curve.control_points[1].pos.z = height;
        for tolerance in [0.08, 0.02] {
            let drawn = super::tessellate(&b, tolerance).unwrap();
            require_actual_ridge_samples(&drawn);
            require_all_six_eave_chains(&b, &drawn);
            let expected = [1., 1., f32::from_bits(crest_bits)];
            let mut seen = [false; 2];
            for (triangle, face) in drawn
                .mesh
                .indices
                .chunks_exact(3)
                .zip(&drawn.triangle_face_ids)
            {
                let sign = match face.0.as_str() {
                    "roof:s" => -1.,
                    "roof:n" => 1.,
                    _ => continue,
                };
                for &i in triangle {
                    if drawn.mesh.positions[i as usize] != expected {
                        continue;
                    }
                    let n = Vec3::new(0., sign * (height - 2.) * 0.6, 1.).normalize();
                    assert!(Vec3::from_f32(drawn.mesh.normals[i as usize]).distance(n) < 1e-6);
                    seen[usize::from(sign > 0.)] = true;
                }
            }
            assert_eq!(
                seen,
                [true, true],
                "{height} at {tolerance}: authored crease center"
            );
        }
    }
}
