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
    let occurrences = model
        .occurrences
        .iter()
        .map(|p| (&p.body_id, p))
        .collect::<BTreeMap<_, _>>();
    let spatial = model
        .spatial
        .iter()
        .map(|s| (s.id.as_str(), s))
        .collect::<BTreeMap<_, _>>();
    let mut used = BTreeSet::new();
    // Decomposition and original placements remain IFC entities; reserve
    // their identities before replacing the temporary per-body product IDs.
    let mut guids = BTreeSet::from([uuid_number(&model.project.uuid)?]);
    for s in &model.spatial {
        guids.insert(uuid_number(&s.uuid)?);
        guids.insert(uuid_number(&s.aggregation_uuid)?);
    }
    let mut member_parent = BTreeMap::new();
    for a in &model.assemblies {
        for uuid in [&a.uuid, &a.containment_uuid, &a.aggregation_uuid] {
            guids.insert(uuid_number(uuid)?);
        }
        for member in &a.member_uuids {
            if member_parent.insert(member.as_str(), a).is_some() {
                return Err(Ifc4Error::Invalid(
                    "logical assembly member has two parents",
                ));
            }
        }
    }
    // Native per-body products can be folded into one actual logical leaf;
    // decomposition edges must follow this mapping instead of dangling.
    let mut collapsed_products = BTreeMap::new();
    let mut drop = BTreeSet::new();
    let mut uncontained = BTreeSet::new();
    // Only opening/fill relations need a product's retained placement,
    // attributes and original factors after emission. A large logical
    // inventory without openings needs no second per-product copy at all.
    let relevant_placements = openings
        .iter()
        .flat_map(|o| {
            [
                Some(o.host_product_uuid.as_str()),
                Some(o.uuid.as_str()),
                o.filling_product_uuid.as_deref(),
            ]
            .into_iter()
            .flatten()
        })
        .collect::<BTreeSet<_>>();
    let mut placements = BTreeMap::<String, LogicalPlacement>::new();
    let opening_groups = openings.iter().map(|o| Ifc4LogicalProduct {
        uuid: o.uuid.clone(),
        body_ids: vec![o.cutter_body_id.clone()],
    });
    let mut replace = BTreeMap::new();
    let original = local
        .text
        .strip_suffix(spf::FOOTER)
        .ok_or(Ifc4Error::Invalid("invalid generated IFC footer"))?;
    let mut w = Spf::continuation(original.len(), doc.rows.len());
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
    // Native material logical groups retain their original order; only the
    // cutter groups are temporary values, exactly as in the previous order.
    let opening_groups = opening_groups.collect::<Vec<_>>();
    for g in groups.iter().chain(&opening_groups) {
        if g.body_ids.is_empty() || !guids.insert(uuid_number(&g.uuid)?) {
            return Err(Ifc4Error::Invalid("duplicate or empty logical IFC product"));
        }
        let mut keep = None;
        let mut items = Vec::new();
        let mut first_parent = None;
        let mut first_attributes = None;
        for id in &g.body_ids {
            if !used.insert(id) {
                return Err(Ifc4Error::Invalid("duplicate logical body binding"));
            }
            let r = receipts
                .get(id)
                .ok_or(Ifc4Error::Invalid("logical body not present"))?;
            let p = occurrences
                .get(id)
                .ok_or(Ifc4Error::Invalid("logical body model missing"))?;
            let storey = spatial
                .get(p.storey_id.as_str())
                .ok_or(Ifc4Error::Invalid("logical storey missing"))?;
            let container_frame = member_parent
                .get(p.uuid.as_str())
                .map(|a| a.world_frame)
                .unwrap_or(storey.world_frame);
            let row = &doc.rows[&r.product_row];
            // Do not merge different authored classifications into whichever
            // per-body row happened to be selected first.
            let attrs = (&row.args[4], &row.args[8..]);
            if first_attributes.is_some_and(|first| first != attrs) {
                return Err(Ifc4Error::Invalid(
                    "logical parts must share predefined and object type",
                ));
            }
            first_attributes.get_or_insert(attrs);
            let placement = rf(&row.args[5])?;
            let parent = rf(&doc.rows[&placement].args[0])?;
            let ctx = Ref::from_row(rf(&doc.rows[&r.shape_representation_row].args[0])?);
            let mut chain = vec![inverse(container_frame)?];
            chain.extend_from_slice(
                factors
                    .get(id)
                    .ok_or(Ifc4Error::Invalid("original factors missing"))?,
            );
            if let Some((class, prev)) = first_parent {
                if p.class != class || parent != prev {
                    return Err(Ifc4Error::Invalid(
                        "logical parts must have same class and placement parent",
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
                if relevant_placements.contains(g.uuid.as_str()) {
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
                }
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
                if let Some((kept, _, _, _, _)) = keep {
                    drop.insert(r.product_row);
                    collapsed_products.insert(r.product_row, kept);
                } else {
                    keep = Some((r.product_row, parent, ctx, container_frame, p.class));
                }
            }
        }
        if let Some((keep, parent, ctx, container_frame, class)) = keep {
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
            if relevant_placements.contains(g.uuid.as_str()) {
                placements.insert(
                    g.uuid.clone(),
                    LogicalPlacement {
                        row: keep,
                        keyword: row.keyword.clone(),
                        args: a,
                        placement,
                        world: vec![container_frame],
                        class,
                    },
                );
            }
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
            .ok_or(Ifc4Error::Invalid("logical opening host missing"))?;
        let cutter = placements
            .get(&o.uuid)
            .ok_or(Ifc4Error::Invalid("logical cutter missing"))?;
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
                    .ok_or(Ifc4Error::Invalid("logical filling missing"))?;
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
        if row.keyword == "IFCRELAGGREGATES" {
            if let V::List(children) = &row.args[5] {
                let mut seen = BTreeSet::new();
                let mut mapped_children = Vec::with_capacity(children.len());
                let mut changed = false;
                for child in children {
                    let old = rf(child)?;
                    let current = collapsed_products.get(&old).copied().unwrap_or(old);
                    changed |= current != old;
                    if seen.insert(current) {
                        mapped_children.push(V::Ref(current));
                    }
                }
                if changed {
                    let mut a = row.args.clone();
                    a[5] = V::List(mapped_children);
                    replace.insert(*n, format!("#{n}={}({});", row.keyword, args(&a)?));
                }
            }
        }
        if row.keyword == "IFCRELCONTAINEDINSPATIALSTRUCTURE" {
            if let V::List(a) = &row.args[4] {
                if a.len() == 1 && (drop.contains(&rf(&a[0])?) || uncontained.contains(&rf(&a[0])?))
                {
                    drop.insert(*n);
                }
            }
        }
    }
    // Do not hold the first parsed tree, a full combined copy and a second
    // parsed tree simultaneously for a large exchange.
    std::mem::drop(doc);
    std::mem::drop(placements);
    let suffix = w.finish();
    let mut out = String::new();
    out.try_reserve_exact(original.len() + suffix.len())
        .map_err(|_| Ifc4Error::ResourceLimit)?;
    for line in original.lines() {
        let row = line
            .strip_prefix('#')
            .and_then(|x| x.split_once('='))
            .and_then(|(n, _)| n.parse::<usize>().ok());
        if row.is_some_and(|n| drop.contains(&n)) {
            continue;
        }
        let emitted = row
            .and_then(|n| replace.get(&n))
            .map_or(line, String::as_str);
        if out.len() + emitted.len() + 1 + suffix.len() > MAX_IFC4_SPF_BYTES {
            return Err(Ifc4Error::ResourceLimit);
        }
        if out.len() + emitted.len() + 1 + suffix.len() > out.capacity() {
            let end = out.len() + emitted.len() + 1 + suffix.len();
            let capacity = out
                .capacity()
                .saturating_mul(2)
                .min(MAX_IFC4_SPF_BYTES)
                .max(end);
            out.try_reserve_exact(capacity - out.len())
                .map_err(|_| Ifc4Error::ResourceLimit)?;
        }
        out.push_str(emitted);
        out.push('\n');
    }
    out.push_str(&suffix);
    std::mem::drop(replace);
    std::mem::drop(suffix);
    parse_spf(&out)?;
    Ok((out, groups.len()))
}
/// Rectangular exact-body opening evidence. The tolerance is only for binary64
/// evaluation of the original factor chain, not a construction/score tolerance.
#[derive(Debug, Clone, Serialize)]
pub struct LogicalNetOpeningProof {
    pub host_product_uuid: String,
    pub actual_host_parts: usize,
    pub actual_host_material_cells: usize,
    pub actual_cutters: usize,
    /// Native material measured once per actual host B-Rep, never gross
    /// envelope minus cutters a second time.
    pub net_material_volume_m3: f64,
    pub net_material_bbox_m: [[f64; 3]; 2],
    pub raw_pair_overlap_m3: f64,
    pub raw_gross_partition_residual_m3: f64,
    pub evaluation_tolerance_m: f64,
}

type Box3 = [[f64; 2]; 3];
const CONTACT_EPS: f64 = 1e-9;
fn world_box(body: &BrepBodyV2, factors: &[Plane]) -> R<Box3> {
    use tomo_nurbs::brep::v2::{Curve3D, PCurve2D, ShellKind, Surface3D};
    if body.vertices.len() != 8
        || body.edges.len() != 12
        || body.faces.len() != 6
        || !matches!(body.shells.as_slice(), [shell] if shell.kind == ShellKind::Outer)
        || !body.faces.iter().all(|face| {
            matches!(face.surface, Surface3D::Plane { .. }) && face.inner_loops.is_empty()
        })
        || !body
            .edges
            .iter()
            .all(|edge| matches!(edge.curve, Curve3D::Line { .. }))
        || !body
            .coedges
            .iter()
            .all(|edge| matches!(edge.pcurve, PCurve2D::Line { .. }))
    {
        return Err(Ifc4Error::Unsupported(
            "logical net opening requires rectangular actual B-Reps",
        ));
    }
    tomo_nurbs::brep::v2::validate::validate(body, CONTACT_EPS)
        .map_err(|_| Ifc4Error::Invalid("actual opening rectangular topology invalid"))?;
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
    let native_volume = tomo_nurbs::brep::v2::measure::measure_with_tolerance(body, CONTACT_EPS)
        .map_err(|_| Ifc4Error::Unsupported("actual rectangular opening volume unverified"))?
        .volume;
    let dims = b.map(|a| a[1] - a[0]);
    let volume_bound =
        CONTACT_EPS * 2. * (dims[0] * dims[1] + dims[0] * dims[2] + dims[1] * dims[2]);
    if !native_volume.is_finite()
        || native_volume <= 0.
        || (native_volume - box_vol(&b)).abs() > volume_bound
    {
        return Err(Ifc4Error::Invalid(
            "actual rectangular body volume differs from corner envelope",
        ));
    }
    Ok(b)
}
/// Derive an occupancy proof, not replacement geometry, from a real cardinal
/// constant-thickness wall. Both cap rings and every extruded side must agree.
fn world_wall_cells(body: &BrepBodyV2, factors: &[Plane]) -> R<Vec<Box3>> {
    use tomo_nurbs::brep::v2::{Curve3D, Orientation, PCurve2D, ShellKind, Surface3D};
    type P = [f64; 3];
    type E = ([f64; 2], [f64; 2]);
    let unsupported = || {
        Ifc4Error::Unsupported(
            "opening host needs actual cardinal extruded wall cap and side rings",
        )
    };
    if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        || !body
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        || !body
            .coedges
            .iter()
            .all(|c| matches!(c.pcurve, PCurve2D::Line { .. }))
    {
        return Err(unsupported());
    }
    for f in factors {
        checked_frame(*f)?;
    }
    tomo_nurbs::brep::v2::validate::validate(body, CONTACT_EPS).map_err(|_| unsupported())?;
    let volume = tomo_nurbs::brep::v2::measure::measure(body)
        .map_err(|_| unsupported())?
        .volume;
    let world = |mut p: Vec3| {
        for f in factors.iter().rev() {
            p = f.origin + f.x_axis * p.x + f.y_axis * p.y + f.normal * p.z;
        }
        [p.x, p.y, p.z]
    };
    let vertices = body
        .vertices
        .iter()
        .map(|v| (&v.id, world(v.position)))
        .collect::<BTreeMap<_, _>>();
    let edges = body
        .edges
        .iter()
        .map(|e| (&e.id, e))
        .collect::<BTreeMap<_, _>>();
    let coedges = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let loops = body
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let mut faces = Vec::<Vec<Vec<P>>>::new();
    for face in &body.faces {
        let mut rings = Vec::new();
        for lid in face.outer_loop.iter().chain(&face.inner_loops) {
            let mut ring = Vec::new();
            for cid in &loops.get(lid).ok_or_else(unsupported)?.coedges {
                let c = coedges.get(cid).ok_or_else(unsupported)?;
                let e = edges.get(&c.edge).ok_or_else(unsupported)?;
                ring.push(
                    *vertices
                        .get(if c.orientation == Orientation::Forward {
                            &e.start
                        } else {
                            &e.end
                        })
                        .ok_or_else(unsupported)?,
                );
            }
            if ring.len() < 3 {
                return Err(unsupported());
            }
            rings.push(ring);
        }
        if rings.is_empty() {
            return Err(unsupported());
        }
        faces.push(rings);
    }
    let near = |a: f64, b: f64| (a - b).abs() <= CONTACT_EPS;
    let mut bounds = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    for p in vertices.values() {
        for i in 0..3 {
            bounds[i][0] = bounds[i][0].min(p[i]);
            bounds[i][1] = bounds[i][1].max(p[i]);
        }
    }
    for axis in 0..2 {
        let [lo, hi] = bounds[axis];
        if hi - lo <= 2. * CONTACT_EPS
            || vertices
                .values()
                .any(|p| !near(p[axis], lo) && !near(p[axis], hi))
        {
            continue;
        }
        let u = 1 - axis;
        let v = 2;
        let proj = |p: &P| [p[u], p[v]];
        let same = |a: &E, b: &E| {
            let eq = |p: [f64; 2], q: [f64; 2]| near(p[0], q[0]) && near(p[1], q[1]);
            (eq(a.0, b.0) && eq(a.1, b.1)) || (eq(a.0, b.1) && eq(a.1, b.0))
        };
        let mut lower = Vec::new();
        let mut upper = Vec::new();
        let mut sides = Vec::new();
        for rings in &faces {
            if rings.iter().flatten().all(|p| near(p[axis], lo)) {
                lower.push(rings);
            } else if rings.iter().flatten().all(|p| near(p[axis], hi)) {
                upper.push(rings);
            } else {
                sides.push(rings);
            }
        }
        let ([a], [b]) = (lower.as_slice(), upper.as_slice()) else {
            continue;
        };
        let cap = |rings: &Vec<Vec<P>>| -> R<Vec<E>> {
            let mut edges = Vec::new();
            for ring in rings {
                for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let (a, b) = (proj(a), proj(b));
                    if near(a[0], b[0]) == near(a[1], b[1]) {
                        return Err(unsupported());
                    }
                    edges.push((a, b));
                }
            }
            Ok(edges)
        };
        let (Ok(a), Ok(mut b)) = (cap(a), cap(b)) else {
            continue;
        };
        if a.len() != b.len() || a.len() != sides.len() {
            continue;
        }
        let mut valid = true;
        for e in &a {
            if let Some(i) = b.iter().position(|other| same(e, other)) {
                b.swap_remove(i);
            } else {
                valid = false;
                break;
            }
        }
        if !valid || !b.is_empty() {
            continue;
        }
        let mut unmatched = a.clone();
        for side in sides {
            let [ring] = side.as_slice() else {
                valid = false;
                break;
            };
            if ring.len() != 4 {
                valid = false;
                break;
            }
            let low = ring
                .iter()
                .filter(|p| near(p[axis], lo))
                .map(proj)
                .collect::<Vec<_>>();
            let high = ring
                .iter()
                .filter(|p| near(p[axis], hi))
                .map(proj)
                .collect::<Vec<_>>();
            let ([l0, l1], [h0, h1]) = (low.as_slice(), high.as_slice()) else {
                valid = false;
                break;
            };
            let e = (*l0, *l1);
            if !same(&e, &(*h0, *h1)) {
                valid = false;
                break;
            }
            if let Some(i) = unmatched.iter().position(|other| same(&e, other)) {
                unmatched.swap_remove(i);
            } else {
                valid = false;
                break;
            }
        }
        if !valid || !unmatched.is_empty() {
            continue;
        }
        let grid = |i: usize| {
            let mut x = a.iter().flat_map(|e| [e.0[i], e.1[i]]).collect::<Vec<_>>();
            x.sort_by(f64::total_cmp);
            x.dedup_by(|a, b| near(*a, *b));
            x
        };
        let (xs, ys) = (grid(0), grid(1));
        if xs.len().saturating_mul(ys.len()) > 65536 {
            continue;
        }
        let mut cells = Vec::new();
        for x in xs.windows(2) {
            for y in ys.windows(2) {
                if x[1] - x[0] <= 2. * CONTACT_EPS || y[1] - y[0] <= 2. * CONTACT_EPS {
                    valid = false;
                    break;
                }
                let (cx, cy) = ((x[0] + x[1]) / 2., (y[0] + y[1]) / 2.);
                // A cell interior cannot cross a certified cardinal boundary.
                // Even-odd occupancy naturally includes the actual inner rings.
                if a.iter()
                    .filter(|(a, b)| {
                        near(a[0], b[0]) && a[0] > cx && cy > a[1].min(b[1]) && cy < a[1].max(b[1])
                    })
                    .count()
                    % 2
                    == 1
                {
                    let mut cell = [[0.; 2]; 3];
                    cell[axis] = [lo, hi];
                    cell[u] = [x[0], x[1]];
                    cell[v] = [y[0], y[1]];
                    cells.push(cell);
                }
            }
        }
        if !valid || cells.is_empty() {
            continue;
        }
        let d = bounds.map(|x| x[1] - x[0]);
        let bound =
            CONTACT_EPS * 2. * (d[0] * d[1] + d[0] * d[2] + d[1] * d[2]) * cells.len() as f64;
        if (cells.iter().map(box_vol).sum::<f64>() - volume).abs() <= bound {
            return Ok(cells);
        }
    }
    Err(unsupported())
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
    let group_map = groups
        .iter()
        .map(|g| (g.uuid.as_str(), g))
        .collect::<BTreeMap<_, _>>();
    if body_map.len() != bodies.len() || group_map.len() != groups.len() {
        return Err(Ifc4Error::Invalid(
            "duplicate native body or logical product identity",
        ));
    }
    let groups = group_map;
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
        let mut h = Vec::new();
        let mut net_material_volume_m3 = 0.;
        for id in &host.body_ids {
            let native = body_map
                .get(id)
                .ok_or(Ifc4Error::Invalid("actual wall host part missing"))?;
            let volume = tomo_nurbs::brep::v2::measure::measure_with_tolerance(native, CONTACT_EPS)
                .map_err(|_| {
                    Ifc4Error::Unsupported("actual native wall material volume unverified")
                })?
                .volume;
            if !volume.is_finite() || volume <= 0. {
                return Err(Ifc4Error::Invalid(
                    "actual native wall material volume invalid",
                ));
            }
            net_material_volume_m3 += volume;
            match native_box(id) {
                Ok(b) => h.push(b),
                Err(Ifc4Error::Invalid(reason)) => return Err(Ifc4Error::Invalid(reason)),
                Err(_) => h.extend(world_wall_cells(
                    body_map
                        .get(id)
                        .ok_or(Ifc4Error::Invalid("actual wall host part missing"))?,
                    factors
                        .get(id)
                        .ok_or(Ifc4Error::Invalid("actual wall host factors missing"))?,
                )?),
            }
        }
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
                if f.body_ids.is_empty() {
                    return Err(Ifc4Error::Invalid("actual logical filling group is empty"));
                }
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
        if !net_material_volume_m3.is_finite()
            || (net_material_volume_m3 - h.iter().map(box_vol).sum::<f64>()).abs() > volume_bound
        {
            return Err(Ifc4Error::Invalid(
                "actual native material volume differs from occupied host cells",
            ));
        }
        result.push(LogicalNetOpeningProof {
            host_product_uuid: uuid.into(),
            actual_host_parts: host.body_ids.len(),
            actual_host_material_cells: h.len(),
            actual_cutters: os.len(),
            net_material_volume_m3,
            net_material_bbox_m: [gross.map(|a| a[0]), gross.map(|a| a[1])],
            raw_pair_overlap_m3: overlap,
            raw_gross_partition_residual_m3: residual,
            evaluation_tolerance_m: CONTACT_EPS,
        });
    }
    Ok(result)
}

#[cfg(test)]
#[path = "logical_assembly_tests.rs"]
mod assembly_tests;
