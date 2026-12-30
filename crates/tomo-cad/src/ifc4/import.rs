//! Closed-world IFC semantic admission. Only explicitly understood rows are consumed.
use super::read_spf::{parse_native_source_spf, parse_spf, SpfDocument, SpfValue as V};
use super::*;
#[path = "legacy_source_labels.rs"]
mod legacy_source_labels;
#[path = "import_assembly.rs"]
mod import_assembly;
use import_assembly::*;
pub use legacy_source_labels::{IfcSourceLabel, IfcSourceLabelSet};
#[path = "legacy_source_metadata.rs"]
mod legacy_source_metadata;
pub use legacy_source_metadata::{IfcSourceMetadataRow, IfcSourceMetadataValue};
use legacy_source_metadata::{read_local_source_metadata, source_metadata_row, LocalSourceMetadata};
#[path = "import_local_context.rs"]
mod import_local_context;
use import_local_context::LocalContext;
#[path = "import_local_openings.rs"]
mod import_local_openings;
use import_local_openings::{certify_local_opening, combine_local_opening_cuts};
#[path = "factorized_import.rs"]
mod factorized_import;
pub(super) use factorized_import::read_factorized_lint_geometry;
pub use factorized_import::{
    read_factorized_ifc_document, reexport_factorized_ifc_document, FactorizedIfcDocument, FactorizedIfcOpening, FactorizedIfcPart,
    FactorizedIfcProduct,
};

#[derive(Debug, Clone, Serialize)]
pub struct Ifc4OpeningBinding {
    pub opening_uuid: String,
    pub name: String,
    pub predefined_type: Ifc4OpeningType,
    pub gross_body: BrepBodyV2,
    pub opening_body: BrepBodyV2,
    pub host_uuid: String,
    pub relation_uuid: String,
    pub host_body_id: BodyId,
    pub opening_body_id: BodyId,
    pub gross_volume_m3: f64,
    pub removed_volume_m3: f64,
    /// Net after this opening alone; the combined value is recorded for multiple openings.
    pub net_volume_m3: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combined_host_net_volume_m3: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filling: Option<Ifc4Filling>,
}
#[derive(Debug, Clone)]
pub struct Ifc4Import {
    pub model: Ifc4Model,
    pub bodies: Vec<BrepBodyV2>,
    pub openings: Vec<Ifc4OpeningBinding>,
    pub quantities: Vec<Ifc4ImportedQuantity>,
    pub source_label_sets: Vec<IfcSourceLabelSet>,
    pub source_metadata_rows: Vec<IfcSourceMetadataRow>,
    pub(super) local_engineering: bool,
    pub(super) source_precision_m: Option<f64>,
    pub(super) source_length_factor_m: Option<f64>,
    /// Actual source geometry kinds, keyed by imported occurrence BodyID.
    pub(super) workbench_groups: Vec<super::WorkbenchGroup>,
    pub(super) cad_unit_system: u32,
    pub(super) workbench_annotations: Vec<super::WorkbenchAnnotation>,
    pub geometry_kinds: Vec<(BodyId, Ifc4GeometryKind)>,
}
/// Numeric evidence from the authored IFC quantity and independent native
/// analytic integration. Geometry is never rounded to admit a quantity.
#[derive(Debug, Clone, Serialize)]
pub struct Ifc4ImportedQuantity {
    pub body_id: BodyId,
    pub source_volume_m3: Option<f64>,
    pub source_surface_area_m2: Option<f64>,
    pub native_volume_m3: Option<f64>,
    pub native_surface_area_m2: Option<f64>,
    pub method: &'static str,
}
fn check_quantity(source: f64, native: f64) -> R<bool> {
    if !source.is_finite() || !native.is_finite() || source <= 0. || native <= 0. {
        return Err(bad());
    }
    if source == native {
        return Ok(true);
    }
    // Exactly the canonical round-to-nearest 15-significant-decimal
    // textual value, not arbitrary relative or absolute tolerance.
    let rounded = format!("{native:.14e}").parse::<f64>().map_err(|_| bad())?;
    if rounded == source {
        Ok(false)
    } else {
        Err(bad())
    }
}
/// Explicit engineering face reconstruction may choose another valid chart
/// for the same authored rail. Its analytic integral then accumulates
/// binary64 roundoff in a different order. Keep the inline/strict quantity
/// contract unchanged; apply only a small relative roundoff budget after a
/// separate native engineering geometry proof, never a model-unit tolerance.
fn quantity_agreement(source: f64, native: f64, engineering: bool) -> R<u8> {
    match check_quantity(source, native) {
        Ok(true) => Ok(0),
        Ok(false) => Ok(1),
        Err(e) => {
            if engineering && source.is_finite() && native.is_finite()
                && source > 0. && native > 0.
                && (source-native).abs() <= (128. * f64::EPSILON) * source.max(native)
            {
                Ok(2)
            } else {
                Err(e)
            }
        }
    }
}

#[cfg(test)]
#[test]
fn engineering_quantity_roundoff_does_not_weaken_strict_admission() {
    let source = 0.4812750000000016;
    let reconstructed = 0.4812750000000017;
    assert_eq!(quantity_agreement(source, reconstructed, true).unwrap(), 2);
    assert!(quantity_agreement(source, reconstructed, false).is_err());
    assert!(quantity_agreement(source, reconstructed * 1.000001, true).is_err());
}

const UNSUPPORTED_SEMANTIC_RECORD: &str = "unverified IFC4 semantic record or relation";
fn bad() -> Ifc4Error {
    Ifc4Error::Unsupported(UNSUPPORTED_SEMANTIC_RECORD)
}
fn null(v: &V) -> R<()> {
    if matches!(v, V::Null) {
        Ok(())
    } else {
        Err(bad())
    }
}
fn en(v: &V, s: &str) -> R<()> {
    if matches!(v,V::Enum(t) if t.trim_matches('.')==s) {
        Ok(())
    } else {
        Err(bad())
    }
}
fn txt(v: &V) -> R<String> {
    if let V::String(s) = v {
        string(s)?;
        Ok(s.clone())
    } else {
        Err(bad())
    }
}
fn rf(v: &V) -> R<usize> {
    if let V::Ref(n) = v {
        Ok(*n)
    } else {
        Err(bad())
    }
}
fn list(v: &V) -> R<&[V]> {
    if let V::List(a) = v {
        Ok(a)
    } else {
        Err(bad())
    }
}
fn num(v: &V) -> R<f64> {
    let n = match v {
        V::Real(n) => *n,
        V::Integer(n) if n.unsigned_abs() <= 1u64 << 53 => *n as f64,
        _ => return Err(bad()),
    };
    if n.is_finite() {
        Ok(n)
    } else {
        Err(bad())
    }
}
fn uuid(v: &V) -> R<String> {
    let s = txt(v)?;
    if s.len() != 22 {
        return Err(bad());
    }
    let mut n = 0u128;
    for (i, b) in s.bytes().enumerate() {
        let d = ALPHABET.iter().position(|x| *x == b).ok_or_else(bad)? as u128;
        if i == 0 && d > 3 {
            return Err(bad());
        }
        n = (n << 6) | d;
    }
    if n == 0 {
        return Err(bad());
    }
    let h = format!("{n:032x}");
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}
fn row<'a>(
    d: &'a SpfDocument,
    u: &mut BTreeSet<usize>,
    n: usize,
    key: &str,
    len: usize,
) -> R<&'a [V]> {
    let r = d.rows.get(&n).ok_or_else(bad)?;
    if r.keyword != key || r.args.len() != len || !u.insert(n) {
        return Err(bad());
    }
    Ok(&r.args)
}
fn vec(d: &SpfDocument, u: &mut BTreeSet<usize>, v: &V, key: &str) -> R<Vec3> {
    let r = row(d, u, rf(v)?, key, 1)?;
    let a = list(&r[0])?;
    if let [x, y, z] = a {
        Ok(Vec3::new(num(x)?, num(y)?, num(z)?))
    } else {
        Err(bad())
    }
}
fn axis_read(d: &SpfDocument, u: &mut BTreeSet<usize>, v: &V, workbench: bool) -> R<Plane> {
    let a = row(d, u, rf(v)?, "IFCAXIS2PLACEMENT3D", 3)?;
    let origin = vec(d, u, &a[0], "IFCCARTESIANPOINT")?;
    let normal = vec(d, u, &a[1], "IFCDIRECTION")?;
    let x_axis = vec(d, u, &a[2], "IFCDIRECTION")?;
    let p = Plane {
        origin,
        normal,
        x_axis,
        y_axis: normal.cross(x_axis),
    };
    frame_mode(p, workbench)?;
    Ok(p)
}
fn place_read(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    v: &V,
    parent: Option<(usize, Plane)>,
    workbench: bool,
) -> R<(usize, Plane)> {
    let n = rf(v)?;
    let a = row(d, u, n, "IFCLOCALPLACEMENT", 2)?;
    match parent {
        None => null(&a[0])?,
        Some((r, _)) if rf(&a[0])? == r => {}
        _ => return Err(bad()),
    }
    let l = axis_read(d, u, &a[1], workbench)?;
    let p = if let Some((_, p)) = parent {
        let f = |v: Vec3| p.x_axis * v.x + p.y_axis * v.y + p.normal * v.z;
        Plane {
            origin: if workbench {
                p.origin + f(l.origin)
            } else {
                exact_sum(p.origin, f(l.origin))?
            },
            x_axis: f(l.x_axis),
            y_axis: f(l.y_axis),
            normal: f(l.normal),
        }
    } else {
        l
    };
    frame_mode(p, workbench)?;
    Ok((n, p))
}
fn exact_text(v: &V, s: &str) -> R<()> {
    if txt(v)? == s {
        Ok(())
    } else {
        Err(bad())
    }
}
fn key_id(d: &SpfDocument, n: usize) -> String {
    format!("{}-row-{n}", d.schema.identity_namespace())
}
fn common(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    a: &[V],
    ids: &mut BTreeSet<u128>,
) -> R<String> {
    let g = uuid(&a[0])?;
    register(ids, &g)?;
    match d.schema {
        IfcSourceSchema::Ifc4 => null(&a[1])?,
        IfcSourceSchema::Ifc2x3 => super::import_legacy::owner_history(d, u, &a[1])?,
    }
    Ok(g)
}
fn common_local(d: &SpfDocument, u: &mut BTreeSet<usize>, a: &[V], ids: &mut BTreeSet<u128>) -> R<String> {
    let g = uuid(&a[0])?;
    register(ids, &g)?;
    if d.schema == IfcSourceSchema::Ifc2x3 || !matches!(a[1], V::Null) {
        super::import_legacy::owner_history(d, u, &a[1])?;
    }
    Ok(g)
}
fn common_with_mode(d: &SpfDocument, u: &mut BTreeSet<usize>, a: &[V], ids: &mut BTreeSet<u128>, local: bool) -> R<String> {
    if local { common_local(d,u,a,ids) } else { common(d,u,a,ids) }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RelationKind {
    Aggregates,
    Contained,
    Material,
    Properties,
    Voids,
    Fills,
}

impl RelationKind {
    fn keyword(self) -> &'static str {
        match self {
            Self::Aggregates => "IFCRELAGGREGATES",
            Self::Contained => "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            Self::Material => "IFCRELASSOCIATESMATERIAL",
            Self::Properties => "IFCRELDEFINESBYPROPERTIES",
            Self::Voids => "IFCRELVOIDSELEMENT",
            Self::Fills => "IFCRELFILLSELEMENT",
        }
    }

    fn child_slot(self) -> usize {
        match self {
            Self::Aggregates | Self::Voids | Self::Fills => 5,
            Self::Contained | Self::Material | Self::Properties => 4,
        }
    }
}

struct Relations {
    // Reconcile each membership, not merely each IFC relationship row.
    pending: BTreeMap<(RelationKind, usize), usize>,
    legacy_label_relations: BTreeMap<usize, Vec<usize>>,
    validated_containment: BTreeMap<usize, (String, usize)>,
    local: bool,
}

impl Relations {
    fn index(d: &SpfDocument, skip: &BTreeSet<usize>, local: bool) -> R<Self> {
        let mut by_child = BTreeMap::new();
        let mut legacy_label_relations = BTreeMap::<usize, Vec<usize>>::new();
        let mut extra_members = 0;
        for (&n, r) in &d.rows {
            if skip.contains(&n) || !r.keyword.starts_with("IFCREL") {
                continue;
            }
            let Some(kind) = [
                RelationKind::Aggregates,
                RelationKind::Contained,
                RelationKind::Material,
                RelationKind::Properties,
                RelationKind::Voids,
                RelationKind::Fills,
            ]
            .into_iter()
            .find(|kind| kind.keyword() == r.keyword) else {
                // Unrecognized rows remain unconsumed and fail the final profile check.
                continue;
            };
            if r.args.len() != 6 {
                return Err(bad());
            }
            let target = &r.args[kind.child_slot()];
            let members = if matches!(kind, RelationKind::Voids | RelationKind::Fills) {
                std::slice::from_ref(target)
            } else {
                list(target)?
            };
            let shared = kind == RelationKind::Contained
                || ((d.schema == IfcSourceSchema::Ifc4 || local) && kind == RelationKind::Aggregates);
            if members.is_empty() || (!shared && members.len() != 1) {
                return Err(bad());
            }
            // Keep the original relation-row budget independently of its fan-out.
            extra_members += members.len() - 1;
            if extra_members > MAX_OBJECTS {
                return Err(Ifc4Error::ResourceLimit);
            }
            for member in members {
                let child = rf(member)?;
                if d.schema == IfcSourceSchema::Ifc2x3 && kind == RelationKind::Properties {
                    let rows = legacy_label_relations.entry(child).or_default();
                    // Preserve the original admission order for single bindings;
                    // identify an unsupported source when another is encountered.
                    if let Some(&first) = rows.first() {
                        legacy_source_labels::check_relation_scope(
                            d,
                            first,
                            child,
                            &d.rows[&first].args[5],
                        )?;
                        legacy_source_labels::check_relation_scope(d, n, child, &r.args[5])?;
                    }
                    rows.push(n);
                    continue;
                }
                if by_child.insert((kind, child), n).is_some() {
                    return Err(bad());
                }
            }
        }
        Ok(Self {
            pending: by_child,
            legacy_label_relations,
            validated_containment: BTreeMap::new(),
            local,
        })
    }

    fn contains(&self, kind: RelationKind, child: usize) -> bool {
        self.pending.contains_key(&(kind, child))
    }

    fn consume(
        &mut self,
        d: &SpfDocument,
        u: &mut BTreeSet<usize>,
        ids: &mut BTreeSet<u128>,
        kind: RelationKind,
        child: usize,
    ) -> R<(String, usize)> {
        let n = self.pending.remove(&(kind, child)).ok_or_else(bad)?;
        if let Some(binding) = self.validated_containment.get(&n) {
            // First member validated the source GlobalId and OwnerHistory.
            return Ok(binding.clone());
        }
        let a = row(d, u, n, kind.keyword(), 6)?;
        let uuid = common_with_mode(d, u, a, ids, self.local)?;
        for v in &a[2..4] {
            if self.local { optional_text(v)?; } else { null(v)?; }
        }
        let parent_slot = if kind.child_slot() == 4 { 5 } else { 4 };
        let binding = (uuid, rf(&a[parent_slot])?);
        if matches!(kind, RelationKind::Contained | RelationKind::Aggregates)
            && list(&a[kind.child_slot()])?.len() > 1
        {
            self.validated_containment.insert(n, binding.clone());
        }
        Ok(binding)
    }
}
// Source operands must be actual certified cardinal boxes, not a pre-cut
// host or an arbitrary bounding-box approximation.
fn opening_box_bounds(b: &BrepBodyV2) -> R<([f64; 3], [f64; 3])> {
    use tomo_nurbs::brep::v2::{Curve3D, Surface3D};
    if b.vertices.len() != 8
        || b.faces.len() != 6
        || b.edges.iter().any(|e| !matches!(e.curve, Curve3D::Line { .. }))
        || b.faces.iter().any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
        || tomo_nurbs::brep::v2::boolean::classify::CertifiedSolid::from_body(b, 1e-9).is_err()
    {
        return Err(Ifc4Error::Unsupported("opening operand is not a certified six-face convex box"));
    }
    let mut a = [f64::INFINITY; 3];
    let mut z = [f64::NEG_INFINITY; 3];
    for v in &b.vertices {
        for (j, x) in components(v.position).into_iter().enumerate() {
            a[j] = a[j].min(x);
            z[j] = z[j].max(x);
        }
    }
    let mut corners = BTreeSet::new();
    for v in &b.vertices {
        let mut bits = 0;
        for (j, x) in components(v.position).into_iter().enumerate() {
            if x == z[j] && z[j] > a[j] {
                bits |= 1 << j
            } else if x != a[j] || z[j] <= a[j] {
                return Err(bad());
            }
        }
        corners.insert(bits);
    }
    if corners.len() != 8 {
        return Err(bad());
    }
    Ok((a, z))
}

fn align_opening_tool(host: &BrepBodyV2, tool: &BrepBodyV2) -> R<BrepBodyV2> {
    let mut aligned = tool.clone();
    let rel = relative(host.placement.frame(), tool.placement.frame())
        .map_err(|_| Ifc4Error::Unsupported("opening operand relative placement is not exact"))?;
    if (Plane {
        origin: Vec3::new(0., 0., 0.),
        ..rel
    }) != Plane::xy()
    {
        return Err(bad());
    }
    // Exact common-frame translation of original line masters and plane
    // supports; UV trims and IDs do not change.
    for v in &mut aligned.vertices {
        v.position = exact_sum(v.position, rel.origin)?;
    }
    use tomo_nurbs::brep::v2::{Curve3D, Surface3D};
    for e in &mut aligned.edges {
        if let Curve3D::Line { start, end } = &mut e.curve {
            *start = exact_sum(*start, rel.origin)?;
            *end = exact_sum(*end, rel.origin)?;
        } else {
            return Err(bad());
        }
    }
    for f in &mut aligned.faces {
        if let Surface3D::Plane { frame } = &mut f.surface {
            frame.origin = exact_sum(frame.origin, rel.origin)?;
        } else {
            return Err(bad());
        }
    }
    aligned.placement = host.placement;
    Ok(aligned)
}

/// The native Boolean splitter sometimes cannot share UV parameters across
/// the separate face charts of a translated create_box. For this *proven*
/// convex line/plane box only, express the identical stored eight endpoints
/// by an exact rectangular sweep in the common host frame. This is a support
/// reparameterization of checked geometry, not a bounding-box approximation.
fn canonical_opening_box(b: &BrepBodyV2) -> R<BrepBodyV2> {
    use tomo_nurbs::brep::v2::sweep_extrude::{
        create_extrude_profile, PlanarProfile, ProfileSegment,
    };
    let (a, z) = opening_box_bounds(b)?;
    let corners = [[a[0],a[1]], [z[0],a[1]], [z[0],z[1]], [a[0],z[1]]];
    let height = exact_add(z[2], -a[2]).ok_or_else(bad)?;
    let mut canonical = create_extrude_profile(
        b.id.clone(),
        &PlanarProfile {
            frame: Plane { origin: Vec3::new(0.,0.,a[2]), ..Plane::xy() },
            outer: (0..4).map(|i| ProfileSegment::Line {
                start: corners[i], end: corners[(i+1)%4],
            }).collect(),
            holes: Vec::new(),
        },
        Vec3::new(0.,0.,height), 1e-9,
    ).map_err(|_| Ifc4Error::Unsupported("opening box chart normalization failed"))?;
    canonical.placement = b.placement;
    if opening_box_bounds(&canonical)? != (a,z) {
        return Err(Ifc4Error::Unsupported("opening normalized support differs from source"));
    }
    Ok(canonical)
}

pub(super) fn certify_opening(
    host: &BrepBodyV2,
    tool: &BrepBodyV2,
) -> R<(BrepBodyV2, f64, f64, f64)> {
    use tomo_nurbs::brep::v2::boolean::{
        ops::{boolean_op, BooleanOpV2},
    };
    let aligned = align_opening_tool(host, tool)?;
    let tool = &aligned;
    let (a, z) = opening_box_bounds(host)?;
    let (c, d) = opening_box_bounds(tool)?;
    let volume = |a: [f64; 3], z: [f64; 3]| -> R<f64> {
        let mut v = 1.;
        for j in 0..3 {
            let x = exact_add(z[j], -a[j]).ok_or_else(bad)?;
            if x <= 0. {
                return Err(bad());
            }
            let p = v * x;
            if !p.is_finite() || v.mul_add(x, -p) != 0. {
                return Err(bad());
            }
            v = p;
        }
        Ok(v)
    };
    let gross = volume(a, z)?;
    let removed = volume(
        std::array::from_fn(|j| a[j].max(c[j])),
        std::array::from_fn(|j| z[j].min(d[j])),
    )?;
    let net = exact_add(gross, -removed).ok_or_else(bad)?;
    if net <= 0. {
        return Err(bad());
    }
    let result = match boolean_op(host, tool, BooleanOpV2::Difference, 1e-9) {
        Ok(result) => result,
        Err(_) => boolean_op(
            &canonical_opening_box(host)?,
            &canonical_opening_box(tool)?,
            BooleanOpV2::Difference, 1e-9,
        ).map_err(|_| Ifc4Error::Unsupported("opening native single Boolean failed"))?,
    };
    let [body] = result.bodies.as_slice() else {
        return Err(Ifc4Error::Unsupported("opening native Boolean did not yield one body"));
    };
    if body.id != host.id {
        return Err(Ifc4Error::Unsupported("opening native Boolean did not retain host body ID"));
    }
    let mut local = body.clone();
    local.placement = RigidPlacement::try_from(Plane::xy()).map_err(|_| bad())?;
    if measure(&local).map_err(|_| Ifc4Error::Unsupported("opening native volume measurement failed"))?.volume != net {
        return Err(Ifc4Error::Unsupported("opening native single Boolean volume did not reconcile"));
    }
    Ok((body.clone(), gross, removed, net))
}
/// Apply the actual native BooleanSets operation to separate, individually
/// certified cutters. For disjoint material deductions the sum of individual
/// removals must match the final analytic solid volume. Nothing modifies the
/// caller's host or cutters, and no bounding box substitutes for material.
pub(super) fn combine_opening_cuts(
    host: &BrepBodyV2,
    tools: &[&BrepBodyV2],
    gross: f64,
    removed: &[f64],
) -> R<(BrepBodyV2, f64)> {
    use tomo_nurbs::brep::v2::{
        command::{BooleanSetOpV2, EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
    };
    if tools.len() < 2 || tools.len() != removed.len() {
        return Err(bad());
    }
    let total = removed
        .iter()
        .try_fold(0., |v, &r| exact_add(v, r).ok_or_else(bad))?;
    let net = exact_add(gross, -total)
        .filter(|v| *v > 0.)
        .ok_or_else(bad)?;
    let execute = |operands: Vec<BrepBodyV2>| -> R<KernelSessionV2> {
        let mut scratch = KernelSessionV2::new("ifc-combined-native-openings").map_err(|_| bad())?;
        scratch.import_bodies_atomic_at(0, operands).map_err(|_| bad())?;
        scratch.execute(KernelCommandV2::BooleanSets {
            operation: BooleanSetOpV2::Difference,
            targets: vec![host.id.clone()],
            tools: tools.iter().map(|t| t.id.clone()).collect(),
        }).map_err(|_| Ifc4Error::Unsupported("native multiple opening Boolean unsupported"))?;
        Ok(scratch)
    };
    let mut operands = vec![host.clone()];
    operands.extend(tools.iter().map(|x| (*x).clone()));
    let scratch = match execute(operands) {
        Ok(scratch) => scratch,
        Err(_) => {
            let mut normalized = vec![canonical_opening_box(host)?];
            for tool in tools {
                normalized.push(canonical_opening_box(&align_opening_tool(host, tool)?)?);
            }
            execute(normalized)?
        }
    };
    if scratch.entities().count() != 1 {
        return Err(Ifc4Error::Unsupported(
            "multiple openings split or removed the host",
        ));
    }
    let body = scratch
        .body(&EntityIdV2(host.id.0.clone()))
        .map_err(|_| bad())?
        .clone();
    let mut local = body.clone();
    local.placement = RigidPlacement::try_from(Plane::xy()).map_err(|_| bad())?;
    if measure(&local).map_err(|_| bad())?.volume != net {
        return Err(Ifc4Error::Unsupported(
            "multiple openings overlap or cannot reconcile individual and combined native material",
        ));
    }
    Ok((body, net))
}
pub fn read_ifc4(text: &str) -> R<Ifc4Import> {
    read_document(parse_spf(text)?, false)
}

/// Admit the existing IFC4 profile or a closed IFC2X3 analytic file subset.
/// The legacy profile requires a complete source OwnerHistory graph, SI
/// metres, cardinal placements and wall/proxy swept solids. It does not
/// imply general IFC2X3 support or interchange with the IFC4 writer.
pub fn read_ifc_native_source(text: &str) -> R<(IfcSourceSchema, Ifc4Import)> {
    let d = parse_native_source_spf(text)?;
    let schema = d.schema;
    let imported = read_document(d, false).map_err(|e| match (schema, e) {
        (IfcSourceSchema::Ifc2x3, Ifc4Error::Unsupported(UNSUPPORTED_SEMANTIC_RECORD)) => {
            Ifc4Error::Ifc2x3Profile("record or relation outside the certified legacy profile")
        }
        (IfcSourceSchema::Ifc2x3, Ifc4Error::Unsupported(s) | Ifc4Error::Invalid(s)) => {
            Ifc4Error::Ifc2x3Profile(s)
        }
        (_, e) => e,
    })?;
    Ok((schema, imported))
}

/// Local-file IFC4 may also contain certified non-cardinal planar face
/// loops (e.g. a sloped roof). Retain the strict import when it succeeds;
/// Unsupported strict source gets a second full native-authored planar proof.
/// The inline IFC4/legacy readers and their existing contracts are unchanged.
pub fn read_ifc_local_file(text: &str) -> R<(IfcSourceSchema, Ifc4Import, bool)> {
    match read_ifc_native_source(text) {
        Ok((schema, imported)) => return Ok((schema, imported, false)),
        Err(Ifc4Error::Unsupported(_)) => {
            if let Ok(imported) = read_ifc4_planar_exchange(text) {
                return Ok((IfcSourceSchema::Ifc4, imported, true));
            }
        }
        Err(Ifc4Error::ResourceLimit) => return Err(Ifc4Error::ResourceLimit),
        Err(_) => {}
    }
    let document = parse_native_source_spf(text)?;
    let schema = document.schema;
    let imported = read_document_mode(document, false, true)?;
    Ok((schema, imported, true))
}

/// Explicit cold admission of native-authored planar exchange copies.
/// Uses the same validated native plane/line shell reconstruction as workbench
/// exchange; the strict default IFC and legacy source profiles remain unchanged.
pub fn read_ifc4_planar_exchange(text: &str) -> R<Ifc4Import> {
    read_document(parse_spf(text)?, true)
}
pub(super) fn read_workbench(text: &str) -> R<Ifc4Import> {
    read_document(parse_spf(text)?, true)
}
fn read_document(d: SpfDocument, workbench: bool) -> R<Ifc4Import> {
    read_document_mode(d, workbench, false)
}
fn read_document_mode(d: SpfDocument, workbench: bool, local: bool) -> R<Ifc4Import> {
    let legacy = d.schema == IfcSourceSchema::Ifc2x3;
    let mut u = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut metadata = if local { read_local_source_metadata(&d, &mut u, &mut ids)? } else { LocalSourceMetadata::default() };
    let mut relations = Relations::index(&d, &metadata.consumed_relations, local)?;
    let projects: Vec<_> = d
        .rows
        .iter()
        .filter(|(_, r)| r.keyword == "IFCPROJECT")
        .collect();
    let [(pr, _)] = projects.as_slice() else {
        return Err(bad());
    };
    let pr = **pr;
    let angle_factor=if local {super::import_geometry::declared_angle_factor(&d,Some(pr))} else {Some(1.)};
    let a = row(&d, &mut u, pr, "IFCPROJECT", 9)?;
    let g = common_with_mode(&d, &mut u, a, &mut ids, local)?;
    let mut cad_unit_system = 4;
    if local {
        optional_text(&a[3])?;
        metadata.rows.push(source_metadata_row(&d, pr)?);
    } else if workbench {
        if let V::String(description) = &a[3] {
            if let Some(unit) = description
                .strip_prefix("TOMO3D CAD display unit: ")
                .and_then(|s| s.strip_suffix("; IFC dimensions in metres"))
            {
                if let Ok(unit) = unit.parse::<u32>() {
                    if super::workbench::cad_factor(unit).is_some() {
                        cad_unit_system = unit;
                    }
                }
            }
        }
    } else {
        null(&a[3])?;
    }
    for v in &a[4..7] {
        if local { optional_text(v)?; } else { null(v)?; }
    }
    let project = Ifc4Project {
        id: key_id(&d, pr),
        uuid: g,
        name: txt(&a[2])?,
    };
    let mut local_context = if local { Some(LocalContext::read(&d, &mut u, &a[7], &a[8])?) } else { None };
    let context = if let Some(ctx) = &local_context {
        if ctx.length_factor == 0.001 { cad_unit_system = 2; }
        else if ctx.length_factor == 0.01 { cad_unit_system = 3; }
        for &r in &ctx.context_rows { metadata.rows.push(source_metadata_row(&d,r)?); }
        metadata.rows.push(source_metadata_row(&d,rf(&a[8])?)?);
        ctx.context
    } else {
        let [ctx] = list(&a[7])? else {
            return Err(bad());
        };
        let context = rf(ctx)?;
        let c = row(&d, &mut u, context, "IFCGEOMETRICREPRESENTATIONCONTEXT", 6)?;
        null(&c[0])?;
        exact_text(&c[1], "Model")?;
        if num(&c[2])? != 3.
            || num(&c[3])? != 1e-9
            || axis_read(&d, &mut u, &c[4], workbench)? != Plane::xy()
        {
            return Err(bad());
        }
        null(&c[5])?;
        let units = row(&d, &mut u, rf(&a[8])?, "IFCUNITASSIGNMENT", 1)?;
        let mut names = BTreeSet::new();
        for v in list(&units[0])? {
            let s = row(&d, &mut u, rf(v)?, "IFCSIUNIT", 4)?;
            if !matches!(s[0], V::Derived) {
                return Err(bad());
            }
            null(&s[2])?;
            let pairs = [
                ("LENGTHUNIT", "METRE"),
                ("AREAUNIT", "SQUARE_METRE"),
                ("VOLUMEUNIT", "CUBIC_METRE"),
                ("PLANEANGLEUNIT", "RADIAN"),
            ];
            let (k, _) = pairs
                .into_iter()
                .find(|(k, n)| en(&s[1], k).is_ok() && en(&s[3], n).is_ok())
                .ok_or_else(bad)?;
            if !names.insert(k) {
                return Err(bad());
            }
        }
        if names.len() != 4 {
            return Err(bad());
        }
        context
    };
    let length_factor = local_context.as_ref().map_or(1., |c| c.length_factor);
    let contexts = local_context.as_ref().map_or_else(||BTreeSet::from([context]), |c|c.context_rows.clone());
    let mut spatial = Vec::new();
    let mut frames = BTreeMap::new();
    for (kind, key, len) in [
        (Ifc4SpatialKind::Site, "IFCSITE", 14),
        (Ifc4SpatialKind::Building, "IFCBUILDING", 12),
        (Ifc4SpatialKind::Storey, "IFCBUILDINGSTOREY", 10),
    ] {
        for (&n, r) in &d.rows {
            if r.keyword != key {
                continue;
            }
            let a = row(&d, &mut u, n, key, len)?;
            let uuid = common_with_mode(&d, &mut u, a, &mut ids, local)?;
            if local {
                optional_text(&a[3])?;
                optional_text(&a[4])?;
                null(&a[6])?;
                optional_text(&a[7])?;
                if !matches!(&a[8], V::Enum(x) if matches!(x.as_str(),"ELEMENT"|"COMPLEX"|"PARTIAL")) { return Err(bad()); }
                for (j,v) in a[9..].iter().enumerate() {
                    if kind == Ifc4SpatialKind::Storey && j == 0 && !matches!(v,V::Null) { num(v)?; }
                    else { null(v)?; }
                }
                metadata.rows.push(source_metadata_row(&d,n)?);
            } else {
                null(&a[3])?;
                null(&a[4])?;
                null(&a[6])?;
                null(&a[7])?;
                en(&a[8], "ELEMENT")?;
                for v in &a[9..] { null(v)?; }
            }
            let (aggregation_uuid, parent) =
                relations.consume(&d, &mut u, &mut ids, RelationKind::Aggregates, n)?;
            let frame = if kind == Ifc4SpatialKind::Site {
                if parent != pr {
                    return Err(bad());
                }
                None
            } else {
                let (rank, p) = frames.get(&parent).copied().ok_or_else(bad)?;
                if rank + 1 != spatial_rank(kind) {
                    return Err(bad());
                }
                Some(p)
            };
            let pos = if let Some(ctx)=&mut local_context { ctx.place_read(&d,&mut u,&a[5])? } else { place_read(&d, &mut u, &a[5], frame, workbench)? };
            frames.insert(n, (spatial_rank(kind), pos));
            spatial.push(Ifc4Spatial {
                id: key_id(&d, n),
                uuid,
                name: txt(&a[2])?,
                parent_id: key_id(&d, parent),
                aggregation_uuid,
                kind,
                world_frame: pos.1,
            });
        }
    }
    let mut materials = Vec::new();
    let mut material_rows = BTreeSet::new();
    let mut used_materials = BTreeSet::new();
    for (&n, r) in &d.rows {
        if r.keyword == "IFCMATERIAL" {
            if material_rows.len() >= MAX_OBJECTS {
                return Err(Ifc4Error::ResourceLimit);
            }
            material_rows.insert(n);
            let a = row(&d, &mut u, n, "IFCMATERIAL", if legacy { 1 } else { 3 })?;
            if !legacy {
                if local { optional_text(&a[1])?; optional_text(&a[2])?; }
                else { null(&a[1])?; null(&a[2])?; }
            }
            if local { metadata.rows.push(source_metadata_row(&d,n)?); }
            materials.push(Ifc4Material {
                id: key_id(&d, n),
                name: txt(&a[0])?,
            });
        }
    }
    // IFC2X3 IfcWallStandardCase has an explicit HasMaterialLayerSetUsage
    // EXPRESS requirement. Do not pretend a mislabeled ordinary wall is
    // schema-conformant; valid standard-case walls with real usage are admitted.
    let mut standard_wall_layer_usage = BTreeSet::new();
    if local && legacy {
        for r in d.rows.values().filter(|r| r.keyword=="IFCRELASSOCIATESMATERIAL" && r.args.len()==6) {
            let target = rf(&r.args[5])?;
            if d.rows.get(&target).is_some_and(|m|m.keyword=="IFCMATERIALLAYERSETUSAGE") {
                for v in list(&r.args[4])? { standard_wall_layer_usage.insert(rf(v)?); }
            }
        }
    }
    let mut source_label_sets = Vec::new();
    let mut label_count = 0;
    let mut quantities_expected = BTreeMap::new();
    let mut occurrences = Vec::new();
    let mut geometry_kinds = Vec::new();
    let mut bodies = Vec::new();
    let mut reps = BTreeMap::new();
    let mut product_refs = BTreeMap::new();
    let (assemblies, assembly_rows) = read_assemblies(
        &d, &mut u, &mut ids, &mut relations, &frames, workbench, &mut local_context,
    )?;
    for (&n, r) in &d.rows {
        if assembly_rows.contains_key(&n) {
            continue;
        }
        let class = match r.keyword.as_str() {
            "IFCWALL" => Ifc4ElementClass::Wall,
            "IFCWALLSTANDARDCASE" if local => {
                if legacy && !standard_wall_layer_usage.contains(&n) {
                    return Err(Ifc4Error::Ifc2x3Profile("IfcWallStandardCase requires its actual material layer set usage"));
                }
                Ifc4ElementClass::Wall
            },
            "IFCSLAB" => Ifc4ElementClass::Slab,
            "IFCROOF" => Ifc4ElementClass::Roof,
            "IFCBUILDINGELEMENTPROXY" => Ifc4ElementClass::BuildingElementProxy,
            "IFCCOLUMN" => Ifc4ElementClass::Column,
            "IFCBEAM" => Ifc4ElementClass::Beam,
            "IFCCURTAINWALL" => Ifc4ElementClass::CurtainWall,
            "IFCDOOR" => Ifc4ElementClass::Door,
            "IFCWINDOW" => Ifc4ElementClass::Window,
            "IFCFOOTING" => Ifc4ElementClass::Footing,
            "IFCSTAIR" => Ifc4ElementClass::Stair,
            "IFCSTAIRFLIGHT" => Ifc4ElementClass::StairFlight,
            "IFCRAILING" => Ifc4ElementClass::Railing,
            "IFCMEMBER" => Ifc4ElementClass::Member,
            "IFCPLATE" => Ifc4ElementClass::Plate,
            "IFCBUILDINGELEMENTPART" => Ifc4ElementClass::BuildingElementPart,
            _ => continue,
        };
        let door = matches!(class, Ifc4ElementClass::Door | Ifc4ElementClass::Window);
        let arity = if legacy && local {
            match class {
                Ifc4ElementClass::Door | Ifc4ElementClass::Window => 10,
                Ifc4ElementClass::StairFlight => 12,
                Ifc4ElementClass::BuildingElementProxy | Ifc4ElementClass::Slab | Ifc4ElementClass::Roof |
                Ifc4ElementClass::Footing | Ifc4ElementClass::Stair | Ifc4ElementClass::Railing => 9,
                _ => 8,
            }
        } else if legacy {
            match class {
                Ifc4ElementClass::Wall => 8,
                Ifc4ElementClass::BuildingElementProxy => 9,
                _ => {
                    return Err(Ifc4Error::Ifc2x3Profile(
                        "only wall and proxy occurrences are certified",
                    ))
                }
            }
        } else if door || class == Ifc4ElementClass::StairFlight {
            13
        } else {
            9
        };
        let a = row(&d, &mut u, n, &r.keyword, arity)?;
        let uuid = common_with_mode(&d, &mut u, a, &mut ids, local)?;
        if local {
            optional_text(&a[3])?;
            optional_text(&a[7])?;
            metadata.rows.push(source_metadata_row(&d,n)?);
        } else {
            null(&a[3])?;
            null(&a[7])?;
        }
        let object_type = optional_text(&a[4])?;
        let predefined_type = if legacy && local {
            if door {
                for v in &a[8..10] { if !matches!(v,V::Null) && num(v)? <= 0. { return Err(bad()); } }
                None
            } else if class == Ifc4ElementClass::StairFlight {
                for v in &a[8..12] { if !matches!(v,V::Null) && num(v)? <= 0. { return Err(bad()); } }
                None
            } else if arity == 9 {
                read_predefined_type(class, &a[8], object_type.as_deref())?
            } else { None }
        } else if legacy {
            null(&a[4])?;
            if class == Ifc4ElementClass::BuildingElementProxy && !matches!(a[8], V::Null) {
                en(&a[8], "ELEMENT")?;
            }
            None
        } else {
            if door {
                if local {
                    for v in &a[8..10] { if !matches!(v,V::Null) && num(v)? <= 0. { return Err(bad()); } }
                    if !matches!(&a[11],V::Null|V::Enum(_)) { return Err(bad()); }
                    optional_text(&a[12])?;
                } else {
                    null(&a[8])?;
                    null(&a[9])?;
                    en(&a[11], "NOTDEFINED")?;
                    null(&a[12])?;
                }
            } else if class == Ifc4ElementClass::StairFlight {
                for v in &a[8..12] {
                    if local { if !matches!(v,V::Null) && num(v)? <= 0. { return Err(bad()); } }
                    else { null(v)?; }
                }
            }
            read_predefined_type(class, &a[if door { 10 } else if class == Ifc4ElementClass::StairFlight { 12 } else { 8 }], object_type.as_deref())?
        };
        let (containment_uuid, parent, p) = if local {
            read_product_parent_local(&d,&mut u,&mut ids,&mut relations,&frames,&assembly_rows,n,class,predefined_type.as_deref())?
        } else {
            read_product_parent(&d,&mut u,&mut ids,&mut relations,&frames,&assembly_rows,n,class,predefined_type.as_deref(),&a[5])?
        };
        let (product_place, frame) = if let Some(ctx)=&mut local_context {ctx.place_read(&d,&mut u,&a[5])?}
            else {place_read(&d,&mut u,&a[5],Some(p),workbench)?};
        let representation = rf(&a[6])?;
        let body_id = BodyId(format!("{}:{}",d.schema.identity_namespace(),ifc_guid(&uuid)?));
        if occurrences.len() >= MAX_OBJECTS { return Err(Ifc4Error::ResourceLimit); }
        let (body,kind,shape) = if local {
            super::import_geometry::decode_body_local_source_with_angle(&d,representation,frame,body_id.clone(),&mut u,length_factor,&contexts,angle_factor)?
        } else {
            let prod=d.rows.get(&representation).ok_or_else(bad)?;
            if prod.args.len()!=3 {return Err(bad());}
            let [shape]=list(&prod.args[2])? else{return Err(bad());};
            let shape=rf(shape)?;
            let sr=d.rows.get(&shape).ok_or_else(bad)?;
            if sr.args.first().map(rf).transpose()?!=Some(context){return Err(bad());}
            if legacy{exact_text(sr.args.get(2).ok_or_else(bad)?,"SweptSolid")?;}
            let (body,kind)=super::import_geometry::decode_body_mode(&d,representation,frame,body_id.clone(),&mut u,workbench)?;
            (body,kind,shape)
        };
        geometry_kinds.push((body_id.clone(), kind));
        let material = if let Some((relation_uuid, source_materials)) = metadata.material_usage.get(&n) {
            for m in source_materials { if !material_rows.contains(m) {return Err(bad());} used_materials.insert(*m); }
            if let [m]=source_materials.as_slice() { Some(Ifc4MaterialBinding { material_id:key_id(&d,*m), relation_uuid:relation_uuid.clone() }) } else { None }
        } else if relations.contains(RelationKind::Material, n) {
            let (relation_uuid, m) =
                relations.consume(&d, &mut u, &mut ids, RelationKind::Material, n)?;
            if !material_rows.contains(&m) {
                return Err(bad());
            }
            used_materials.insert(m);
            Some(Ifc4MaterialBinding {
                material_id: key_id(&d, m),
                relation_uuid,
            })
        } else {
            None
        };
        if let Some(rows) = relations.legacy_label_relations.remove(&n) {
            let mut names = BTreeSet::new();
            for relation in rows {
                let set = legacy_source_labels::read_set(
                    &d,
                    &mut u,
                    &mut ids,
                    n,
                    &body_id,
                    relation,
                    &mut label_count,
                )?;
                if !names.insert(set.name.clone()) {
                    return Err(bad());
                }
                source_label_sets.push(set);
            }
        }
        let quantity = if relations.contains(RelationKind::Properties, n) {
            if legacy {
                return Err(Ifc4Error::Ifc2x3Profile(
                    "property and quantity relations are not certified",
                ));
            }
            let (relation_uuid, q) =
                relations.consume(&d, &mut u, &mut ids, RelationKind::Properties, n)?;
            let a = row(&d, &mut u, q, "IFCELEMENTQUANTITY", 6)?;
            let set_uuid = common(&d, &mut u, a, &mut ids)?;
            exact_text(&a[2], "TOMO3D_GeometryCertificate")?;
            null(&a[3])?;
            exact_text(&a[4], "Certified local analytic BRep")?;
            let mut values = (None, None);
            let mut volume = false;
            let mut surface_area = false;
            for v in list(&a[5])? {
                let q = rf(v)?;
                let kind = &d.rows.get(&q).ok_or_else(bad)?.keyword;
                let a = row(&d, &mut u, q, kind, 5)?;
                null(&a[1])?;
                null(&a[2])?;
                null(&a[4])?;
                let mut actual = num(&a[3])?;
                if let Some(ctx)=&local_context {
                    actual *= match kind.as_str() {
                        "IFCQUANTITYVOLUME"=>ctx.volume_factor.unwrap_or(length_factor.powi(3)),
                        "IFCQUANTITYAREA"=>ctx.area_factor.unwrap_or(length_factor.powi(2)),
                        _=>1.,
                    };
                }
                match kind.as_str() {
                    "IFCQUANTITYVOLUME" if !volume => {
                        exact_text(&a[0], "MaterialVolume")?;
                        volume = true;
                        values.0 = Some(actual);
                    }
                    "IFCQUANTITYAREA" if !surface_area => {
                        exact_text(&a[0], "BoundaryArea")?;
                        surface_area = true;
                        values.1 = Some(actual);
                    }
                    _ => return Err(bad()),
                };
                if actual <= 0. {
                    return Err(bad());
                }
            }
            if !volume && !surface_area {
                return Err(bad());
            }
            quantities_expected.insert(occurrences.len(), values);
            Some(Ifc4QuantityRequest {
                set_uuid,
                relation_uuid,
                volume,
                surface_area,
            })
        } else {
            None
        };
        reps.insert(shape, occurrences.len());
        product_refs.insert(n, (occurrences.len(), product_place));
        bodies.push(body);
        occurrences.push(Ifc4Occurrence {
            body_id,
            uuid,
            name: txt(&a[2])?,
            storey_id: key_id(&d, parent),
            containment_uuid,
            class,
            predefined_type,
            object_type,
            layer: None,
            material,
            quantity,
        });
    }
    let mut workbench_annotations = Vec::<WorkbenchAnnotation>::new();
    if workbench {
        for (&n, r) in &d.rows {
            if r.keyword != "IFCANNOTATION" {
                continue;
            }
            let a = row(&d, &mut u, n, "IFCANNOTATION", 7)?;
            let uuid = common(&d, &mut u, a, &mut ids)?;
            null(&a[3])?;
            null(&a[4])?;
            let (containment_uuid, parent) =
                relations.consume(&d, &mut u, &mut ids, RelationKind::Contained, n)?;
            let (rank, p) = frames.get(&parent).copied().ok_or_else(bad)?;
            if rank != 2 {
                return Err(bad());
            }
            let (product_place, frame) = place_read(&d, &mut u, &a[5], Some(p), workbench)?;
            let (mut curve, shape) =
                super::curve_annotations::read(&d, rf(&a[6])?, context, &mut u)?;
            let pose = RigidPlacement::try_from(frame).map_err(|_| bad())?;
            let point = |p| pose.world_point(p).map_err(|_| bad());
            match &mut curve {
                tomo_nurbs::brep::v2::Curve3D::Line { start, end } => {
                    *start = point(*start)?;
                    *end = point(*end)?;
                }
                tomo_nurbs::brep::v2::Curve3D::NurbsCurve { curve } => {
                    for p in &mut curve.control_points {
                        p.pos = point(p.pos)?;
                    }
                }
                tomo_nurbs::brep::v2::Curve3D::Circle { frame, .. }
                | tomo_nurbs::brep::v2::Curve3D::Ellipse { frame, .. }
                | tomo_nurbs::brep::v2::Curve3D::Arc { frame, .. } => {
                    frame.origin = point(frame.origin)?;
                    frame.x_axis = pose.world_vector(frame.x_axis).map_err(|_| bad())?;
                    frame.y_axis = pose.world_vector(frame.y_axis).map_err(|_| bad())?;
                    frame.normal = pose.world_vector(frame.normal).map_err(|_| bad())?;
                }
            }
            let material = if relations.contains(RelationKind::Material, n) {
                let (relation_uuid, m) =
                    relations.consume(&d, &mut u, &mut ids, RelationKind::Material, n)?;
                if !material_rows.contains(&m) {
                    return Err(bad());
                }
                used_materials.insert(m);
                Some(Ifc4MaterialBinding {
                    material_id: key_id(&d, m),
                    relation_uuid,
                })
            } else {
                None
            };
            let body_id = BodyId(format!("ifc4:{}", ifc_guid(&uuid)?));
            let i = occurrences.len() + workbench_annotations.len();
            reps.insert(shape, i);
            product_refs.insert(n, (i, product_place));
            workbench_annotations.push(WorkbenchAnnotation {
                occurrence: Ifc4Occurrence {
                    body_id,
                    uuid,
                    name: txt(&a[2])?,
                    storey_id: key_id(&d, parent),
                    containment_uuid,
                    class: Ifc4ElementClass::BuildingElementProxy,
                    predefined_type: None,
                    object_type: None,
                    layer: None,
                    material,
                    quantity: None,
                },
                curve,
            });
        }
    }
    let mut layer_names = BTreeSet::new();
    let mut layer_ids = BTreeSet::new();
    for (&n, r) in &d.rows {
        if r.keyword == "IFCPRESENTATIONLAYERASSIGNMENT" {
            let a = row(&d, &mut u, n, &r.keyword, 4)?;
            if local { optional_text(&a[1])?; } else { null(&a[1])?; }
            let name = txt(&a[0])?;
            let identifier = if matches!(a[3], V::Null) {
                None
            } else {
                Some(txt(&a[3])?)
            };
            if !layer_names.insert(name.clone())
                || identifier
                    .as_ref()
                    .is_some_and(|i| !layer_ids.insert(i.clone()))
            {
                return Err(bad());
            }
            let items = list(&a[2])?;
            if items.is_empty() {
                return Err(bad());
            }
            for v in items {
                let i = *reps.get(&rf(v)?).ok_or_else(bad)?;
                let o = if i < occurrences.len() {
                    &mut occurrences[i]
                } else {
                    &mut workbench_annotations[i - occurrences.len()].occurrence
                };
                if o.layer.is_some() {
                    return Err(bad());
                }
                o.layer = Some(Ifc4Layer {
                    id: key_id(&d, n),
                    name: name.clone(),
                    identifier: identifier.clone(),
                })
            }
        }
    }
    let mut openings = Vec::new();
    let mut opening_rows = BTreeMap::new();
    let mut opening_host_indices = Vec::new();
    let mut host_cuts = BTreeMap::<usize, (BrepBodyV2, Vec<usize>)>::new();
    for (&n, r) in &d.rows {
        if r.keyword != "IFCOPENINGELEMENT" {
            continue;
        }
        if legacy && !local {
            return Err(Ifc4Error::Ifc2x3Profile("openings are not certified in the legacy profile"));
        }
        let a = row(&d, &mut u, n, "IFCOPENINGELEMENT", if legacy {8} else {9})?;
        let opening_uuid = common_with_mode(&d, &mut u, a, &mut ids, local)?;
        let name = txt(&a[2])?;
        for v in [&a[3], &a[4], &a[7]] {
            if local {optional_text(v)?;} else {null(v)?;}
        }
        if local {metadata.rows.push(source_metadata_row(&d,n)?);}
        let predefined_type = if legacy || en(&a[8], "OPENING").is_ok() {
            Ifc4OpeningType::Opening
        } else {
            en(&a[8], "NOTDEFINED")?;
            Ifc4OpeningType::NotDefined
        };
        let (relation_uuid, host) =
            relations.consume(&d, &mut u, &mut ids, RelationKind::Voids, n)?;
        let &(i, host_place) = product_refs.get(&host).ok_or_else(bad)?;
        let occ = occurrences.get(i).ok_or_else(bad)?;
        if !matches!(occ.class, Ifc4ElementClass::Wall | Ifc4ElementClass::Slab) {
            return Err(bad());
        }
        let (_, frame) = if let Some(ctx)=&mut local_context {
            ctx.place_read(&d,&mut u,&a[5])?
        } else {
            place_read(&d,&mut u,&a[5],Some((host_place,bodies[i].placement.frame())),workbench)?
        };
        let representation = rf(&a[6])?;
        let opening_body_id = BodyId(format!("{}:{}",d.schema.identity_namespace(),ifc_guid(&opening_uuid)?));
        let tool = if local {
            super::import_geometry::decode_body_local_source_with_angle(&d,representation,frame,opening_body_id.clone(),&mut u,length_factor,&contexts,angle_factor)?.0
        } else {
            let prod=d.rows.get(&representation).ok_or_else(bad)?;
            if prod.args.len()!=3{return Err(bad());}
            let [shape]=list(&prod.args[2])? else{return Err(bad());};
            let sr=d.rows.get(&rf(shape)?).ok_or_else(bad)?;
            if sr.args.first().map(rf).transpose()?!=Some(context){return Err(bad());}
            super::import_geometry::decode_body_mode(&d,representation,frame,opening_body_id.clone(),&mut u,workbench)?.0
        };
        let (cut,gross_volume_m3,removed_volume_m3,net_volume_m3) = if local {
            certify_local_opening(&bodies[i],&tool)?
        } else {certify_opening(&bodies[i],&tool)?};
        let gross_body = bodies[i].clone();
        host_cuts
            .entry(i)
            .or_insert_with(|| (cut, Vec::new()))
            .1
            .push(openings.len());
        opening_rows.insert(n, openings.len());
        opening_host_indices.push(i);
        openings.push(Ifc4OpeningBinding {
            opening_uuid,
            name,
            predefined_type,
            gross_body,
            opening_body: tool,
            host_uuid: occ.uuid.clone(),
            relation_uuid,
            host_body_id: occ.body_id.clone(),
            opening_body_id,
            gross_volume_m3,
            removed_volume_m3,
            net_volume_m3,
            combined_host_net_volume_m3: None,
            filling: None,
        });
    }
    for (i, (single, indices)) in host_cuts {
        if indices.len() == 1 {
            bodies[i] = single;
            continue;
        }
        let tools = indices
            .iter()
            .map(|&index| &openings[index].opening_body)
            .collect::<Vec<_>>();
        let removed = indices
            .iter()
            .map(|&index| openings[index].removed_volume_m3)
            .collect::<Vec<_>>();
        let (net, volume) = if local {combine_local_opening_cuts(&bodies[i],&tools,openings[indices[0]].gross_volume_m3,&removed)?}
            else {combine_opening_cuts(&bodies[i],&tools,openings[indices[0]].gross_volume_m3,&removed)?};
        bodies[i] = net;
        for index in indices {
            openings[index].combined_host_net_volume_m3 = Some(volume);
        }
    }
    for (&product, &(index, _)) in &product_refs {
        if !relations
            .pending
            .contains_key(&(RelationKind::Fills, product))
        {
            continue;
        }
        let (relation_uuid, opening_row) =
            relations.consume(&d, &mut u, &mut ids, RelationKind::Fills, product)?;
        let opening_index = *opening_rows.get(&opening_row).ok_or_else(bad)?;
        let opening = openings.get_mut(opening_index).ok_or_else(bad)?;
        let fill = occurrences.get(index).ok_or_else(bad)?;
        let host = occurrences
            .get(opening_host_indices[opening_index])
            .ok_or_else(bad)?;
        if (legacy && !local)
            || opening.filling.is_some()
            || !matches!(
                fill.class,
                Ifc4ElementClass::Door | Ifc4ElementClass::Window
            )
            || fill.storey_id != host.storey_id
        {
            return Err(bad());
        }
        opening.filling = Some(Ifc4Filling {
            opening_uuid: opening.opening_uuid.clone(),
            filling_body_id: fill.body_id.clone(),
            relation_uuid,
        });
    }
    // Quantities explicitly named material/boundary are checked against
    // actual net geometry, never against the gross host of a void relation.
    let mut quantities = Vec::new();
    for (i, (volume, area)) in quantities_expected {
        let mut local_body = bodies[i].clone();
        local_body.placement = RigidPlacement::try_from(Plane::xy()).map_err(|_| bad())?;
        let native_volume = if volume.is_some() {
            Some(
                tomo_nurbs::brep::v2::measure::volume_centroid(&local_body, 1e-9)
                    .map_err(|_| bad())?
                    .volume,
            )
        } else {
            None
        };
        let native_area = if area.is_some() {
            Some(measure(&local_body).map_err(|_| bad())?.area)
        } else {
            None
        };
        let vol_agreement = volume
            .zip(native_volume)
            .map(|(x, y)| quantity_agreement(x, y, workbench || local))
            .transpose()?
            .unwrap_or(0);
        let area_agreement = area
            .zip(native_area)
            .map(|(x, y)| quantity_agreement(x, y, workbench || local))
            .transpose()?
            .unwrap_or(0);
        quantities.push(Ifc4ImportedQuantity {
            body_id: bodies[i].id.clone(),
            source_volume_m3: volume,
            source_surface_area_m2: area,
            native_volume_m3: native_volume,
            native_surface_area_m2: native_area,
            method: match vol_agreement.max(area_agreement) {
                0 => "exact_binary64",
                1 => "canonical_15_significant_decimal",
                _ => "engineering_binary64_roundoff",
            },
        });
    }
    let mut workbench_groups = Vec::new();
    if workbench {
        let mut group_rows = BTreeMap::new();
        for (&n, r) in &d.rows {
            if r.keyword == "IFCGROUP" {
                let a = row(&d, &mut u, n, "IFCGROUP", 5)?;
                let uuid = common(&d, &mut u, a, &mut ids)?;
                null(&a[3])?;
                null(&a[4])?;
                group_rows.insert(n, (uuid, txt(&a[2])?));
            }
        }
        for (&n, r) in &d.rows {
            if r.keyword == "IFCRELASSIGNSTOGROUP" {
                let a = row(&d, &mut u, n, "IFCRELASSIGNSTOGROUP", 7)?;
                let relation_uuid = common(&d, &mut u, a, &mut ids)?;
                null(&a[2])?;
                null(&a[3])?;
                null(&a[5])?;
                let (uuid, name) = group_rows.remove(&rf(&a[6])?).ok_or_else(bad)?;
                let mut members = BTreeSet::new();
                for p in list(&a[4])? {
                    let (i, _) = product_refs.get(&rf(p)?).ok_or_else(bad)?;
                    let o = if *i < occurrences.len() {
                        &occurrences[*i]
                    } else {
                        &workbench_annotations[*i - occurrences.len()].occurrence
                    };
                    if !members.insert(o.body_id.clone()) {
                        return Err(bad());
                    }
                }
                if members.is_empty() {
                    return Err(bad());
                }
                workbench_groups.push(WorkbenchGroup {
                    uuid,
                    name,
                    relation_uuid,
                    members: members.into_iter().collect(),
                });
            }
        }
        if !group_rows.is_empty() {
            return Err(bad());
        }
    }
    if (occurrences.is_empty() && workbench_annotations.is_empty())
        || !relations.pending.is_empty()
        || !relations.legacy_label_relations.is_empty()
        || u.len() != d.rows.len()
        || (!local && used_materials != material_rows)
    {
        return Err(bad());
    }
    metadata.rows.sort_by_key(|r| r.row);
    metadata.rows.dedup_by_key(|r| r.row);
    Ok(Ifc4Import {
        model: Ifc4Model {
            project,
            spatial,
            materials,
            occurrences,
            assemblies,
        },
        bodies,
        openings,
        quantities,
        source_label_sets,
        source_metadata_rows: metadata.rows,
        local_engineering: local,
        source_precision_m: local_context.as_ref().and_then(|ctx|ctx.precision_m),
        source_length_factor_m: local_context.as_ref().map(|ctx|ctx.length_factor),
        geometry_kinds,
        workbench_groups,
        cad_unit_system,
        workbench_annotations,
    })
}

#[cfg(test)]
mod opening_chart_tests {
    use super::*;
    use tomo_nurbs::brep::v2::primitives::create_box;

    #[test]
    fn translated_native_box_charts_cut_three_independent_openings() {
        let make_box = |id: &str, origin: Vec3, dimensions: Vec3| {
            create_box(BodyId(id.into()),
                RigidPlacement::try_from(Plane { origin, ..Plane::xy() }).unwrap(),
                dimensions.x, dimensions.y, dimensions.z).unwrap()
        };
        let host = make_box("wall", Vec3::new(0.,0.,0.), Vec3::new(12.,1.,4.));
        let tools = [
            make_box("door", Vec3::new(1.,-1.,0.), Vec3::new(2.,4.,3.)),
            make_box("window1", Vec3::new(5.,-1.,1.), Vec3::new(2.,4.,1.5)),
            make_box("window2", Vec3::new(9.,-1.,1.), Vec3::new(2.,4.,1.5)),
        ];
        let mut removed = Vec::new();
        for (tool, expected) in tools.iter().zip([6.,3.,3.]) {
            let (cut,gross,volume,net) = certify_opening(&host, tool).unwrap();
            assert_eq!((gross,volume,net), (48.,expected,48.-expected));
            assert_eq!(cut.id,host.id);
            removed.push(volume);
        }
        let (net,volume) = combine_opening_cuts(&host,
            &tools.iter().collect::<Vec<_>>(), 48., &removed).unwrap();
        assert_eq!(volume,36.);
        assert_eq!(measure(&net).unwrap().volume,36.);
        assert_eq!(measure(&host).unwrap().volume,48.);
        assert_eq!(net.id,host.id);
    }
}
