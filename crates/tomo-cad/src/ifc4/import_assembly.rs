//! IFC4 decomposition is independent of geometry: an assembly owns its actual
//! child products, not a synthetic BRep. Source row identities are preserved.
use super::*;

pub(super) fn optional_text(v: &V) -> R<Option<String>> {
    match v {
        V::Null => Ok(None),
        _ => txt(v).map(Some),
    }
}

pub(super) fn read_predefined_type(
    class: Ifc4ElementClass,
    v: &V,
    object_type: Option<&str>,
) -> R<Option<String>> {
    let kind = match v {
        V::Null => None,
        V::Enum(s) if s == "NOTDEFINED" => None,
        V::Enum(s) => Some(s.clone()),
        _ => return Err(bad()),
    };
    validate_predefined_type(class, kind.as_deref(), object_type)?;
    Ok(kind)
}

pub(super) struct AssemblyPlacement {
    class: Ifc4ElementClass,
    storey: usize,
    storey_frame: (usize, Plane),
    local_frame: Option<(usize, Plane)>,
}

type SpatialFrames = BTreeMap<usize, (u8, (usize, Plane))>;

fn assembly_class(keyword: &str) -> Option<Ifc4ElementClass> {
    Some(match keyword {
        "IFCSTAIR" => Ifc4ElementClass::Stair,
        "IFCCURTAINWALL" => Ifc4ElementClass::CurtainWall,
        "IFCRAILING" => Ifc4ElementClass::Railing,
        _ => return None,
    })
}

pub(super) fn read_assemblies(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    ids: &mut BTreeSet<u128>,
    relations: &mut Relations,
    frames: &SpatialFrames,
    workbench: bool,
    local_context: &mut Option<LocalContext>,
) -> R<(Vec<Ifc4Assembly>, BTreeMap<usize, AssemblyPlacement>)> {
    if d.schema != IfcSourceSchema::Ifc4 {
        return Ok((Vec::new(), BTreeMap::new()));
    }
    let mut decompositions = BTreeMap::new();
    for (&n, r) in &d.rows {
        if r.keyword != "IFCRELAGGREGATES" {
            continue;
        }
        let parent = rf(&r.args[4])?;
        let product = d.rows.get(&parent).ok_or_else(bad)?;
        if assembly_class(&product.keyword).is_some() {
            if decompositions.insert(parent, n).is_some() {
                // The exchange contract has one aggregation identity per parent.
                return Err(bad());
            }
        }
    }
    let mut assemblies = Vec::new();
    let mut placements = BTreeMap::new();
    for (n, decomposition) in decompositions {
        let product = d.rows.get(&n).ok_or_else(bad)?;
        let class = assembly_class(&product.keyword).ok_or_else(bad)?;
        if !assembly_class_allowed(class) {
            return Err(bad());
        }
        let a = row(d, u, n, &product.keyword, 9)?;
        let uuid = common_with_mode(d, u, a, ids, local_context.is_some())?;
        if local_context.is_some() {optional_text(&a[3])?;} else {null(&a[3])?;}
        let object_type = optional_text(&a[4])?;
        null(&a[6])?; // A decomposed parent is not an extra body.
        null(&a[7])?;
        let predefined_type = read_predefined_type(class, &a[8], object_type.as_deref())?;
        let (containment_uuid, storey) =
            relations.consume(d, u, ids, RelationKind::Contained, n)?;
        let (rank, storey_frame) = frames.get(&storey).copied().ok_or_else(bad)?;
        if rank != 2 {
            return Err(bad());
        }
        let local_frame = match &a[5] {
            V::Null => None,
            placement => Some(if let Some(ctx)=local_context {ctx.place_read(d,u,placement)?} else {place_read(d, u, placement, Some(storey_frame), workbench)?}),
        };
        let relation = d.rows.get(&decomposition).ok_or_else(bad)?;
        let aggregation_uuid = uuid_value(&relation.args[0])?;
        let members = list(&relation.args[5])?;
        let mut member_uuids = Vec::with_capacity(members.len());
        for value in members {
            let member = d.rows.get(&rf(value)?).ok_or_else(bad)?;
            member_uuids.push(uuid_value(member.args.first().ok_or_else(bad)?)?);
        }
        assemblies.push(Ifc4Assembly {
            uuid,
            name: txt(&a[2])?,
            class,
            predefined_type,
            object_type,
            storey_id: key_id(d, storey),
            world_frame: local_frame.unwrap_or(storey_frame).1,
            containment_uuid,
            aggregation_uuid,
            member_uuids,
        });
        placements.insert(n, AssemblyPlacement {
            class,
            storey,
            storey_frame,
            local_frame,
        });
    }
    Ok((assemblies, placements))
}

fn uuid_value(v: &V) -> R<String> { uuid(v) }

/// A child is spatially contained through its decomposition. It may have a
/// placement relative to that assembly or directly to the same storey.
pub(super) fn read_product_parent(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    ids: &mut BTreeSet<u128>,
    relations: &mut Relations,
    frames: &SpatialFrames,
    assembly_rows: &BTreeMap<usize, AssemblyPlacement>,
    n: usize,
    class: Ifc4ElementClass,
    predefined_type: Option<&str>,
    placement: &V,
) -> R<(String, usize, (usize, Plane))> {
    if relations.contains(RelationKind::Aggregates, n) {
        let (aggregation_uuid, parent) =
            relations.consume(d, u, ids, RelationKind::Aggregates, n)?;
        let assembly = assembly_rows.get(&parent).ok_or_else(bad)?;
        if !assembly_member_allowed(assembly.class, class, predefined_type) {
            return Err(bad());
        }
        if relations.contains(RelationKind::Contained, n) {
            // IFC decomposition is the child's containment. An explicit
            // second containment with incompatible parent is not equivalent.
            return Err(bad());
        }
        let local = d.rows.get(&rf(placement)?).ok_or_else(bad)?;
        if local.keyword != "IFCLOCALPLACEMENT" || local.args.len() != 2 {
            return Err(bad());
        }
        let placement_parent = rf(&local.args[0])?;
        let reference = if placement_parent == assembly.storey_frame.0 {
            assembly.storey_frame
        } else {
            assembly.local_frame.filter(|(r, _)| *r == placement_parent).ok_or_else(bad)?
        };
        return Ok((aggregation_uuid, assembly.storey, reference));
    }
    let (containment_uuid, parent) =
        relations.consume(d, u, ids, RelationKind::Contained, n)?;
    let (rank, p) = frames.get(&parent).copied().ok_or_else(bad)?;
    if rank != 2 {
        return Err(bad());
    }
    Ok((containment_uuid, parent, p))
}

/// Local files may place a product in a nested independent object-placement
/// graph; spatial ownership still follows the verified explicit relations.
pub(super) fn read_product_parent_local(
    d:&SpfDocument,u:&mut BTreeSet<usize>,ids:&mut BTreeSet<u128>,relations:&mut Relations,
    frames:&SpatialFrames,assembly_rows:&BTreeMap<usize,AssemblyPlacement>,n:usize,
    class:Ifc4ElementClass,predefined_type:Option<&str>,
)->R<(String,usize,(usize,Plane))>{
    if relations.contains(RelationKind::Aggregates,n) {
        let (guid,parent)=relations.consume(d,u,ids,RelationKind::Aggregates,n)?;
        let assembly=assembly_rows.get(&parent).ok_or_else(bad)?;
        if !assembly_member_allowed(assembly.class,class,predefined_type) || relations.contains(RelationKind::Contained,n) {return Err(bad());}
        return Ok((guid,assembly.storey,assembly.local_frame.unwrap_or(assembly.storey_frame)));
    }
    let (guid,parent)=relations.consume(d,u,ids,RelationKind::Contained,n)?;
    let (rank,p)=frames.get(&parent).copied().ok_or_else(bad)?;
    if rank!=2{return Err(bad());}
    Ok((guid,parent,p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::primitives::create_box;

    fn id(n: u64) -> String {
        format!("00112233-4455-6677-8899-{n:012x}")
    }

    #[test]
    fn component_aggregation_preserves_body_and_parent_without_extra_geometry() {
        let p = Plane::xy();
        let landing = Ifc4Occurrence {
            body_id: BodyId("landing".into()), uuid: id(9), name: "Landing".into(),
            storey_id: "storey".into(), containment_uuid: id(20),
            class: Ifc4ElementClass::Slab, predefined_type: Some("LANDING".into()),
            object_type: None, layer: None, material: None, quantity: None,
        };
        let flight = Ifc4Occurrence {
            body_id: BodyId("flight".into()), uuid: id(10), name: "Flight".into(),
            class: Ifc4ElementClass::StairFlight, predefined_type: Some("STRAIGHT".into()),
            ..landing.clone()
        };
        let model = Ifc4Model {
            project: Ifc4Project { id: "project".into(), name: "Generic stair".into(), uuid: id(1) },
            spatial: [
                ("site", "project", Ifc4SpatialKind::Site, 2),
                ("building", "site", Ifc4SpatialKind::Building, 4),
                ("storey", "building", Ifc4SpatialKind::Storey, 6),
            ].into_iter().map(|(name, parent, kind, i)| Ifc4Spatial {
                id: name.into(), uuid: id(i), name: name.into(), parent_id: parent.into(),
                aggregation_uuid: id(i+1), kind, world_frame: p,
            }).collect(),
            materials: Vec::new(),
            occurrences: vec![landing, flight],
            assemblies: vec![Ifc4Assembly {
                uuid: id(18), name: "Stair A".into(), class: Ifc4ElementClass::Stair,
                predefined_type: Some("STRAIGHT_RUN_STAIR".into()), object_type: None,
                storey_id: "storey".into(), world_frame: p,
                containment_uuid: id(19), aggregation_uuid: id(20),
                member_uuids: vec![id(9), id(10)],
            }],
        };
        let bodies: Vec<_> = model.occurrences.iter().enumerate().map(|(i, occurrence)| {
            let frame = Plane { origin: Vec3::new(i as f64 * 2., 1., 0.), ..p };
            create_box(occurrence.body_id.clone(), RigidPlacement::try_from(frame).unwrap(), 1., 1., 0.25).unwrap()
        }).collect();
        let export = write_ifc4(&model, &bodies.iter().collect::<Vec<_>>()).unwrap();
        let cold = read_ifc4(&export.text).unwrap();
        assert_eq!(cold.bodies.len(), 2);
        assert_eq!(cold.model.assemblies.len(), 1);
        let assembly = &cold.model.assemblies[0];
        assert_eq!(assembly.uuid, id(18));
        assert_eq!(assembly.aggregation_uuid, id(20));
        assert_eq!(assembly.member_uuids, vec![id(9), id(10)]);
        assert_eq!(assembly.predefined_type.as_deref(), Some("STRAIGHT_RUN_STAIR"));
        for o in &cold.model.occurrences {
            assert_eq!(o.containment_uuid, assembly.aggregation_uuid);
            assert_eq!(o.storey_id, assembly.storey_id);
        }
        let o = cold.model.occurrences.iter().find(|o| o.uuid == id(9)).unwrap();
        assert_eq!(o.predefined_type.as_deref(), Some("LANDING"));
        let replay = write_ifc4(&cold.model, &cold.bodies.iter().collect::<Vec<_>>()).unwrap();
        let second = read_ifc4(&replay.text).unwrap();
        assert_eq!(second.model.assemblies[0].member_uuids, assembly.member_uuids);
        assert_eq!(second.bodies.len(), 2);
    }
}
