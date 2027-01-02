//! Structural and geometric validation. Unsupported families fail closed.
//! A successful structural walk alone does not certify a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};

#[path = "sphere_seam.rs"]
mod sphere_seam;

pub(super) fn spherical_seam_candidate(b: &BrepBodyV2) -> bool {
    sphere_seam::candidate(b)
}

type Check<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];

fn topo(entity: TopologyId, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidTopology {
        entity,
        reason: reason.into(),
    }
}
fn geom(entity: TopologyId, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidGeometry {
        entity,
        reason: reason.into(),
    }
}
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "validate",
        reason: reason.into(),
    }
}
fn finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}
fn range(d: ParameterRange) -> bool {
    d.min.is_finite() && d.max.is_finite() && d.min < d.max && (d.max - d.min).is_finite()
}
fn fits(a: Vec3, b: Vec3, t: f64) -> bool {
    a.distance(b) <= t
}
fn index<T>(
    ids: &[T],
    id: impl Fn(&T) -> &str,
    entity: impl Fn(&T) -> TopologyId,
) -> Check<BTreeMap<&str, usize>> {
    let mut map = BTreeMap::new();
    for (i, row) in ids.iter().enumerate() {
        let k = id(row);
        if k.trim().is_empty() {
            return Err(topo(entity(row), "empty identifier"));
        }
        if map.insert(k, i).is_some() {
            return Err(BrepV2Error::DuplicateId(entity(row)));
        }
    }
    Ok(map)
}
struct Links {
    // Indices into the authoritative body arrays.
    edge_of: Vec<usize>,
    ends: Vec<(usize, usize)>,
    uses: Vec<Vec<usize>>,
    rings: Vec<Vec<usize>>,
    face_rings: Vec<Vec<usize>>,
    shell_faces: Vec<Vec<usize>>,
}
fn own(owners: &mut [Option<usize>], child: usize, parent: usize, id: TopologyId) -> Check<()> {
    if owners[child].replace(parent).is_some() {
        Err(topo(id, "more than one owner or repeated child"))
    } else {
        Ok(())
    }
}
fn owned(v: Vec<Option<usize>>, id: impl Fn(usize) -> TopologyId) -> Check<Vec<usize>> {
    v.into_iter()
        .enumerate()
        .map(|(i, x)| x.ok_or_else(|| topo(id(i), "unowned entity")))
        .collect()
}
fn connected(adj: &[Vec<usize>], first: usize) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![first];
    while let Some(i) = stack.pop() {
        if seen.insert(i) {
            stack.extend(adj[i].iter().copied());
        }
    }
    seen
}
impl Links {
    fn build(b: &BrepBodyV2) -> Check<Self> {
        macro_rules! idx {
            ($t:ident,$xs:ident) => {
                index(
                    &b.$xs,
                    |x| x.id.0.as_str(),
                    |x| TopologyId::$t(x.id.clone()),
                )?
            };
        }
        let _shell = idx!(Shell, shells);
        let face = idx!(Face, faces);
        let ring = idx!(Loop, loops);
        let co = idx!(Coedge, coedges);
        let edge = idx!(Edge, edges);
        let vert = idx!(Vertex, vertices);
        macro_rules! find {
            ($m:expr,$id:expr,$t:ident) => {
                *$m.get($id.0.as_str())
                    .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::$t($id.clone())))?
            };
        }
        if b.id.0.trim().is_empty() || b.shells.is_empty() {
            return Err(topo(
                TopologyId::Body(b.id.clone()),
                "body must be named and have a shell",
            ));
        }
        let mut fo = vec![None; b.faces.len()];
        let mut shell_faces = vec![vec![]; b.shells.len()];
        for (i, s) in b.shells.iter().enumerate() {
            if s.faces.is_empty() {
                return Err(topo(TopologyId::Shell(s.id.clone()), "empty shell"));
            }
            for f in &s.faces {
                let j = find!(face, f, Face);
                own(&mut fo, j, i, TopologyId::Face(f.clone()))?;
                shell_faces[i].push(j);
            }
        }
        let face_shell = owned(fo, |i| TopologyId::Face(b.faces[i].id.clone()))?;
        let mut lo = vec![None; b.loops.len()];
        let mut face_rings = vec![vec![]; b.faces.len()];
        for (i, f) in b.faces.iter().enumerate() {
            if f.outer_loop.is_none() && !f.inner_loops.is_empty() {
                return Err(topo(
                    TopologyId::Face(f.id.clone()),
                    "holes without outer loop",
                ));
            }
            for l in f.outer_loop.iter().chain(f.inner_loops.iter()) {
                let j = find!(ring, l, Loop);
                own(&mut lo, j, i, TopologyId::Loop(l.clone()))?;
                face_rings[i].push(j);
            }
        }
        let loop_face = owned(lo, |i| TopologyId::Loop(b.loops[i].id.clone()))?;
        let mut cu = vec![None; b.coedges.len()];
        let mut rings = vec![vec![]; b.loops.len()];
        for (i, l) in b.loops.iter().enumerate() {
            if l.coedges.is_empty() {
                return Err(topo(TopologyId::Loop(l.id.clone()), "empty loop"));
            }
            for c in &l.coedges {
                let j = find!(co, c, Coedge);
                own(&mut cu, j, i, TopologyId::Coedge(c.clone()))?;
                rings[i].push(j);
            }
        }
        let co_loop = owned(cu, |i| TopologyId::Coedge(b.coedges[i].id.clone()))?;
        let mut used = vec![false; b.vertices.len()];
        let mut ends = Vec::new();
        for e in &b.edges {
            let a = find!(vert, e.start, Vertex);
            let z = find!(vert, e.end, Vertex);
            used[a] = true;
            used[z] = true;
            ends.push((a, z));
        }
        if let Some(i) = used.iter().position(|x| !*x) {
            return Err(topo(
                TopologyId::Vertex(b.vertices[i].id.clone()),
                "unreferenced vertex",
            ));
        }
        let mut uses = vec![vec![]; b.edges.len()];
        let mut edge_of = Vec::new();
        for (i, c) in b.coedges.iter().enumerate() {
            let j = find!(edge, c.edge, Edge);
            edge_of.push(j);
            uses[j].push(i);
        }
        let mut adj = vec![vec![]; b.faces.len()];
        for (i, v) in uses.iter().enumerate() {
            let face_of = |c: usize| loop_face[co_loop[c]];
            let err = || {
                topo(
                    TopologyId::Edge(b.edges[i].id.clone()),
                    "non-manifold edge or invalid twin pairing",
                )
            };
            match v.as_slice() {
                &[a] if b.shells[face_shell[face_of(a)]].kind == ShellKind::Open
                    && b.coedges[a].twin.is_none() => {}
                &[a, z] => {
                    let (x, y) = (&b.coedges[a], &b.coedges[z]);
                    let (f, g) = (face_of(a), face_of(z));
                    if x.twin.as_ref() != Some(&y.id)
                        || y.twin.as_ref() != Some(&x.id)
                        || x.orientation == y.orientation
                        || face_shell[f] != face_shell[g]
                    {
                        return Err(err());
                    }
                    adj[f].push(g);
                    adj[g].push(f);
                }
                _ => return Err(err()),
            }
        }
        let inc = Self {
            edge_of,
            ends,
            uses,
            rings,
            face_rings,
            shell_faces,
        };
        for (i, cs) in inc.rings.iter().enumerate() {
            for j in 0..cs.len() {
                if inc.directed(b, cs[j]).1 != inc.directed(b, cs[(j + 1) % cs.len()]).0 {
                    return Err(topo(
                        TopologyId::Loop(b.loops[i].id.clone()),
                        "successive coedges do not meet at the same persistent vertex",
                    ));
                }
            }
        }
        for (i, fs) in inc.shell_faces.iter().enumerate() {
            if connected(&adj, fs[0]).len() != fs.len() {
                return Err(topo(
                    TopologyId::Shell(b.shells[i].id.clone()),
                    "face adjacency is disconnected",
                ));
            }
        }
        Ok(inc)
    }
    fn directed(&self, b: &BrepBodyV2, c: usize) -> (usize, usize) {
        let (a, z) = self.ends[self.edge_of[c]];
        if b.coedges[c].orientation == Orientation::Forward {
            (a, z)
        } else {
            (z, a)
        }
    }
}
fn cross(a: Uv, b: Uv, c: Uv) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn dist(a: Uv, b: Uv) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn segments(r: &[Uv]) -> impl Iterator<Item = (Uv, Uv)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}
fn apart(a: Uv, b: Uv, c: Uv, d: Uv, t: f64) -> bool {
    if (0..2).any(|i| a[i].max(b[i]) + t < c[i].min(d[i]) || c[i].max(d[i]) + t < a[i].min(b[i])) {
        return true;
    }
    let side = |a, b, c, d| {
        let k = dist(a, b) * t;
        let m = cross(a, b, c);
        let n = cross(a, b, d);
        m.min(n) > k || m.max(n) < -k
    };
    side(a, b, c, d) || side(c, d, a, b)
}
fn inside(p: Uv, r: &[Uv]) -> bool {
    segments(r)
        .filter(|&(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && (cross(a, b, p) > 0.) == (b[1] > a[1]))
        .count()
        % 2
        == 1
}
// Returns signed area; subtract a nearby origin before summing, including
// when a face uses large UV offsets. No derived mesh participates.
pub(super) fn region(rings: &[Vec<Uv>], orientation: Orientation, t: f64) -> Option<f64> {
    let mut total = 0.;
    for (i, r) in rings.iter().enumerate() {
        if r.len() < 3 {
            return None;
        }
        let mut twice = 0.;
        let mut perimeter = 0.;
        for (j, (a, b)) in segments(r).enumerate() {
            let z = r[(j + 2) % r.len()];
            let l = dist(a, b);
            if l <= t || !l.is_finite() {
                return None;
            }
            // Nearly-collinear *backtracking* invalidates a boundary even if
            // its total signed area is nonzero. Straight subdivisions are OK.
            if cross(a, b, z).abs() <= t * l
                && (b[0] - a[0]) * (z[0] - b[0]) + (b[1] - a[1]) * (z[1] - b[1]) < 0.
            {
                return None;
            }
            for (k, (c, d)) in segments(r).enumerate().skip(j + 2) {
                if !(j == 0 && k + 1 == r.len()) && !apart(a, b, c, d, t) {
                    return None;
                }
            }
            twice += cross(r[0], a, b);
            perimeter += l;
        }
        if !twice.is_finite()
            || twice.abs() <= t * perimeter
            || (twice > 0.) != ((i == 0) == (orientation == Orientation::Forward))
        {
            return None;
        }
        for (j, q) in rings[..i].iter().enumerate() {
            if !segments(r).all(|(a, b)| segments(q).all(|(c, d)| apart(a, b, c, d, t))) {
                return None;
            }
            if inside(r[0], q) != (j == 0) || inside(q[0], r) {
                return None;
            }
        }
        total += 0.5 * twice;
    }
    (total.is_finite() && total.abs() > t * t).then_some(total)
}
fn in_d(x: f64, d: ParameterRange, t: f64) -> bool {
    x.is_finite() && x >= d.min - t && x <= d.max + t
}
fn frame_p(f: Plane, uv: Uv) -> Vec3 {
    f.origin + f.x_axis * uv[0] + f.y_axis * uv[1]
}
fn checked_plane(f: &Face) -> Check<Plane> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported("nonplanar trimmed face"));
    };
    RigidPlacement::try_from(frame)
        .map_err(|_| geom(TopologyId::Face(f.id.clone()), "invalid surface frame"))?;
    Ok(frame)
}
// Affine lifted segments have their maximum deviation at an endpoint.
fn planar_area(b: &BrepBodyV2, a: &Links, fi: usize, frame: Plane, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let id = || TopologyId::Face(f.id.clone());
    let mut loops = vec![];
    for &li in &a.face_rings[fi] {
        let mut uv = vec![];
        let mut prev = None;
        let mut first = None;
        for &ci in &a.rings[li] {
            let c = &b.coedges[ci];
            let e = &b.edges[a.edge_of[ci]];
            let Curve3D::Line { start, end } = e.curve else {
                return Err(unsupported("nonlinear planar boundary"));
            };
            let PCurve2D::Line {
                start: u,
                end: v,
                domain,
            } = c.pcurve
            else {
                return Err(unsupported("nonlinear planar pcurve"));
            };
            if !range(domain)
                || ![u, v]
                    .iter()
                    .all(|q| in_d(q[0], f.domain.u, t) && in_d(q[1], f.domain.v, t))
            {
                return Err(geom(
                    TopologyId::Coedge(c.id.clone()),
                    "invalid pcurve domain or endpoints outside face domain",
                ));
            }
            let (s, z) = if c.orientation == Orientation::Forward {
                (e.domain.min, e.domain.max)
            } else {
                (e.domain.max, e.domain.min)
            };
            if !fits(frame_p(frame, u), start.lerp(end, s), t)
                || !fits(frame_p(frame, v), start.lerp(end, z), t)
            {
                return Err(geom(
                    TopologyId::Coedge(c.id.clone()),
                    "3D edge and lifted UV trim disagree",
                ));
            }
            if prev.is_some_and(|p| dist(p, u) > t) {
                return Err(geom(id(), "UV loop has a gap"));
            }
            prev = Some(v);
            first.get_or_insert(u);
            uv.push(u);
        }
        if !matches!((prev,first),(Some(z),Some(s)) if dist(z,s)<=t) {
            return Err(geom(id(), "UV loop not closed"));
        }
        loops.push(uv);
    }
    if loops.is_empty() {
        return Err(geom(id(), "plane requires finite outer trim"));
    }
    region(&loops, f.orientation, t).ok_or_else(|| {
        geom(
            id(),
            "invalid region: winding, size, separation or containment",
        )
    })
}
fn topo_invariants(b: &BrepBodyV2, a: &Links) -> Check<()> {
    // Links of a vertex must be one cycle (interior) or one path (boundary).
    // Nodes are edge *ends*, distinguishing the two ends of a periodic edge.
    let mut adj = vec![vec![]; 2 * b.edges.len()];
    let mut per_vertex = vec![vec![]; b.vertices.len()];
    for (i, &(s, z)) in a.ends.iter().enumerate() {
        per_vertex[s].push(2 * i);
        per_vertex[z].push(2 * i + 1);
    }
    let begin = |c: usize| {
        2 * a.edge_of[c] + usize::from(b.coedges[c].orientation == Orientation::Reversed)
    };
    for ring in &a.rings {
        for j in 0..ring.len() {
            let i = begin(ring[j]) ^ 1;
            let k = begin(ring[(j + 1) % ring.len()]);
            adj[i].push(k);
            adj[k].push(i);
        }
    }
    for (i, nodes) in per_vertex.iter().enumerate() {
        let n1 = nodes.iter().filter(|&&v| adj[v].len() == 1).count();
        if !matches!(n1, 0 | 2)
            || nodes.iter().any(|&v| !(1..=2).contains(&adj[v].len()))
            || connected(&adj, nodes[0]).len() != nodes.len()
        {
            return Err(topo(
                TopologyId::Vertex(b.vertices[i].id.clone()),
                "disconnected or branched vertex link",
            ));
        }
    }
    for (si, faces) in a.shell_faces.iter().enumerate() {
        // Naturally boundaryless supports have a known intrinsic topology,
        // not a fake disk face in an artificial V-E+F cell decomposition.
        if faces.len() == 1 && a.face_rings[faces[0]].is_empty() {
            continue;
        }
        let mut vertices = BTreeSet::new();
        let mut edges = BTreeSet::new();
        let mut fc = 0_i64;
        for &fi in faces {
            fc += 1 - b.faces[fi].inner_loops.len() as i64;
            for &li in &a.face_rings[fi] {
                for &ci in &a.rings[li] {
                    let ei = a.edge_of[ci];
                    edges.insert(ei);
                    let (x, y) = a.ends[ei];
                    vertices.insert(x);
                    vertices.insert(y);
                }
            }
        }
        let mut badj = BTreeMap::<usize, Vec<usize>>::new();
        for &ei in &edges {
            if a.uses[ei].len() == 1 {
                let (x, y) = a.ends[ei];
                badj.entry(x).or_default().push(y);
                badj.entry(y).or_default().push(x);
            }
        }
        let mut seen = BTreeSet::new();
        let mut boundaries = 0_i64;
        for (&v, nn) in &badj {
            if nn.len() != 2 {
                return Err(topo(
                    TopologyId::Shell(b.shells[si].id.clone()),
                    "boundary is not a simple cycle",
                ));
            }
            if !seen.contains(&v) {
                boundaries += 1;
                let mut stk = vec![v];
                while let Some(n) = stk.pop() {
                    if seen.insert(n) {
                        stk.extend(badj[&n].iter().copied());
                    }
                }
            }
        }
        let defect = 2 - boundaries - (vertices.len() as i64 - edges.len() as i64 + fc);
        if defect < 0
            || defect % 2 != 0
            || ((boundaries > 0) != (b.shells[si].kind == ShellKind::Open))
        {
            return Err(topo(
                TopologyId::Shell(b.shells[si].id.clone()),
                "Euler characteristic or declared closure is inconsistent",
            ));
        }
    }
    Ok(())
}

#[path = "validate/analytic.rs"]
mod analytic;
use analytic::{aerr, Trace, harmonic, trace_edge, trace_curve, check_edges, check_edges_except, curved_patch, solid_analytic};
pub(super) use analytic::{finite_open_cylinder, hemisphere_support};
#[path = "validate/mixed_prism_proof.rs"]
mod mixed_prism_proof;
use mixed_prism_proof::{cap_area, mixed_prism, translated_caps};
#[path = "validate_translated_collar.rs"]
mod translated_collar;
pub(super) use translated_collar::certificate as translated_collar_proof;
/// Recover a translated section using the same complete finite-edge proof
/// as native mixed-prism validation, not a cap normal or edge-name guess.
/// The input has already passed full native validation.
pub(super) fn translated_edit_caps(
    b: &BrepBodyV2,
    base: usize,
    t: f64,
) -> Check<Option<(usize, Vec3)>> {
    let links = Links::build(b)?;
    let areas = mixed_prism_proof::mixed_prism_areas(b, &links, t)?;
    mixed_prism_proof::translated_section(b, &links, &areas, Some(base), t)
}
#[path = "validate/planar_intersection.rs"]
mod planar_intersection;
use planar_intersection::{uv_on, planar_shell};
#[path = "validate/convex_quad.rs"]
mod convex_quad;
/// Exact native convex face-boundary proof used by explicit exchange copies.
pub(crate) fn certify_convex_quad_boundary(b:&BrepBodyV2)->Check<()> {
    let a=Links::build(b)?;
    topo_invariants(b,&a)?;
    convex_quad::certify(b,&a)
}

#[path = "validate/spline_patch.rs"]
mod spline_patch;
use spline_patch::{check_homogeneous, rational_patch, ruled_strip_certificate, revolution_patch, affine_nurbs_certificate};
pub(super) use spline_patch::{ruled_strip_target};
/// Full native NURBS sheet exchange: prove actual topology, regularity and
/// complete isoparametric edge masters even when an authored sheet uses the
/// lightweight interactive marker. The marker itself grants no authority.
pub(crate) fn certify_native_natural_sheet(b:&BrepBodyV2,t:f64)->Check<()> {
    if b.shells.len()!=1||b.shells[0].kind!=ShellKind::Open||b.faces.len()!=1
        ||!matches!(b.faces[0].surface,Surface3D::NurbsSurface{..}) {
        return Err(unsupported("requires a single naturally bounded NURBS sheet"));
    }
    let links=Links::build(b)?;
    topo_invariants(b,&links)?;
    rational_patch(b,&links,0,t)
}

#[path = "validate/height_graph_proof.rs"]
mod height_graph_proof;
use height_graph_proof::{height_graph};
pub(super) use height_graph_proof::{closed_graph_candidate};
#[path = "validate/component_proof.rs"]
mod component_proof;
use component_proof::{polyhedral_components};
#[path = "validate/nested_line_prism.rs"]
mod nested_line_prism;
pub(super) use nested_line_prism::clearance as nested_prism_clearance;
/// The native finite prism proof also certifies each lifted trim point;
/// this identifies the stable local-anchor mass integration path without
/// widening the existing exact UV-domain checks.
pub(super) fn verified_nested_line_prism(b: &BrepBodyV2, t: f64) -> bool {
    nested_line_prism::candidate(b) && nested_line_prism::certify(b, t).is_ok()
}


/// The convex exchange profile needs this specific certificate even when
/// the interactive native validator also admits a finite concave prism.
pub(super) fn strict_convex_components(b: &BrepBodyV2, t: f64) -> Check<()> {
    validate(b, t)?;
    let links = Links::build(b)?;
    topo_invariants(b, &links)?;
    check_edges(b, &links, t)?;
    polyhedral_components(b, &links, t)
}

#[path = "validate/rational_sector.rs"]
mod rational_sector;
use rational_sector::{rational_sector_prism};
#[path = "validate/affine_reduction.rs"]
mod affine_reduction;
use affine_reduction::{affine_uv, affine_3d};

/// Certify the supported manifold/geometry subset, in body-local metres.
/// No points are welded, no display meshes are consulted and caller data
/// is never repaired. Unsupported geometry is distinct from malformed data.
/// Check a planar outer shell without dispatching on legacy shell labels.
/// A persistent STEP label is not evidence for topology or UV incidence.
pub(super) fn validate_planar_outer_records(b: &BrepBodyV2, t: f64) -> Check<()> {
    if !matches!(b.shells.as_slice(), [s] if s.kind == ShellKind::Outer) {
        return Err(unsupported("requires one planar outer shell"));
    }
    let links = Links::build(b)?;
    topo_invariants(b, &links)?;
    for f in &b.faces {
        if !range(f.domain.u) || !range(f.domain.v) {
            return Err(aerr(f, "invalid face domain"));
        }
    }
    check_edges(b, &links, t)?;
    planar_shell(b, &links, 0, t)
}

pub fn validate(b: &BrepBodyV2, tolerance: f64) -> Check<()> {
    let t = tolerance;
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a finite positive length".into(),
        });
    }
    if super::native_subd::candidate(b) { return super::native_subd::validate_cage(b); }
    if super::section_sweep::factored(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::section_sweep::certificate(b, t).map(|_| ());
    }
    if finite_open_cylinder(b) {
        // A fitted or legacy shell label cannot stand in for the four
        // actual directed cylinder trims or their real 3D masters.
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        check_edges(b, &links, t)?;
        let face = &b.faces[0];
        for domain in [face.domain.u, face.domain.v] {
            if !range(domain) {
                return Err(aerr(face, "invalid face domain"));
            }
        }
        return curved_patch(b, &links, 0, t);
    }
    if super::boolean::periodic_strip_cut::is_planar_product(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::boolean::periodic_strip_cut::verify_planar_product(b, t).map(|_| ());
    }
    if super::spline_trim::candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::spline_trim::verify(b);
    }
    if super::surface_trim::candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::surface_trim::verify(b, t);
    }
    if super::hemisphere_shell::open_support(b).is_some() {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        check_edges(b, &links, t)?;
        return curved_patch(b, &links, 0, t);
    }
    if super::hemisphere_shell::candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::hemisphere_shell::certificate(b, t).map(|_| ());
    }
    if super::revolved_sector_solid::candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::revolved_sector_solid::certificate(b, t).map(|_| ());
    }
    if super::extra_primitives::candidate(b) {
        return super::extra_primitives::certificate(b);
    }
    if super::extra_surface_ops::candidate(b) {
        return super::extra_surface_ops::certificate(b);
    }
    if super::fillet::edge_fillet_rim::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::fillet::edge_fillet_rim::certificate(b,t).map(|_|());
    }
    if super::fillet::spherical_star::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::fillet::spherical_star::certificate(b,t).map(|_|());
    }
    if super::subd_limit::periodic::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::subd_limit::periodic::certificate(b,t).map(|_|());
    }
    if super::subd_limit::sheet_candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::subd_limit::certify_sheet(b,t);
    }
    if super::oblique_collar::candidate(b) && super::oblique_collar::certify(b,t).is_ok() {
        let a = Links::build(b)?;
        return topo_invariants(b, &a);
    }
    if super::boolean::oblique_cylinder::candidate(b)
        && super::boolean::oblique_cylinder::proof(b, t).is_ok()
    {
        let a = Links::build(b)?;
        return topo_invariants(b, &a);
    }
    if super::boolean::level_graph_cone::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::boolean::level_graph_cone::certificate(b,t).map(|_|());
    }
    if super::boolean::level_graph_cylinder::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::boolean::level_graph_cylinder::certificate(b,t).map(|_|());
    }
    if super::boolean::height_partition::candidate(b) {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        return super::boolean::height_partition::certificate(b, t).map(|_| ());
    }
    if super::rounded_corner_band::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::rounded_corner_band::certificate(b,t).map(|_|());
    }
    if super::ruled_tower::candidate(b) {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        return super::ruled_tower::certify(b, t);
    }
    if super::rounded_rectangle_loft::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::rounded_rectangle_loft::certificate(b,t).map(|_|());
    }
    if super::section_sweep::candidate(b) {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        return super::section_sweep::certificate(b, t).map(|_| ());
    }
    if b.faces.len() == 5
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 1
        && b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count()
            == 2
    {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        return rational_sector_prism(b, &a, t);
    }
    if let ([shell], [f]) = (b.shells.as_slice(), b.faces.as_slice()) {
        if shell.kind == ShellKind::Open
            && !f.inner_loops.is_empty()
            && matches!(&f.surface, Surface3D::NurbsSurface { surface: s }
                if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3))
        {
            if super::affine_trim::open_with_hole(b, f).is_none() {
                return Err(unsupported(
                    "trimmed quadratic sheet needs an exactly affine chart and linear UV trims",
                ));
            }
            let links = Links::build(b)?;
            topo_invariants(b, &links)?;
            return affine_nurbs_certificate(b, &links, t);
        }
    }
    if let Some(proof) = super::fillet::variable_fillet::certified_closed_variable_fillet(b, t) {
        return proof;
    }
    if let Some(Ok(_)) = super::fillet::oblique_edge_roll::proof(b, t) {
        return Ok(());
    }
    if let Some(proof) = weighted_closed_ridge_certificate(b, t) {
        return proof.map(|_| ());
    }
    if closed_graph_candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        let i = b
            .faces
            .iter()
            .position(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .ok_or_else(|| unsupported("missing roof"))?;
        let Surface3D::NurbsSurface { surface: s } = &b.faces[i].surface else {
            return Err(unsupported("missing actual roof"));
        };
        if !(1..=16).contains(&s.degree_u)
            || !(1..=16).contains(&s.degree_v)
            || s.num_u != s.degree_u + 1
            || s.num_v != s.degree_v + 1
            || !s.control_points.iter().all(|p| p.weight == 1.)
        {
            return Err(unsupported(
                "curved shell needs a bounded unit-weight Bezier height graph",
            ));
        }
        return height_graph(b, &links, i, t);
    }
    if super::boolean::mixed_trim::planar_graph_candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::boolean::mixed_trim::certify_planar_graph_trim(b, t);
    }
    if super::edit::bezier_prism_candidate(b) {
        let links=Links::build(b)?;
        topo_invariants(b,&links)?;
        return super::edit::certified_bezier_prism(b,t).map(|_|());
    }
    // These verification-only changes of coordinates do not change a
    // canonical record. Apply at most once: every matching variant is
    // eliminated before recursion; failures are returned without repair.
    let uv_splines = b
        .coedges
        .iter()
        .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }));
    let linear_traces = !b.faces.iter().any(|f| {
        matches!(
            f.surface,
            Surface3D::NurbsSurface { .. } | Surface3D::RevolvedSurface { .. }
        )
    }) && b
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }));
    if uv_splines || linear_traces {
        let mut exact = b.clone();
        if uv_splines {
            for c in &mut exact.coedges {
                if let Some(line) = affine_uv(&c.pcurve)? {
                    c.pcurve = line
                }
            }
        }
        if linear_traces {
            for e in &mut exact.edges {
                if let Some(line) = affine_3d(e)? {
                    e.curve = line;
                    e.domain = ParameterRange { min: 0., max: 1. }
                }
            }
        }
        return validate(&exact, t);
    }
    let a = Links::build(b)?;
    topo_invariants(b, &a)?;
    if let Some(grid)=super::circular_grid::Grid::read(b){
        // Compare indexed incidence, never names. The regenerated chart
        // certifies shared trims and all 3D masters including the seam.
        let proof=grid.build(b,t)?;
        let links=Links::build(&proof)?;
        if a.edge_of!=links.edge_of || a.ends!=links.ends || a.uses!=links.uses ||
           a.rings!=links.rings || a.face_rings!=links.face_rings || a.shell_faces!=links.shell_faces ||
           b.shells[0].kind!=ShellKind::Outer || b.vertices.len()!=proof.vertices.len() ||
           b.vertices.iter().zip(&proof.vertices).any(|(x,y)|(x.position-y.position).length()>t) ||
           b.edges.iter().zip(&proof.edges).enumerate().any(|(i,(x,y))|{
               // A rail is defined by the two stored vertices. The chart
               // already checks their locations against the ideal cylinder.
               // Recomputing sin/cos need not give identical bits across hosts.
               x.domain!=y.domain || match (&x.curve,&y.curve) {
                   (Curve3D::Line{start,end},Curve3D::Line{..})=>{
                       let (u,v)=a.ends[i];
                       *start!=b.vertices[u].position || *end!=b.vertices[v].position
                   }
                   _=>x.curve!=y.curve
               }
           }) ||
           b.coedges.iter().zip(&proof.coedges).any(|(x,y)|x.orientation!=y.orientation||x.pcurve!=y.pcurve) ||
           b.faces.iter().zip(&proof.faces).any(|(x,y)|x.orientation!=y.orientation||x.surface!=y.surface||x.domain!=y.domain||!x.inner_loops.is_empty()){
            return Err(unsupported("inconsistent cylindrical grid trims"));
        }
        return Ok(());
    }
    if b.shells.len() == 1 && b.shells[0].kind == ShellKind::Void {
        return Err(topo(
            TopologyId::Shell(b.shells[0].id.clone()),
            "void shell without enclosing material",
        ));
    }
    for f in &b.faces {
        if !range(f.domain.u) || !range(f.domain.v) {
            return Err(aerr(f, "invalid face domain"));
        }
    }
    if b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && b.faces.len() == 1
        && matches!(b.faces[0].surface, Surface3D::RevolvedSurface { .. })
    {
        return revolution_patch(b, &a, t);
    }
    if super::sweep_extrude::wall_candidate(b) {
        for i in 0..b.faces.len(){rational_patch(b,&a,i,t)?;}
        return super::sweep_extrude::certify_wall(b,t);
    }
    if ruled_strip_target(b) {
        return ruled_strip_certificate(b, &a, t);
    }
    if closed_ridge_proof::candidate(b) {
        return closed_ridge_proof::certify(b, &a, t).map(|_| ());
    }
    if b.shells.len() > 1 {
        check_edges(b, &a, t)?;
        match polyhedral_components(b, &a, t) {
            Ok(()) => return Ok(()),
            Err(_) if orthogonal_box_void::candidate(b) => return orthogonal_box_void::certify(b, &a, t),
            Err(_) if nested_line_prism::candidate(b) => return nested_line_prism::certify(b, t),
            Err(e) => return Err(e),
        }
    }
    if b.faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
    {
        if convex_quad::candidate(b) && convex_quad::certify(b,&a).is_ok() {return Ok(());}
        if b.faces.len() == 1 && b.shells[0].kind == ShellKind::Open {
            match rational_patch(b, &a, 0, t) {
                Ok(()) => return Ok(()),
                Err(BrepV2Error::UnsupportedGeometry { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        let roofs = b
            .faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match &f.surface {
                Surface3D::NurbsSurface { surface } if surface.num_u >= 3 && surface.num_v >= 3 => {
                    Some(i)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if let [i] = roofs.as_slice() {
            return height_graph(b, &a, *i, t);
        }
        // A low-degree authored graph can be genuinely curved (e.g.
        // a 2×2 Sweep2 saddle). Admit it only on the same closed-roof
        // proof. A different low-degree family still reaches its
        // existing affine certificate instead of inheriting this proof's
        // narrower roof constraints.
        if super::boolean::height_partition::canonical_stock_hint(b, t) {
            if let Some(i) = b.faces.iter().position(|f| matches!(f.surface, Surface3D::NurbsSurface { .. })) {
                if height_graph(b, &a, i, t).is_ok() {
                    return Ok(());
                }
            }
        }
        return affine_nurbs_certificate(b, &a, t);
    }
    check_edges(b, &a, t)?;
    if sphere_seam::candidate(b) {
        return sphere_seam::certify(b, &a, t);
    }
    if super::boolean::curved_opening::candidate(b) {
        return super::boolean::curved_opening::certify(b, t);
    }
    let fs = &a.shell_faces[0];
    if fs
        .iter()
        .all(|&i| matches!(b.faces[i].surface, Surface3D::Plane { .. }))
    {
        return planar_shell(b, &a, 0, t);
    }
    if b.shells[0].kind == ShellKind::Open
        && b.faces.iter().any(|f|matches!(f.surface,Surface3D::ExtrudedSurface{..}))
        && b.faces.iter().all(|f|matches!(f.surface,Surface3D::Plane{..}|Surface3D::ExtrudedSurface{..}))
    {
        // A truly uncapped analytic translated wall is valid iff its
        // actual directed planar boundaries close into a certified solid.
        return super::edit::close_analytic_open(b,"__open_wall_certificate",t).map(|_|());
    }
    if b.shells[0].kind != ShellKind::Outer {
        return Err(unsupported("open nonplanar shell certificate"));
    }
    if fs
        .iter()
        .any(|&i| matches!(b.faces[i].surface, Surface3D::ExtrudedSurface { .. }))
    {
        return match mixed_prism(b, &a, t) {
            Err(e @ BrepV2Error::UnsupportedGeometry { .. }) => {
                if translated_collar::with_links(b, &a, t).is_some() { Ok(()) } else { Err(e) }
            }
            result => result,
        };
    }
    solid_analytic(b, &a, fs, t)
}

#[cfg(test)]
#[path = "validate_tests.rs"]
pub(super) mod tests;

#[path = "orthogonal_box_void.rs"]
mod orthogonal_box_void;

pub(super) fn verified_orthogonal_box_void(b: &BrepBodyV2, t: f64) -> bool {
    orthogonal_box_void::candidate(b)
        && Links::build(b).is_ok_and(|a| orthogonal_box_void::certify(b, &a, t).is_ok())
}

#[path = "sealed_cardinal_box_void.rs"]
mod sealed_cardinal_box_void;

pub(super) fn cardinal_outer_box_bounds(b: &BrepBodyV2, t: f64) -> Option<[[f64; 3]; 2]> {
    sealed_cardinal_box_void::outer_box_bounds(b, t)
}

pub(super) use sealed_cardinal_box_void::SealedCardinalBoxVoidProof;

/// Bounded native receipt: only two cardinal rectangular shells with exact
/// authored edge/chart coincidence and strictly interior cavity clearance.
pub(super) fn sealed_cardinal_box_void(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<SealedCardinalBoxVoidProof>> {
    if !sealed_cardinal_box_void::candidate(b) {
        return None;
    }
    Some((|| {
        if !t.is_finite() || t <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "tolerance",
                reason: "expected a finite positive length".into(),
            });
        }
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        check_edges(b, &links, t)?;
        sealed_cardinal_box_void::certify(b, &links, t)
    })())
}

#[path = "closed_ridge_proof.rs"]
mod closed_ridge_proof;

#[cfg(test)]
#[path = "closed_ridge_cert_tests.rs"]
pub(super) mod closed_ridge_cert_tests;

pub(super) use closed_ridge_proof::ClosedRidgeProof;

pub(super) fn closed_ridge_certificate(b: &BrepBodyV2, t: f64) -> Option<Check<ClosedRidgeProof>> {
    if !closed_ridge_proof::candidate(b) {
        return None;
    }
    Some((|| {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        closed_ridge_proof::certify(b, &links, t)
    })())
}

pub(super) use closed_ridge_proof::BoundedRationalClosedRidgeProof;

#[cfg(test)]
pub(super) fn experimental_rational_ridge_proof(
    b: &BrepBodyV2,
    t: f64,
) -> Check<BoundedRationalClosedRidgeProof> {
    let a = Links::build(b)?;
    topo_invariants(b, &a)?;
    closed_ridge_proof::certify_rational(b, &a, t)
}

pub(super) enum ClosedRidgeExchangeProof {
    Unit(ClosedRidgeProof),
    ExactThreeHalves(BoundedRationalClosedRidgeProof),
}

pub(super) fn weighted_closed_ridge_certificate(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<BoundedRationalClosedRidgeProof>> {
    if !closed_ridge_proof::candidate(b)
        || !b.faces.iter().any(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface { surface }
            if surface.control_points.iter().any(|p| p.weight != 1.))
        })
    {
        return None;
    }
    Some((|| {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        closed_ridge_proof::certify_rational(b, &a, t)
    })())
}

pub(super) fn closed_ridge_exchange_proof(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<ClosedRidgeExchangeProof>> {
    if let Some(rational) = weighted_closed_ridge_certificate(b, t) {
        return Some(rational.map(ClosedRidgeExchangeProof::ExactThreeHalves));
    }
    closed_ridge_certificate(b, t).map(|result| result.map(ClosedRidgeExchangeProof::Unit))
}


#[cfg(test)]
#[path = "validate/open_cylinder_labels.rs"]
mod open_cylinder_labels;
