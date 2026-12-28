//! Exact primitive B-Reps, in body-local metres. A placement is never baked
//! into geometry. Topology IDs are stable for the same primitive layout and
//! scoped by the caller-provided body ID.
use super::*;
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};

type Result<T> = std::result::Result<T, BrepV2Error>;
use Orientation::{Forward, Reversed};

fn range(min: f64, max: f64) -> ParameterRange {
    ParameterRange { min, max }
}
fn domain(u0: f64, u1: f64, v0: f64, v1: f64) -> SurfaceDomain {
    SurfaceDomain {
        u: range(u0, u1),
        v: range(v0, v1),
    }
}
fn frame(origin: Vec3, x_axis: Vec3, y_axis: Vec3) -> Plane {
    Plane {
        origin,
        x_axis,
        y_axis,
        normal: x_axis.cross(y_axis),
    }
}
fn trim(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: range(0., 1.),
    }
}
fn check_length(field: &'static str, value: f64) -> Result<()> {
    if value.is_finite() && value > 0. {
        Ok(())
    } else {
        Err(BrepV2Error::InvalidParameter {
            field,
            reason: "expected a finite, positive local length".into(),
        })
    }
}
fn representable(value: f64, operation: &'static str) -> Result<()> {
    if value.is_normal() && value > 0. {
        Ok(())
    } else {
        Err(BrepV2Error::UnsupportedDegeneracy {
            operation,
            reason: "primitive scale is outside the representable normal f64 range".into(),
        })
    }
}

pub(super) struct Builder {
    body: BrepBodyV2,
    // per edge: first use; used once more thereafter. Construct both twin
    // IDs here rather than duplicating pairing tables in each constructor.
    uses: Vec<Vec<usize>>,
}
impl Builder {
    pub(super) fn new(id: BodyId, placement: RigidPlacement) -> Result<Self> {
        if id.0.trim().is_empty() {
            return Err(BrepV2Error::InvalidParameter {
                field: "id",
                reason: "empty body ID".into(),
            });
        }
        Ok(Self {
            body: BrepBodyV2 {
                schema: BrepSchemaV2::V2,
                id,
                placement,
                shells: vec![],
                faces: vec![],
                loops: vec![],
                coedges: vec![],
                edges: vec![],
                vertices: vec![],
            },
            uses: vec![],
        })
    }
    pub(super) fn vertex(&mut self, p: Vec3) -> usize {
        let i = self.body.vertices.len();
        self.body.vertices.push(Vertex {
            id: VertexId(format!("v{i}")),
            position: p,
        });
        i
    }
    pub(super) fn edge(&mut self, start: usize, end: usize, curve: Curve3D, domain: ParameterRange) -> usize {
        let i = self.body.edges.len();
        self.body.edges.push(Edge {
            id: EdgeId(format!("e{i}")),
            start: self.body.vertices[start].id.clone(),
            end: self.body.vertices[end].id.clone(),
            curve,
            domain,
        });
        self.uses.push(vec![]);
        i
    }
    pub(super) fn line(&mut self, a: usize, b: usize) -> usize {
        self.edge(
            a,
            b,
            Curve3D::Line {
                start: self.body.vertices[a].position,
                end: self.body.vertices[b].position,
            },
            range(0., 1.),
        )
    }
    fn circle(&mut self, v: usize, frame: Plane, radius: f64) -> usize {
        self.edge(v, v, Curve3D::Circle { frame, radius }, range(0., TAU))
    }
    fn boundary_loop(
        &mut self,
        boundary: impl IntoIterator<Item = (usize, Orientation, PCurve2D)>,
    ) -> LoopId {
        let i = self.body.loops.len();
        let loop_id = LoopId(format!("l{i}"));
        let mut coedges = vec![];
        for (edge, sense, pcurve) in boundary {
            let j = self.body.coedges.len();
            let id = CoedgeId(format!("c{j}"));
            self.uses[edge].push(j);
            coedges.push(id.clone());
            self.body.coedges.push(Coedge {
                id,
                edge: self.body.edges[edge].id.clone(),
                twin: None,
                orientation: sense,
                pcurve,
            });
        }
        self.body.loops.push(Loop {
            id: loop_id.clone(),
            coedges,
        });
        loop_id
    }
    pub(super) fn sheet_hole(&mut self, boundary: Vec<(usize, Orientation, PCurve2D)>) {
        let id = self.boundary_loop(boundary);
        self.body.faces[0].inner_loops.push(id);
    }
    pub(super) fn face(
        &mut self,
        surface: Surface3D,
        domain: SurfaceDomain,
        orientation: Orientation,
        boundary: impl IntoIterator<Item = (usize, Orientation, PCurve2D)>,
    ) {
        let i = self.body.faces.len();
        let loop_id = self.boundary_loop(boundary);
        self.body.faces.push(Face {
            id: FaceId(format!("f{i}")),
            surface,
            domain,
            orientation,
            outer_loop: Some(loop_id),
            inner_loops: vec![],
        });
    }
    fn cap(&mut self, frame: Plane, r: f64, e: usize, sense: Orientation) {
        self.face(
            Surface3D::Plane { frame },
            domain(-r, r, -r, r),
            sense,
            [(
                e,
                sense,
                PCurve2D::Arc {
                    center: [0., 0.],
                    radius: r,
                    angles: range(0., TAU),
                    reversed: sense == Reversed,
                },
            )],
        );
    }
    pub(super) fn finish_sheet(mut self) -> BrepBodyV2 {
        self.body.shells.push(Shell {
            id: ShellId("s0".into()),
            kind: ShellKind::Open,
            faces: vec![self.body.faces[0].id.clone()],
        });
        self.body
    }
    pub(super) fn finish(mut self) -> Result<BrepBodyV2> {
        for (e, pair) in self.uses.iter().enumerate() {
            let cs = &mut self.body.coedges;
            match pair.as_slice() {
                [a, b] if cs[*a].orientation != cs[*b].orientation => {
                    cs[*a].twin = Some(cs[*b].id.clone());
                    cs[*b].twin = Some(cs[*a].id.clone());
                }
                _ => {
                    return Err(BrepV2Error::InvalidTopology {
                        entity: TopologyId::Edge(self.body.edges[e].id.clone()),
                        reason: "primitive edge requires two opposite uses".into(),
                    })
                }
            }
        }
        self.body.shells.push(Shell {
            id: ShellId("s0".into()),
            kind: ShellKind::Outer,
            faces: self.body.faces.iter().map(|f| f.id.clone()).collect(),
        });
        Ok(self.body)
    }
}

/// Box in [0,dx] × [0,dy] × [0,dz].
pub fn create_box(
    id: BodyId,
    placement: RigidPlacement,
    dx: f64,
    dy: f64,
    dz: f64,
) -> Result<BrepBodyV2> {
    for (k, d) in [("dx", dx), ("dy", dy), ("dz", dz)] {
        check_length(k, d)?;
    }
    representable(dx * dy * dz, "create_box")?;
    let mut b = Builder::new(id, placement)?;
    for n in 0..8 {
        b.vertex(Vec3::new(
            if n & 1 == 0 { 0. } else { dx },
            if n & 2 == 0 { 0. } else { dy },
            if n & 4 == 0 { 0. } else { dz },
        ));
    }
    let (x, y, z) = (Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z());
    let mut edges = BTreeMap::new();
    for (corners, u, v, w, h) in [
        ([0, 2, 3, 1], y, x, dy, dx),
        ([4, 5, 7, 6], x, y, dx, dy),
        ([0, 1, 5, 4], x, z, dx, dz),
        ([2, 6, 7, 3], z, x, dz, dx),
        ([0, 4, 6, 2], z, y, dz, dy),
        ([1, 3, 7, 5], y, z, dy, dz),
    ] {
        let s = frame(b.body.vertices[corners[0]].position, u, v);
        let uv = [[0., 0.], [w, 0.], [w, h], [0., h]];
        let mut uses = vec![];
        for i in 0..4 {
            let j = (i + 1) % 4;
            let (a, c) = (corners[i], corners[j]);
            let key = (a.min(c), a.max(c));
            let e = *edges.entry(key).or_insert_with(|| b.line(key.0, key.1));
            uses.push((
                e,
                if a < c { Forward } else { Reversed },
                trim(uv[i], uv[j]),
            ));
        }
        b.face(
            Surface3D::Plane { frame: s },
            domain(0., w, 0., h),
            Forward,
            uses,
        );
    }
    b.finish()
}

/// Cardinal box in one definition-local datum. Each coordinate comes from
/// the shared endpoint table, not from adding a rounded origin and extent.
/// Face frames have zero tangent origin; UV endpoints are the same stored
/// coordinates as master vertices. This preserves the exact lift identity.
pub(super) fn create_box_endpoints(id: BodyId, lo: [f64; 3], hi: [f64; 3]) -> Result<BrepBodyV2> {
    for i in 0..3 {
        check_length("box endpoint span", hi[i] - lo[i])?;
    }
    representable(
        (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]),
        "create_box_endpoints",
    )?;
    let mut b = Builder::new(id, RigidPlacement::try_from(Plane::xy())?)?;
    let points: [Vec3; 8] = std::array::from_fn(|n| {
        let a: [f64; 3] = std::array::from_fn(|k| if n & (1 << k) == 0 { lo[k] } else { hi[k] });
        Vec3::new(a[0], a[1], a[2])
    });
    for point in points {
        b.vertex(point);
    }
    let axes = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let xyz = |p: Vec3| [p.x, p.y, p.z];
    let mut edges = BTreeMap::new();
    for (corners, u, v) in [
        ([0, 2, 3, 1], 1, 0),
        ([4, 5, 7, 6], 0, 1),
        ([0, 1, 5, 4], 0, 2),
        ([2, 6, 7, 3], 2, 0),
        ([0, 4, 6, 2], 2, 1),
        ([1, 3, 7, 5], 1, 2),
    ] {
        let normal_axis = 3 - u - v;
        let mut origin = [0.; 3];
        origin[normal_axis] = xyz(points[corners[0]])[normal_axis];
        let s = frame(Vec3::new(origin[0], origin[1], origin[2]), axes[u], axes[v]);
        let uv = corners.map(|i| {
            let a = xyz(points[i]);
            [a[u], a[v]]
        });
        let mut uses = vec![];
        for i in 0..4 {
            let j = (i + 1) % 4;
            let (a, c) = (corners[i], corners[j]);
            let key = (a.min(c), a.max(c));
            let e = *edges.entry(key).or_insert_with(|| b.line(key.0, key.1));
            uses.push((
                e,
                if a < c { Forward } else { Reversed },
                trim(uv[i], uv[j]),
            ));
        }
        b.face(
            Surface3D::Plane { frame: s },
            domain(lo[u], hi[u], lo[v], hi[v]),
            Forward,
            uses,
        );
    }
    b.finish()
}

/// Circular cylinder, bottom at z=0, top at z=height. Its real straight
/// seam has two distinct UV trims on the same cylindrical face.
pub fn create_cylinder(
    id: BodyId,
    placement: RigidPlacement,
    radius: f64,
    height: f64,
) -> Result<BrepBodyV2> {
    check_length("radius", radius)?;
    check_length("height", height)?;
    representable(PI * radius * radius * height, "create_cylinder")?;
    let mut b = Builder::new(id, placement)?;
    let bottom = Plane::xy();
    let top = Plane {
        origin: Vec3::new(0., 0., height),
        ..bottom
    };
    let a = b.vertex(Vec3::new(radius, 0., 0.));
    let c = b.vertex(Vec3::new(radius, 0., height));
    let e0 = b.circle(a, bottom, radius);
    let e1 = b.circle(c, top, radius);
    let seam = b.line(a, c);
    b.face(
        Surface3D::Cylinder {
            frame: bottom,
            radius,
        },
        domain(0., TAU, 0., height),
        Forward,
        [
            (e0, Forward, trim([0., 0.], [TAU, 0.])),
            (seam, Forward, trim([TAU, 0.], [TAU, height])),
            (e1, Reversed, trim([TAU, height], [0., height])),
            (seam, Reversed, trim([0., height], [0., 0.])),
        ],
    );
    b.cap(bottom, radius, e0, Reversed);
    b.cap(top, radius, e1, Forward);
    b.finish()
}

/// Upper and lower analytic hemispheres. Their only trim is their common
/// equator; latitude poles are natural surface singularities, not fake
/// zero-length edges. Longitude is periodic on each hemisphere.
pub fn create_sphere(id: BodyId, placement: RigidPlacement, radius: f64) -> Result<BrepBodyV2> {
    check_length("radius", radius)?;
    representable((4. * PI / 3.) * radius * radius * radius, "create_sphere")?;
    let mut b = Builder::new(id, placement)?;
    let frame = Plane::xy();
    let a = b.vertex(Vec3::new(radius, 0., 0.));
    let equator = b.circle(a, frame, radius);
    for (v0, v1, sense, u0, u1) in [
        (0., FRAC_PI_2, Forward, 0., TAU),
        (-FRAC_PI_2, 0., Reversed, TAU, 0.),
    ] {
        b.face(
            Surface3D::Sphere { frame, radius },
            domain(0., TAU, v0, v1),
            Forward,
            [(equator, sense, trim([u0, 0.], [u1, 0.]))],
        );
    }
    b.finish()
}

/// A closed analytic hemisphere along local +Z, with a single shared
/// equator and a planar disk. The pole is not a topological edge or vertex.
pub fn create_hemisphere(id: BodyId, placement: RigidPlacement, radius: f64) -> Result<BrepBodyV2> {
    check_length("radius", radius)?;
    representable(
        (2. * PI / 3.) * radius * radius * radius,
        "create_hemisphere",
    )?;
    let mut b = Builder::new(id, placement)?;
    let frame = Plane::xy();
    let seam = b.vertex(Vec3::new(radius, 0., 0.));
    let equator = b.circle(seam, frame, radius);
    b.face(
        Surface3D::Sphere { frame, radius },
        domain(0., TAU, 0., FRAC_PI_2),
        Forward,
        [(equator, Forward, trim([0., 0.], [TAU, 0.]))],
    );
    b.cap(frame, radius, equator, Reversed);
    b.finish()
}

// atan2 is supplied by the target's math library and may differ by an ULP
// between native and WASM. Here the angle becomes persistent model data.
// Reduce the acute angle twice using tan(a/2) = t/(1 + sqrt(1+t²)).
// With t <= tan(pi/16) < 0.2 after reduction, the first omitted atan
// term (4*t^29/29) is < 8e-22. Only IEEE arithmetic and sqrt are used.
fn cone_semi_angle(r: f64, h: f64) -> f64 {
    if r == h {
        return std::f64::consts::FRAC_PI_4;
    }
    let mut x = r.min(h) / r.max(h);
    let mut factor = 1.;
    if x > 0.125 {
        for _ in 0..2 {
            x /= 1. + (1. + x * x).sqrt();
        }
        factor = 4.;
    }
    let xx = x * x;
    let mut odd = 0.;
    for k in (1..=13).rev() {
        odd = 1. / ((2 * k + 1) as f64) - xx * odd;
    }
    let reduced = (factor * x) * (1. - xx * odd);
    if r > h {
        FRAC_PI_2 - reduced
    } else {
        reduced
    }
}

/// Right circular cone with base on z=0 and apex at z=height. The surface
/// axis points from apex to base, v measures positive axial distance, and
/// the collapsed v=0 parameter side does not represent a 3D edge.
pub fn create_cone(
    id: BodyId,
    placement: RigidPlacement,
    radius: f64,
    height: f64,
) -> Result<BrepBodyV2> {
    check_length("radius", radius)?;
    check_length("height", height)?;
    representable((PI / 3.) * radius * radius * height, "create_cone")?;
    let angle = cone_semi_angle(radius, height);
    // For a broad cone an angular ULP is amplified by approximately r/h
    // in the reconstructed base radius. Refuse ill-conditioned inputs
    // rather than depending on platform tan() at a tolerance boundary.
    if !(angle > 0. && angle < FRAC_PI_2)
        || (radius > height && height / radius < 8. * f64::EPSILON / 1e-9)
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "create_cone",
            reason: "cannot represent requested cone slope at f64 precision".into(),
        });
    }
    let mut b = Builder::new(id, placement)?;
    let apex = Vec3::new(0., 0., height);
    let base_frame = frame(Vec3::zero(), Vec3::unit_x(), -Vec3::unit_y());
    let apex_frame = Plane {
        origin: apex,
        ..base_frame
    };
    let a = b.vertex(apex);
    let c = b.vertex(Vec3::new(radius, 0., 0.));
    let base = b.circle(c, base_frame, radius);
    let seam = b.line(a, c);
    b.face(
        Surface3D::Cone {
            apex_frame,
            semi_angle: angle,
        },
        domain(0., TAU, 0., height),
        Forward,
        [
            (seam, Forward, trim([TAU, 0.], [TAU, height])),
            (base, Reversed, trim([TAU, height], [0., height])),
            (seam, Reversed, trim([0., height], [0., 0.])),
        ],
    );
    b.cap(base_frame, radius, base, Forward);
    b.finish()
}

/// Ring torus. The two natural periodic seams are circles, each represented
/// once as an edge with two coedges on the same face. Horn and spindle
/// tori are singular/self-intersecting and are explicitly unsupported.
pub fn create_torus(
    id: BodyId,
    placement: RigidPlacement,
    major_radius: f64,
    minor_radius: f64,
) -> Result<BrepBodyV2> {
    check_length("major_radius", major_radius)?;
    check_length("minor_radius", minor_radius)?;
    if major_radius <= minor_radius
        || major_radius + minor_radius == major_radius
        || major_radius - minor_radius == major_radius
    {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "create_torus",
            reason: "expected a regular, representable ring torus with major_radius > minor_radius"
                .into(),
        });
    }
    representable(
        2. * PI * PI * major_radius * minor_radius * minor_radius,
        "create_torus",
    )?;
    let mut b = Builder::new(id, placement)?;
    let frame_xy = Plane::xy();
    let radius = major_radius + minor_radius;
    let v = b.vertex(Vec3::new(radius, 0., 0.));
    let longitude = b.circle(v, frame_xy, radius);
    let meridian = b.circle(
        v,
        frame(
            Vec3::new(major_radius, 0., 0.),
            Vec3::unit_x(),
            Vec3::unit_z(),
        ),
        minor_radius,
    );
    b.face(
        Surface3D::Torus {
            frame: frame_xy,
            major_radius,
            minor_radius,
        },
        domain(0., TAU, 0., TAU),
        Forward,
        [
            (longitude, Forward, trim([0., 0.], [TAU, 0.])),
            (meridian, Forward, trim([TAU, 0.], [TAU, TAU])),
            (longitude, Reversed, trim([TAU, TAU], [0., TAU])),
            (meridian, Reversed, trim([0., TAU], [0., 0.])),
        ],
    );
    b.finish()
}

#[cfg(test)]
#[path = "primitives_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "hemisphere_tests.rs"]
mod hemisphere_tests;

#[path = "orthogonal_box_composition.rs"]
mod orthogonal_box_composition;
pub use orthogonal_box_composition::compose_box_cavity;
