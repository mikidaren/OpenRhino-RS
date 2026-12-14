//! Only world coordinates may enter a v1 SceneDoc. Local construction and
//! measurement stay private so a temporary mesh cannot escape to an exporter.
use super::{bbox_value, vec3_json, CliResult};
use openrhino_geom::{extrude_curve, mesh_volume_and_area, Curve, CurveKind, TriMesh, Vec3};
use serde_json::{json, Value};

const LOSS: &str = "ExtrudeCrv: v1 world coordinates cannot preserve this prism within 10 ppm per axis. Move the profile closer to the origin before extrusion.";
const INVALID: &str =
    "ExtrudeCrv: empty, non-finite or degenerate mesh. Check profile and direction.";

fn validate(mesh: TriMesh) -> CliResult<TriMesh> {
    if mesh.indices.is_empty()
        || mesh.indices.chunks_exact(3).any(|tri| {
            let vertex = |i: usize| Vec3::from_f32(mesh.positions[tri[i] as usize]);
            let a = vertex(0);
            let area = (vertex(1) - a).cross(vertex(2) - a).length();
            !area.is_finite() || area == 0.0
        })
    {
        return Err(INVALID.into());
    }
    Ok(mesh)
}

// Limit quantity reporting to simple, horizontal, axis-aligned rectangles.
// An arbitrary closed curve need not have a valid triangle fan.
fn rectangle(curve: &Curve) -> bool {
    if !curve.closed || !matches!(curve.kind, CurveKind::Polyline | CurveKind::Rectangle) {
        return false;
    }
    let [a, b, c, d] = curve.points.as_slice() else {
        return false;
    };
    let u = *b - *a;
    let v = *d - *a;
    u.z == 0.0
        && v.z == 0.0
        && *c - *b == v
        && *c - *d == u
        && ((u.x != 0.0 && u.y == 0.0 && v.x == 0.0 && v.y != 0.0)
            || (u.y != 0.0 && u.x == 0.0 && v.y == 0.0 && v.x != 0.0))
}

struct Prism<'a> {
    source: &'a Curve,
    height: f64,
    origin: Vec3,
    local: TriMesh,
}

impl<'a> Prism<'a> {
    fn stage(curve: &'a Curve, height: f64) -> CliResult<Self> {
        if !height.is_finite() || height == 0.0 {
            return Err("ExtrudeCrv needs a finite, nonzero height".into());
        }
        let origin = curve.bounding_box().min;
        let mut profile = curve.clone();
        for p in &mut profile.points {
            *p = *p - origin;
        }
        let local = validate(extrude_curve(&profile, Vec3::new(0., 0., height), true))?;
        Ok(Self {
            source: curve,
            height,
            origin,
            local,
        })
    }

    fn world(&self) -> CliResult<TriMesh> {
        // Generate from the original f64 profile, not by translating already
        // rounded local f32 positions. This preserves legacy cap centers.
        let mesh = extrude_curve(self.source, Vec3::new(0., 0., self.height), true);
        // The two kernel calls must emit corresponding faces and edge pairs.
        if self.local.indices != mesh.indices
            || self.local.positions.len() != mesh.positions.len()
            || self.local.edges.len() != mesh.edges.len()
        {
            return Err(LOSS.into());
        }
        let mesh = validate(mesh).map_err(|_| LOSS.to_string())?;
        let size = self.local.bounding_box().size();
        let local = self.local.positions.iter().chain(&self.local.edges);
        let world = mesh.positions.iter().chain(&mesh.edges);
        for (&p, &q) in local.zip(world) {
            let delta = Vec3::from_f32(q) - self.origin - Vec3::from_f32(p);
            // Compare each axis independently: a tall column must not hide
            // loss of its narrow footprint. Budget: 10 ppm of each extent.
            if delta.x.abs() > size.x * 1e-5
                || delta.y.abs() > size.y * 1e-5
                || delta.z.abs() > size.z * 1e-5
            {
                return Err(LOSS.into());
            }
        }
        Ok(mesh)
    }
}

pub(super) fn world_mesh(curve: &Curve, direction: Vec3, cap: bool) -> CliResult<TriMesh> {
    if cap && direction.x == 0.0 && direction.y == 0.0 && rectangle(curve) {
        return Prism::stage(curve, direction.z)?.world();
    }
    validate(extrude_curve(curve, direction, cap))
}

pub(super) fn preview(curves: &[Curve], height: f64) -> CliResult<Value> {
    let [curve] = curves else {
        return Err("--extrude-height requires exactly one curve".into());
    };
    if !rectangle(curve) {
        return Err("--extrude-height requires a closed horizontal axis-aligned rectangle".into());
    }
    let prism = Prism::stage(curve, height)?;
    let (volume, surface_area) = mesh_volume_and_area(&prism.local);
    let origin = prism.origin;
    let top = origin.z + height;
    let mut world = curve.bounding_box();
    world.min.z = origin.z.min(top);
    world.max.z = origin.z.max(top);
    if top == origin.z || !world.is_valid() || volume <= 0.0 || !volume.is_finite() {
        return Err(LOSS.into());
    }
    Ok(json!({
        "origin": vec3_json(origin), "bbox": bbox_value(&world),
        "volume": volume, "surface_area": surface_area,
        "scene_v1_writable": prism.world().is_ok(),
    }))
}
