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
/// A genuine native cutter on an already authored rectangular net host.
/// The cutter is a local verification part, not a material IFC product.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifc4LogicalOpening {
    pub uuid: String,
    pub cutter_body_id: BodyId,
    pub host_product_uuid: String,
    pub void_relation_uuid: String,
    pub filling_product_uuid: Option<String>,
    pub fill_relation_uuid: Option<String>,
}

#[derive(Clone)]
struct LogicalPlacement {
    row: usize,
    keyword: String,
    args: Vec<V>,
    placement: Ref,
    world: Vec<Plane>,
    class: Ifc4ElementClass,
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
    compose_factorized_logical_exchange_with_openings(local, model, factors, groups, &[])
}

pub fn compose_factorized_logical_exchange_with_openings(
    local: &Ifc4Export,
    model: &Ifc4Model,
    factors: &Ifc4FactorManifest,
    groups: &[Ifc4LogicalProduct],
    openings: &[Ifc4LogicalOpening],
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
    let mut uncontained = BTreeSet::new();
    let mut placements = BTreeMap::<String, LogicalPlacement>::new();
    let mut all_groups = groups.to_vec();
    for o in openings {
        all_groups.push(Ifc4LogicalProduct {
            uuid: o.uuid.clone(),
            body_ids: vec![o.cutter_body_id.clone()],
        });
    }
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
    for g in &all_groups {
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
                placements.insert(
                    g.uuid.clone(),
                    LogicalPlacement {
                        row: r.product_row,
                        keyword: row.keyword.clone(),
                        args: a,
                        placement,
                        world: factors[id].clone(),
                        class: p.class,
                    },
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
                    keep = Some((r.product_row, parent, ctx, storey.world_frame, p.class));
                } else {
                    drop.insert(r.product_row);
                }
            }
        }
        if let Some((keep, parent, ctx, storey_frame, class)) = keep {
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
            placements.insert(
                g.uuid.clone(),
                LogicalPlacement {
                    row: keep,
                    keyword: row.keyword.clone(),
                    args: a,
                    placement,
                    world: vec![storey_frame],
                    class,
                },
            );
        }
    }
    if used.len() != receipts.len() || factors.len() != receipts.len() {
        return Err(Ifc4Error::Invalid(
            "logical product mapping must cover all native parts",
        ));
    }
    let mut filled = BTreeSet::new();
    for o in openings {
        let host = placements
            .get(&o.host_product_uuid)
            .ok_or(Ifc4Error::Invalid("logical opening host missing"))?
            .clone();
        let cutter = placements
            .get(&o.uuid)
            .ok_or(Ifc4Error::Invalid("logical cutter missing"))?
            .clone();
        if host.class != Ifc4ElementClass::Wall
            || cutter.class != Ifc4ElementClass::BuildingElementProxy
            || host.row == cutter.row
            || !guids.insert(uuid_number(&o.void_relation_uuid)?)
        {
            return Err(Ifc4Error::Invalid(
                "logical opening needs wall host and separate actual cutter",
            ));
        }
        let mut placement = host.placement;
        for f in host
            .world
            .iter()
            .rev()
            .map(|p| inverse(*p))
            .chain(cutter.world.iter().copied().map(Ok))
        {
            placement = place(&mut w, Some(placement), f?, false)?;
        }
        let mut a = cutter.args.clone();
        a[5] = V::Ref(placement.row());
        a[8] = V::Enum("OPENING".into());
        replace.insert(
            cutter.row,
            format!("#{}=IFCOPENINGELEMENT({});", cutter.row, args(&a)?),
        );
        uncontained.insert(cutter.row);
        w.entity(
            "IFCRELVOIDSELEMENT",
            format!(
                "{},$,$,$,#{},#{}",
                guid_literal(&o.void_relation_uuid)?,
                host.row,
                cutter.row
            ),
        )?;
        match (&o.filling_product_uuid, &o.fill_relation_uuid) {
            (None, None) => {}
            (Some(id), Some(relation)) => {
                let fill = placements
                    .get(id)
                    .ok_or(Ifc4Error::Invalid("logical filling missing"))?
                    .clone();
                if !matches!(
                    fill.class,
                    Ifc4ElementClass::Door | Ifc4ElementClass::Window
                ) || !filled.insert(fill.row)
                    || !guids.insert(uuid_number(relation)?)
                {
                    return Err(Ifc4Error::Invalid("invalid logical filling relation"));
                }
                let mut p = placement;
                for f in cutter
                    .world
                    .iter()
                    .rev()
                    .map(|p| inverse(*p))
                    .chain(fill.world.iter().copied().map(Ok))
                {
                    p = place(&mut w, Some(p), f?, false)?;
                }
                let mut a = fill.args.clone();
                a[5] = V::Ref(p.row());
                replace.insert(
                    fill.row,
                    format!("#{}={}({});", fill.row, fill.keyword, args(&a)?),
                );
                w.entity(
                    "IFCRELFILLSELEMENT",
                    format!(
                        "{},$,$,$,#{},#{}",
                        guid_literal(relation)?,
                        cutter.row,
                        fill.row
                    ),
                )?;
            }
            _ => {
                return Err(Ifc4Error::Invalid(
                    "logical filling and relation must be supplied together",
                ))
            }
        }
    }
    for (n, row) in &doc.rows {
        if row.keyword == "IFCRELCONTAINEDINSPATIALSTRUCTURE" {
            if let V::List(a) = &row.args[4] {
                if a.len() == 1 && (drop.contains(&rf(&a[0])?) || uncontained.contains(&rf(&a[0])?))
                {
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
/// Rectangular exact-body opening evidence. The tolerance is only for binary64
/// evaluation of the original factor chain, not a construction/score tolerance.
#[derive(Debug, Clone, Serialize)]
pub struct LogicalNetOpeningProof {
    pub host_product_uuid: String,
    pub actual_host_parts: usize,
    pub actual_cutters: usize,
    pub raw_pair_overlap_m3: f64,
    pub raw_gross_partition_residual_m3: f64,
    pub evaluation_tolerance_m: f64,
}

type Box3 = [[f64; 2]; 3];
const CONTACT_EPS: f64 = 1e-9;
fn world_box(body: &BrepBodyV2, factors: &[Plane]) -> R<Box3> {
    if body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || body.shells.len() != 1
    {
        return Err(Ifc4Error::Unsupported(
            "logical net opening requires rectangular actual B-Reps",
        ));
    }
    for p in factors {
        checked_frame(*p)?;
    }
    let points = body
        .vertices
        .iter()
        .map(|v| {
            let mut p = v.position;
            for f in factors.iter().rev() {
                p = f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z;
            }
            [p.x, p.y, p.z]
        })
        .collect::<Vec<_>>();
    let mut b = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    for p in &points {
        for i in 0..3 {
            b[i][0] = b[i][0].min(p[i]);
            b[i][1] = b[i][1].max(p[i]);
        }
    }
    if b.iter()
        .any(|a| !a[0].is_finite() || !a[1].is_finite() || a[1] - a[0] <= CONTACT_EPS)
    {
        return Err(Ifc4Error::Unsupported(
            "degenerate logical opening rectangular part",
        ));
    }
    let mut corners = BTreeSet::new();
    for p in points {
        let mut corner = 0usize;
        for i in 0..3 {
            if (p[i] - b[i][0]).abs() <= CONTACT_EPS {
            } else if (p[i] - b[i][1]).abs() <= CONTACT_EPS {
                corner |= 1 << i
            } else {
                return Err(Ifc4Error::Unsupported(
                    "nonrectangular logical opening part",
                ));
            }
        }
        if !corners.insert(corner) {
            return Err(Ifc4Error::Unsupported("duplicate rectangular corner"));
        }
    }
    Ok(b)
}
fn box_vol(b: &Box3) -> f64 {
    b.iter().map(|a| a[1] - a[0]).product()
}
fn contains_box(a: &Box3, b: &Box3) -> bool {
    (0..3).all(|i| a[i][0] - CONTACT_EPS <= b[i][0] && b[i][1] <= a[i][1] + CONTACT_EPS)
}

pub fn verify_logical_net_openings(
    bodies: &[&BrepBodyV2],
    factors: &Ifc4FactorManifest,
    groups: &[Ifc4LogicalProduct],
    openings: &[Ifc4LogicalOpening],
) -> R<Vec<LogicalNetOpeningProof>> {
    let mut result = Vec::new();
    let body_map = bodies
        .iter()
        .map(|b| (&b.id, *b))
        .collect::<BTreeMap<_, _>>();
    let groups = groups
        .iter()
        .map(|g| (g.uuid.as_str(), g))
        .collect::<BTreeMap<_, _>>();
    let native_box = |id: &BodyId| -> R<Box3> {
        world_box(
            body_map
                .get(id)
                .ok_or(Ifc4Error::Invalid("actual opening part missing"))?,
            factors
                .get(id)
                .ok_or(Ifc4Error::Invalid("actual opening factor chain missing"))?,
        )
    };
    let mut host_openings = BTreeMap::<&str, Vec<&Ifc4LogicalOpening>>::new();
    for o in openings {
        host_openings
            .entry(&o.host_product_uuid)
            .or_default()
            .push(o);
    }
    for (uuid, os) in host_openings {
        let host = groups
            .get(uuid)
            .ok_or(Ifc4Error::Invalid("actual logical host group missing"))?;
        let h = host
            .body_ids
            .iter()
            .map(&native_box)
            .collect::<R<Vec<_>>>()?;
        if h.is_empty() {
            return Err(Ifc4Error::Invalid("empty opening host"));
        }
        let mut gross = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
        for b in &h {
            for i in 0..3 {
                gross[i][0] = gross[i][0].min(b[i][0]);
                gross[i][1] = gross[i][1].max(b[i][1]);
            }
        }
        let mut material_and_void = h.clone();
        for o in &os {
            let cut = native_box(&o.cutter_body_id)?;
            if !contains_box(&gross, &cut) {
                return Err(Ifc4Error::Invalid(
                    "actual cutter outside rectangular host envelope",
                ));
            }
            if let Some(fill) = &o.filling_product_uuid {
                let f = groups
                    .get(fill.as_str())
                    .ok_or(Ifc4Error::Invalid("actual logical filling group missing"))?;
                for id in &f.body_ids {
                    if !contains_box(&cut, &native_box(id)?) {
                        return Err(Ifc4Error::Invalid(
                            "actual filling part outside rough opening",
                        ));
                    }
                }
            }
            material_and_void.push(cut);
        }
        let mut overlap = 0.;
        for i in 0..material_and_void.len() {
            for j in 0..i {
                let a = &material_and_void[i];
                let b = &material_and_void[j];
                let d = (0..3)
                    .map(|k| (a[k][1].min(b[k][1]) - a[k][0].max(b[k][0])).max(0.))
                    .collect::<Vec<_>>();
                if d.iter().all(|x| *x > CONTACT_EPS) {
                    return Err(Ifc4Error::Invalid(
                        "actual host or cutter has positive material overlap",
                    ));
                }
                overlap += d.iter().product::<f64>();
            }
        }
        let residual = box_vol(&gross) - material_and_void.iter().map(box_vol).sum::<f64>();
        let d = gross.map(|a| a[1] - a[0]);
        let volume_bound = CONTACT_EPS
            * 2.
            * (d[0] * d[1] + d[0] * d[2] + d[1] * d[2])
            * material_and_void.len() as f64;
        if residual.abs() > volume_bound {
            return Err(Ifc4Error::Unsupported(
                "actual cutters and net host do not partition rectangular envelope",
            ));
        }
        result.push(LogicalNetOpeningProof {
            host_product_uuid: uuid.into(),
            actual_host_parts: h.len(),
            actual_cutters: os.len(),
            raw_pair_overlap_m3: overlap,
            raw_gross_partition_residual_m3: residual,
            evaluation_tolerance_m: CONTACT_EPS,
        });
    }
    Ok(result)
}
