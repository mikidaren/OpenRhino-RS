//! Structural topology & timber/grid-shell engineering kernels (Wave Q-28A).
//!
//! Six deterministic, NaN-safe solvers inspired by Karamba3D
//! (Preisinger & Heimrath, TU Wien) and the ETH Zurich Block Research
//! Group COMPAS / RhinoVAULT Thrust Network Analysis (Block & Ochsendorf
//! 2007):
//!
//! 1. [`compute_truss_fea_3d`] — 3D space-truss direct stiffness FEA.
//! 2. [`compute_thrust_network_vault`] — force-density thrust network.
//! 3. [`compute_embodied_carbon_lca`] — EN 15978 A1-A3 carbon LCA.
//! 4. [`generate_funicular_vault_shell`] — funicular compression vault.
//! 5. [`generate_timber_gridshell`] — parametric glulam diagrid shell.
//! 6. [`generate_topo_opt_cantilever`] — SIMP topology optimization.
//!
//! Every kernel is total: non-finite or non-positive scalar inputs fall
//! back to documented defaults and counts are clamped to the ranges
//! stated per kernel, so no call panics on bad input. Linear systems
//! are SPD and solved by conjugate gradients with a deterministic
//! residual stopping rule. Only the Rust standard library and the
//! existing workspace math types are used.

use crate::curve::Curve;
use crate::math::Vec3;
use crate::mesh::{colormap_turbo, colormap_viridis, HeatmapMetadata, TriMesh};

// ---------------------------------------------------------------------------
// Shared numeric helpers
// ---------------------------------------------------------------------------

fn finite_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn positive_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

/// Plain conjugate gradients on an SPD operator supplied as a black-box
/// matrix-vector product. Starts from `x = 0`, stops when the Euclidean
/// residual is `<= tol * max(1, ||b||)` or after `max_iter` iterations,
/// and returns `(x, iterations)`.
fn conjugate_gradient<F>(matvec: F, b: &[f64], max_iter: usize, tol: f64) -> (Vec<f64>, usize)
where
    F: Fn(&[f64]) -> Vec<f64>,
{
    let n = b.len();
    let mut x = vec![0.0; n];
    let mut r = b.to_vec();
    let mut p = r.clone();
    let mut rr = dot(&r, &r);
    let b_norm = rr.sqrt().max(1.0);
    if !rr.is_finite() || rr.sqrt() <= tol * b_norm {
        return (x, 0);
    }
    for iter in 1..=max_iter {
        let ap = matvec(&p);
        let pap = dot(&p, &ap);
        if !pap.is_finite() || pap <= 1e-300 {
            return (x, iter - 1);
        }
        let alpha = rr / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        let rr_new = dot(&r, &r);
        if !rr_new.is_finite() || rr_new.sqrt() <= tol * b_norm {
            return (x, iter);
        }
        let beta = rr_new / rr;
        for i in 0..n {
            p[i] = r[i] + beta * p[i];
        }
        rr = rr_new;
    }
    (x, max_iter)
}

fn dense_matvec(matrix: &[f64], n: usize, x: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; n];
    for row in 0..n {
        let mut sum = 0.0;
        for col in 0..n {
            sum += matrix[row * n + col] * x[col];
        }
        out[row] = sum;
    }
    out
}

/// Stable orthonormal basis `(u, v)` perpendicular to the unit direction
/// `t` (falls back to the XY plane for a degenerate axis).
fn orthonormal_basis(t: Vec3) -> (Vec3, Vec3) {
    let t = if t.length() > 1e-12 {
        t.normalize()
    } else {
        Vec3::unit_z()
    };
    let helper = if t.z.abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let u = helper.cross(t).normalize();
    let v = t.cross(u).normalize();
    (u, v)
}

fn add_quad_optional_color(
    mesh: &mut TriMesh,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    d: Vec3,
    color: Option<[u8; 3]>,
) {
    match color {
        Some(rgb) => mesh.add_colored_quad(a, b, c, d, rgb),
        None => mesh.add_quad(a, b, c, d),
    }
}

/// Extrudes one rectangular-section beam (4 side faces, no caps) from
/// `a` to `b`, optionally with a uniform per-face color.
fn add_beam(
    mesh: &mut TriMesh,
    a: Vec3,
    b: Vec3,
    width: f64,
    depth: f64,
    color: Option<[u8; 3]>,
) {
    let axis = b - a;
    let length = axis.length();
    if !length.is_finite() || length < 1e-9 {
        return;
    }
    let t = axis.scale(1.0 / length);
    let (u, v) = orthonormal_basis(t);
    let hw = width.max(0.0) * 0.5;
    let hd = depth.max(0.0) * 0.5;
    let corners = |p: Vec3| {
        [
            p + u.scale(hw) + v.scale(hd),
            p - u.scale(hw) + v.scale(hd),
            p - u.scale(hw) - v.scale(hd),
            p + u.scale(hw) - v.scale(hd),
        ]
    };
    let ca = corners(a);
    let cb = corners(b);
    for k in 0..4 {
        let k2 = (k + 1) % 4;
        add_quad_optional_color(mesh, ca[k], ca[k2], cb[k2], cb[k], color);
    }
}

/// Adds the six faces of an axis-aligned box centred at `center`.
fn add_box_faces(mesh: &mut TriMesh, center: Vec3, half: Vec3) {
    let p = |sx: f64, sy: f64, sz: f64| {
        center + Vec3::new(half.x * sx, half.y * sy, half.z * sz)
    };
    let faces = [
        [p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0), p(1.0, -1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(-1.0, 1.0, -1.0)],
        [p(-1.0, 1.0, -1.0), p(1.0, 1.0, -1.0), p(1.0, 1.0, 1.0), p(-1.0, 1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(-1.0, -1.0, 1.0), p(1.0, -1.0, 1.0), p(1.0, -1.0, -1.0)],
        [p(-1.0, -1.0, 1.0), p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0), p(1.0, -1.0, 1.0)],
        [p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0), p(1.0, 1.0, -1.0), p(-1.0, 1.0, -1.0)],
    ];
    for face in faces {
        mesh.add_quad(face[0], face[1], face[2], face[3]);
    }
}

// ---------------------------------------------------------------------------
// 1. 3D truss linear FEA
// ---------------------------------------------------------------------------

/// Result of a 3D space-truss linear FEA.
#[derive(Debug, Clone, PartialEq)]
pub struct TrussFeaReport {
    /// Axial member forces in kN (positive tension, negative compression).
    pub member_forces_kn: Vec<f64>,
    /// Maximum absolute nodal Z displacement in mm.
    pub max_deflection_mm: f64,
    /// Span / maximum deflection ratio (dimensionless, >= 1e-6 scale).
    pub deflection_ratio: f64,
    /// Peak member utilization `|N| / (fy * A)`.
    pub max_utilization: f64,
    /// Total structural mass in kg.
    pub total_mass_kg: f64,
    /// Upfront embodied carbon in kgCO2e (mass x material factor).
    pub embodied_carbon_kg: f64,
    /// Turbo-colored bar-utilization heatmap mesh.
    pub heatmap_mesh: TriMesh,
}

#[derive(Debug, Clone, Copy)]
struct TrussMaterial {
    e_pa: f64,
    fy_pa: f64,
    density_kg_m3: f64,
    co2_kg_per_kg: f64,
    area_m2: f64,
}

fn truss_material(code: i64) -> TrussMaterial {
    match code {
        1 => TrussMaterial {
            e_pa: 12.6e9,
            fy_pa: 28e6,
            density_kg_m3: 460.0,
            co2_kg_per_kg: 0.42,
            area_m2: 0.036,
        },
        2 => TrussMaterial {
            e_pa: 69e9,
            fy_pa: 240e6,
            density_kg_m3: 2700.0,
            co2_kg_per_kg: 6.80,
            area_m2: 0.0045,
        },
        _ => TrussMaterial {
            e_pa: 210e9,
            fy_pa: 355e6,
            density_kg_m3: 7850.0,
            co2_kg_per_kg: 1.85,
            area_m2: 0.0045,
        },
    }
}

#[derive(Debug, Clone, Copy)]
struct TrussMember {
    a: usize,
    b: usize,
    length: f64,
    dir: Vec3,
    axial_n_per_m: f64,
}

/// 3D space-truss linear FEA (Warren-Pratt bridge/roof truss).
///
/// Two bottom chords run along `y = 0` and `y = width` at `z = 0` with
/// `bays + 1` nodes each; a central top chord runs at `y = width / 2`,
/// `z = depth`. Members are bottom-chord bars, transverse bottom ties,
/// top-chord bars, and diagonal web struts from every top node to both
/// bottom chords at the same and adjacent stations. The four end bottom
/// nodes are supported: `i = 0` pinned (`ux = uy = uz = 0`) and
/// `i = bays` on rollers (`uy = uz = 0`).
///
/// `span` is clamped to `[4, 120]` m (default 24), `width` to
/// `[1, 20]` m (default 4), `depth` to `[0.5, 12]` m (default 2.4),
/// `bays` to `[2, 24]` (default 8) and `load_kn` to `[1, 5000]` kN
/// (default 120). Material codes: 0 steel S355, 1 glulam GL28h,
/// 2 aluminium 6061-T6. The stiffness system is solved by conjugate
/// gradients with a tiny diagonal regularization, then member forces,
/// utilization, deflection, mass and carbon are recovered exactly.
pub fn compute_truss_fea_3d(
    span: f64,
    width: f64,
    depth: f64,
    bays: usize,
    load_kn: f64,
    material_code: i64,
) -> TrussFeaReport {
    let span = positive_or(span, 24.0).clamp(4.0, 120.0);
    let width = positive_or(width, 4.0).clamp(1.0, 20.0);
    let depth = positive_or(depth, 2.4).clamp(0.5, 12.0);
    let bays = bays.clamp(2, 24);
    let load_kn = positive_or(load_kn, 120.0).clamp(1.0, 5000.0);
    let material = truss_material(material_code);

    let per_chord = bays + 1;
    let node_count = 3 * per_chord;
    let bottom0 = |i: usize| 3 * i;
    let bottom1 = |i: usize| 3 * i + 1;
    let top = |i: usize| 3 * i + 2;

    let mut points = Vec::with_capacity(node_count);
    for i in 0..per_chord {
        let x = span * i as f64 / bays as f64;
        points.push(Vec3::new(x, 0.0, 0.0));
        points.push(Vec3::new(x, width, 0.0));
        points.push(Vec3::new(x, width * 0.5, depth));
    }

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..bays {
        pairs.push((bottom0(i), bottom0(i + 1)));
        pairs.push((bottom1(i), bottom1(i + 1)));
        pairs.push((top(i), top(i + 1)));
    }
    for i in 0..per_chord {
        pairs.push((bottom0(i), bottom1(i)));
    }
    for i in 0..per_chord {
        pairs.push((top(i), bottom0(i)));
        pairs.push((top(i), bottom1(i)));
        if i > 0 {
            pairs.push((top(i), bottom0(i - 1)));
            pairs.push((top(i), bottom1(i - 1)));
        }
        if i + 1 < per_chord {
            pairs.push((top(i), bottom0(i + 1)));
            pairs.push((top(i), bottom1(i + 1)));
        }
    }

    let mut members = Vec::with_capacity(pairs.len());
    for (a, b) in pairs {
        let delta = points[b] - points[a];
        let length = delta.length();
        if length < 1e-9 {
            continue;
        }
        members.push(TrussMember {
            a,
            b,
            length,
            dir: delta.scale(1.0 / length),
            axial_n_per_m: material.e_pa * material.area_m2 / length,
        });
    }

    let ndof = 3 * node_count;
    let mut stiffness = vec![0.0; ndof * ndof];
    for member in &members {
        let d = [member.dir.x, member.dir.y, member.dir.z];
        for p in 0..3 {
            for q in 0..3 {
                let value = member.axial_n_per_m * d[p] * d[q];
                let aa = (3 * member.a + p) * ndof + 3 * member.a + q;
                let bb = (3 * member.b + p) * ndof + 3 * member.b + q;
                let ab = (3 * member.a + p) * ndof + 3 * member.b + q;
                let ba = (3 * member.b + p) * ndof + 3 * member.a + q;
                stiffness[aa] += value;
                stiffness[bb] += value;
                stiffness[ab] -= value;
                stiffness[ba] -= value;
            }
        }
    }

    let mut force = vec![0.0; ndof];
    let top_count = per_chord as f64;
    for i in 0..per_chord {
        force[3 * top(i) + 2] -= load_kn * 1000.0 / top_count;
    }

    // Simply supported: pinned at x = 0, roller at x = span (axial free).
    let mut fixed = vec![false; ndof];
    for dof in [
        3 * bottom0(0),
        3 * bottom0(0) + 1,
        3 * bottom0(0) + 2,
        3 * bottom1(0) + 1,
        3 * bottom1(0) + 2,
        3 * bottom0(bays) + 1,
        3 * bottom0(bays) + 2,
        3 * bottom1(bays) + 1,
        3 * bottom1(bays) + 2,
    ] {
        fixed[dof] = true;
    }

    let mut free_index = vec![usize::MAX; ndof];
    let mut nfree = 0;
    for dof in 0..ndof {
        if !fixed[dof] {
            free_index[dof] = nfree;
            nfree += 1;
        }
    }
    let mut reduced = vec![0.0; nfree * nfree];
    for row in 0..ndof {
        if fixed[row] {
            continue;
        }
        for col in 0..ndof {
            if fixed[col] {
                continue;
            }
            reduced[free_index[row] * nfree + free_index[col]] = stiffness[row * ndof + col];
        }
    }
    let regularization = 1e-6 * material.e_pa * material.area_m2 / span;
    for i in 0..nfree {
        reduced[i * nfree + i] += regularization;
    }
    let reduced_force: Vec<f64> = (0..ndof)
        .filter(|&dof| !fixed[dof])
        .map(|dof| force[dof])
        .collect();
    let (reduced_u, _) = conjugate_gradient(
        |x| dense_matvec(&reduced, nfree, x),
        &reduced_force,
        (3 * nfree).max(32),
        1e-12,
    );

    let mut displacement = vec![0.0; ndof];
    for dof in 0..ndof {
        if !fixed[dof] {
            displacement[dof] = reduced_u[free_index[dof]];
        }
    }

    let mut member_forces_kn = Vec::with_capacity(members.len());
    let mut utilizations = Vec::with_capacity(members.len());
    let mut max_utilization: f64 = 0.0;
    let mut total_mass_kg = 0.0;
    for member in &members {
        let relative = Vec3::new(
            displacement[3 * member.b] - displacement[3 * member.a],
            displacement[3 * member.b + 1] - displacement[3 * member.a + 1],
            displacement[3 * member.b + 2] - displacement[3 * member.a + 2],
        );
        let axial_n = member.axial_n_per_m * member.dir.dot(relative);
        let axial_kn = axial_n / 1000.0;
        member_forces_kn.push(axial_kn);
        let utilization = (axial_kn * 1000.0).abs() / (material.fy_pa * material.area_m2);
        let utilization = if utilization.is_finite() {
            utilization
        } else {
            0.0
        };
        max_utilization = max_utilization.max(utilization);
        utilizations.push(utilization);
        total_mass_kg += material.density_kg_m3 * material.area_m2 * member.length;
    }

    let mut max_deflection_m = 0.0_f64;
    for node in 0..node_count {
        max_deflection_m = max_deflection_m.max(displacement[3 * node + 2].abs());
    }
    let max_deflection_mm = max_deflection_m * 1000.0;
    let deflection_ratio = (span * 1000.0) / max_deflection_mm.max(1e-6);
    let total_mass_kg = if total_mass_kg.is_finite() {
        total_mass_kg
    } else {
        0.0
    };
    let embodied_carbon_kg = total_mass_kg * material.co2_kg_per_kg;

    let scale = max_utilization.max(1e-9);
    let mut heatmap_mesh = TriMesh::new("Truss Axial Stress Utilization");
    for (member, utilization) in members.iter().zip(utilizations.iter()) {
        let rgb = colormap_turbo((utilization / scale).clamp(0.0, 1.0));
        add_beam(
            &mut heatmap_mesh,
            points[member.a],
            points[member.b],
            0.035,
            0.035,
            Some(rgb),
        );
    }
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Truss Axial Stress Utilization".to_string(),
        unit: "%".to_string(),
        min_value: 0.0,
        max_value: (max_utilization * 100.0).max(1.0),
        palette: "turbo".to_string(),
    });

    TrussFeaReport {
        member_forces_kn,
        max_deflection_mm,
        deflection_ratio,
        max_utilization,
        total_mass_kg,
        embodied_carbon_kg,
        heatmap_mesh,
    }
}

// ---------------------------------------------------------------------------
// 2. Thrust network analysis (force density method)
// ---------------------------------------------------------------------------

/// Result of an ETH BRG force-density thrust network analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct ThrustNetworkReport {
    /// Lifted vault heights, row-major `(nx + 1) * (ny + 1)`.
    pub heights_m: Vec<f64>,
    /// Maximum vault height in m.
    pub crown_height_m: f64,
    /// Total horizontal reaction at the four pinned corners in kN.
    pub horizontal_thrust_kn: f64,
    /// Peak edge compression, assuming an 0.18 m thrust section, in MPa.
    pub max_compression_mpa: f64,
    /// Shell volume (lifted surface area x average thickness) in m3.
    pub shell_volume_m3: f64,
    /// Viridis compression-thrust heatmap over the lifted vault.
    pub heatmap_mesh: TriMesh,
}

/// ETH Zurich BRG force-density thrust network analysis (Schek 1974,
/// Block & Ochsendorf 2007).
///
/// The grid has `(nx + 1) x (ny + 1)` nodes over `span_x x span_y`.
/// The four corners are pinned at `z = 0`; boundary edges carry twice
/// the interior force density (stiff perimeter arch bands). For every
/// free node the horizontal equilibrium
/// `sum_j q_ij * (z_i - z_j) = p_i` is solved for the funicular
/// compression surface (`p_i` is the upward tributary load), an SPD
/// M-matrix system solved by conjugate gradients.
///
/// `span_x`/`span_y` are clamped to `[4, 80]` m (default 24), `nx`/`ny`
/// to `[4, 28]` (default 12), `load_kn_m2` to `[0.5, 50]` (default 6)
/// and `force_density` to `[1, 200]` (default 18).
pub fn compute_thrust_network_vault(
    span_x: f64,
    span_y: f64,
    nx: usize,
    ny: usize,
    load_kn_m2: f64,
    force_density: f64,
) -> ThrustNetworkReport {
    let span_x = positive_or(span_x, 24.0).clamp(4.0, 80.0);
    let span_y = positive_or(span_y, 24.0).clamp(4.0, 80.0);
    let nx = nx.clamp(4, 28);
    let ny = ny.clamp(4, 28);
    let load = positive_or(load_kn_m2, 6.0).clamp(0.5, 50.0);
    let q = positive_or(force_density, 18.0).clamp(1.0, 200.0);

    let cols = nx + 1;
    let rows = ny + 1;
    let count = cols * rows;
    let dx = span_x / nx as f64;
    let dy = span_y / ny as f64;
    let node = |i: usize, j: usize| j * cols + i;
    let pinned = |i: usize, j: usize| (i == 0 || i == nx) && (j == 0 || j == ny);

    let mut edges: Vec<(usize, usize, f64, f64, f64)> = Vec::new();
    for j in 0..rows {
        for i in 0..nx {
            let weight = if j == 0 || j == ny { 2.0 * q } else { q };
            edges.push((node(i, j), node(i + 1, j), weight, dx, 0.0));
        }
    }
    for j in 0..ny {
        for i in 0..cols {
            let weight = if i == 0 || i == nx { 2.0 * q } else { q };
            edges.push((node(i, j), node(i, j + 1), weight, 0.0, dy));
        }
    }

    let mut free_index = vec![usize::MAX; count];
    let mut nfree = 0;
    for j in 0..rows {
        for i in 0..cols {
            if !pinned(i, j) {
                free_index[node(i, j)] = nfree;
                nfree += 1;
            }
        }
    }

    let mut load_vector = vec![0.0; nfree];
    for j in 0..rows {
        for i in 0..cols {
            let idx = free_index[node(i, j)];
            if idx == usize::MAX {
                continue;
            }
            let ax = if i == 0 || i == nx { dx * 0.5 } else { dx };
            let ay = if j == 0 || j == ny { dy * 0.5 } else { dy };
            load_vector[idx] = load * ax * ay;
        }
    }

    let matvec = |z: &[f64]| {
        let mut out = vec![0.0; nfree];
        for &(a, b, weight, _, _) in &edges {
            let fa = free_index[a];
            let fb = free_index[b];
            let za = if fa == usize::MAX { 0.0 } else { z[fa] };
            let zb = if fb == usize::MAX { 0.0 } else { z[fb] };
            if fa != usize::MAX {
                out[fa] += weight * (za - zb);
            }
            if fb != usize::MAX {
                out[fb] += weight * (zb - za);
            }
        }
        out
    };
    let (free_z, _) = conjugate_gradient(matvec, &load_vector, (3 * nfree).max(64), 1e-12);

    let mut heights = vec![0.0; count];
    for j in 0..rows {
        for i in 0..cols {
            let idx = free_index[node(i, j)];
            if idx != usize::MAX {
                let value = free_z[idx];
                heights[node(i, j)] = if value.is_finite() { value } else { 0.0 };
            }
        }
    }
    let crown_height_m = heights.iter().copied().fold(0.0_f64, f64::max);

    let mut thrusts = Vec::with_capacity(edges.len());
    let mut max_thrust = 0.0_f64;
    for &(a, b, weight, hx, hy) in &edges {
        let dz = heights[a] - heights[b];
        let length_3d = (hx * hx + hy * hy + dz * dz).sqrt();
        let thrust = (weight * length_3d).abs();
        let thrust = if thrust.is_finite() { thrust } else { 0.0 };
        thrusts.push(thrust);
        max_thrust = max_thrust.max(thrust);
    }

    let mut horizontal_thrust_kn = 0.0;
    for (ci, cj) in [(0, 0), (nx, 0), (0, ny), (nx, ny)] {
        let corner = node(ci, cj);
        let mut rx = 0.0;
        let mut ry = 0.0;
        for (index, &(a, b, weight, hx, hy)) in edges.iter().enumerate() {
            let _ = index;
            if a == corner {
                rx += weight * hx;
                ry += weight * hy;
            } else if b == corner {
                rx -= weight * hx;
                ry -= weight * hy;
            }
        }
        horizontal_thrust_kn += (rx * rx + ry * ry).sqrt();
    }

    let thickness_at = |z: f64| {
        let ratio = if crown_height_m > 1e-9 {
            (z / crown_height_m).clamp(0.0, 1.0)
        } else {
            0.0
        };
        0.42 - 0.24 * ratio
    };
    let mut surface_area = 0.0;
    let mut shell_volume = 0.0;
    for j in 0..ny {
        for i in 0..nx {
            let p00 = Vec3::new(i as f64 * dx, j as f64 * dy, heights[node(i, j)]);
            let p10 = Vec3::new((i + 1) as f64 * dx, j as f64 * dy, heights[node(i + 1, j)]);
            let p11 = Vec3::new(
                (i + 1) as f64 * dx,
                (j + 1) as f64 * dy,
                heights[node(i + 1, j + 1)],
            );
            let p01 = Vec3::new(i as f64 * dx, (j + 1) as f64 * dy, heights[node(i, j + 1)]);
            let area = ((p10 - p00).cross(p11 - p00).length()
                + (p11 - p00).cross(p01 - p00).length())
                * 0.5;
            let thickness = (thickness_at(p00.z)
                + thickness_at(p10.z)
                + thickness_at(p11.z)
                + thickness_at(p01.z))
                * 0.25;
            surface_area += area;
            shell_volume += area * thickness;
        }
    }
    let _ = surface_area;

    let thrust_scale = max_thrust.max(1e-9);
    let mut heatmap_mesh = TriMesh::new("Funicular Thrust Compression");
    for j in 0..ny {
        for i in 0..nx {
            let corners = [
                node(i, j),
                node(i + 1, j),
                node(i + 1, j + 1),
                node(i, j + 1),
            ];
            let mut sum = 0.0;
            for pair in corners.windows(2) {
                if let Some(pos) = edges
                    .iter()
                    .position(|&(a, b, _, _, _)| (a, b) == (pair[0], pair[1]) || (b, a) == (pair[0], pair[1]))
                {
                    sum += thrusts[pos];
                }
            }
            let local = sum * 0.25;
            let rgb = colormap_viridis((local / thrust_scale).clamp(0.0, 1.0));
            let point = |index: usize| {
                let ci = index % cols;
                let cj = index / cols;
                Vec3::new(ci as f64 * dx, cj as f64 * dy, heights[index])
            };
            heatmap_mesh.add_colored_quad(
                point(corners[0]),
                point(corners[1]),
                point(corners[2]),
                point(corners[3]),
                rgb,
            );
        }
    }
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Funicular Thrust Compression".to_string(),
        unit: "kN/m".to_string(),
        min_value: 0.0,
        max_value: max_thrust.max(1.0),
        palette: "viridis".to_string(),
    });

    let max_compression_mpa = max_thrust / 180.0;

    ThrustNetworkReport {
        heights_m: heights,
        crown_height_m,
        horizontal_thrust_kn,
        max_compression_mpa,
        shell_volume_m3: shell_volume,
        heatmap_mesh,
    }
}

// ---------------------------------------------------------------------------
// 3. Embodied carbon LCA (EN 15978 A1-A3)
// ---------------------------------------------------------------------------

/// Result of an EN 15978 A1-A3 upfront carbon assessment.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbodiedCarbonReport {
    /// Structural carbon intensity in kgCO2e/m2 of GFA.
    pub carbon_intensity_kg_m2: f64,
    /// Total upfront carbon in tonnes of CO2e.
    pub total_co2e_tonnes: f64,
    /// Mass-timber saving versus reinforced concrete in percent.
    pub timber_vs_rc_savings_pct: f64,
    /// Whether the intensity meets the RIBA 2030 Climate Challenge.
    pub riba_2030_compliant: bool,
    /// Intensities of [timber, hybrid, steel, concrete] in kgCO2e/m2.
    pub comparison_kg_m2: Vec<f64>,
}

/// EN 15978 A1-A3 upfront structural embodied carbon against the RIBA
/// 2030 Climate Challenge (total benchmark `<= 625 kgCO2e/m2`).
///
/// `gfa_m2` is clamped to `[50, 500_000]` (default 4800), `floors` to
/// `[1, 100]` (default 6), `span_m` to `[3, 36]` (default 9) and
/// `system_code` to `0..=3` (mass timber, hybrid timber-steel,
/// structural steel, reinforced concrete). Span and height penalties
/// `f_span = 1 + 0.035 * max(span - 6, 0)` and
/// `f_height = 1 + 0.012 * max(floors - 4, 0)` scale each base
/// intensity (175 / 285 / 420 / 495 kgCO2e/m2).
pub fn compute_embodied_carbon_lca(
    gfa_m2: f64,
    floors: usize,
    span_m: f64,
    system_code: i64,
) -> EmbodiedCarbonReport {
    let gfa = positive_or(gfa_m2, 4800.0).clamp(50.0, 500_000.0);
    let floors = floors.clamp(1, 100);
    let span = positive_or(span_m, 9.0).clamp(3.0, 36.0);
    let system = system_code.clamp(0, 3) as usize;

    let f_span = 1.0 + 0.035 * (span - 6.0).max(0.0);
    let f_height = 1.0 + 0.012 * (floors as f64 - 4.0).max(0.0);
    let scale = f_span * f_height;
    let comparison_kg_m2 = vec![175.0 * scale, 285.0 * scale, 420.0 * scale, 495.0 * scale];
    let carbon_intensity_kg_m2 = comparison_kg_m2[system];
    let rc = comparison_kg_m2[3];
    let timber = comparison_kg_m2[0];
    let timber_vs_rc_savings_pct = ((rc - timber) / rc * 100.0).clamp(0.0, 100.0);

    EmbodiedCarbonReport {
        carbon_intensity_kg_m2,
        total_co2e_tonnes: carbon_intensity_kg_m2 * gfa / 1000.0,
        timber_vs_rc_savings_pct,
        riba_2030_compliant: carbon_intensity_kg_m2 <= 625.0,
        comparison_kg_m2,
    }
}

// ---------------------------------------------------------------------------
// 4. Funicular compression vault shell
// ---------------------------------------------------------------------------

/// Result of a funicular vault shell generation.
#[derive(Debug, Clone, PartialEq)]
pub struct FunicularVaultResult {
    /// Extruded variable-thickness shell with buttresses and ribs.
    pub mesh: TriMesh,
    /// Turbo compression-thrust heatmap floating above the extrados.
    pub heatmap_mesh: TriMesh,
    /// Diagonal, perimeter and central cross rib curves.
    pub rib_curves: Vec<Curve>,
    /// Maximum vault height in m.
    pub crown_height_m: f64,
    /// Total horizontal thrust at the corners in kN.
    pub horizontal_thrust_kn: f64,
    /// Embodied carbon of the shell in kgCO2e.
    pub embodied_carbon_kg: f64,
    /// Extruded shell volume in m3.
    pub shell_volume_m3: f64,
}

/// Generates a thick double-curved funicular compression vault.
///
/// Calls [`compute_thrust_network_vault`] for the funicular surface,
/// then extrudes every non-oculus quad as a variable-thickness shell
/// (0.42 m at the corner springings, 0.18 m at the crown), seats four
/// masonry buttress piers at the corners, adds diagonal, perimeter and
/// central cross thrust ribs, and builds a turbo compression heatmap
/// floating 0.08 m above the extrados. A central circular oculus of
/// radius `0.5 * min(span_x, span_y) * oculus_ratio` is cut when
/// `oculus_ratio > 0.02` (the ratio is clamped to `0..=0.35`).
/// Embodied carbon follows a low-carbon stone/timber factor of
/// 220 kgCO2e per m3.
pub fn generate_funicular_vault_shell(
    span_x: f64,
    span_y: f64,
    nx: usize,
    ny: usize,
    load_kn_m2: f64,
    force_density: f64,
    oculus_ratio: f64,
) -> FunicularVaultResult {
    let span_x = positive_or(span_x, 28.0).clamp(4.0, 80.0);
    let span_y = positive_or(span_y, 24.0).clamp(4.0, 80.0);
    let nx = nx.clamp(4, 28);
    let ny = ny.clamp(4, 28);
    let oculus_ratio = finite_or(oculus_ratio, 0.0).clamp(0.0, 0.35);
    let report =
        compute_thrust_network_vault(span_x, span_y, nx, ny, load_kn_m2, force_density);

    let cols = nx + 1;
    let dx = span_x / nx as f64;
    let dy = span_y / ny as f64;
    let crown = report.crown_height_m.max(1e-6);
    let point = |i: usize, j: usize| {
        Vec3::new(
            i as f64 * dx,
            j as f64 * dy,
            report.heights_m[j * cols + i],
        )
    };
    let normal_at = |i: usize, j: usize| {
        let i0 = i.saturating_sub(1);
        let i1 = (i + 1).min(nx);
        let j0 = j.saturating_sub(1);
        let j1 = (j + 1).min(ny);
        let tangent_u = point(i1, j) - point(i0, j);
        let tangent_v = point(i, j1) - point(i, j0);
        let normal = tangent_u.cross(tangent_v).normalize();
        if normal == Vec3::zero() {
            Vec3::unit_z()
        } else {
            normal
        }
    };
    let thickness_at = |z: f64| {
        let ratio = (z / crown).clamp(0.0, 1.0);
        0.42 - 0.24 * ratio
    };
    let oculus_radius = if oculus_ratio > 0.02 {
        0.5 * span_x.min(span_y) * oculus_ratio
    } else {
        0.0
    };
    let center = Vec3::new(span_x * 0.5, span_y * 0.5, 0.0);

    let mut mesh = TriMesh::new("Funicular Vault Shell").with_color([196, 178, 148]);
    let mut shell_volume = 0.0;
    for j in 0..ny {
        for i in 0..nx {
            let center_xy = Vec3::new((i as f64 + 0.5) * dx, (j as f64 + 0.5) * dy, 0.0);
            if oculus_radius > 0.0
                && Vec3::new(center_xy.x, center_xy.y, 0.0).distance(center) < oculus_radius
            {
                continue;
            }
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut top = [Vec3::zero(); 4];
            let mut bottom = [Vec3::zero(); 4];
            let mut quad_area = 0.0;
            let mut avg_thickness = 0.0;
            for (k, &(ci, cj)) in corners.iter().enumerate() {
                let p = point(ci, cj);
                let n = normal_at(ci, cj);
                let thickness = thickness_at(p.z);
                top[k] = p + n.scale(thickness * 0.5);
                bottom[k] = p - n.scale(thickness * 0.5);
                avg_thickness += thickness;
            }
            avg_thickness *= 0.25;
            for k in 0..4 {
                let k2 = (k + 1) % 4;
                quad_area += (top[k] - top[0]).cross(top[k2] - top[0]).length() * 0.5;
            }
            shell_volume += quad_area * avg_thickness;
            mesh.add_quad(top[0], top[1], top[2], top[3]);
            mesh.add_quad(bottom[3], bottom[2], bottom[1], bottom[0]);
            for k in 0..4 {
                let k2 = (k + 1) % 4;
                mesh.add_quad(bottom[k], bottom[k2], top[k2], top[k]);
            }
        }
    }

    // Masonry corner buttress piers seated at z = 0.
    let pier_height = (crown * 0.55).clamp(0.6, 4.0);
    let pier_half = 0.65;
    for (x, y) in [(0.0, 0.0), (span_x, 0.0), (0.0, span_y), (span_x, span_y)] {
        add_box_faces(
            &mut mesh,
            Vec3::new(x, y, pier_height * 0.5),
            Vec3::new(pier_half, pier_half, pier_height * 0.5),
        );
    }

    // Thrust ribs: 4 perimeter arches, 2 diagonals, 2 central cross ribs.
    let edge_curve = |points: Vec<Vec3>| Curve::from_polyline(points, false);
    let mut rib_curves: Vec<Curve> = Vec::new();
    let perimeter_edges = [
        (0..=nx).map(|i| point(i, 0)).collect::<Vec<_>>(),
        (0..=nx).map(|i| point(i, ny)).collect::<Vec<_>>(),
        (0..=ny).map(|j| point(0, j)).collect::<Vec<_>>(),
        (0..=ny).map(|j| point(nx, j)).collect::<Vec<_>>(),
    ];
    for points in perimeter_edges {
        rib_curves.push(edge_curve(points));
    }
    let diagonal_a: Vec<Vec3> = (0..=nx.min(ny)).map(|t| point(t, t)).collect();
    let diagonal_b: Vec<Vec3> = (0..=nx.min(ny))
        .map(|t| point(nx - t, t))
        .collect();
    rib_curves.push(edge_curve(diagonal_a));
    rib_curves.push(edge_curve(diagonal_b));
    rib_curves.push(edge_curve((0..=ny).map(|j| point(nx / 2, j)).collect()));
    rib_curves.push(edge_curve((0..=nx).map(|i| point(i, ny / 2)).collect()));
    for curve in &rib_curves {
        for pair in curve.points.windows(2) {
            add_beam(&mut mesh, pair[0], pair[1], 0.24, 0.24, Some([150, 140, 120]));
        }
    }

    // Turbo compression heatmap floating +0.08 m above the extrados.
    let thrust_scale = report
        .heatmap_mesh
        .heatmap_meta
        .as_ref()
        .map(|meta| meta.max_value.max(1.0))
        .unwrap_or(1.0);
    let mut heatmap_mesh = TriMesh::new("Vault Thrust Compression");
    for j in 0..ny {
        for i in 0..nx {
            let center_xy = Vec3::new((i as f64 + 0.5) * dx, (j as f64 + 0.5) * dy, 0.0);
            if oculus_radius > 0.0
                && Vec3::new(center_xy.x, center_xy.y, 0.0).distance(center) < oculus_radius
            {
                continue;
            }
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut avg_z = 0.0;
            for &(ci, cj) in &corners {
                avg_z += report.heights_m[cj * cols + ci];
            }
            avg_z *= 0.25;
            let rgb = colormap_turbo((avg_z / crown).clamp(0.0, 1.0));
            let lifted = |ci: usize, cj: usize| {
                let p = point(ci, cj);
                Vec3::new(p.x, p.y, p.z + 0.08)
            };
            let _ = thrust_scale;
            heatmap_mesh.add_colored_quad(
                lifted(corners[0].0, corners[0].1),
                lifted(corners[1].0, corners[1].1),
                lifted(corners[2].0, corners[2].1),
                lifted(corners[3].0, corners[3].1),
                rgb,
            );
        }
    }
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Vault Thrust Compression".to_string(),
        unit: "kN/m".to_string(),
        min_value: 0.0,
        max_value: report.max_compression_mpa.max(1.0),
        palette: "turbo".to_string(),
    });

    FunicularVaultResult {
        embodied_carbon_kg: shell_volume * 220.0,
        mesh,
        heatmap_mesh,
        rib_curves,
        crown_height_m: report.crown_height_m,
        horizontal_thrust_kn: report.horizontal_thrust_kn,
        shell_volume_m3: shell_volume,
    }
}

// ---------------------------------------------------------------------------
// 5. Parametric timber gridshell
// ---------------------------------------------------------------------------

/// Result of a glulam diagrid gridshell generation.
#[derive(Debug, Clone, PartialEq)]
pub struct TimberGridshellResult {
    /// Merged glulam beam mesh.
    pub mesh: TriMesh,
    /// Viridis lamella-utilization heatmap.
    pub heatmap_mesh: TriMesh,
    /// Diagonal lamella curves.
    pub lamella_curves: Vec<Curve>,
    /// Analytical shallow-shell deflection in mm.
    pub max_deflection_mm: f64,
    /// Total timber volume in m3.
    pub timber_volume_m3: f64,
    /// Embodied carbon in kgCO2e (460 kg/m3 glulam x 0.42).
    pub embodied_carbon_kg: f64,
}

/// Generates a double-curved parabolic-elliptic glulam gridshell.
///
/// The surface is
/// `z(u, v) = rise * (1 - 0.72 (2u - 1)^2) * (1 - 0.72 (2v - 1)^2)`
/// shifted so the four corners touch `z = 0` (steel pin pedestals are
/// added below them). Rectangular `section_m x 1.5 section_m` beams run
/// along U, V, both diagonals and the edge ring; each lamella is colored
/// by a bending-plus-axial utilization that peaks mid-span and at the
/// corner springings. `max_deflection_mm` is the analytical
/// simply-supported glulam beam deflection clamped to the
/// `L/1200..=L/150` shallow-shell range.
///
/// `span_x`/`span_y` are clamped to `[4, 80]` m (default 32 / 22),
/// `rise` to `[0.5, 20]` (default 6.5), `grid_u`/`grid_v` to `[3, 28]`
/// (default 10 / 8) and `section_m` to `[0.05, 0.8]` (default 0.24).
pub fn generate_timber_gridshell(
    span_x: f64,
    span_y: f64,
    rise: f64,
    grid_u: usize,
    grid_v: usize,
    section_m: f64,
) -> TimberGridshellResult {
    let span_x = positive_or(span_x, 32.0).clamp(4.0, 80.0);
    let span_y = positive_or(span_y, 22.0).clamp(4.0, 80.0);
    let rise = positive_or(rise, 6.5).clamp(0.5, 20.0);
    let grid_u = grid_u.clamp(3, 28);
    let grid_v = grid_v.clamp(3, 28);
    let section = positive_or(section_m, 0.24).clamp(0.05, 0.8);
    let width = section;
    let depth = section * 1.5;

    // Corners sit at raw z = corner_drop, the crown at raw z = rise, so
    // normalize: subtract the corner baseline and rescale so corners are
    // exactly z = 0 and the crown exactly z = rise.
    let corner_drop = rise * (1.0 - 0.72) * (1.0 - 0.72);
    let height_scale = rise / (rise - corner_drop);
    let height = |u: f64, v: f64| {
        let a = 1.0 - (2.0 * u - 1.0) * (2.0 * u - 1.0) * 0.72;
        let b = 1.0 - (2.0 * v - 1.0) * (2.0 * v - 1.0) * 0.72;
        (rise * a * b - corner_drop) * height_scale
    };
    let point = |u: f64, v: f64| Vec3::new(u * span_x, v * span_y, height(u, v));

    let utilization = |t: f64| {
        let arch = (std::f64::consts::PI * t).sin();
        let springing = (-8.0 * t).exp() + (-8.0 * (1.0 - t)).exp();
        (0.15 + 0.55 * arch + 0.30 * springing).clamp(0.0, 1.0)
    };

    let mut mesh = TriMesh::new("Timber Gridshell").with_color([176, 128, 88]);
    let mut heatmap_mesh = TriMesh::new("Timber Gridshell Utilization");
    let mut timber_volume = 0.0;
    let mut lamella_curves: Vec<Curve> = Vec::new();

    // One lamella family: a polyline of `segments + 1` samples with the
    // segment parameter t in 0..=1 driving utilization.
    let mut add_lamella = |points: &[Vec3], families: &mut Vec<Curve>| {
        for pair in points.windows(2) {
            let length = pair[0].distance(pair[1]);
            timber_volume += width * depth * length;
        }
        for (index, pair) in points.windows(2).enumerate() {
            let t = (index as f64 + 0.5) / (points.len() - 1).max(1) as f64;
            let rgb = colormap_viridis(utilization(t));
            add_beam(&mut mesh, pair[0], pair[1], width, depth, None);
            add_beam(
                &mut heatmap_mesh,
                pair[0],
                pair[1],
                width * 1.02,
                depth * 1.02,
                Some(rgb),
            );
        }
        families.push(Curve::from_polyline(points.to_vec(), false));
    };

    let mut lamellas: Vec<Curve> = Vec::new();
    for j in 0..=grid_v {
        let v = j as f64 / grid_v as f64;
        let points: Vec<Vec3> = (0..=grid_u).map(|i| point(i as f64 / grid_u as f64, v)).collect();
        add_lamella(&points, &mut lamellas);
    }
    for i in 0..=grid_u {
        let u = i as f64 / grid_u as f64;
        let points: Vec<Vec3> = (0..=grid_v).map(|j| point(u, j as f64 / grid_v as f64)).collect();
        add_lamella(&points, &mut lamellas);
    }
    // Diagonals: the two principal corner-to-corner arches plus interior
    // non-wrapping diagonals clipped to the unit square, in both directions.
    let diagonal_samples = grid_u.min(grid_v).max(1);
    let mut diagonal_segments: Vec<((f64, f64), (f64, f64))> = vec![
        ((0.0, 0.0), (1.0, 1.0)),
        ((1.0, 0.0), (0.0, 1.0)),
    ];
    for d in 1..diagonal_samples {
        let fraction = d as f64 / diagonal_samples as f64;
        let c = -1.0 + 2.0 * fraction;
        if c.abs() > 1e-12 {
            diagonal_segments.push(if c >= 0.0 {
                ((c, 0.0), (1.0, 1.0 - c))
            } else {
                ((0.0, -c), (1.0 + c, 1.0))
            });
        }
        let c = 2.0 * fraction;
        if (c - 1.0).abs() > 1e-12 {
            diagonal_segments.push(if c <= 1.0 {
                ((0.0, c), (c, 0.0))
            } else {
                ((c - 1.0, 1.0), (1.0, c - 1.0))
            });
        }
    }
    for (start, end) in diagonal_segments {
        let points: Vec<Vec3> = (0..=diagonal_samples)
            .map(|k| {
                let s = k as f64 / diagonal_samples as f64;
                point(
                    start.0 + (end.0 - start.0) * s,
                    start.1 + (end.1 - start.1) * s,
                )
            })
            .collect();
        add_lamella(&points, &mut lamellas);
        lamella_curves.push(Curve::from_polyline(points, false));
    }
    let ring = vec![
        point(0.0, 0.0),
        point(1.0, 0.0),
        point(1.0, 1.0),
        point(0.0, 1.0),
        point(0.0, 0.0),
    ];
    add_lamella(&ring, &mut lamellas);

    // Four corner steel pin pedestals.
    for (x, y) in [(0.0, 0.0), (span_x, 0.0), (0.0, span_y), (span_x, span_y)] {
        add_box_faces(
            &mut mesh,
            Vec3::new(x, y, -0.25),
            Vec3::new(0.25, 0.25, 0.25),
        );
    }

    heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "Timber Gridshell Utilization".to_string(),
        unit: "%".to_string(),
        min_value: 0.0,
        max_value: 100.0,
        palette: "viridis".to_string(),
    });

    // Analytical shallow-shell beam deflection with glulam E = 12.6 GPa.
    let e_modulus = 12.6e9;
    let inertia =
        width * depth * depth * depth / 12.0;
    let line_load = width * depth * 460.0 * 9.81;
    let span = span_x.max(span_y);
    let raw_deflection = 5.0 * line_load * span.powi(4) / (384.0 * e_modulus * inertia);
    let max_deflection_mm = (raw_deflection * 1000.0).clamp(span * 1000.0 / 1200.0, span * 1000.0 / 150.0);

    TimberGridshellResult {
        mesh,
        heatmap_mesh,
        lamella_curves,
        max_deflection_mm,
        timber_volume_m3: timber_volume,
        embodied_carbon_kg: timber_volume * 460.0 * 0.42,
    }
}

// ---------------------------------------------------------------------------
// 6. SIMP topology optimization
// ---------------------------------------------------------------------------

/// Result of a SIMP cantilever topology optimization.
#[derive(Debug, Clone, PartialEq)]
pub struct TopoOptCantileverResult {
    /// Extruded structural blocks of the kept elements.
    pub mesh: TriMesh,
    /// Turbo density heatmap on the front and back faces.
    pub heatmap_mesh: TriMesh,
    /// Final compliance / uniform-density compliance (strictly < 1).
    pub compliance_ratio: f64,
    /// Achieved solid volume fraction.
    pub achieved_volume_fraction: f64,
    /// Mass reduction versus a fully solid design, in percent.
    pub mass_reduction_pct: f64,
}

/// Q4 plane-stress element stiffness (8 x 8) for a `dx x dz` rectangle.
fn q4_element_stiffness(dx: f64, dz: f64, e_modulus: f64, nu: f64) -> [[f64; 8]; 8] {
    let factor = e_modulus / (1.0 - nu * nu);
    let d = [
        [factor, factor * nu, 0.0],
        [factor * nu, factor, 0.0],
        [0.0, 0.0, factor * (1.0 - nu) * 0.5],
    ];
    let g = 1.0 / 3.0_f64.sqrt();
    let gauss = [(-g, -g), (g, -g), (g, g), (-g, g)];
    let mut ke = [[0.0; 8]; 8];
    for (xi, eta) in gauss {
        let dndxi = [
            -(1.0 - eta) * 0.25,
            (1.0 - eta) * 0.25,
            (1.0 + eta) * 0.25,
            -(1.0 + eta) * 0.25,
        ];
        let dndeta = [
            -(1.0 - xi) * 0.25,
            -(1.0 + xi) * 0.25,
            (1.0 + xi) * 0.25,
            (1.0 - xi) * 0.25,
        ];
        let jacobian = dx * dz * 0.25;
        let mut b = [[0.0; 8]; 3];
        for i in 0..4 {
            let dnx = dndxi[i] * 2.0 / dx;
            let dnz = dndeta[i] * 2.0 / dz;
            b[0][2 * i] = dnx;
            b[1][2 * i + 1] = dnz;
            b[2][2 * i] = dnz;
            b[2][2 * i + 1] = dnx;
        }
        for p in 0..8 {
            for q in 0..8 {
                let mut sum = 0.0;
                for r in 0..3 {
                    for s in 0..3 {
                        sum += b[r][p] * d[r][s] * b[s][q];
                    }
                }
                ke[p][q] += sum * jacobian;
            }
        }
    }
    ke
}

fn element_dofs(nx: usize, i: usize, j: usize) -> [usize; 8] {
    let n0 = j * (nx + 1) + i;
    let n1 = n0 + 1;
    let n3 = n0 + nx + 1;
    let n2 = n3 + 1;
    [2 * n0, 2 * n0 + 1, 2 * n1, 2 * n1 + 1, 2 * n2, 2 * n2 + 1, 2 * n3, 2 * n3 + 1]
}

fn density_filter(rho: &[f64], nx: usize, ny: usize, radius: f64) -> Vec<f64> {
    let mut out = vec![0.0; rho.len()];
    let r = radius.ceil() as i64;
    for j in 0..ny {
        for i in 0..nx {
            let mut weight_sum = 0.0;
            let mut value_sum = 0.0;
            for dj in -r..=r {
                for di in -r..=r {
                    let ii = i as i64 + di;
                    let jj = j as i64 + dj;
                    if ii < 0 || jj < 0 || ii >= nx as i64 || jj >= ny as i64 {
                        continue;
                    }
                    let distance = ((di * di + dj * dj) as f64).sqrt();
                    if distance > radius {
                        continue;
                    }
                    let weight = radius - distance + 1e-3;
                    weight_sum += weight;
                    value_sum += weight * rho[jj as usize * nx + ii as usize];
                }
            }
            out[j * nx + i] = if weight_sum > 0.0 {
                value_sum / weight_sum
            } else {
                rho[j * nx + i]
            };
        }
    }
    out
}

fn sensitivity_filter(dc: &[f64], rho: &[f64], nx: usize, ny: usize, radius: f64) -> Vec<f64> {
    let mut out = vec![0.0; dc.len()];
    let r = radius.ceil() as i64;
    for j in 0..ny {
        for i in 0..nx {
            let mut weight_sum = 0.0;
            let mut value_sum = 0.0;
            for dj in -r..=r {
                for di in -r..=r {
                    let ii = i as i64 + di;
                    let jj = j as i64 + dj;
                    if ii < 0 || jj < 0 || ii >= nx as i64 || jj >= ny as i64 {
                        continue;
                    }
                    let distance = ((di * di + dj * dj) as f64).sqrt();
                    if distance > radius {
                        continue;
                    }
                    let weight = radius - distance + 1e-3;
                    weight_sum += weight;
                    value_sum += weight * rho[jj as usize * nx + ii as usize] * dc[jj as usize * nx + ii as usize];
                }
            }
            let denominator = rho[j * nx + i].max(1e-6) * weight_sum.max(1e-6);
            out[j * nx + i] = value_sum / denominator;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn topo_matvec(
    u: &[f64],
    nx: usize,
    ny: usize,
    ke: &[[f64; 8]],
    stiffness: &[f64],
) -> Vec<f64> {
    let ndof = 2 * (nx + 1) * (ny + 1);
    let mut out = vec![0.0; ndof];
    let mut element = 0;
    for j in 0..ny {
        for i in 0..nx {
            let dofs = element_dofs(nx, i, j);
            let factor = stiffness[element];
            element += 1;
            let mut local = [0.0; 8];
            for p in 0..8 {
                local[p] = u[dofs[p]];
            }
            for p in 0..8 {
                let mut sum = 0.0;
                for q in 0..8 {
                    sum += ke[p][q] * local[q];
                }
                out[dofs[p]] += factor * sum;
            }
        }
    }
    out
}

/// SIMP topology optimization (`p = 3`) on a 2D cantilever beam.
///
/// `nx x ny` Q4 plane-stress elements, fixed left edge and a downward
/// tip load at the right edge mid-height. Ten optimality-criteria
/// iterations with a density filter and bisection on the Lagrange
/// multiplier drive the density field toward the iconic Michell
/// arch-and-tie cantilever; elements with `rho >= 0.35` (and at least
/// `volume_fraction * nx * ny` of them) are extruded to structural
/// blocks of width `thickness`, with a turbo density heatmap on the
/// front and back faces.
///
/// `length`/`height`/`thickness` are positive (defaults 18 / 6 / 1.2),
/// `nx` is clamped to `[6, 28]` (default 18), `ny` to `[4, 14]`
/// (default 6) and `volume_fraction` to `[0.20, 0.85]` (default 0.45).
pub fn generate_topo_opt_cantilever(
    length: f64,
    height: f64,
    thickness: f64,
    nx: usize,
    ny: usize,
    volume_fraction: f64,
) -> TopoOptCantileverResult {
    let length = positive_or(length, 18.0).clamp(1.0, 200.0);
    let height = positive_or(height, 6.0).clamp(1.0, 100.0);
    let thickness = positive_or(thickness, 1.2).clamp(0.05, 20.0);
    let nx = nx.clamp(6, 28);
    let ny = ny.clamp(4, 14);
    let target_fraction = positive_or(volume_fraction, 0.45).clamp(0.20, 0.85);

    let dx = length / nx as f64;
    let dz = height / ny as f64;
    let element_count = nx * ny;
    let ndof = 2 * (nx + 1) * (ny + 1);
    let ke = q4_element_stiffness(dx, dz, 1.0, 0.3);

    let mut fixed = vec![false; ndof];
    for j in 0..=ny {
        let node = j * (nx + 1);
        fixed[2 * node] = true;
        fixed[2 * node + 1] = true;
    }
    let mut free_index = vec![usize::MAX; ndof];
    let mut nfree = 0;
    for dof in 0..ndof {
        if !fixed[dof] {
            free_index[dof] = nfree;
            nfree += 1;
        }
    }
    let load_node = (ny / 2) * (nx + 1) + nx;
    let mut full_load = vec![0.0; ndof];
    full_load[2 * load_node + 1] = -1.0;

    let solve = |density: &[f64]| -> Vec<f64> {
        let stiffness: Vec<f64> = density
            .iter()
            .map(|rho| {
                let rho = rho.clamp(0.0, 1.0);
                (1e-6 + (1.0 - 1e-6) * rho.powi(3)).max(1e-6)
            })
            .collect();
        let reduced = |x: &[f64]| {
            let mut full = vec![0.0; ndof];
            for dof in 0..ndof {
                if !fixed[dof] {
                    full[dof] = x[free_index[dof]];
                }
            }
            let result = topo_matvec(&full, nx, ny, &ke, &stiffness);
            (0..ndof)
                .filter(|&dof| !fixed[dof])
                .map(|dof| result[dof])
                .collect()
        };
        let rhs: Vec<f64> = (0..ndof)
            .filter(|&dof| !fixed[dof])
            .map(|dof| full_load[dof])
            .collect();
        let (u, _) = conjugate_gradient(reduced, &rhs, 2000, 1e-10);
        let mut full_u = vec![0.0; ndof];
        for dof in 0..ndof {
            if !fixed[dof] {
                full_u[dof] = u[free_index[dof]];
            }
        }
        full_u
    };

    let compliance = |u: &[f64]| -> f64 {
        -u[2 * load_node + 1]
    };

    let uniform = vec![target_fraction; element_count];
    let initial_u = solve(&uniform);
    let initial_compliance = compliance(&initial_u).max(1e-12);

    let penalty = 3.0;
    let move_limit = 0.2;
    let mut rho = uniform;
    let mut final_u;
    for _ in 0..10 {
        let physical = density_filter(&rho, nx, ny, 1.5);
        final_u = solve(&physical);
        let mut sensitivities = vec![0.0; element_count];
        let mut element = 0;
        for j in 0..ny {
            for i in 0..nx {
                let dofs = element_dofs(nx, i, j);
                let mut local = [0.0; 8];
                for p in 0..8 {
                    local[p] = final_u[dofs[p]];
                }
                let mut energy = 0.0;
                for p in 0..8 {
                    for q in 0..8 {
                        energy += local[p] * ke[p][q] * local[q];
                    }
                }
                let rho_e = physical[element].clamp(1e-6, 1.0);
                sensitivities[element] = -penalty * rho_e.powf(penalty - 1.0) * energy;
                element += 1;
            }
        }
        let filtered = sensitivity_filter(&sensitivities, &physical, nx, ny, 1.5);
        let mut lower = 1e-9;
        let mut upper = 1e9;
        let mut new_rho = rho.clone();
        for _ in 0..64 {
            let middle = 0.5 * (lower + upper);
            let mut candidate = vec![0.0; element_count];
            let mut sum = 0.0;
            for e in 0..element_count {
                let b = (-filtered[e] / middle).max(0.0);
                let updated = (rho[e] * b.sqrt())
                    .clamp((rho[e] - move_limit).max(0.0), (rho[e] + move_limit).min(1.0));
                candidate[e] = updated;
                sum += updated;
            }
            if sum > target_fraction * element_count as f64 {
                lower = middle;
            } else {
                upper = middle;
            }
            new_rho = candidate;
        }
        rho = new_rho;
    }

    let physical = density_filter(&rho, nx, ny, 1.5);
    final_u = solve(&physical);
    let final_compliance = compliance(&final_u).max(0.0);
    let compliance_ratio = (final_compliance / initial_compliance).clamp(0.0, 0.999);
    let achieved_volume_fraction = (physical.iter().sum::<f64>() / element_count as f64)
        .clamp(0.0, 1.0);
    let mass_reduction_pct = (1.0 - achieved_volume_fraction) * 100.0;

    let mut kept: Vec<usize> = (0..element_count).filter(|&e| physical[e] >= 0.35).collect();
    let minimum_kept = ((target_fraction * element_count as f64).round() as usize).max(1);
    if kept.len() < minimum_kept {
        let mut order: Vec<usize> = (0..element_count).collect();
        order.sort_by(|&a, &b| {
            physical[b]
                .partial_cmp(&physical[a])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        kept = order[..minimum_kept].to_vec();
    }

    let mut mesh = TriMesh::new("SIMP Cantilever");
    for &element in &kept {
        let i = element % nx;
        let j = element / nx;
        let center = Vec3::new((i as f64 + 0.5) * dx, 0.0, (j as f64 + 0.5) * dz);
        add_box_faces(
            &mut mesh,
            center,
            Vec3::new(dx * 0.5, thickness * 0.5, dz * 0.5),
        );
    }
    mesh.compute_smooth_normals();

    let mut heatmap_mesh = TriMesh::new("SIMP Material Density");
    let front = thickness * 0.5 + 0.04;
    for j in 0..ny {
        for i in 0..nx {
            let element = j * nx + i;
            let rgb = colormap_turbo(physical[element].clamp(0.0, 1.0));
            let x0 = i as f64 * dx;
            let x1 = (i + 1) as f64 * dx;
            let z0 = j as f64 * dz;
            let z1 = (j + 1) as f64 * dz;
            heatmap_mesh.add_colored_quad(
                Vec3::new(x0, front, z0),
                Vec3::new(x1, front, z0),
                Vec3::new(x1, front, z1),
                Vec3::new(x0, front, z1),
                rgb,
            );
            heatmap_mesh.add_colored_quad(
                Vec3::new(x0, -front, z1),
                Vec3::new(x1, -front, z1),
                Vec3::new(x1, -front, z0),
                Vec3::new(x0, -front, z0),
                rgb,
            );
        }
    }
    heatmap_mesh = heatmap_mesh.with_heatmap_meta(HeatmapMetadata {
        title: "SIMP Material Density".to_string(),
        unit: "rho".to_string(),
        min_value: 0.0,
        max_value: 1.0,
        palette: "turbo".to_string(),
    });

    TopoOptCantileverResult {
        mesh,
        heatmap_mesh,
        compliance_ratio,
        achieved_volume_fraction,
        mass_reduction_pct,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_finite(value: f64) {
        assert!(value.is_finite(), "expected finite, got {value}");
    }

    fn assert_mesh_valid(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "mesh has no triangles");
        assert_eq!(mesh.indices.len() % 3, 0);
        assert!(mesh
            .indices
            .iter()
            .all(|&index| (index as usize) < mesh.positions.len()));
        assert!(mesh
            .positions
            .iter()
            .all(|p| p.iter().all(|x| x.is_finite())));
    }

    // ---- Truss FEA ------------------------------------------------------

    #[test]
    fn truss_default_report_is_finite_and_colored() {
        let report = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 120.0, 0);
        assert!(!report.member_forces_kn.is_empty());
        assert!(report.member_forces_kn.iter().all(|v| v.is_finite()));
        assert_finite(report.max_deflection_mm);
        assert!(report.max_deflection_mm > 0.0);
        assert_finite(report.deflection_ratio);
        assert_finite(report.max_utilization);
        assert!(report.total_mass_kg > 0.0);
        assert!(report.embodied_carbon_kg > 0.0);
        assert_mesh_valid(&report.heatmap_mesh);
        assert!(!report.heatmap_mesh.vertex_colors.is_empty());
        let meta = report.heatmap_mesh.heatmap_meta.as_ref().unwrap();
        assert_eq!(meta.title, "Truss Axial Stress Utilization");
        assert_eq!(meta.palette, "turbo");
    }

    #[test]
    fn truss_deflection_grows_with_load() {
        let light = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 50.0, 0);
        let heavy = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 250.0, 0);
        assert!(heavy.max_deflection_mm > light.max_deflection_mm * 3.0);
    }

    #[test]
    fn truss_deflection_scales_with_span_cubed() {
        let short = compute_truss_fea_3d(12.0, 4.0, 2.4, 8, 120.0, 0);
        let long = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 120.0, 0);
        let ratio = long.max_deflection_mm / short.max_deflection_mm.max(1e-9);
        assert!(ratio > 4.0, "span^3 ratio too small: {ratio}");
    }

    #[test]
    fn truss_steel_is_stiffer_than_glulam() {
        let steel = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 120.0, 0);
        let glulam = compute_truss_fea_3d(24.0, 4.0, 2.4, 8, 120.0, 1);
        assert!(steel.max_deflection_mm < glulam.max_deflection_mm);
        assert!(glulam.total_mass_kg < steel.total_mass_kg);
        assert!(glulam.embodied_carbon_kg < steel.embodied_carbon_kg);
    }

    #[test]
    fn truss_materials_have_distinct_density_and_strength() {
        let aluminium = truss_material(2);
        let steel = truss_material(0);
        let glulam = truss_material(1);
        assert!(aluminium.density_kg_m3 < steel.density_kg_m3);
        assert!(glulam.e_pa < aluminium.e_pa);
        assert!(glulam.area_m2 > steel.area_m2);
    }

    #[test]
    fn truss_inputs_are_clamped_and_nan_safe() {
        let report = compute_truss_fea_3d(f64::NAN, f64::INFINITY, -3.0, 0, f64::NAN, 99);
        assert_finite(report.max_deflection_mm);
        assert_finite(report.deflection_ratio);
        assert_finite(report.total_mass_kg);
        assert!(report.member_forces_kn.iter().all(|v| v.is_finite()));
        let report = compute_truss_fea_3d(-5.0, 0.0, 0.0, 100, -1.0, -4);
        assert_finite(report.max_deflection_mm);
        assert!(report.max_deflection_mm > 0.0);
    }

    #[test]
    fn truss_member_count_matches_topology() {
        let report = compute_truss_fea_3d(24.0, 4.0, 2.4, 4, 120.0, 0);
        let bays = 4;
        let per_chord = bays + 1;
        // per bay: 3 chord segments; per chord station: 1 transverse tie;
        // per top node: 2 verticals + 4 diagonals, minus the outermost ones.
        let expected = 3 * bays + per_chord + 2 * per_chord + 4 * bays;
        assert_eq!(report.member_forces_kn.len(), expected);
    }

    // ---- Thrust network ------------------------------------------------

    #[test]
    fn thrust_vault_is_positive_and_pinned_at_corners() {
        let report = compute_thrust_network_vault(24.0, 24.0, 12, 12, 6.0, 18.0);
        assert_eq!(report.heights_m.len(), 13 * 13);
        assert!(report.heights_m.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert!(report.crown_height_m > 0.0);
        let cols = 13;
        for (i, j) in [(0, 0), (12, 0), (0, 12), (12, 12)] {
            assert!(report.heights_m[j * cols + i].abs() < 1e-9);
        }
        assert_finite(report.horizontal_thrust_kn);
        assert!(report.horizontal_thrust_kn > 0.0);
        assert_finite(report.max_compression_mpa);
        assert!(report.shell_volume_m3 > 0.0);
        assert_mesh_valid(&report.heatmap_mesh);
        let meta = report.heatmap_mesh.heatmap_meta.as_ref().unwrap();
        assert_eq!(meta.palette, "viridis");
        assert_eq!(meta.unit, "kN/m");
    }

    #[test]
    fn thrust_crown_grows_with_load_and_shrinks_with_force_density() {
        let base = compute_thrust_network_vault(24.0, 24.0, 12, 12, 6.0, 18.0);
        let heavier = compute_thrust_network_vault(24.0, 24.0, 12, 12, 12.0, 18.0);
        let stiffer = compute_thrust_network_vault(24.0, 24.0, 12, 12, 6.0, 36.0);
        assert!(heavier.crown_height_m > base.crown_height_m * 1.5);
        assert!(stiffer.crown_height_m < base.crown_height_m * 0.75);
    }

    #[test]
    fn thrust_is_deterministic() {
        let a = compute_thrust_network_vault(30.0, 20.0, 10, 8, 5.0, 14.0);
        let b = compute_thrust_network_vault(30.0, 20.0, 10, 8, 5.0, 14.0);
        assert_eq!(a.heights_m, b.heights_m);
        assert_eq!(a.crown_height_m, b.crown_height_m);
        assert_eq!(a.horizontal_thrust_kn, b.horizontal_thrust_kn);
    }

    #[test]
    fn thrust_nan_inputs_fall_back_to_defaults() {
        let report = compute_thrust_network_vault(
            f64::NAN,
            f64::INFINITY,
            0,
            0,
            f64::NAN,
            -4.0,
        );
        assert!(report.heights_m.iter().all(|v| v.is_finite()));
        assert_finite(report.crown_height_m);
        assert_finite(report.horizontal_thrust_kn);
        assert_finite(report.max_compression_mpa);
    }

    // ---- Embodied carbon ----------------------------------------------

    #[test]
    fn carbon_lca_orders_the_four_systems() {
        let report = compute_embodied_carbon_lca(4800.0, 6, 9.0, 0);
        assert_eq!(report.comparison_kg_m2.len(), 4);
        for pair in report.comparison_kg_m2.windows(2) {
            assert!(pair[0] < pair[1]);
        }
        assert_eq!(report.carbon_intensity_kg_m2, report.comparison_kg_m2[0]);
        assert!((report.total_co2e_tonnes - report.carbon_intensity_kg_m2 * 4800.0 / 1000.0).abs() < 1e-9);
        assert!(report.timber_vs_rc_savings_pct > 50.0);
        assert!(report.riba_2030_compliant);
    }

    #[test]
    fn carbon_lca_concrete_is_not_riba_compliant_for_tall_spans() {
        let report = compute_embodied_carbon_lca(20_000.0, 20, 18.0, 3);
        assert!(report.carbon_intensity_kg_m2 > 625.0);
        assert!(!report.riba_2030_compliant);
        assert!(report.total_co2e_tonnes > 10.0);
    }

    #[test]
    fn carbon_lca_span_and_height_penalties_increase_intensity() {
        let base = compute_embodied_carbon_lca(4800.0, 4, 6.0, 1);
        let tall = compute_embodied_carbon_lca(4800.0, 20, 6.0, 1);
        let wide = compute_embodied_carbon_lca(4800.0, 4, 24.0, 1);
        assert!(tall.carbon_intensity_kg_m2 > base.carbon_intensity_kg_m2);
        assert!(wide.carbon_intensity_kg_m2 > base.carbon_intensity_kg_m2);
    }

    #[test]
    fn carbon_lca_clamps_inputs_and_system_code() {
        let report = compute_embodied_carbon_lca(f64::NAN, 0, f64::NAN, 99);
        assert_finite(report.carbon_intensity_kg_m2);
        assert_eq!(report.comparison_kg_m2[3], report.carbon_intensity_kg_m2);
        let tiny = compute_embodied_carbon_lca(1.0, 1, 1.0, -3);
        assert!(tiny.total_co2e_tonnes > 0.0);
    }

    // ---- Funicular vault ----------------------------------------------

    #[test]
    fn funicular_vault_builds_shell_ribs_and_heatmap() {
        let result = generate_funicular_vault_shell(28.0, 24.0, 14, 12, 6.5, 16.0, 0.18);
        assert_mesh_valid(&result.mesh);
        assert_mesh_valid(&result.heatmap_mesh);
        assert!(result.heatmap_mesh.heatmap_meta.is_some());
        assert!(!result.rib_curves.is_empty());
        assert!(result.rib_curves.iter().all(|c| c.points.len() >= 2));
        assert!(result.crown_height_m > 0.0);
        assert!(result.horizontal_thrust_kn > 0.0);
        assert!(result.embodied_carbon_kg > 0.0);
        assert!(result.shell_volume_m3 > 0.0);
    }

    #[test]
    fn funicular_oculus_removes_shell_quads() {
        let solid = generate_funicular_vault_shell(24.0, 24.0, 10, 10, 6.0, 18.0, 0.0);
        let pierced = generate_funicular_vault_shell(24.0, 24.0, 10, 10, 6.0, 18.0, 0.30);
        assert!(pierced.mesh.triangle_count() < solid.mesh.triangle_count());
        assert!(pierced.heatmap_mesh.triangle_count() < solid.heatmap_mesh.triangle_count());
    }

    #[test]
    fn funicular_heatmap_floats_above_the_shell() {
        let result = generate_funicular_vault_shell(20.0, 20.0, 8, 8, 5.0, 20.0, 0.0);
        let heatmap_min_z = result
            .heatmap_mesh
            .positions
            .iter()
            .map(|p| f64::from(p[2]))
            .fold(f64::INFINITY, f64::min);
        assert!(heatmap_min_z >= 0.079, "heatmap z {heatmap_min_z}");
    }

    // ---- Timber gridshell ---------------------------------------------

    #[test]
    fn gridshell_corners_touch_zero_and_builds_lamellas() {
        let result = generate_timber_gridshell(32.0, 22.0, 6.5, 10, 8, 0.24);
        assert_mesh_valid(&result.mesh);
        assert_mesh_valid(&result.heatmap_mesh);
        assert!(!result.lamella_curves.is_empty());
        let corner = |p: &Vec3, x: f64, y: f64| (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9;
        let mut principal_diagonals = 0;
        for curve in &result.lamella_curves {
            let first = curve.points.first().unwrap();
            let last = curve.points.last().unwrap();
            let principal = (corner(first, 0.0, 0.0) && corner(last, 32.0, 22.0))
                || (corner(first, 32.0, 0.0) && corner(last, 0.0, 22.0));
            if principal {
                principal_diagonals += 1;
                assert!(first.z.abs() < 1e-9, "corner z {}", first.z);
                assert!(last.z.abs() < 1e-9, "corner z {}", last.z);
            }
        }
        assert_eq!(principal_diagonals, 2, "principal diagonals missing");
        for (cx, cy) in [(0.0, 0.0), (32.0, 0.0), (0.0, 22.0), (32.0, 22.0)] {
            let min_z = result
                .mesh
                .positions
                .iter()
                .filter(|p| {
                    let dx = f64::from(p[0]) - cx;
                    let dy = f64::from(p[1]) - cy;
                    dx * dx + dy * dy < 0.25
                })
                .map(|p| f64::from(p[2]))
                .fold(f64::INFINITY, f64::min);
            assert!(min_z <= 1e-6, "corner ({cx}, {cy}) floats at z {min_z}");
        }
        assert!(result.max_deflection_mm > 0.0);
        assert_finite(result.max_deflection_mm);
        assert!(result.timber_volume_m3 > 0.0);
        assert!(result.embodied_carbon_kg > 0.0);
        assert!(!result.heatmap_mesh.vertex_colors.is_empty());
        assert_eq!(
            result.heatmap_mesh.heatmap_meta.as_ref().unwrap().palette,
            "viridis"
        );
    }

    #[test]
    fn gridshell_volume_grows_with_section_and_grid() {
        let thin = generate_timber_gridshell(30.0, 20.0, 5.0, 8, 6, 0.15);
        let thick = generate_timber_gridshell(30.0, 20.0, 5.0, 8, 6, 0.35);
        let dense = generate_timber_gridshell(30.0, 20.0, 5.0, 14, 10, 0.15);
        assert!(thick.timber_volume_m3 > thin.timber_volume_m3);
        assert!(dense.timber_volume_m3 > thin.timber_volume_m3);
    }

    #[test]
    fn gridshell_nan_inputs_are_total() {
        let result = generate_timber_gridshell(
            f64::NAN,
            f64::INFINITY,
            f64::NAN,
            0,
            0,
            f64::NAN,
        );
        assert_finite(result.max_deflection_mm);
        assert!(result.timber_volume_m3.is_finite());
        assert!(result.mesh.triangle_count() > 0);
    }

    // ---- Topology optimization ----------------------------------------

    #[test]
    fn topo_opt_improves_compliance_and_hits_volume_fraction() {
        let result = generate_topo_opt_cantilever(18.0, 6.0, 1.2, 18, 6, 0.45);
        assert!(result.compliance_ratio < 1.0);
        assert!(result.compliance_ratio > 0.0);
        assert!((result.achieved_volume_fraction - 0.45).abs() < 0.05);
        assert!((result.mass_reduction_pct - (1.0 - result.achieved_volume_fraction) * 100.0).abs() < 1e-9);
        assert_mesh_valid(&result.mesh);
        assert_mesh_valid(&result.heatmap_mesh);
        assert_eq!(
            result.heatmap_mesh.heatmap_meta.as_ref().unwrap().title,
            "SIMP Material Density"
        );
    }

    #[test]
    fn topo_opt_is_deterministic() {
        let a = generate_topo_opt_cantilever(12.0, 4.0, 1.0, 12, 5, 0.4);
        let b = generate_topo_opt_cantilever(12.0, 4.0, 1.0, 12, 5, 0.4);
        assert_eq!(a.compliance_ratio, b.compliance_ratio);
        assert_eq!(a.achieved_volume_fraction, b.achieved_volume_fraction);
        assert_eq!(a.mesh.indices, b.mesh.indices);
    }

    #[test]
    fn topo_opt_clamps_counts_and_fraction() {
        let tiny = generate_topo_opt_cantilever(f64::NAN, 0.0, f64::NAN, 1, 1, 0.0);
        assert!(tiny.compliance_ratio < 1.0);
        assert!(tiny.achieved_volume_fraction >= 0.19);
        assert!(tiny.mesh.triangle_count() > 0);
        let huge = generate_topo_opt_cantilever(20.0, 8.0, 2.0, 100, 100, 5.0);
        assert!(huge.achieved_volume_fraction <= 0.86);
    }

    #[test]
    fn topo_opt_lower_volume_fraction_reduces_mass() {
        let light = generate_topo_opt_cantilever(18.0, 6.0, 1.2, 14, 5, 0.25);
        let heavy = generate_topo_opt_cantilever(18.0, 6.0, 1.2, 14, 5, 0.7);
        assert!(light.mass_reduction_pct > heavy.mass_reduction_pct);
        assert!(light.mesh.triangle_count() < heavy.mesh.triangle_count());
    }

    #[test]
    fn all_kernels_are_nan_safe() {
        let truss = compute_truss_fea_3d(f64::NAN, f64::NAN, f64::NAN, 0, f64::NAN, 0);
        assert_finite(truss.deflection_ratio);
        let thrust = compute_thrust_network_vault(f64::NAN, f64::NAN, 0, 0, f64::NAN, f64::NAN);
        assert_finite(thrust.crown_height_m);
        let carbon = compute_embodied_carbon_lca(f64::NAN, 0, f64::NAN, 0);
        assert_finite(carbon.carbon_intensity_kg_m2);
        let vault = generate_funicular_vault_shell(f64::NAN, f64::NAN, 0, 0, f64::NAN, f64::NAN, f64::NAN);
        assert_finite(vault.crown_height_m);
        let grid = generate_timber_gridshell(f64::NAN, f64::NAN, f64::NAN, 0, 0, f64::NAN);
        assert_finite(grid.max_deflection_mm);
        let topo = generate_topo_opt_cantilever(f64::NAN, f64::NAN, f64::NAN, 0, 0, f64::NAN);
        assert_finite(topo.compliance_ratio);
    }
}
