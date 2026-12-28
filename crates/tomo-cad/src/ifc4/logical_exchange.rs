use super::{
    read_spf::{parse_spf, SpfValue as V},
    *,
};

/// Exact original factors, never a flattened native approximation. The
/// exchange copy supports proper signed-cardinal rigid charts; mesh is absent.
pub type Ifc4FactorManifest = BTreeMap<BodyId, Vec<Plane>>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4LogicalProduct {
    pub uuid: String,
    pub body_ids: Vec<BodyId>,
}

fn rf(v: &V) -> R<usize> {
    if let V::Ref(n) = v {
        Ok(*n)
    } else {
        Err(Ifc4Error::Invalid("expected IFC reference"))
    }
}
fn value(v: &V) -> R<String> {
    Ok(match v {
        V::Null => "$".into(),
        V::Derived => "*".into(),
        V::Ref(n) => format!("#{n}"),
        V::String(s) => string(s)?,
        V::Integer(n) => n.to_string(),
        V::Real(x) => real(*x)?,
        V::Enum(e) => format!(".{e}."),
        V::List(a) => format!("({})", args(a)?),
        V::Typed(t, a) => format!("{t}({})", args(a)?),
    })
}
fn args(a: &[V]) -> R<String> {
    Ok(a.iter().map(value).collect::<R<Vec<_>>>()?.join(","))
}
fn inverse(p: Plane) -> R<Plane> {
    checked_frame(p)?;
    let a = p.x_axis;
    let b = p.y_axis;
    let c = p.normal;
    Ok(Plane {
        origin: Vec3::new(-p.origin.dot(a), -p.origin.dot(b), -p.origin.dot(c)),
        x_axis: Vec3::new(a.x, b.x, c.x),
        y_axis: Vec3::new(a.y, b.y, c.y),
        normal: Vec3::new(a.z, b.z, c.z),
    })
}
fn mapped(w: &mut Spf, ctx: Ref, rep: Ref, chain: &[Plane]) -> R<Ref> {
    let mut rep = rep;
    for p in chain.iter().rev() {
        checked_frame(*p)?;
        let origin = axis(w, Plane::xy(), false)?;
        let map = w.entity("IFCREPRESENTATIONMAP", format!("{origin},{rep}"))?;
        let o = w.entity("IFCCARTESIANPOINT", vector(p.origin)?)?;
        let a = w.entity("IFCDIRECTION", vector(p.x_axis)?)?;
        let b = w.entity("IFCDIRECTION", vector(p.y_axis)?)?;
        let c = w.entity("IFCDIRECTION", vector(p.normal)?)?;
        let transform = w.entity(
            "IFCCARTESIANTRANSFORMATIONOPERATOR3D",
            format!("{a},{b},{o},1.,{c}"),
        )?;
        let item = w.entity("IFCMAPPEDITEM", format!("{map},{transform}"))?;
        rep = w.entity(
            "IFCSHAPEREPRESENTATION",
            format!("{ctx},'Body','MappedRepresentation',({item})"),
        )?;
    }
    Ok(rep)
}

/// Build a standard factorized exchange copy from locally verified native
/// body representations. The intermediate per-body file is never published.
/// Storey-local original factors are retained as IFC placements/mapped items.
/// Strict native import still has a separate single-body/flat placement scope.
pub fn compose_factorized_logical_exchange(
    local: &Ifc4Export,
    model: &Ifc4Model,
    factors: &Ifc4FactorManifest,
    groups: &[Ifc4LogicalProduct],
) -> R<(String, usize)> {
    if model
        .occurrences
        .iter()
        .any(|p| p.material.is_some() || p.quantity.is_some() || p.layer.is_some())
    {
        return Err(Ifc4Error::Unsupported(
            "factorized logical exchange requires explicit shared material/quantity mapping",
        ));
    }
    let doc = parse_spf(&local.text)?;
    let receipts = local
        .occurrences
        .iter()
        .map(|r| (&r.source_body_id, r))
        .collect::<BTreeMap<_, _>>();
    let mut used = BTreeSet::new();
    let mut guids = BTreeSet::new();
    let mut drop = BTreeSet::new();
    let mut replace = BTreeMap::new();
    let mut w = Spf::resume_generated(&local.text, doc.rows.len())?;
    // Explicit nominal elevation is redundant to the actual placement, but
    // useful for standard BIM clients. It is source metadata, not a survey.
    let storeys = model
        .spatial
        .iter()
        .filter(|s| s.kind == Ifc4SpatialKind::Storey)
        .map(|s| Ok((ifc_guid(&s.uuid)?, s.world_frame.origin.z)))
        .collect::<R<BTreeMap<_, _>>>()?;
    for (n, row) in &doc.rows {
        if row.keyword == "IFCBUILDINGSTOREY" {
            let V::String(guid) = &row.args[0] else {
                return Err(Ifc4Error::Invalid("generated storey GUID"));
            };
            let mut a = row.args.clone();
            a[9] = V::Real(
                *storeys
                    .get(guid)
                    .ok_or(Ifc4Error::Invalid("generated storey not mapped"))?,
            );
            replace.insert(*n, format!("#{n}={}({});", row.keyword, args(&a)?));
        }
    }
    for g in groups {
        if g.body_ids.is_empty() || !guids.insert(uuid_number(&g.uuid)?) {
            return Err(Ifc4Error::Invalid("duplicate or empty logical IFC product"));
        }
        let mut keep = None;
        let mut items = Vec::new();
        let mut first_parent = None;
        for id in &g.body_ids {
            if !used.insert(id) {
                return Err(Ifc4Error::Invalid("duplicate logical body binding"));
            }
            let r = receipts
                .get(id)
                .ok_or(Ifc4Error::Invalid("logical body not present"))?;
            let p = model
                .occurrences
                .iter()
                .find(|p| &p.body_id == id)
                .ok_or(Ifc4Error::Invalid("logical body model missing"))?;
            let storey = model
                .spatial
                .iter()
                .find(|s| s.id == p.storey_id)
                .ok_or(Ifc4Error::Invalid("logical storey missing"))?;
            let row = &doc.rows[&r.product_row];
            let placement = rf(&row.args[5])?;
            let parent = rf(&doc.rows[&placement].args[0])?;
            let ctx = Ref::from_row(rf(&doc.rows[&r.shape_representation_row].args[0])?);
            let mut chain = vec![inverse(storey.world_frame)?];
            chain.extend_from_slice(
                factors
                    .get(id)
                    .ok_or(Ifc4Error::Invalid("original factors missing"))?,
            );
            if let Some((class, prev)) = first_parent {
                if p.class != class || parent != prev {
                    return Err(Ifc4Error::Invalid(
                        "logical parts must have same class/storey",
                    ));
                }
            } else {
                first_parent = Some((p.class, parent));
            }
            if g.body_ids.len() == 1 {
                let mut placement = Ref::from_row(parent);
                for f in chain {
                    placement = place(&mut w, Some(placement), f, false)?;
                }
                let mut a = row.args.clone();
                a[0] = V::String(ifc_guid(&g.uuid)?);
                a[5] = V::Ref(placement.row());
                replace.insert(
                    r.product_row,
                    format!("#{}={}({});", r.product_row, row.keyword, args(&a)?),
                );
            } else {
                drop.insert(r.representation_row);
                let rep = mapped(
                    &mut w,
                    ctx,
                    Ref::from_row(r.shape_representation_row),
                    &chain,
                )?;
                // Each returned representation has one nested mapped item. All
                // top-level items can share one Body representation.
                items.push(rep);
                if keep.is_none() {
                    keep = Some((r.product_row, parent, ctx));
                } else {
                    drop.insert(r.product_row);
                }
            }
        }
        if let Some((keep, parent, ctx)) = keep {
            let mut all = Vec::new();
            // Additional identity mappings retain each part's already exact
            // chain and permit one semantic occurrence with many solids.
            for rep in items {
                let o = axis(&mut w, Plane::xy(), false)?;
                let rm = w.entity("IFCREPRESENTATIONMAP", format!("{o},{rep}"))?;
                let p = w.entity("IFCCARTESIANPOINT", "(0.,0.,0.)")?;
                let t = w.entity(
                    "IFCCARTESIANTRANSFORMATIONOPERATOR3D",
                    format!("$,$,{p},1.,$"),
                )?;
                all.push(w.entity("IFCMAPPEDITEM", format!("{rm},{t}"))?);
            }
            let rep = w.entity(
                "IFCSHAPEREPRESENTATION",
                format!(
                    "{ctx},'Body','MappedRepresentation',{}",
                    reference_list(&all)
                ),
            )?;
            let shape = w.entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({rep})"))?;
            let placement = place(&mut w, Some(Ref::from_row(parent)), Plane::xy(), false)?;
            let row = &doc.rows[&keep];
            let mut a = row.args.clone();
            a[0] = V::String(ifc_guid(&g.uuid)?);
            a[5] = V::Ref(placement.row());
            a[6] = V::Ref(shape.row());
            replace.insert(keep, format!("#{keep}={}({});", row.keyword, args(&a)?));
        }
    }
    if used.len() != receipts.len() || factors.len() != receipts.len() {
        return Err(Ifc4Error::Invalid(
            "logical product mapping must cover all native parts",
        ));
    }
    for (n, row) in &doc.rows {
        if row.keyword == "IFCRELCONTAINEDINSPATIALSTRUCTURE" {
            if let V::List(a) = &row.args[4] {
                if a.len() == 1 && drop.contains(&rf(&a[0])?) {
                    drop.insert(*n);
                }
            }
        }
    }
    let full = w.finish();
    let mut out = String::new();
    for line in full.lines() {
        let row = line
            .strip_prefix('#')
            .and_then(|x| x.split_once('='))
            .and_then(|(n, _)| n.parse::<usize>().ok());
        if row.is_some_and(|n| drop.contains(&n)) {
            continue;
        }
        out.push_str(
            row.and_then(|n| replace.get(&n))
                .map(String::as_str)
                .unwrap_or(line),
        );
        out.push('\n');
    }
    parse_spf(&out)?;
    Ok((out, groups.len()))
}
