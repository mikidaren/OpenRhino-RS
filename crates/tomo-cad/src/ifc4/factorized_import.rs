//! Explicit source-authored signed-cardinal IFC4 mapped representation import.
//! Native body leaves remain editable local BReps; placement factors become
//! real nested native instances, never a flattened numerical approximation.
use super::super::{
    import_geometry::decode_leaf_body_mode,
    workbench::{key, make_layer},
};
use super::{super::read_spf::SpfRow, *};
use tomo_nurbs::brep::v2::{
    command::KernelEntityV2, session::KernelSessionV2, session_document::*,
};

#[derive(Debug, Clone, Serialize)]
pub struct FactorizedIfcPart {
    pub source_shape_representation_row: usize,
    pub native_body_id: BodyId,
    pub native_object_id: DocumentIdV2,
    pub native_instance_path: Vec<DocumentIdV2>,
    pub ordered_factors: Vec<Plane>,
}
#[derive(Debug, Clone, Serialize)]
pub struct FactorizedIfcProduct {
    pub global_id: String,
    pub native_root_id: DocumentIdV2,
    pub class: Ifc4ElementClass,
    pub name: String,
    pub storey_uuid: String,
    pub storey_elevation_m: f64,
    pub parts: Vec<FactorizedIfcPart>,
}
#[derive(Debug, Serialize)]
pub struct FactorizedIfcOpening {
    pub opening_global_id: String,
    pub host_native_root_id: DocumentIdV2,
    pub fill_native_root_id: Option<DocumentIdV2>,
    pub void_relation_global_id: String,
    pub fill_relation_global_id: Option<String>,
    pub native_cutter: BrepBodyV2,
    pub original_ordered_factors: Vec<Plane>,
}
#[derive(Debug, Serialize)]
pub struct FactorizedIfcDocument {
    pub checkpoint: String,
    pub revision: u64,
    pub semantic_source_model: Ifc4Model,
    pub products: Vec<FactorizedIfcProduct>,
    pub leaf_body_count: usize,
    pub openings: Vec<FactorizedIfcOpening>,
    pub opening_net_proofs: Vec<super::super::LogicalNetOpeningProof>,
}
fn unsupported_factorized() -> Ifc4Error {
    Ifc4Error::Unsupported("factorized IFC4 import requires explicit metres, supported wall/roof/slab/column/etc material products, signed-cardinal unit-scale maps and native BRep leaves; only verified native net-wall/cutter and filling relationships may be admitted")
}
fn class_of(k: &str) -> Option<Ifc4ElementClass> {
    [
        Ifc4ElementClass::Wall,
        Ifc4ElementClass::Slab,
        Ifc4ElementClass::Roof,
        Ifc4ElementClass::Column,
        Ifc4ElementClass::Beam,
        Ifc4ElementClass::CurtainWall,
        Ifc4ElementClass::Door,
        Ifc4ElementClass::Window,
        Ifc4ElementClass::Footing,
        Ifc4ElementClass::Stair,
        Ifc4ElementClass::StairFlight,
        Ifc4ElementClass::Railing,
        Ifc4ElementClass::BuildingElementProxy,
        Ifc4ElementClass::Member,
        Ifc4ElementClass::Plate,
        Ifc4ElementClass::BuildingElementPart,
    ]
    .into_iter()
    .find(|c| element_keyword(*c) == k)
}
fn placement_chain(d: &SpfDocument, id: usize, used: &mut BTreeSet<usize>) -> R<Vec<Plane>> {
    let mut chain = Vec::new();
    let mut visited = BTreeSet::new();
    let mut current = id;
    let mut local = BTreeSet::new();
    loop {
        if !visited.insert(current) || chain.len() >= 32 {
            return Err(unsupported_factorized());
        }
        let a = row(d, &mut local, current, "IFCLOCALPLACEMENT", 2)?;
        chain.push(axis_read(d, &mut local, &a[1], false)?);
        match a[0] {
            V::Null => break,
            V::Ref(parent) => current = parent,
            _ => return Err(unsupported_factorized()),
        }
    }
    used.extend(local);
    chain.reverse();
    Ok(chain)
}
fn leaves(
    d: &SpfDocument,
    rep: usize,
    chain: &[Plane],
    ctx: usize,
    used: &mut BTreeSet<usize>,
    stack: &mut BTreeSet<usize>,
    out: &mut Vec<(usize, Vec<Plane>)>,
) -> R<()> {
    if chain.len() >= 32 || !stack.insert(rep) {
        return Err(unsupported_factorized());
    }
    let mut local = BTreeSet::new();
    let a = row(d, &mut local, rep, "IFCSHAPEREPRESENTATION", 4)?;
    if rf(&a[0])? != ctx || txt(&a[1])? != "Body" {
        return Err(unsupported_factorized());
    }
    match txt(&a[2])?.as_str() {
        "MappedRepresentation" => {
            let mut unique = BTreeSet::new();
            for item in list(&a[3])? {
                let item_id = rf(item)?;
                if !unique.insert(item_id) {
                    return Err(Ifc4Error::Invalid("duplicate mapped representation item"));
                }
                let x = row(d, &mut local, item_id, "IFCMAPPEDITEM", 2)?;
                let m = row(d, &mut local, rf(&x[0])?, "IFCREPRESENTATIONMAP", 2)?;
                // The supported authored exchange uses identity mapping origin
                // and true unit-scale signed-cardinal transformation factors.
                if axis_read(d, &mut local, &m[0], false)? != Plane::xy() {
                    return Err(unsupported_factorized());
                }
                let t = row(
                    d,
                    &mut local,
                    rf(&x[1])?,
                    "IFCCARTESIANTRANSFORMATIONOPERATOR3D",
                    5,
                )?;
                let dir = |v: &V, default: Vec3, u: &mut BTreeSet<usize>| {
                    if matches!(v, V::Null) {
                        Ok(default)
                    } else {
                        vec(d, u, v, "IFCDIRECTION")
                    }
                };
                let f = Plane {
                    origin: vec(d, &mut local, &t[2], "IFCCARTESIANPOINT")?,
                    x_axis: dir(&t[0], Vec3::unit_x(), &mut local)?,
                    y_axis: dir(&t[1], Vec3::unit_y(), &mut local)?,
                    normal: dir(&t[4], Vec3::unit_z(), &mut local)?,
                };
                if num(&t[3])? != 1. {
                    return Err(unsupported_factorized());
                }
                checked_frame(f)?;
                let mut factors = chain.to_vec();
                factors.push(f);
                leaves(d, rf(&m[1])?, &factors, ctx, used, stack, out)?;
            }
        }
        "Brep" | "SweptSolid" | "AdvancedBrep" | "CSG" => out.push((rep, chain.to_vec())),
        _ => return Err(unsupported_factorized()),
    }
    used.extend(local);
    stack.remove(&rep);
    Ok(())
}
fn ancestor(d: &SpfDocument, mut child: usize, parent: usize) -> R<bool> {
    let mut seen = BTreeSet::new();
    loop {
        if child == parent {
            return Ok(true);
        }
        if !seen.insert(child) {
            return Err(unsupported_factorized());
        }
        let r = d.rows.get(&child).ok_or_else(bad)?;
        if r.keyword != "IFCLOCALPLACEMENT" || r.args.len() != 2 {
            return Err(unsupported_factorized());
        }
        match r.args[0] {
            V::Null => return Ok(false),
            V::Ref(n) => child = n,
            _ => return Err(unsupported_factorized()),
        }
    }
}
fn direct_source_guid(r: &SpfRow) -> R<String> {
    uuid(r.args.first().ok_or_else(bad)?)
}
fn actual_opening_relations(
    d: &SpfDocument,
    ctx: usize,
    shapes: &BTreeMap<String, Vec<(usize, Vec<Plane>)>>,
    bodies: &BTreeMap<usize, BrepBodyV2>,
    containment: &BTreeMap<usize, usize>,
    used: &mut BTreeSet<usize>,
) -> R<(
    Vec<FactorizedIfcOpening>,
    Vec<super::super::LogicalNetOpeningProof>,
)> {
    let mut voids = BTreeMap::<usize, (String, usize)>::new();
    let mut fills = BTreeMap::<usize, (String, usize)>::new();
    let mut guids = BTreeSet::new();
    for (&id, r) in &d.rows {
        if class_of(&r.keyword).is_some()
            || matches!(
                r.keyword.as_str(),
                "IFCPROJECT"
                    | "IFCSITE"
                    | "IFCBUILDING"
                    | "IFCBUILDINGSTOREY"
                    | "IFCOPENINGELEMENT"
            )
            || r.keyword.starts_with("IFCREL")
        {
            if !guids.insert(direct_source_guid(r)?) {
                return Err(unsupported_factorized());
            }
        }
        if !matches!(
            r.keyword.as_str(),
            "IFCRELVOIDSELEMENT" | "IFCRELFILLSELEMENT"
        ) {
            continue;
        }
        if r.args.len() != 6 {
            return Err(unsupported_factorized());
        }
        for x in &r.args[1..4] {
            null(x)?;
        }
        let guid = direct_source_guid(r)?;
        let a = rf(&r.args[4])?;
        let b = rf(&r.args[5])?;
        let duplicate = if r.keyword == "IFCRELVOIDSELEMENT" {
            voids.insert(b, (guid, a)).is_some()
        } else {
            fills.insert(a, (guid, b)).is_some()
        };
        if duplicate {
            return Err(unsupported_factorized());
        }
        used.insert(id);
    }
    let opening_ids = d
        .rows
        .iter()
        .filter(|(_, r)| r.keyword == "IFCOPENINGELEMENT")
        .map(|(id, _)| *id)
        .collect::<BTreeSet<_>>();
    if voids.keys().copied().collect::<BTreeSet<_>>() != opening_ids
        || fills.keys().any(|id| !opening_ids.contains(id))
    {
        return Err(unsupported_factorized());
    }
    let mut result = Vec::new();
    let mut native_links = Vec::new();
    let mut proof_bodies = Vec::new();
    let mut groups = BTreeMap::<String, Ifc4LogicalProduct>::new();
    let mut factors = Ifc4FactorManifest::new();
    let material = |id: usize,
                    proof_bodies: &mut Vec<BrepBodyV2>,
                    groups: &mut BTreeMap<String, Ifc4LogicalProduct>,
                    factors: &mut Ifc4FactorManifest|
     -> R<String> {
        let r = d.rows.get(&id).ok_or_else(bad)?;
        let guid = direct_source_guid(r)?;
        if groups.contains_key(&guid) {
            return Ok(guid);
        }
        let parts = shapes.get(&guid).ok_or_else(unsupported_factorized)?;
        let mut ids = Vec::new();
        for (i, (leaf, chain)) in parts.iter().enumerate() {
            let mut body = bodies.get(leaf).ok_or_else(bad)?.clone();
            // Separate per-occurrence IDs for native world occupancy proof.
            // No body archive in the editable document is rewritten.
            body.id = BodyId(format!("ifc-proof:{guid}:{i}"));
            ids.push(body.id.clone());
            factors.insert(body.id.clone(), chain.clone());
            proof_bodies.push(body);
        }
        groups.insert(
            guid.clone(),
            Ifc4LogicalProduct {
                uuid: guid.clone(),
                body_ids: ids,
            },
        );
        Ok(guid)
    };
    let mut linked_fills = BTreeSet::new();
    for id in opening_ids {
        let r = d.rows.get(&id).ok_or_else(bad)?;
        if r.args.len() != 9 {
            return Err(unsupported_factorized());
        }
        for i in [1, 3, 4, 7] {
            null(&r.args[i])?;
        }
        en(&r.args[8], "OPENING")?;
        let guid = direct_source_guid(r)?;
        let place = rf(&r.args[5])?;
        let (rel, host_id) = voids.remove(&id).ok_or_else(bad)?;
        let host = d.rows.get(&host_id).ok_or_else(bad)?;
        if host.keyword != "IFCWALL" || !ancestor(d, place, rf(&host.args[5])?)? {
            return Err(Ifc4Error::Invalid(
                "actual logical opening placement does not belong to its wall host",
            ));
        }
        if containment.contains_key(&id) {
            return Err(Ifc4Error::Invalid(
                "actual opening has direct spatial containment",
            ));
        }
        let host_guid = material(host_id, &mut proof_bodies, &mut groups, &mut factors)?;
        let placer = placement_chain(d, place, used)?;
        let mut local = BTreeSet::new();
        let pds = row(
            d,
            &mut local,
            rf(&r.args[6])?,
            "IFCPRODUCTDEFINITIONSHAPE",
            3,
        )?;
        null(&pds[0])?;
        null(&pds[1])?;
        let [rep] = list(&pds[2])? else {
            return Err(unsupported_factorized());
        };
        let mut parts = Vec::new();
        leaves(
            d,
            rf(rep)?,
            &placer,
            ctx,
            &mut local,
            &mut BTreeSet::new(),
            &mut parts,
        )?;
        let [(leaf, chain)] = parts.as_slice() else {
            return Err(unsupported_factorized());
        };
        let mut geom = BTreeSet::new();
        let (cutter, _) = decode_leaf_body_mode(
            d,
            *leaf,
            Plane::xy(),
            BodyId(format!("ifc-factorized-opening:{guid}")),
            &mut geom,
            true,
        )?;
        used.extend(local);
        used.extend(geom);
        used.insert(id);
        factors.insert(cutter.id.clone(), chain.clone());
        proof_bodies.push(cutter.clone());
        let (fill_guid, fill_relation) = if let Some((relation, fill_id)) = fills.remove(&id) {
            let fill = d.rows.get(&fill_id).ok_or_else(bad)?;
            if !matches!(fill.keyword.as_str(), "IFCDOOR" | "IFCWINDOW")
                || !ancestor(d, rf(&fill.args[5])?, place)?
                || !linked_fills.insert(fill_id)
            {
                return Err(Ifc4Error::Invalid(
                    "actual logical filling placement or relationship invalid",
                ));
            }
            if containment.get(&host_id).is_none()
                || containment.get(&fill_id) != containment.get(&host_id)
            {
                return Err(Ifc4Error::Invalid(
                    "actual filling and its wall host have different spatial containment",
                ));
            }
            (
                Some(material(
                    fill_id,
                    &mut proof_bodies,
                    &mut groups,
                    &mut factors,
                )?),
                Some(relation),
            )
        } else {
            (None, None)
        };
        native_links.push(Ifc4LogicalOpening {
            uuid: guid.clone(),
            cutter_body_id: cutter.id.clone(),
            host_product_uuid: host_guid.clone(),
            void_relation_uuid: rel.clone(),
            filling_product_uuid: fill_guid.clone(),
            fill_relation_uuid: fill_relation.clone(),
        });
        result.push(FactorizedIfcOpening {
            opening_global_id: ifc_guid(&guid)?,
            host_native_root_id: DocumentIdV2(host_guid),
            fill_native_root_id: fill_guid.map(DocumentIdV2),
            void_relation_global_id: ifc_guid(&rel)?,
            fill_relation_global_id: fill_relation.map(|id| ifc_guid(&id)).transpose()?,
            native_cutter: cutter,
            original_ordered_factors: chain.clone(),
        });
    }
    if !voids.is_empty() || !fills.is_empty() {
        return Err(unsupported_factorized());
    }
    let groups = groups.into_values().collect::<Vec<_>>();
    let refs = proof_bodies.iter().collect::<Vec<_>>();
    let proofs = verify_logical_net_openings(&refs, &factors, &groups, &native_links)?;
    Ok((result, proofs))
}
fn reachable(d: &SpfDocument, roots: &BTreeSet<usize>) -> R<BTreeSet<usize>> {
    fn references(v: &V, out: &mut Vec<usize>) {
        match v {
            V::Ref(n) => out.push(*n),
            V::List(a) | V::Typed(_, a) => {
                for x in a {
                    references(x, out)
                }
            }
            _ => {}
        }
    }
    let mut pending = roots.iter().copied().collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(n) = pending.pop() {
        if !seen.insert(n) {
            continue;
        }
        let r = d.rows.get(&n).ok_or_else(bad)?;
        for a in &r.args {
            references(a, &mut pending);
        }
    }
    Ok(seen)
}
fn insert(d: &mut SpfDocument, n: &mut usize, kind: &str, args: Vec<V>) -> R<usize> {
    *n = n.checked_add(1).ok_or(Ifc4Error::ResourceLimit)?;
    if d.rows
        .insert(
            *n,
            SpfRow {
                keyword: kind.into(),
                args,
            },
        )
        .is_some()
    {
        return Err(bad());
    }
    Ok(*n)
}
fn xyz(p: Vec3) -> V {
    V::List(vec![V::Real(p.x), V::Real(p.y), V::Real(p.z)])
}
fn identity_place(d: &mut SpfDocument, n: &mut usize, parent: usize) -> R<usize> {
    let p = insert(d, n, "IFCCARTESIANPOINT", vec![xyz(Vec3::zero())])?;
    let z = insert(d, n, "IFCDIRECTION", vec![xyz(Vec3::unit_z())])?;
    let x = insert(d, n, "IFCDIRECTION", vec![xyz(Vec3::unit_x())])?;
    let a = insert(
        d,
        n,
        "IFCAXIS2PLACEMENT3D",
        vec![V::Ref(p), V::Ref(z), V::Ref(x)],
    )?;
    insert(d, n, "IFCLOCALPLACEMENT", vec![V::Ref(parent), V::Ref(a)])
}
fn matrix(p: Plane) -> [[f64; 4]; 4] {
    [
        [p.x_axis.x, p.y_axis.x, p.normal.x, p.origin.x],
        [p.x_axis.y, p.y_axis.y, p.normal.y, p.origin.y],
        [p.x_axis.z, p.y_axis.z, p.normal.z, p.origin.z],
        [0., 0., 0., 1.],
    ]
}
fn definition(id: DocumentIdV2, name: String, members: Vec<DocumentIdV2>) -> DocumentDefinitionV2 {
    DocumentDefinitionV2 {
        id,
        name,
        description: "IFC source logical part/placement".into(),
        url: String::new(),
        url_tag: String::new(),
        units: 4,
        metres_per_unit: 1.,
        custom_unit_name: String::new(),
        members,
    }
}
fn instance(
    id: DocumentIdV2,
    name: String,
    owner: DocumentOwnerV2,
    def: DocumentIdV2,
    layer: DocumentIdV2,
    p: Plane,
) -> DocumentInstanceV2 {
    let mode = if owner == DocumentOwnerV2::Model {
        DocumentObjectModeV2::Normal
    } else {
        DocumentObjectModeV2::DefinitionMember
    };
    DocumentInstanceV2 {
        id,
        name,
        owner,
        mode,
        definition: def,
        layer,
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        native_transform: matrix(p),
        metre_transform: matrix(p),
    }
}

/// Explicit factorized IFC4 native material and verified net-opening admission.
/// Existing strict IFC import is unchanged. No unsupported source entity or
/// relation is silently dropped; a separate semantic receipt binds the
/// original logical GUID/storey/class to actual native root and part paths.
pub fn read_factorized_ifc_document(text: &str) -> R<FactorizedIfcDocument> {
    read_factorized_ifc_with(text, |document, _| Ok(document))
}

/// Shared strict native admission path; lint receives the already decoded
/// B-Reps only after native document creation and strict cold readback.
fn read_factorized_ifc_with<T>(
    text: &str,
    finish: impl FnOnce(FactorizedIfcDocument, &BTreeMap<usize, BrepBodyV2>) -> R<T>,
) -> R<T> {
    let d = parse_spf(text)?;
    let mut normalized = d.clone();
    let mut n = *d.rows.keys().next_back().ok_or_else(bad)?;
    let mut roots = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut shapes = BTreeMap::<String, Vec<(usize, Vec<Plane>)>>::new();
    let contexts = d
        .rows
        .iter()
        .filter(|(_, r)| r.keyword == "IFCGEOMETRICREPRESENTATIONCONTEXT")
        .map(|(n, _)| *n)
        .collect::<Vec<_>>();
    let [ctx] = contexts.as_slice() else {
        return Err(unsupported_factorized());
    };
    let mut containment = BTreeMap::new();
    let mut explicit_elevations = BTreeMap::new();
    for r in d
        .rows
        .values()
        .filter(|r| r.keyword == "IFCRELCONTAINEDINSPATIALSTRUCTURE")
    {
        if r.args.len() != 6 {
            return Err(unsupported_factorized());
        }
        let [child] = list(&r.args[4])? else {
            return Err(unsupported_factorized());
        };
        if containment.insert(rf(child)?, rf(&r.args[5])?).is_some() {
            return Err(unsupported_factorized());
        }
    }
    for (&id, r) in &d.rows {
        // Standard IFC4 allows explicit Elevation. The existing strict
        // semantic reader was intentionally authored for the older $ profile.
        // Validate the original redundant datum against its actual placement
        // after semantic admission; only the temporary validation row uses $.
        if r.keyword == "IFCBUILDINGSTOREY" && r.args.len() == 10 && !matches!(r.args[9], V::Null) {
            let guid = uuid(&r.args[0])?;
            if explicit_elevations.insert(guid, num(&r.args[9])?).is_some() {
                return Err(bad());
            }
            normalized.rows.get_mut(&id).ok_or_else(bad)?.args[9] = V::Null;
        }
        if matches!(
            r.keyword.as_str(),
            "IFCRELASSOCIATESMATERIAL"
                | "IFCRELDEFINESBYPROPERTIES"
                | "IFCPRESENTATIONLAYERASSIGNMENT"
        ) {
            return Err(unsupported_factorized());
        }
        if matches!(
            r.keyword.as_str(),
            "IFCPROJECT"
                | "IFCSITE"
                | "IFCBUILDING"
                | "IFCBUILDINGSTOREY"
                | "IFCRELAGGREGATES"
                | "IFCRELCONTAINEDINSPATIALSTRUCTURE"
        ) {
            roots.insert(id);
        }
        if class_of(&r.keyword).is_none() {
            continue;
        }
        roots.insert(id);
        let guid = uuid(r.args.first().ok_or_else(bad)?)?;
        let place = rf(r.args.get(5).ok_or_else(bad)?)?;
        let factors = placement_chain(&d, place, &mut used)
            .map_err(|_| Ifc4Error::Unsupported("factorized source product placement chain"))?;
        let pds = rf(r.args.get(6).ok_or_else(bad)?)?;
        let mut local = BTreeSet::new();
        let p = row(&d, &mut local, pds, "IFCPRODUCTDEFINITIONSHAPE", 3)?;
        null(&p[0])?;
        null(&p[1])?;
        let [rep] = list(&p[2])? else {
            return Err(unsupported_factorized());
        };
        let mut parts = Vec::new();
        leaves(
            &d,
            rf(rep)?,
            &factors,
            *ctx,
            &mut local,
            &mut BTreeSet::new(),
            &mut parts,
        )?;
        if parts.is_empty() || shapes.insert(guid, parts.clone()).is_some() {
            return Err(bad());
        }
        used.extend(local);
        let storey = d
            .rows
            .get(containment.get(&id).ok_or_else(unsupported_factorized)?)
            .ok_or_else(bad)?;
        if storey.keyword != "IFCBUILDINGSTOREY" {
            return Err(unsupported_factorized());
        }
        // Normalize only a temporary semantic-validation document. Actual
        // source geometry and factors are decoded independently below.
        let storey_place = rf(storey.args.get(5).ok_or_else(bad)?)?;
        let new_place = identity_place(&mut normalized, &mut n, storey_place)?;
        normalized.rows.get_mut(&id).ok_or_else(bad)?.args[5] = V::Ref(new_place);
        normalized.rows.get_mut(&pds).ok_or_else(bad)?.args[2] = V::List(vec![V::Ref(parts[0].0)]);
    }
    if shapes.is_empty() {
        return Err(unsupported_factorized());
    }
    let keep = reachable(&normalized, &roots)?;
    normalized.rows.retain(|n, _| keep.contains(n));
    used.extend(keep.iter().copied());
    let semantic = read_document(normalized, true)
        .map_err(|_| Ifc4Error::Unsupported("factorized source normalized semantic metadata"))?;
    if !semantic.model.assemblies.is_empty() {
        return Err(Ifc4Error::Unsupported("factorized native admission does not yet bind geometric part relations to decomposed IFC assemblies; use the existing decomposition import for supported non-mapped source"));
    }
    for (guid, z) in explicit_elevations {
        let actual = semantic
            .model
            .spatial
            .iter()
            .find(|s| s.uuid == guid && s.kind == Ifc4SpatialKind::Storey)
            .ok_or_else(bad)?;
        if actual.world_frame.origin.z != z {
            return Err(Ifc4Error::Invalid(
                "IFC source storey Elevation differs from actual placement",
            ));
        }
    } // Each original native leaf is decoded once, even when shared by many
      // logical products. No second geometry source or mesh is consulted.
    let mut bodies = BTreeMap::new();
    for parts in shapes.values() {
        for (rep, _) in parts {
            if bodies.contains_key(rep) {
                continue;
            }
            let mut geometry = BTreeSet::new();
            let (b, _) = decode_leaf_body_mode(
                &d,
                *rep,
                Plane::xy(),
                BodyId(format!("ifc-factorized-leaf-{rep}")),
                &mut geometry,
                true,
            )?;
            used.extend(geometry);
            bodies.insert(*rep, b);
        }
    }
    let (openings, opening_net_proofs) =
        actual_opening_relations(&d, *ctx, &shapes, &bodies, &containment, &mut used)?;
    // Own factorized writer can retain unused old placement records. Decode
    // each actual orphan placement and its ancestry; never ignore geometry,
    // products, properties or relationships outside the admitted subset.
    for (&n, r) in &d.rows {
        if r.keyword == "IFCLOCALPLACEMENT" && !used.contains(&n) {
            placement_chain(&d, n, &mut used).map_err(|_| {
                Ifc4Error::Unsupported("factorized orphan original placement chain")
            })?;
        }
    }
    if d.rows.keys().any(|n| !used.contains(n)) || !semantic.openings.is_empty() {
        return Err(unsupported_factorized());
    }
    let layer = DocumentIdV2(key("ifc-factorized-layer", "material"));
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.,
        source_omissions: vec![],
        layers: vec![make_layer(layer.clone(), "IFC material".into())],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    let mut leaf_defs = BTreeMap::new();
    for (rep, b) in &bodies {
        let def = DocumentIdV2(key("ifc-factorized-leaf-def", &rep.to_string()));
        let object = DocumentIdV2(key("ifc-factorized-leaf-object", &rep.to_string()));
        graph.definitions.push(definition(
            def.clone(),
            b.id.0.clone(),
            vec![object.clone()],
        ));
        graph.objects.push(DocumentObjectV2 {
            id: object.clone(),
            name: b.id.0.clone(),
            owner: DocumentOwnerV2::Definition { id: def.clone() },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::DefinitionEntity {
                entity: KernelEntityV2::Body { body: b.clone() }.into(),
            },
        });
        leaf_defs.insert(*rep, (def, object));
    }
    let mut products = Vec::new();
    let mut storey_groups = BTreeMap::<String, (String, Vec<DocumentIdV2>)>::new();
    for p in &semantic.model.occurrences {
        let source = shapes.remove(&p.uuid).ok_or_else(bad)?;
        let storey = semantic
            .model
            .spatial
            .iter()
            .find(|s| s.id == p.storey_id && s.kind == Ifc4SpatialKind::Storey)
            .ok_or_else(bad)?;
        let root = DocumentIdV2(p.uuid.clone());
        let def = DocumentIdV2(key("ifc-factorized-logical", &p.uuid));
        let mut children = Vec::new();
        let mut part_rows = Vec::new();
        for (i, (rep, factors)) in source.into_iter().enumerate() {
            let (leaf, obj) = leaf_defs.get(&rep).ok_or_else(bad)?;
            let mut target = leaf.clone();
            let mut path = Vec::new();
            // Each factor gets a real owned native instance; no multiplied
            // flattened matrix is ever authored. The identity case is a block.
            let factors = if factors.is_empty() {
                vec![Plane::xy()]
            } else {
                factors
            };
            for (j, f) in factors.iter().enumerate().rev() {
                let id = DocumentIdV2(key(
                    "ifc-factorized-factor-inst",
                    &format!("{}:{i}:{j}", p.uuid),
                ));
                let parent = if j == 0 {
                    def.clone()
                } else {
                    DocumentIdV2(key(
                        "ifc-factorized-factor-def",
                        &format!("{}:{i}:{j}", p.uuid),
                    ))
                };
                graph.instances.push(instance(
                    id.clone(),
                    format!("IFC factor {j}"),
                    DocumentOwnerV2::Definition { id: parent.clone() },
                    target,
                    layer.clone(),
                    *f,
                ));
                if j != 0 {
                    graph.definitions.push(definition(
                        parent.clone(),
                        format!("IFC factor {j}"),
                        vec![id.clone()],
                    ));
                } else {
                    children.push(id.clone());
                }
                target = parent;
                path.push(id);
            }
            path.reverse();
            path.insert(0, root.clone());
            part_rows.push(FactorizedIfcPart {
                source_shape_representation_row: rep,
                native_body_id: bodies[&rep].id.clone(),
                native_object_id: obj.clone(),
                native_instance_path: path,
                ordered_factors: factors,
            });
        }
        graph
            .definitions
            .push(definition(def.clone(), p.name.clone(), children));
        graph.instances.push(instance(
            root.clone(),
            p.name.clone(),
            DocumentOwnerV2::Model,
            def,
            layer.clone(),
            Plane::xy(),
        ));
        storey_groups
            .entry(storey.uuid.clone())
            .or_insert_with(|| (storey.name.clone(), Vec::new()))
            .1
            .push(root.clone());
        products.push(FactorizedIfcProduct {
            global_id: ifc_guid(&p.uuid)?,
            native_root_id: root,
            class: p.class,
            name: p.name.clone(),
            storey_uuid: storey.uuid.clone(),
            storey_elevation_m: storey.world_frame.origin.z,
            parts: part_rows,
        });
    }
    if !shapes.is_empty() {
        return Err(bad());
    }
    graph.groups = storey_groups
        .into_iter()
        .map(|(id, (name, members))| DocumentGroupV2 {
            id: DocumentIdV2(id),
            name,
            members,
        })
        .collect();
    let mut session = KernelSessionV2::new("ifc-factorized-native").map_err(|_| bad())?;
    session
        .import_document_atomic_at(0, graph.clone(), vec![])
        .map_err(|_| unsupported_factorized())?;
    let checkpoint = session.export_checkpoint_json().map_err(|_| bad())?;
    let cold = KernelSessionV2::import_checkpoint_json("ifc-factorized-cold", &checkpoint)
        .map_err(|_| bad())?;
    if cold.document_graph() != session.document_graph()
        || cold.export_checkpoint_json().map_err(|_| bad())? != checkpoint
    {
        return Err(bad());
    }
    finish(
        FactorizedIfcDocument {
            checkpoint,
            revision: cold.revision(),
            semantic_source_model: semantic.model,
            products,
            leaf_body_count: bodies.len(),
            openings,
            opening_net_proofs,
        },
        &bodies,
    )
}

/// Independent lint witness from exactly the same admitted native source.
/// Signed-cardinal factors map actual native analytic bounds by a permutation
/// of axes; for spline lower/upper envelopes preserve their certified status.
pub(in crate::ifc4) fn read_factorized_lint_geometry(
    text: &str,
) -> R<BTreeMap<String, super::super::lint_geometry::LintGeometry>> {
    use super::super::lint_geometry::LintGeometry;
    use tomo_nurbs::brep::v2::measure;
    // Reuse native local measurements for each shared leaf. Source occurrence
    // factors are applied individually, retaining every real part.
    fn local(body: &BrepBodyV2) -> Option<(f64, [[f64; 3]; 2], bool)> {
        let point = |v: Vec3| [v.x, v.y, v.z];
        let result = measure::measure_with_tolerance(body, 1e-9)
            .ok()
            .map(|m| (m.volume, [point(m.bounds.min), point(m.bounds.max)], true))
            .or_else(|| {
                let volume = measure::volume_centroid(body, 1e-9).ok()?.volume;
                let bounds = measure::spline_bounds(body, 1e-9, 1e-6).ok()?;
                Some((volume, [bounds.min_lo, bounds.max_hi], false))
            })?;
        (result.0.is_finite() && result.0 > 0. && result.1.iter().flatten().all(|x| x.is_finite()))
            .then_some(result)
    }
    fn transformed(bounds: [[f64; 3]; 2], factors: &[Plane]) -> Option<[[f64; 3]; 2]> {
        let mut result = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for corner in 0..8 {
            let mut p = Vec3::new(
                bounds[(corner & 1 != 0) as usize][0],
                bounds[(corner & 2 != 0) as usize][1],
                bounds[(corner & 4 != 0) as usize][2],
            );
            for f in factors.iter().rev() {
                checked_frame(*f).ok()?;
                p = f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z;
            }
            for (axis, value) in [p.x, p.y, p.z].into_iter().enumerate() {
                if !value.is_finite() {
                    return None;
                }
                result[0][axis] = result[0][axis].min(value);
                result[1][axis] = result[1][axis].max(value);
            }
        }
        Some(result)
    }
    read_factorized_ifc_with(text, |document, bodies| {
        let mut result = BTreeMap::new();
        let local_measures = bodies
            .iter()
            .map(|(rep, body)| (*rep, local(body)))
            .collect::<BTreeMap<_, _>>();
        let proofs = document
            .opening_net_proofs
            .iter()
            .map(|p| (p.host_product_uuid.as_str(), p))
            .collect::<BTreeMap<_, _>>();
        for product in &document.products {
            // Already-cut wall geometry is NET. Proof independently checks
            // host cells + actual opening cutters partition gross material.
            if let Some(proof) = proofs.get(product.native_root_id.0.as_str()) {
                if proof.actual_host_parts != product.parts.len() {
                    return Err(bad());
                }
                result.insert(
                    product.global_id.clone(),
                    LintGeometry {
                        volume_m3: proof.net_material_volume_m3,
                        bbox_m: proof.net_material_bbox_m,
                        volume_basis: "native_material_after_openings",
                        bbox_basis: "native_analytic",
                        native_part_count: Some(proof.actual_host_parts),
                    },
                );
                continue;
            }
            let measured = (|| {
                let mut volume = 0.;
                let mut bbox = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
                let mut analytic = true;
                for part in &product.parts {
                    let (local_volume, bounds, exact) = local_measures
                        .get(&part.source_shape_representation_row)
                        .copied()
                        .flatten()?;
                    let world = transformed(bounds, &part.ordered_factors)?;
                    volume += local_volume;
                    analytic &= exact;
                    for axis in 0..3 {
                        bbox[0][axis] = bbox[0][axis].min(world[0][axis]);
                        bbox[1][axis] = bbox[1][axis].max(world[1][axis]);
                    }
                }
                if !volume.is_finite() || volume <= 0. || product.parts.is_empty() {
                    return None;
                }
                Some(LintGeometry {
                    volume_m3: volume,
                    bbox_m: bbox,
                    volume_basis: "native_factorized_material_part_sum",
                    bbox_basis: if analytic {
                        "native_analytic"
                    } else {
                        "certified_outer_envelope"
                    },
                    native_part_count: Some(product.parts.len()),
                })
            })();
            if let Some(g) = measured {
                result.insert(product.global_id.clone(), g);
            }
        }
        for opening in &document.openings {
            if let Some((volume, bounds, analytic)) = local(&opening.native_cutter) {
                if let Some(bbox) = transformed(bounds, &opening.original_ordered_factors) {
                    result.insert(
                        opening.opening_global_id.clone(),
                        LintGeometry {
                            volume_m3: volume,
                            bbox_m: bbox,
                            volume_basis: "represented_body_before_separate_openings",
                            bbox_basis: if analytic {
                                "native_analytic"
                            } else {
                                "certified_outer_envelope"
                            },
                            native_part_count: Some(1),
                        },
                    );
                }
            }
        }
        Ok(result)
    })
}

/// Write a new exchange from a genuinely edited native checkpoint using the
/// original import's explicit semantic identities. The source SPF is not the
/// output and is never substituted for current native geometry. This scoped
/// path preserves the same logical roots and part identities, rejects unmapped
/// new/deleted parts, and re-proves original net-wall apertures before linking.
pub fn reexport_factorized_ifc_document(
    source: &FactorizedIfcDocument,
    session: &KernelSessionV2,
) -> R<String> {
    let graph = session
        .document_graph()
        .ok_or_else(unsupported_factorized)?;
    if !graph.source_omissions.is_empty()
        || graph.metres_per_unit != 1.
        || session.entities().next().is_some()
    {
        return Err(Ifc4Error::Unsupported(
            "factorized re-export requires complete mapped native material",
        ));
    }
    let original =
        KernelSessionV2::import_checkpoint_json("ifc-reexport-source", &source.checkpoint)
            .map_err(|_| bad())?;
    let original_graph = original.document_graph().ok_or_else(bad)?;
    if graph.layers != original_graph.layers
        || graph.materials != original_graph.materials
        || graph.groups != original_graph.groups
    {
        return Err(Ifc4Error::Unsupported(
            "factorized re-export requires unchanged source storey and material bindings",
        ));
    }
    let expected_roots = source
        .products
        .iter()
        .map(|p| &p.native_root_id)
        .collect::<BTreeSet<_>>();
    let actual_roots = graph
        .instances
        .iter()
        .filter(|i| i.owner == DocumentOwnerV2::Model)
        .map(|i| &i.id)
        .collect::<BTreeSet<_>>();
    if expected_roots != actual_roots
        || graph
            .objects
            .iter()
            .any(|o| o.owner == DocumentOwnerV2::Model)
    {
        return Err(Ifc4Error::Unsupported(
            "factorized re-export needs explicit mapping for added or deleted products",
        ));
    }
    let mut model = source.semantic_source_model.clone();
    let original_products = std::mem::take(&mut model.occurrences);
    let mut factors = Ifc4FactorManifest::new();
    let mut parts = Vec::new();
    let mut groups = Vec::new();
    let mut profiles = Vec::new();
    let objects = graph
        .objects
        .iter()
        .map(|o| (&o.id, o))
        .collect::<BTreeMap<_, _>>();
    let frame = |m: [[f64; 4]; 4]| -> R<Plane> {
        let col = |i| Vec3::new(m[0][i], m[1][i], m[2][i]);
        let p = Plane {
            origin: col(3),
            x_axis: col(0),
            y_axis: col(1),
            normal: col(2),
        };
        if m[3] != [0., 0., 0., 1.] {
            return Err(unsupported_factorized());
        }
        checked_frame(p)?;
        Ok(p)
    };
    // Identity factors have no geometric effect. Eliminating only exact
    // identities prevents unnecessary chain growth across repeated exchange.
    let compact = |mut chain: Vec<Plane>| {
        chain.retain(|p| *p != Plane::xy());
        if chain.is_empty() {
            chain.push(Plane::xy());
        }
        chain
    };
    for p in &source.products {
        let source_product = original_products
            .iter()
            .find(|o| o.uuid == p.native_root_id.0)
            .ok_or_else(bad)?;
        let storey = model
            .spatial
            .iter()
            .find(|s| s.id == source_product.storey_id)
            .ok_or_else(bad)?;
        let leaves = session
            .resolve_document_occurrence_factors(&p.native_root_id, 4096)
            .map_err(|_| unsupported_factorized())?;
        if leaves.len() != p.parts.len() {
            return Err(Ifc4Error::Unsupported(
                "factorized re-export needs explicit mapping for changed native parts",
            ));
        }
        let mut logical = Ifc4LogicalProduct {
            uuid: p.native_root_id.0.clone(),
            body_ids: Vec::new(),
        };
        let mut used = BTreeSet::new();
        for (i, part) in p.parts.iter().enumerate() {
            let leaf = leaves
                .iter()
                .find(|l| {
                    l.instance_path == part.native_instance_path
                        && l.object_id == part.native_object_id
                        && l.entity_id.0 == part.native_body_id.0
                })
                .ok_or(Ifc4Error::Unsupported(
                    "factorized re-export native occurrence identity changed",
                ))?;
            if !used.insert(&leaf.instance_path)
                || leaf.orientation_reversed
                || leaf.material.is_some()
            {
                return Err(unsupported_factorized());
            }
            let obj = objects.get(&leaf.object_id).ok_or_else(bad)?;
            let DocumentGeometryV2::DefinitionEntity { entity } = &obj.geometry else {
                return Err(unsupported_factorized());
            };
            let KernelEntityV2::Body { body } = entity.as_ref() else {
                return Err(unsupported_factorized());
            };
            let id = BodyId(format!("ifc-reexport:{}:{i}", p.native_root_id.0));
            let mut chain = leaf
                .instance_metre_transforms
                .iter()
                .copied()
                .map(frame)
                .collect::<R<Vec<_>>>()?;
            chain.push(frame(leaf.geometry_to_definition)?);
            factors.insert(id.clone(), compact(chain));
            let mut b = body.clone();
            b.id = id.clone();
            b.placement = RigidPlacement::try_from(storey.world_frame)
                .map_err(|_| unsupported_factorized())?;
            let mut o = source_product.clone();
            o.body_id = id.clone();
            o.uuid = key("ifc-factorized-reexport-part", &id.0);
            if i != 0 {
                o.containment_uuid = key("ifc-factorized-reexport-containment", &id.0);
            }
            model.occurrences.push(o);
            profiles.push(Ifc4ProfileBinding {
                body_id: id.clone(),
                profile: Ifc4OccurrenceProfile::PlanarFacets,
            });
            logical.body_ids.push(id);
            parts.push(b);
        }
        groups.push(logical);
    }
    let mut logical_openings = Vec::new();
    for opening in &source.openings {
        let host = original_products
            .iter()
            .find(|o| o.uuid == opening.host_native_root_id.0)
            .ok_or_else(bad)?;
        let storey = model
            .spatial
            .iter()
            .find(|s| s.id == host.storey_id)
            .ok_or_else(bad)?;
        let opening_uuid = uuid(&V::String(opening.opening_global_id.clone()))?;
        let id = BodyId(format!("ifc-reexport-cutter:{opening_uuid}"));
        let mut cutter = opening.native_cutter.clone();
        cutter.id = id.clone();
        cutter.placement =
            RigidPlacement::try_from(storey.world_frame).map_err(|_| unsupported_factorized())?;
        factors.insert(
            id.clone(),
            compact(opening.original_ordered_factors.clone()),
        );
        let mut o = host.clone();
        o.body_id = id.clone();
        o.uuid = key("ifc-factorized-reexport-cutter", &id.0);
        o.containment_uuid = key("ifc-factorized-reexport-cutter-containment", &id.0);
        o.name = "Opening".into();
        o.class = Ifc4ElementClass::BuildingElementProxy;
        o.predefined_type = None;
        o.object_type = None;
        model.occurrences.push(o);
        profiles.push(Ifc4ProfileBinding {
            body_id: id.clone(),
            profile: Ifc4OccurrenceProfile::PlanarFacets,
        });
        parts.push(cutter);
        logical_openings.push(Ifc4LogicalOpening {
            uuid: opening_uuid,
            cutter_body_id: id,
            host_product_uuid: opening.host_native_root_id.0.clone(),
            void_relation_uuid: uuid(&V::String(opening.void_relation_global_id.clone()))?,
            filling_product_uuid: opening.fill_native_root_id.as_ref().map(|x| x.0.clone()),
            fill_relation_uuid: opening
                .fill_relation_global_id
                .as_ref()
                .map(|u| uuid(&V::String(u.clone())))
                .transpose()?,
        });
    }
    let refs = parts.iter().collect::<Vec<_>>();
    verify_logical_net_openings(&refs,&factors,&groups,&logical_openings).map_err(|_|Ifc4Error::Unsupported("edited host/filling no longer proves the original source opening; update its relationship before exchange"))?;
    let local = write_ifc4_mixed(&model, &refs, &profiles, &[])?;
    let (text, count) = compose_factorized_logical_exchange_with_openings(
        &local,
        &model,
        &factors,
        &groups,
        &logical_openings,
    )?;
    let cold = read_factorized_ifc_document(&text)?;
    if count != source.products.len()
        || cold.products.len() != count
        || cold.leaf_body_count + source.openings.len() != parts.len()
        || cold.openings.len() != source.openings.len()
    {
        return Err(bad());
    }
    for p in &source.products {
        let q = cold
            .products
            .iter()
            .find(|q| q.global_id == p.global_id)
            .ok_or_else(bad)?;
        if p.class != q.class
            || p.storey_uuid != q.storey_uuid
            || p.storey_elevation_m != q.storey_elevation_m
            || p.parts.len() != q.parts.len()
        {
            return Err(bad());
        }
    }
    for o in &source.openings {
        let q = cold
            .openings
            .iter()
            .find(|q| q.opening_global_id == o.opening_global_id)
            .ok_or_else(bad)?;
        if o.host_native_root_id != q.host_native_root_id
            || o.fill_native_root_id != q.fill_native_root_id
            || o.void_relation_global_id != q.void_relation_global_id
            || o.fill_relation_global_id != q.fill_relation_global_id
        {
            return Err(bad());
        }
    }
    Ok(text)
}
