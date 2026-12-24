//! Read-only geometric evidence for one finite opaque orthographic ray.
//! Not a live selection: the host must independently attest the active pane,
//! pointer, projection, display policy, document incarnation and generations.
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    projection::ProjectionView,
    session::KernelSessionV2,
    session_document::*,
    spatial_bounds::{entity_bounds, WorldAabb},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceQueryDisplay {
    OpaqueShaded,
    Clipped,
    Other,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceHitV2 {
    pub session_id: String,
    pub revision: u64,
    pub entity_id: EntityIdV2,
    pub body: BodyId,
    pub face: FaceId,
    /// None denotes a loose root, not an inferred document UUID.
    pub object_id: Option<DocumentIdV2>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaceQueryResult {
    Hit(FaceHitV2),
    Miss,
    BlockedLocked,
    Ambiguous,
    Unsupported,
    Stale,
    BudgetExceeded,
}

struct Ray {
    frame: ProjectionFrame,
    near: P3,
    far: P3,
    bbox: WorldAabb,
}
impl Ray {
    fn new(view: ProjectionView, near: Vec3, far: Vec3) -> R<Self> {
        if matches!(
            view,
            ProjectionView::Isometric | ProjectionView::Custom { .. }
        ) {
            return Err(unsupported("face query requires a signed cardinal chart"));
        }
        let frame = ProjectionFrame::new(view)?;
        let [a, b] = [near, far].map(|v| [v.x, v.y, v.z]);
        let bbox = WorldAabb {
            min: std::array::from_fn(|i| a[i].min(b[i])),
            max: std::array::from_fn(|i| a[i].max(b[i])),
        };
        let (near, far) = (
            p3(frame.project_point(near)?)?,
            p3(frame.project_point(far)?)?,
        );
        if xy(near) != xy(far) || near[2].cmp(far[2])? != Greater {
            return Err(unsupported(
                "expected strictly descending finite cardinal ray endpoints",
            ));
        }
        Ok(Self {
            frame,
            near,
            far,
            bbox,
        })
    }
    fn edge_on(&self, origin: P3, n: P3, rings: &[Vec<P3>]) -> R<bool> {
        if dot(n, sub3(self.near, origin)?)? != D::ZERO {
            return Ok(false);
        }
        // All vertices of this certified line-trimmed planar face project
        // to the same support line. A conservative range suffices for refusal.
        let (mut lo, mut hi) = (origin, origin);
        for &p in rings.iter().flatten() {
            for i in 0..3 {
                if p[i].cmp(lo[i])? == Less {
                    lo[i] = p[i]
                }
                if p[i].cmp(hi[i])? == Greater {
                    hi[i] = p[i]
                }
            }
        }
        for i in 0..2 {
            if self.near[i].cmp(lo[i])? == Less || self.near[i].cmp(hi[i])? == Greater {
                return Ok(false);
            }
        }
        Ok(self.near[2].cmp(lo[2])? != Less && self.far[2].cmp(hi[2])? != Greater)
    }
}

struct Candidate {
    depth: Ratio,
    hit: FaceHitV2,
    locked: bool,
}
#[derive(Default)]
struct Nearest {
    best: Option<Candidate>,
    tied: bool,
}
impl Nearest {
    fn consider(&mut self, v: Candidate) -> R<()> {
        let cmp = match &self.best {
            None => Greater,
            Some(old) => v.depth.cmp(old.depth)?,
        };
        match cmp {
            Greater => {
                self.best = Some(v);
                self.tied = false
            }
            Equal => self.tied = true,
            Less => {}
        }
        Ok(())
    }
    fn finish(self) -> FaceQueryResult {
        match self.best {
            None => FaceQueryResult::Miss,
            Some(_) if self.tied => FaceQueryResult::Ambiguous,
            Some(v) if v.locked => FaceQueryResult::BlockedLocked,
            Some(v) => FaceQueryResult::Hit(v.hit),
        }
    }
}
fn in_region(m: &PlanarMask, c: CameraCurve) -> R<Region> {
    let w = Witness::Line(Ratio::from_d(D::ZERO));
    let outer = ring_location(&m.rings[0], c, w)?;
    if outer != Region::Inside {
        return Ok(outer);
    }
    for hole in &m.rings[1..] {
        match ring_location(hole, c, w)? {
            Region::Boundary => return Ok(Region::Boundary),
            Region::Inside => return Ok(Region::Outside),
            Region::Outside => {}
        }
    }
    Ok(Region::Inside)
}
fn visit(
    s: &KernelSessionV2,
    ray: &Ray,
    b: &BrepBodyV2,
    id: &EntityIdV2,
    object: Option<&DocumentIdV2>,
    locked: bool,
    nearest: &mut Nearest,
) -> R<bool> {
    let mut ambiguous = false;
    let masks =
        mask_table_with_edge_on(std::slice::from_ref(b), &ray.frame, 1e-9, &mut |o, n, r| {
            ambiguous |= ray.edge_on(o, n, r)?;
            Ok(())
        })?;
    let c = CameraCurve {
        p: [ray.near[0], ray.near[1], D::ZERO],
        a: [D::ZERO; 3],
        b: [D::ZERO; 3],
    };
    let mut before = false;
    let mut behind = false;
    for m in masks {
        if m.disjoint_box([xy(c.p); 2])? {
            continue;
        }
        let MaskKind::Planar(mask) = m.kind else {
            return Err(unsupported("unavailable face mask"));
        };
        let loc = in_region(&mask, c)?;
        if loc == Region::Outside {
            continue;
        }
        // depth() is the signed plane numerator, normalized to positive
        // depth normal. Keep the quotient rational throughout ranking.
        let depth = Ratio::new(mask.depth(c)?.a, mask.normal[2].abs()?)?;
        let near = depth.cmp(Ratio::from_d(ray.near[2]))?;
        let far = depth.cmp(Ratio::from_d(ray.far[2]))?;
        before |= near == Greater;
        behind |= near == Less;
        if near == Greater || far == Less {
            continue;
        }
        if near == Equal || far == Equal || loc == Region::Boundary {
            ambiguous = true;
            continue;
        }
        nearest.consider(Candidate {
            depth,
            locked,
            hit: FaceHitV2 {
                session_id: s.session_id().into(),
                revision: s.revision(),
                entity_id: id.clone(),
                body: m.owner.body,
                face: m.owner.face,
                object_id: object.cloned(),
            },
        })?;
    }
    // Do not select through a clipped solid from an origin inside it.
    Ok(ambiguous || (before && behind))
}

const MAX_GRAPH_ROWS: usize = 256;
fn query(s: &KernelSessionV2, ray: &Ray) -> Result<FaceQueryResult, FaceQueryResult> {
    use FaceQueryResult::{BudgetExceeded, Unsupported};
    let graph = s.document_graph();
    let mut root_rows = BTreeMap::new();
    if let Some(g) = graph {
        if !g.source_omissions.is_empty() {
            return Err(Unsupported);
        }
        if [
            g.layers.len(),
            g.materials.len(),
            g.objects.len(),
            g.instances.len(),
        ]
        .into_iter()
        .any(|n| n > MAX_GRAPH_ROWS)
        {
            return Err(BudgetExceeded);
        }
        for i in &g.instances {
            if i.owner == DocumentOwnerV2::Model
                && s.document_effective_properties(&i.id, &[])
                    .map_err(|_| Unsupported)?
                    .visible
            {
                // Definition geometry is not in the loose-root spatial index.
                return Err(Unsupported);
            }
        }
        for o in &g.objects {
            if let DocumentGeometryV2::SessionEntity { id } = &o.geometry {
                if o.owner != DocumentOwnerV2::Model || root_rows.insert(id, o).is_some() {
                    return Err(Unsupported);
                }
            }
        }
    }
    if s.entities().take(MAX_BODIES + 1).count() > MAX_BODIES {
        return Err(BudgetExceeded);
    }
    let mut nearest = Nearest::default();
    let (mut faces, mut rails) = (0usize, 0usize);
    for (id, e) in s.entities() {
        let row = root_rows.get(id).copied();
        let mut locked = false;
        if let (Some(o), Some(g)) = (row, graph) {
            let p = s
                .document_effective_properties(&o.id, &[])
                .map_err(|_| Unsupported)?;
            if !p.visible {
                continue;
            }
            locked = p.locked;
            let layer = g
                .layers
                .iter()
                .find(|l| l.id == p.authored_layer)
                .ok_or(Unsupported)?;
            if layer.color[3] != 0
                || p.material_kind == DocumentEffectiveMaterialKindV2::UnresolvedParent
            {
                return Err(Unsupported);
            }
            if let Some(mid) = p.material {
                let m = g
                    .materials
                    .iter()
                    .find(|m| m.id == mid)
                    .ok_or(Unsupported)?;
                if m.transparency != 0.
                    || m.diffuse[3] != 0
                    || m.use_texture_alpha
                    || m.plugin_id.is_some()
                    || m.render_material_id.is_some()
                {
                    return Err(Unsupported);
                }
            }
        }
        let KernelEntityV2::Body { body: b } = e else {
            // A verified standalone point/short analytic master can be
            // excluded by its conservative bounds, never certified by them.
            if matches!(
                e,
                KernelEntityV2::Curve {
                    curve: Curve3D::NurbsCurve { .. },
                    ..
                }
            ) || entity_bounds(e).is_none_or(|v| v.intersects(&ray.bbox))
            {
                return Err(Unsupported);
            }
            continue;
        };
        if b.faces.len() > MAX_FACES - faces
            || b.coedges.len() > MAX_RAILS - rails
            || [b.vertices.len(), b.edges.len(), b.loops.len()]
                .into_iter()
                .any(|n| n > MAX_RAILS)
            || b.shells.len() > MAX_FACES
            || b.faces.iter().any(|f| f.inner_loops.len() > MAX_RAILS)
            || b.shells.iter().any(|sh| sh.faces.len() > MAX_FACES)
            || b.loops
                .iter()
                .try_fold(0usize, |n, l| n.checked_add(l.coedges.len()))
                .is_none_or(|n| n > MAX_RAILS)
        {
            return Err(BudgetExceeded);
        }
        faces += b.faces.len();
        rails += b.coedges.len();
        // Unknown support complexity/bounds is never treated as empty
        // space. Only call the bounds routine on bounded-size analytic rows.
        if b.faces.iter().any(|f| {
            !matches!(
                f.surface,
                Surface3D::Plane { .. }
                    | Surface3D::Cylinder { .. }
                    | Surface3D::Sphere { .. }
                    | Surface3D::Torus { .. }
            )
        }) || b
            .edges
            .iter()
            .any(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            || b.coedges
                .iter()
                .any(|e| matches!(e.pcurve, PCurve2D::NurbsCurve { .. }))
        {
            return Err(Unsupported);
        }
        if entity_bounds(e).is_some_and(|v| !v.intersects(&ray.bbox)) {
            continue;
        }
        if b.faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
            || b.edges
                .iter()
                .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
        {
            return Err(Unsupported);
        }
        if visit(s, ray, b, id, row.map(|o| &o.id), locked, &mut nearest)
            .map_err(|_| Unsupported)?
        {
            return Ok(FaceQueryResult::Ambiguous);
        }
    }
    Ok(nearest.finish())
}

/// Query only the immutable native session. A returned face is geometric
/// evidence for these inputs, never a retained token or write authorization.
pub fn query_cardinal_face_hit(
    s: &KernelSessionV2,
    expected_session: &str,
    expected_revision: u64,
    view: ProjectionView,
    near_world: Vec3,
    far_world: Vec3,
    display: FaceQueryDisplay,
) -> FaceQueryResult {
    if expected_session != s.session_id() || expected_revision != s.revision() {
        return FaceQueryResult::Stale;
    }
    if display != FaceQueryDisplay::OpaqueShaded {
        return FaceQueryResult::Unsupported;
    }
    let Ok(ray) = Ray::new(view, near_world, far_world) else {
        return FaceQueryResult::Unsupported;
    };
    query(s, &ray).unwrap_or_else(|e| e)
}

#[cfg(test)]
#[path = "projection_face_hit_tests.rs"]
mod tests;
