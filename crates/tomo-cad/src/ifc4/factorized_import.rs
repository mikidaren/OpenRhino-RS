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
pub struct FactorizedIfcDocument {
    pub checkpoint: String,
    pub revision: u64,
    pub semantic_source_model: Ifc4Model,
    pub products: Vec<FactorizedIfcProduct>,
    pub leaf_body_count: usize,
}
fn unsupported_factorized() -> Ifc4Error {
    Ifc4Error::Unsupported("factorized IFC4 import requires explicit metres, supported wall/roof/slab/column/etc material products, signed-cardinal unit-scale maps and native BRep leaves; opening/fill and other true source relations not yet admitted")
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
            for item in list(&a[3])? {
                let x = row(d, &mut local, rf(item)?, "IFCMAPPEDITEM", 2)?;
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

/// Explicit material-only factorized IFC4 native document admission.
/// Existing strict IFC import is unchanged. No unsupported source entity or
/// relation is silently dropped; a separate semantic receipt binds the
/// original logical GUID/storey/class to actual native root and part paths.
pub fn read_factorized_ifc_document(text: &str) -> R<FactorizedIfcDocument> {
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
            "IFCOPENINGELEMENT"
                | "IFCRELVOIDSELEMENT"
                | "IFCRELFILLSELEMENT"
                | "IFCRELASSOCIATESMATERIAL"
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
                entity: KernelEntityV2::Body { body: b.clone() },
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
    Ok(FactorizedIfcDocument {
        checkpoint,
        revision: cold.revision(),
        semantic_source_model: semantic.model,
        products,
        leaf_body_count: bodies.len(),
    })
}
