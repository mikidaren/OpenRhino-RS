//! Versioned, read-only architectural program traceability against the live
//! native document. Source IFC spatial identity and native geometry are
//! deliberately different witnesses: no geometry is inferred from an IFC label.
use crate::ifc4::{ProgramSpatialCatalog, ProgramSpatialClass};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2,
    measure::{measure_with_tolerance, spline_bounds},
    session::KernelSessionV2,
    session_document::{DocumentGeometryV2, DocumentOwnerV2},
    workbench_quantities::{metrics, Matrix, Part, Quantity},
    Curve3D, ShellKind, Surface3D,
};

const SCHEMA: &str = "tomo.program-brief/1";
const MAX_REQUIREMENTS: usize = 4096;
const MAX_BINDINGS: usize = 65_536;
const IDENTITY: Matrix = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramBrief {
    pub schema: String,
    pub id: String,
    pub title: String,
    pub requirements: Vec<ProgramRequirement>,
    #[serde(default)]
    pub space_registry: Vec<ProgramSpace>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramSpace {
    pub id: String,
    pub label: String,
    pub bindings: Vec<ProgramBinding>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramRequirement {
    pub id: String,
    pub label: String,
    pub metric: ProgramMetric,
    pub target: ProgramTarget,
    pub bindings: Vec<ProgramBinding>,
    #[serde(default)]
    pub denominator_bindings: Vec<ProgramBinding>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramMetric {
    FloorAreaM2,
    VolumeM3,
    HeightM,
    Far,
    Count,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default)]
    pub tolerance: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native: Option<ProgramNativeSelector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc: Option<ProgramSpatialRef>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramNativeSelector {
    pub kind: ProgramNativeKind,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_id: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramNativeKind {
    Entity,
    Body,
    Object,
    Layer,
    Group,
    Instance,
    Face,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramSpatialRef {
    pub source_sha256: String,
    pub class: ProgramSpatialClass,
    pub global_id: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProgramInterval {
    pub lower: f64,
    pub upper: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramStatus {
    Pass,
    Fail,
    Unverified,
    Unlanded,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramReportRow {
    pub requirement_id: String,
    pub label: String,
    pub metric: ProgramMetric,
    pub target: ProgramTarget,
    pub measured: Option<ProgramInterval>,
    /// Signed deficit below min, excess above max, or zero inside the nominal target range.
    /// Tolerance is applied only when classifying status.
    pub difference: Option<ProgramInterval>,
    pub status: ProgramStatus,
    pub issues: Vec<String>,
    pub root_ids: Vec<String>,
    pub source_refs: Vec<ProgramSpatialRef>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramReport {
    pub schema: String,
    pub brief_id: String,
    pub revision: u64,
    pub rows: Vec<ProgramReportRow>,
    pub unlanded_requirements: Vec<String>,
    pub unassigned_native_roots: Vec<String>,
    pub unassigned_spatial: Vec<ProgramSpatialRef>,
    pub unassigned_spaces: Vec<String>,
}

fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 4096 && !id.chars().any(char::is_control)
}
fn all_bindings<'a>(brief: &'a ProgramBrief) -> impl Iterator<Item = &'a ProgramBinding> {
    brief
        .requirements
        .iter()
        .flat_map(|r| r.bindings.iter().chain(&r.denominator_bindings))
        .chain(brief.space_registry.iter().flat_map(|s| s.bindings.iter()))
}
pub fn validate_program_brief(brief: &ProgramBrief) -> Result<(), String> {
    if brief.schema != SCHEMA
        || !valid_id(&brief.id)
        || !valid_id(&brief.title)
        || brief.requirements.len() > MAX_REQUIREMENTS
        || brief.space_registry.len() > MAX_REQUIREMENTS
        || all_bindings(brief).take(MAX_BINDINGS + 1).count() > MAX_BINDINGS
    {
        return Err("invalid or oversized versioned program brief".into());
    }
    let mut ids = BTreeSet::new();
    for r in &brief.requirements {
        let t = &r.target;
        if !valid_id(&r.id)
            || !valid_id(&r.label)
            || !ids.insert(&r.id)
            || t.min.is_none() && t.max.is_none()
            || t.min
                .into_iter()
                .chain(t.max)
                .any(|v| !v.is_finite() || v < 0.)
            || !t.tolerance.is_finite()
            || t.tolerance < 0.
            || t.min.zip(t.max).is_some_and(|(lo, hi)| lo > hi)
            || t.max.is_some_and(|v| !(v + t.tolerance).is_finite())
            || r.metric != ProgramMetric::Far && !r.denominator_bindings.is_empty()
        {
            return Err(format!("invalid requirement or target {}", r.id));
        }
    }
    ids.clear();
    for s in &brief.space_registry {
        if !valid_id(&s.id) || !valid_id(&s.label) || !ids.insert(&s.id) {
            return Err(format!("invalid program space {}", s.id));
        }
    }
    for b in all_bindings(brief) {
        if b.native.is_none() && b.ifc.is_none()
            || b.native.as_ref().is_some_and(|n| {
                !valid_id(&n.id)
                    || if n.kind == ProgramNativeKind::Face {
                        n.body_id.as_deref().is_none_or(|s| !valid_id(s))
                    } else {
                        n.body_id.is_some()
                    }
            })
            || b.ifc.as_ref().is_some_and(|s| {
                !valid_id(&s.global_id)
                    || s.source_sha256.len() != 64
                    || !s
                        .source_sha256
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            return Err("invalid explicit native or IFC spatial binding".into());
        }
    }
    Ok(())
}
fn frame(p: Plane) -> Matrix {
    [
        [p.x_axis.x, p.y_axis.x, p.normal.x, p.origin.x],
        [p.x_axis.y, p.y_axis.y, p.normal.y, p.origin.y],
        [p.x_axis.z, p.y_axis.z, p.normal.z, p.origin.z],
        [0., 0., 0., 1.],
    ]
}
fn vector(m: Matrix, p: Vec3) -> Vec3 {
    let at = |i: usize| m[i][0] * p.x + m[i][1] * p.y + m[i][2] * p.z;
    Vec3::new(at(0), at(1), at(2))
}
fn point(m: Matrix, p: Vec3) -> Vec3 {
    vector(m, p) + Vec3::new(m[0][3], m[1][3], m[2][3])
}
struct Leaf<'a> {
    id: String,
    root: String,
    entity: &'a KernelEntityV2,
    object: Option<String>,
    layer: Option<String>,
    geometry: Matrix,
    definition: Matrix,
    instance: bool,
}
struct Inventory<'a> {
    leaves: Vec<Leaf<'a>>,
    roots: BTreeSet<String>,
    failed_roots: BTreeSet<String>,
    groups: BTreeMap<String, Vec<String>>,
    layers: BTreeSet<String>,
    root_layers: BTreeMap<String, String>,
}
fn inventory(session: &KernelSessionV2) -> Inventory<'_> {
    let mut inv = Inventory {
        leaves: vec![],
        roots: BTreeSet::new(),
        failed_roots: BTreeSet::new(),
        groups: BTreeMap::new(),
        layers: BTreeSet::new(),
        root_layers: BTreeMap::new(),
    };
    let mut mapped = BTreeMap::new();
    if let Some(g) = session.document_graph() {
        inv.groups = g
            .groups
            .iter()
            .map(|x| {
                (
                    x.id.0.clone(),
                    x.members.iter().map(|m| m.0.clone()).collect(),
                )
            })
            .collect();
        inv.layers = g.layers.iter().map(|l| l.id.0.clone()).collect();
        let objects: BTreeMap<_, _> = g.objects.iter().map(|o| (&o.id, o)).collect();
        for o in &g.objects {
            if let (DocumentOwnerV2::Model, DocumentGeometryV2::SessionEntity { id }) =
                (&o.owner, &o.geometry)
            {
                mapped.insert(id, (o.id.0.clone(), o.layer.0.clone()));
            }
        }
        let roots: Vec<_> = g
            .instances
            .iter()
            .filter(|i| i.owner == DocumentOwnerV2::Model)
            .map(|i| {
                inv.roots.insert(i.id.0.clone());
                inv.root_layers.insert(i.id.0.clone(), i.layer.0.clone());
                i.id.clone()
            })
            .collect();
        match session.resolve_document_occurrence_leaves_batch(&roots, 32_768) {
            Ok(leaves) => {
                for l in leaves {
                    let Some(o) = objects.get(&l.object_id) else {
                        inv.failed_roots.insert(l.root_instance_id.0);
                        continue;
                    };
                    let DocumentGeometryV2::DefinitionEntity { entity } = &o.geometry else {
                        inv.failed_roots.insert(l.root_instance_id.0);
                        continue;
                    };
                    let id = l
                        .instance_path
                        .iter()
                        .map(|p| p.0.as_str())
                        .chain([l.object_id.0.as_str()])
                        .collect::<Vec<_>>()
                        .join("/");
                    inv.leaves.push(Leaf {
                        id,
                        root: l.root_instance_id.0,
                        entity,
                        object: Some(l.object_id.0),
                        layer: Some(l.layer.0),
                        geometry: l.geometry_to_world,
                        definition: l.definition_to_world,
                        instance: true,
                    });
                }
            }
            Err(_) => inv.failed_roots.extend(roots.into_iter().map(|r| r.0)),
        }
    }
    for (id, e) in session.entities() {
        // Native planning inventory reports geometry roots rather than every
        // incidental selection aid; no reference curve is deemed a building space.
        if e.body().is_none() {
            continue;
        }
        let pair = mapped.get(id).cloned();
        let root = pair
            .as_ref()
            .map(|p| p.0.clone())
            .unwrap_or_else(|| id.0.clone());
        inv.roots.insert(root.clone());
        if let Some((_, l)) = &pair {
            inv.root_layers.insert(root.clone(), l.clone());
        }
        inv.leaves.push(Leaf {
            id: root.clone(),
            root,
            entity: e,
            object: pair.as_ref().map(|p| p.0.clone()),
            layer: pair.map(|p| p.1),
            geometry: e.body().map_or(IDENTITY, |b| frame(b.placement.frame())),
            definition: IDENTITY,
            instance: false,
        });
    }
    inv
}
fn group_roots(inv: &Inventory<'_>, group: &str) -> BTreeSet<String> {
    let mut visited = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut pending = vec![group.to_owned()];
    while let Some(id) = pending.pop() {
        if !visited.insert(id.clone()) {
            continue;
        }
        if let Some(m) = inv.groups.get(&id) {
            pending.extend(m.iter().cloned())
        } else {
            roots.insert(id);
        }
    }
    roots
}
fn quantity(q: Quantity) -> Option<ProgramInterval> {
    match q {
        Quantity::AnalyticNumeric { value } if value.is_finite() && value >= 0. => {
            Some(ProgramInterval {
                lower: value,
                upper: value,
            })
        }
        Quantity::CertifiedInterval { lower, upper }
            if lower.is_finite() && upper.is_finite() && lower >= 0. && lower <= upper =>
        {
            Some(ProgramInterval { lower, upper })
        }
        _ => None,
    }
}
fn add(a: ProgramInterval, b: ProgramInterval) -> ProgramInterval {
    let lower = a.lower + b.lower;
    let upper = a.upper + b.upper;
    if a.lower == a.upper && b.lower == b.upper {
        ProgramInterval { lower, upper }
    } else {
        ProgramInterval {
            lower: lower.next_down().max(0.),
            upper: upper.next_up(),
        }
    }
}
fn extent(l: &Leaf<'_>) -> Option<(ProgramInterval, ProgramInterval)> {
    let body = l.entity.body()?;
    let scalar = |x| ProgramInterval { lower: x, upper: x };
    if !l.instance {
        if let Ok(m) = measure_with_tolerance(body, 1e-9) {
            return Some((scalar(m.bounds.min.z), scalar(m.bounds.max.z)));
        }
        let r = spline_bounds(body, 1e-9, 0.001).ok()?;
        return Some((
            ProgramInterval {
                lower: r.min_lo[2],
                upper: r.min_hi[2],
            },
            ProgramInterval {
                lower: r.max_lo[2],
                upper: r.max_hi[2],
            },
        ));
    }
    // For an affine occurrence of a certified straight planar polyhedron,
    // every linear coordinate extremum is attained at a represented vertex.
    if !body
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
    {
        return None;
    }
    let (lo, hi) = body
        .vertices
        .iter()
        .map(|v| point(l.geometry, v.position).z)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| {
            (lo.min(z), hi.max(z))
        });
    (lo.is_finite() && hi.is_finite() && lo <= hi).then(|| (scalar(lo), scalar(hi)))
}
fn floor_face(l: &Leaf<'_>, selected: Option<&str>) -> Option<String> {
    let b = l.entity.body()?;
    let f = if let Some(id) = selected {
        b.faces.iter().find(|f| f.id.0 == id)?
    } else {
        if b.faces.len() != 1 || b.shells.iter().any(|s| s.kind != ShellKind::Open) {
            return None;
        }
        &b.faces[0]
    };
    let Surface3D::Plane { frame } = &f.surface else {
        return None;
    };
    let x = vector(l.geometry, frame.x_axis);
    let y = vector(l.geometry, frame.y_axis);
    // An explicit horizontal floor/site face is measured on the native
    // master, including actual trims. No solid surface or bbox footprint.
    if x.z.abs() > 1e-9 * x.length() || y.z.abs() > 1e-9 * y.length() {
        return None;
    }
    Some(f.id.0.clone())
}
fn valid_source(s: &ProgramSpatialRef, catalogs: &[ProgramSpatialCatalog]) -> bool {
    catalogs.iter().any(|c| {
        c.source_sha256 == s.source_sha256
            && c.entries
                .iter()
                .any(|e| e.global_id == s.global_id && e.class == s.class)
    })
}
#[derive(Default)]
struct Selection {
    /// keyed by physical leaf path + optional selected face
    items: BTreeSet<(usize, Option<String>)>,
    roots: BTreeSet<String>,
    issues: Vec<String>,
    sources: Vec<ProgramSpatialRef>,
}
fn select(
    inv: &Inventory<'_>,
    bindings: &[ProgramBinding],
    catalogs: &[ProgramSpatialCatalog],
    selection: &mut Selection,
) {
    for b in bindings {
        if let Some(s) = &b.ifc {
            if valid_source(s, catalogs) {
                if !selection.sources.contains(s) {
                    selection.sources.push(s.clone())
                }
            } else {
                selection.issues.push(format!(
                    "IFC spatial source unavailable or mismatched: {}",
                    s.global_id
                ));
            }
        }
        let Some(n) = &b.native else {
            selection
                .issues
                .push("IFC binding has no native geometry assignment".into());
            continue;
        };
        let group = if n.kind == ProgramNativeKind::Group {
            group_roots(inv, &n.id)
        } else {
            BTreeSet::new()
        };
        let mut matched = false;
        for (i, l) in inv.leaves.iter().enumerate() {
            let entity = l.entity.id().0;
            let hit = match n.kind {
                ProgramNativeKind::Entity | ProgramNativeKind::Body => {
                    !l.instance && entity == n.id
                }
                ProgramNativeKind::Object => !l.instance && l.object.as_deref() == Some(&n.id),
                ProgramNativeKind::Instance => l.instance && l.root == n.id,
                ProgramNativeKind::Layer => {
                    l.layer.as_deref() == Some(&n.id) || inv.root_layers.get(&l.root) == Some(&n.id)
                }
                ProgramNativeKind::Group => group.contains(&l.root) || group.contains(&entity),
                ProgramNativeKind::Face => {
                    n.body_id.as_ref().is_some_and(|id| {
                        id == &l.id
                            || !l.instance && (id == &entity || l.object.as_ref() == Some(id))
                    }) && l
                        .entity
                        .body()
                        .is_some_and(|b| b.faces.iter().any(|f| f.id.0 == n.id))
                }
            };
            if hit {
                matched = true;
                selection.roots.insert(l.root.clone());
                selection
                    .items
                    .insert((i, (n.kind == ProgramNativeKind::Face).then(|| n.id.clone())));
            }
        }
        if !matched {
            selection.issues.push(format!(
                "native selector {:?} {} is empty, absent or unresolved",
                n.kind, n.id
            ));
        }
        if inv.failed_roots.iter().any(|root| match n.kind {
            ProgramNativeKind::Instance => root == &n.id,
            ProgramNativeKind::Group => group.contains(root),
            ProgramNativeKind::Layer => {
                inv.root_layers.get(root) == Some(&n.id) || inv.layers.contains(&n.id)
            }
            ProgramNativeKind::Face => n
                .body_id
                .as_ref()
                .is_some_and(|b| b.starts_with(&format!("{root}/"))),
            _ => false,
        }) {
            selection
                .issues
                .push(format!("native occurrence expansion incomplete: {}", n.id));
        }
    }
}
fn materialize(
    inv: &Inventory<'_>,
    s: &mut Selection,
    metric: ProgramMetric,
) -> Option<ProgramInterval> {
    if s.items.is_empty() {
        return None;
    }
    let mut total = ProgramInterval {
        lower: 0.,
        upper: 0.,
    };
    let mut seen = BTreeSet::new();
    let mut lo: Option<ProgramInterval> = None;
    let mut hi: Option<ProgramInterval> = None;
    for (i, part) in &s.items {
        let leaf = &inv.leaves[*i];
        let q = match metric {
            ProgramMetric::Count => {
                if !seen.insert((*i, None)) {
                    continue;
                }
                Some(ProgramInterval {
                    lower: 1.,
                    upper: 1.,
                })
            }
            ProgramMetric::FloorAreaM2 | ProgramMetric::Far => {
                let Some(id) = floor_face(leaf, part.as_deref()) else {
                    s.issues.push(format!(
                        "{} requires a horizontal planar face, not whole-solid surface area",
                        leaf.id
                    ));
                    continue;
                };
                if !seen.insert((*i, Some(id.clone()))) {
                    continue;
                }
                quantity(
                    metrics(
                        leaf.entity,
                        leaf.geometry,
                        leaf.definition,
                        Some(Part::Face(&id)),
                    )
                    .area_m2,
                )
            }
            ProgramMetric::VolumeM3 => {
                if part.is_some() {
                    s.issues
                        .push(format!("{} volume requires a complete body", leaf.id));
                    continue;
                }
                if !seen.insert((*i, None)) {
                    continue;
                }
                quantity(metrics(leaf.entity, leaf.geometry, leaf.definition, None).volume_m3)
            }
            ProgramMetric::HeightM => {
                if part.is_some() {
                    s.issues.push(format!(
                        "{} height requires a complete body elevation envelope",
                        leaf.id
                    ));
                    continue;
                }
                if !seen.insert((*i, None)) {
                    continue;
                }
                if let Some((a, b)) = extent(leaf) {
                    lo = Some(lo.map_or(a, |x| ProgramInterval {
                        lower: x.lower.min(a.lower),
                        upper: x.upper.min(a.upper),
                    }));
                    hi = Some(hi.map_or(b, |x| ProgramInterval {
                        lower: x.lower.max(b.lower),
                        upper: x.upper.max(b.upper),
                    }));
                } else {
                    s.issues
                        .push(format!("native bounds unavailable for {}", leaf.id))
                }
                continue;
            }
        };
        if let Some(q) = q {
            total = add(total, q)
        } else {
            s.issues
                .push(format!("native metric unavailable for {}", leaf.id))
        }
    }
    if metric == ProgramMetric::HeightM {
        let (a, b) = (lo?, hi?);
        total = ProgramInterval {
            lower: (b.lower - a.upper).max(0.),
            upper: (b.upper - a.lower).max(0.),
        };
        if a.lower != a.upper || b.lower != b.upper {
            total.lower = total.lower.next_down().max(0.);
            total.upper = total.upper.next_up();
        }
    }
    (total.lower.is_finite()
        && total.upper.is_finite()
        && total.lower <= total.upper
        && s.issues.is_empty())
    .then_some(total)
}
fn diff(t: &ProgramTarget, x: f64) -> f64 {
    if let Some(lo) = t.min {
        if x < lo {
            return x - lo;
        }
    }
    if let Some(hi) = t.max {
        if x > hi {
            return x - hi;
        }
    }
    0.
}
fn status(t: &ProgramTarget, v: ProgramInterval) -> ProgramStatus {
    let min = t.min.map_or(f64::NEG_INFINITY, |x| x - t.tolerance);
    let max = t.max.map_or(f64::INFINITY, |x| x + t.tolerance);
    if v.lower >= min && v.upper <= max {
        ProgramStatus::Pass
    } else if v.upper < min || v.lower > max {
        ProgramStatus::Fail
    } else {
        ProgramStatus::Unverified
    }
}
pub fn evaluate_program_brief(
    session: &KernelSessionV2,
    brief: &ProgramBrief,
    catalogs: &[ProgramSpatialCatalog],
) -> Result<ProgramReport, String> {
    validate_program_brief(brief)?;
    let inv = inventory(session);
    let mut assigned = BTreeSet::new();
    let mut sources = Vec::new();
    let mut rows = Vec::new();
    for r in &brief.requirements {
        let mut s = Selection::default();
        select(&inv, &r.bindings, catalogs, &mut s);
        let mut measured = materialize(&inv, &mut s, r.metric);
        let mut landed = r.bindings.iter().any(|b| b.native.is_some());
        if r.metric == ProgramMetric::Far {
            let mut d = Selection::default();
            select(&inv, &r.denominator_bindings, catalogs, &mut d);
            let denominator = materialize(&inv, &mut d, ProgramMetric::FloorAreaM2);
            landed &= r.denominator_bindings.iter().any(|b| b.native.is_some());
            s.roots.extend(d.roots);
            s.issues.extend(d.issues);
            for source in d.sources {
                if !s.sources.contains(&source) {
                    s.sources.push(source)
                }
            }
            measured = measured.zip(denominator).and_then(|(a, b)| {
                if b.lower <= 0. {
                    return None;
                }
                let lo = a.lower / b.upper;
                let hi = a.upper / b.lower;
                if !lo.is_finite() || !hi.is_finite() {
                    return None;
                }
                if a.lower == a.upper && b.lower == b.upper {
                    Some(ProgramInterval {
                        lower: lo,
                        upper: hi,
                    })
                } else {
                    Some(ProgramInterval {
                        lower: lo.next_down().max(0.),
                        upper: hi.next_up(),
                    })
                }
            });
            if measured.is_none() {
                s.issues.push(
                    "FAR requires complete explicit floor and positive site-face area".into(),
                );
            }
        }
        if !s.issues.is_empty() {
            measured = None
        }
        let state = if !landed {
            ProgramStatus::Unlanded
        } else if let Some(v) = measured {
            status(&r.target, v)
        } else {
            ProgramStatus::Unverified
        };
        assigned.extend(s.roots.iter().cloned());
        for source in &s.sources {
            if !sources.contains(source) {
                sources.push(source.clone())
            }
        }
        rows.push(ProgramReportRow {
            requirement_id: r.id.clone(),
            label: r.label.clone(),
            metric: r.metric,
            target: r.target.clone(),
            measured,
            difference: measured.map(|v| ProgramInterval {
                lower: diff(&r.target, v.lower),
                upper: diff(&r.target, v.upper),
            }),
            status: state,
            issues: s.issues,
            root_ids: s.roots.into_iter().collect(),
            source_refs: s.sources,
        });
    }
    let mut unassigned_spaces = Vec::new();
    for space in &brief.space_registry {
        let mut s = Selection::default();
        select(&inv, &space.bindings, catalogs, &mut s);
        if s.roots.is_empty() || s.roots.iter().all(|r| !assigned.contains(r)) {
            unassigned_spaces.push(space.id.clone())
        }
    }
    let unassigned_spatial = catalogs
        .iter()
        .flat_map(|c| {
            c.entries.iter().filter_map(|e| {
                if e.class == ProgramSpatialClass::Project {
                    return None;
                }
                let r = ProgramSpatialRef {
                    source_sha256: c.source_sha256.clone(),
                    global_id: e.global_id.clone(),
                    class: e.class,
                };
                (!sources.contains(&r)).then_some(r)
            })
        })
        .collect();
    let unlanded_requirements = rows
        .iter()
        .filter(|r| r.status == ProgramStatus::Unlanded)
        .map(|r| r.requirement_id.clone())
        .collect();
    Ok(ProgramReport {
        schema: "tomo.program-report/1".into(),
        brief_id: brief.id.clone(),
        revision: session.revision(),
        rows,
        unlanded_requirements,
        unassigned_native_roots: inv.roots.difference(&assigned).cloned().collect(),
        unassigned_spatial,
        unassigned_spaces,
    })
}

#[cfg(test)]
#[path = "program_brief_tests.rs"]
mod tests;
