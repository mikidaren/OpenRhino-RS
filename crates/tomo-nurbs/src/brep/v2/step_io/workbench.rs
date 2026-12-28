//! Multi-product AP214/AP242 exchange, using each existing certified B-Rep
//! representation unchanged. Native standalone geometry is a bounded wireframe
//! or point representation. Product and layer/group metadata are STEP entities,
//! not a checkpoint or hidden substitute for the geometry.
use super::*;
use crate::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    session_document::*,
};

const WIRE: &str = "GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION";
const UNIT_PROPERTY: &str = "Document length unit";
fn string(s: &str) -> R<String> {
    if s.is_empty() {
        Ok("''".into())
    } else {
        label(s)
    }
}
fn values(values: &[Val], sep: &str) -> R<String> {
    Ok(values.iter().map(render).collect::<R<Vec<_>>>()?.join(sep))
}
fn render(v: &Val) -> R<String> {
    Ok(match v {
        Val::Str(s) => string(s)?,
        Val::Ref(id) => format!("#{id}"),
        Val::Atom(a) => a.clone(),
        Val::Call(k, args) => format!("{k}({})", values(args, ",")?),
        Val::List(items) => format!(
            "({})",
            values(
                items,
                if items.iter().all(|v| matches!(v, Val::Call(..))) {
                    ""
                } else {
                    ","
                }
            )?
        ),
    })
}
fn remap(v: &mut Val, ids: &BTreeMap<u64, u64>) {
    match v {
        Val::Ref(id) => *id = ids[id],
        Val::List(a) | Val::Call(_, a) => {
            for x in a {
                remap(x, ids)
            }
        }
        _ => {}
    }
}
fn refs_of(v: &Val, refs: &mut Vec<u64>) {
    match v {
        Val::Ref(id) => refs.push(*id),
        Val::Call(_, children) | Val::List(children) => {
            for c in children {
                refs_of(c, refs)
            }
        }
        _ => {}
    }
}
fn closure(d: &Data, root: u64) -> R<BTreeSet<u64>> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        if seen.insert(id) {
            refs_of(d.get(id)?, &mut todo);
        }
    }
    Ok(seen)
}
fn native_item(v: &Val) -> bool {
    [
        "MANIFOLD_SOLID_BREP",
        "BREP_WITH_VOIDS",
        "SHELL_BASED_SURFACE_MODEL",
        "GEOMETRIC_CURVE_SET",
        "GEOMETRIC_SET",
    ]
    .iter()
    .any(|k| v.is(k))
}
fn product_scope(d: &Data, sdr: u64) -> R<BTreeSet<u64>> {
    let mut scope = closure(d, sdr)?;
    if !scope.iter().any(|id| native_item(&d.0[id])) {
        // AP214 identity wrappers sometimes link their B-Rep through an
        // inverse SHAPE_REPRESENTATION_RELATIONSHIP rather than MAPPED_ITEM.
        for (&id, v) in &d.0 {
            if v.is("SHAPE_REPRESENTATION_RELATIONSHIP") {
                let rel = v.args("SHAPE_REPRESENTATION_RELATIONSHIP", 4)?;
                if scope.contains(&rel[2].id()?) {
                    scope.extend(closure(d, id)?);
                }
            }
        }
    }
    Ok(scope)
}
fn format_file(d: &Data, schema: StepSchema) -> R<String> {
    use std::fmt::Write;
    let mut s=format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Exact document geometry'),'2;1');\nFILE_NAME('document.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n",schema.name());
    for (id, v) in &d.0 {
        writeln!(s, "#{id}={};", render(v)?).map_err(|_| err("cannot write STEP document"))?;
    }
    s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(s)
}
fn alloc(d: &mut Data, v: Val) -> u64 {
    let id = d.0.last_key_value().map_or(1, |(n, _)| n + 1);
    d.0.insert(id, v);
    id
}
fn call(name: &str, args: Vec<Val>) -> Val {
    Val::Call(name.into(), args)
}
fn st(s: impl Into<String>) -> Val {
    Val::Str(s.into())
}
fn r(id: u64) -> Val {
    Val::Ref(id)
}
fn list(ids: impl IntoIterator<Item = u64>) -> Val {
    Val::List(ids.into_iter().map(r).collect())
}

#[derive(Clone, Copy)]
struct Product {
    pd: u64,
    product: u64,
    rep: u64,
    item: u64,
}
fn product(d: &Data, sdr: u64) -> R<Product> {
    let a = d.args(sdr, "SHAPE_DEFINITION_REPRESENTATION", 2)?;
    let rep = a[1].id()?;
    let pds = d.args(a[0].id()?, "PRODUCT_DEFINITION_SHAPE", 3)?;
    let pd = pds[2].id()?;
    let formation = d.args(pd, "PRODUCT_DEFINITION", 4)?[2].id()?;
    let f = d.get(formation)?;
    let p = match f {
        Val::Call(k, a)
            if matches!(
                k.as_str(),
                "PRODUCT_DEFINITION_FORMATION"
                    | "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE"
            ) && a.len() >= 3 =>
        {
            a[2].id()?
        }
        _ => return Err(err("invalid STEP product formation")),
    };
    d.args(p, "PRODUCT", 4)?;
    let reachable = product_scope(d, sdr)?;
    let items: Vec<_> = reachable
        .into_iter()
        .filter(|id| native_item(&d.0[id]))
        .collect();
    check(
        items.len() == 1,
        "STEP product must own one native geometric item",
    )?;
    Ok(Product {
        pd,
        product: p,
        rep,
        item: items[0],
    })
}
fn append(d: &mut Data, mut part: Data) -> R<Product> {
    let sdr = part.unique("SHAPE_DEFINITION_REPRESENTATION")?;
    let base = d.0.last_key_value().map_or(0, |(n, _)| *n);
    let ids: BTreeMap<_, _> = part
        .0
        .keys()
        .enumerate()
        .map(|(i, n)| (*n, base + i as u64 + 1))
        .collect();
    for (old, mut v) in std::mem::take(&mut part.0) {
        remap(&mut v, &ids);
        d.0.insert(ids[&old], v);
    }
    product(d, ids[&sdr])
}

fn unit_name(unit: u32) -> Option<&'static str> {
    Some(match unit {
        1 => "micrometre",
        2 => "millimetre",
        3 => "centimetre",
        4 => "metre",
        5 => "kilometre",
        8 => "inch",
        9 => "foot",
        _ => return None,
    })
}
fn unit_from_name(s: &str) -> Option<u32> {
    [1, 2, 3, 4, 5, 8, 9]
        .into_iter()
        .find(|id| unit_name(*id) == Some(s))
}
fn add_unit_property(d: &mut Data, pd: u64, unit: u32) -> R<()> {
    let unit = unit_name(unit).ok_or_else(|| err("unknown document unit"))?;
    let property = alloc(
        d,
        call(
            "PROPERTY_DEFINITION",
            vec![st(UNIT_PROPERTY), st(""), r(pd)],
        ),
    );
    let item = alloc(
        d,
        call(
            "DESCRIPTIVE_REPRESENTATION_ITEM",
            vec![st("Unit"), st(unit)],
        ),
    );
    let context = alloc(
        d,
        call(
            "REPRESENTATION_CONTEXT",
            vec![st("Document"), st("Metadata")],
        ),
    );
    let rep = alloc(
        d,
        call(
            "REPRESENTATION",
            vec![st(UNIT_PROPERTY), list([item]), r(context)],
        ),
    );
    alloc(
        d,
        call(
            "PROPERTY_DEFINITION_REPRESENTATION",
            vec![r(property), r(rep)],
        ),
    );
    Ok(())
}
fn declared_unit(d: &Data) -> R<Option<u32>> {
    let mut result = None;
    for v in
        d.0.values()
            .filter(|v| v.is("PROPERTY_DEFINITION_REPRESENTATION"))
    {
        let a = v.args("PROPERTY_DEFINITION_REPRESENTATION", 2)?;
        let p = d.get(a[0].id()?)?;
        if !p.is("PROPERTY_DEFINITION") {
            continue;
        }
        if p.args("PROPERTY_DEFINITION", 3)?[0].string()? != UNIT_PROPERTY {
            continue;
        }
        let rep = d.args(a[1].id()?, "REPRESENTATION", 3)?;
        let items = rep[1].refs()?;
        check(items.len() == 1, "invalid document unit property")?;
        let item = d.args(items[0], "DESCRIPTIVE_REPRESENTATION_ITEM", 2)?;
        let unit =
            unit_from_name(item[1].string()?).ok_or_else(|| err("unknown document length unit"))?;
        check(
            result.is_none_or(|old| old == unit),
            "ambiguous document length unit",
        )?;
        result = Some(unit);
    }
    Ok(result)
}

pub(super) fn wire_part(entity: &KernelEntityV2, schema: StepSchema) -> R<Data> {
    let mut w = Writer {
        entities: vec![],
        affine_mm: false,
        integer_portal: false,
    };
    let item = match entity {
        KernelEntityV2::Point { point, .. } => w.triple("CARTESIAN_POINT", *point)?,
        KernelEntityV2::Curve { curve, .. } => match curve {
            Curve3D::Line { start, end } => {
                let a = w.triple("CARTESIAN_POINT", *start)?;
                let b = w.triple("CARTESIAN_POINT", *end)?;
                w.put(format!("POLYLINE('',(#{a},#{b}))"))
            }
            Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
                let ax = w.axis(*frame)?;
                let circ = w.put(format!("CIRCLE('',#{ax},{})", real(*radius)));
                if let Curve3D::Arc { angles, .. } = curve {
                    w.put(format!("TRIMMED_CURVE('',#{circ},(PARAMETER_VALUE({})),(PARAMETER_VALUE({})),.T.,.PARAMETER.)",real(angles.min),real(angles.max)))
                } else {
                    circ
                }
            }
            Curve3D::Ellipse {
                frame,
                radius_x,
                radius_y,
            } => {
                let ax = w.axis(*frame)?;
                w.put(format!(
                    "ELLIPSE('',#{ax},{},{})",
                    real(*radius_x),
                    real(*radius_y)
                ))
            }
            Curve3D::NurbsCurve { curve } => curves::write_curve_mode(&mut w, curve, false, true)?,
        },
        _ => return Err(err("expected standalone native geometry")),
    };
    let name = label(&entity.id().0)?;
    let set = w.put(format!(
        "{}({name},(#{item}))",
        if matches!(entity, KernelEntityV2::Point { .. }) {
            "GEOMETRIC_SET"
        } else {
            "GEOMETRIC_CURVE_SET"
        }
    ));
    let mu = w.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))");
    let rad = w.put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let ster = w.put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let tol = w.put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-12),#{mu},'distance_accuracy_value','')"
    ));
    let context=w.put(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{tol}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mu},#{rad},#{ster}))REPRESENTATION_CONTEXT('','3D'))"));
    let rep = w.put(format!("{WIRE}('',(#{set}),#{context})"));
    let app = w.put("APPLICATION_CONTEXT('mechanical design')");
    let (year, protocol) = match schema {
        StepSchema::Ap214 => (2000, "automotive_design"),
        StepSchema::Ap242 => (2014, "ap242_managed_model_based_3d_engineering"),
    };
    w.put(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','{protocol}',{year},#{app})"
    ));
    let pc = w.put(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let p = w.put(format!("PRODUCT({name},{name},'',(#{pc}))"));
    let f = w.put(format!("PRODUCT_DEFINITION_FORMATION('1','',#{p})"));
    let pdc = w.put(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let pd = w.put(format!("PRODUCT_DEFINITION('design','',#{f},#{pdc})"));
    let pds = w.put(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    w.put(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    let mut raw=format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('Exact curve geometry'),'2;1');\nFILE_NAME('part.step','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('{}'));\nENDSEC;\nDATA;\n",schema.name());
    for (i, s) in w.entities.iter().enumerate() {
        raw.push_str(&format!("#{}={s};\n", i + 1));
    }
    raw.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    parse(&raw)
}

fn read_circle(d: &Data, id: u64, scale: f64) -> R<(Plane, f64)> {
    let a = d.args(id, "CIRCLE", 3)?;
    Ok((d.frame(a[1].id()?, scale)?, a[2].real()? * scale))
}
fn read_wire(d: &Data, p: Product) -> R<KernelEntityV2> {
    let a = d.args(p.rep, WIRE, 3)?;
    let scale = d.scale(a[2].id()?)?;
    check(
        a[1].refs()? == [p.item],
        "wireframe product item ownership differs",
    )?;
    let set = d.get(p.item)?;
    let args = match set {
        Val::Call(_, a) if a.len() == 2 => a,
        _ => return Err(err("invalid geometric curve set")),
    };
    let id = EntityIdV2(name(&args[0], p.item)?);
    let refs = args[1].refs()?;
    check(
        refs.len() == 1,
        "one bounded wireframe item required per product",
    )?;
    let item = refs[0];
    let v = d.get(item)?;
    if v.is("CARTESIAN_POINT") {
        return Ok(KernelEntityV2::Point {
            id,
            point: d.triple(item, "CARTESIAN_POINT")? * scale,
        });
    }
    let curve = if v.is("POLYLINE") {
        let a = v.args("POLYLINE", 2)?;
        let pts = a[1].refs()?;
        if pts.len() == 2 {
            Curve3D::Line {
                start: d.triple(pts[0], "CARTESIAN_POINT")? * scale,
                end: d.triple(pts[1], "CARTESIAN_POINT")? * scale,
            }
        } else {
            let points = pts
                .into_iter()
                .map(|p| Ok(d.triple(p, "CARTESIAN_POINT")? * scale))
                .collect::<R<Vec<_>>>()?;
            check(points.len() >= 2, "invalid polyline")?;
            let closed = points.first() == points.last();
            Curve3D::NurbsCurve {
                curve: crate::NurbsCurve::from_polyline(
                    if closed {
                        &points[..points.len() - 1]
                    } else {
                        &points
                    },
                    closed,
                ),
            }
        }
    } else if v.is("CIRCLE") {
        let (frame, radius) = read_circle(d, item, scale)?;
        Curve3D::Circle { frame, radius }
    } else if v.is("ELLIPSE") {
        let a = v.args("ELLIPSE", 4)?;
        Curve3D::Ellipse {
            frame: d.frame(a[1].id()?, scale)?,
            radius_x: a[2].real()? * scale,
            radius_y: a[3].real()? * scale,
        }
    } else if v.is("TRIMMED_CURVE") {
        let a = v.args("TRIMMED_CURVE", 6)?;
        check(
            a[5].atom()? == ".PARAMETER." && a[4].atom()? == ".T.",
            "requires forward parameter trims",
        )?;
        let param = |i: usize| -> R<f64> {
            let a = a[i].list()?;
            check(a.len() == 1, "one parameter trim required")?;
            Ok(a[0].args("PARAMETER_VALUE", 1)?[0].real()?)
        };
        let (frame, radius) = read_circle(d, a[1].id()?, scale)?;
        Curve3D::Arc {
            frame,
            radius,
            angles: ParameterRange {
                min: param(2)?,
                max: param(3)?,
            },
        }
    } else {
        Curve3D::NurbsCurve {
            curve: curves::spline_curve_xyz_mode(d, item, scale, false, true, |p| {
                Ok(d.triple(p, "CARTESIAN_POINT")? * scale)
            })?,
        }
    };
    Ok(KernelEntityV2::Curve { id, curve })
}

pub(super) fn new_id(used: &mut BTreeSet<String>, next: &mut u64, preferred: Option<&str>) -> DocumentIdV2 {
    if let Some(id) = preferred {
        let id = DocumentIdV2(id.into());
        if id.0.len() == 36
            && id.0 != "00000000-0000-0000-0000-000000000000"
            && id.0.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
            })
            && used.insert(id.0.clone())
        {
            return id;
        }
    }
    loop {
        let id = format!("ffffffff-ffff-4fff-8fff-{:012x}", *next);
        *next += 1;
        if used.insert(id.clone()) {
            return DocumentIdV2(id);
        }
    }
}
fn make_layer(id: DocumentIdV2, name: String) -> DocumentLayerV2 {
    DocumentLayerV2 {
        id,
        name,
        parent: None,
        material: None,
        color: [160, 160, 160, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.,
        visible: true,
        locked: false,
        expanded: true,
    }
}
fn layer_description(layer: &DocumentLayerV2) -> String {
    format!("Layer {}; parent {}; visible {}; locked {}; expanded {}; color {} {} {} {}; plot {} {} {} {}; weight {}",
        layer.id.0,layer.parent.as_ref().map_or("-",|id|id.0.as_str()),layer.visible,layer.locked,layer.expanded,
        layer.color[0],layer.color[1],layer.color[2],layer.color[3],
        layer.plot_color[0],layer.plot_color[1],layer.plot_color[2],layer.plot_color[3],layer.plot_weight_mm)
}
fn mode_name(mode: DocumentObjectModeV2) -> &'static str {
    match mode {
        DocumentObjectModeV2::Normal => "normal",
        DocumentObjectModeV2::Hidden => "hidden",
        DocumentObjectModeV2::Locked => "locked",
        _ => "definition",
    }
}
fn read_mode(desc: &str) -> DocumentObjectModeV2 {
    match desc {
        "Object mode hidden" => DocumentObjectModeV2::Hidden,
        "Object mode locked" => DocumentObjectModeV2::Locked,
        _ => DocumentObjectModeV2::Normal,
    }
}

pub fn write_workbench_step(session: &KernelSessionV2, schema: StepSchema) -> R<Vec<u8>> {
    let graph = session.document_graph();
    // An independent product is not a STEP assembly occurrence. Do not
    // misrepresent native linked definitions as flattened independent objects.
    if graph.is_some_and(|g| !g.instances.is_empty()) {
        return Err(err("STEP linked Block assemblies are not yet represented; choose Assembly=Geometry for explicitly independent world geometry, or use 3DM to preserve linked assembly identity."));
    }
    let mut d = Data(BTreeMap::new());
    let mut layer_items: BTreeMap<DocumentIdV2, Vec<u64>> = BTreeMap::new();
    let authored: BTreeMap<_, _> = graph
        .into_iter()
        .flat_map(|g| g.objects.iter())
        .filter_map(|o| {
            if let DocumentGeometryV2::SessionEntity { id } = &o.geometry {
                Some((id, o))
            } else {
                None
            }
        })
        .collect();
    let mut layers = graph.map_or_else(Vec::new, |g| g.layers.clone());
    let mut used: BTreeSet<_> = graph
        .into_iter()
        .flat_map(|g| {
            g.layers
                .iter()
                .map(|x| &x.id)
                .chain(g.objects.iter().map(|x| &x.id))
                .chain(g.groups.iter().map(|x| &x.id))
                .chain(g.materials.iter().map(|x| &x.id))
                .chain(g.definitions.iter().map(|x| &x.id))
        })
        .map(|id| id.0.clone())
        .collect();
    let mut next = 1;
    let mut default_layer = layers
        .iter()
        .find(|l| l.name == "Default" && l.parent.is_none())
        .map(|l| l.id.clone());
    let mut products = BTreeMap::new();
    let mut first_pd = None;
    for (id, e) in session.entities() {
        let component = match e {
            KernelEntityV2::Body { body } => parse(&write_step(body, schema)?)?,
            _ => wire_part(e, schema)?,
        };
        let p = append(&mut d, component)?;
        first_pd.get_or_insert(p.pd);
        let (object_id, name, layer, mode) = if let Some(o) = authored.get(id) {
            (o.id.clone(), o.name.as_str(), o.layer.clone(), o.mode)
        } else {
            let layer = default_layer
                .get_or_insert_with(|| {
                    let id = new_id(&mut used, &mut next, None);
                    layers.push(make_layer(id.clone(), "Default".into()));
                    id
                })
                .clone();
            (
                new_id(&mut used, &mut next, None),
                id.0.as_str(),
                layer,
                DocumentObjectModeV2::Normal,
            )
        };
        let Val::Call(_, fields) = d.0.get_mut(&p.product).unwrap() else {
            unreachable!()
        };
        fields[0] = st(&object_id.0);
        fields[1] = st(name);
        fields[2] = st(format!("Object mode {}", mode_name(mode)));
        products.insert(object_id, p.pd);
        layer_items.entry(layer).or_default().push(p.item);
    }
    let pd = first_pd.ok_or_else(|| err("There are no exact objects to export."))?;
    add_unit_property(&mut d, pd, graph.map_or(4, |g| g.unit_system))?;
    for layer in &layers {
        let mut items = layer_items.remove(&layer.id).unwrap_or_default();
        if items.is_empty() {
            // Layer assignments require a nonempty assigned-items set. A
            // descriptive representation item preserves an otherwise empty
            // layer without creating any CAD geometry or a dummy object.
            items.push(alloc(
                &mut d,
                call(
                    "DESCRIPTIVE_REPRESENTATION_ITEM",
                    vec![st("Layer metadata"), st(&layer.name)],
                ),
            ));
        }
        alloc(
            &mut d,
            call(
                "PRESENTATION_LAYER_ASSIGNMENT",
                vec![st(&layer.name), st(layer_description(layer)), list(items)],
            ),
        );
    }
    check(layer_items.is_empty(), "an object has no native layer")?;
    if let Some(g) = graph {
        let groups: BTreeMap<_, _> = g
            .groups
            .iter()
            .map(|group| {
                let id = alloc(
                    &mut d,
                    call("GROUP", vec![st(&group.name), st(&group.id.0)]),
                );
                (&group.id, id)
            })
            .collect();
        for group in &g.groups {
            let items: Vec<_> = group
                .members
                .iter()
                .filter_map(|m| products.get(m).copied().or_else(|| groups.get(m).copied()))
                .collect();
            check(
                items.len() == group.members.len(),
                "STEP group contains an unexported member",
            )?;
            if !items.is_empty() {
                alloc(
                    &mut d,
                    call(
                        "APPLIED_GROUP_ASSIGNMENT",
                        vec![r(groups[&group.id]), list(items)],
                    ),
                );
            }
        }
    }
    let raw = format_file(&d, schema)?;
    // The standard document reader checks each component after renumbering.
    // The existing writer has already certified the unmerged native body.
    let (_, decoded) = read_workbench_step(raw.as_bytes())?;
    check(
        decoded.len() == session.entities().count(),
        "STEP document changed its native object count",
    )?;
    for e in decoded {
        let original = session
            .entity(&e.id())
            .ok_or_else(|| err("STEP document changed a native geometry ID"))?;
        if &e != original {
            let frame_equal = |a: Plane, b: Plane| {
                a.origin == b.origin
                    && a.x_axis.distance(b.x_axis) < 1e-9
                    && a.y_axis.distance(b.y_axis) < 1e-9
                    && a.normal.distance(b.normal) < 1e-9
            };
            let equivalent = match (&e, original) {
                (
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Circle {
                                frame: a,
                                radius: r1,
                            },
                        ..
                    },
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Circle {
                                frame: b,
                                radius: r2,
                            },
                        ..
                    },
                ) => r1 == r2 && frame_equal(*a, *b),
                (
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Arc {
                                frame: a,
                                radius: r1,
                                angles: t1,
                            },
                        ..
                    },
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Arc {
                                frame: b,
                                radius: r2,
                                angles: t2,
                            },
                        ..
                    },
                ) => r1 == r2 && t1 == t2 && frame_equal(*a, *b),
                (
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Ellipse {
                                frame: a,
                                radius_x: x1,
                                radius_y: y1,
                            },
                        ..
                    },
                    KernelEntityV2::Curve {
                        curve:
                            Curve3D::Ellipse {
                                frame: b,
                                radius_x: x2,
                                radius_y: y2,
                            },
                        ..
                    },
                ) => x1 == x2 && y1 == y2 && frame_equal(*a, *b),
                _ => false,
            };
            check(equivalent, "STEP document changed native geometry")?;
        }
    }
    Ok(raw.into_bytes())
}

fn layer_from(
    d: &Data,
    row: u64,
    used: &mut BTreeSet<String>,
    next: &mut u64,
) -> R<DocumentLayerV2> {
    let a = d.args(row, "PRESENTATION_LAYER_ASSIGNMENT", 3)?;
    let desc = a[1].string().unwrap_or("");
    let fields: Vec<_> = desc
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|s| !s.is_empty())
        .collect();
    let preferred = (fields.first() == Some(&"Layer"))
        .then(|| fields.get(1).copied())
        .flatten();
    let mut layer = make_layer(new_id(used, next, preferred), a[0].string()?.to_owned());
    // Our descriptions contain ordinary text metadata; external layer names
    // and assignments work even when their descriptions use other formats.
    if fields.len() == 22
        && fields[0] == "Layer"
        && fields[2] == "parent"
        && fields[4] == "visible"
        && fields[6] == "locked"
        && fields[8] == "expanded"
        && fields[10] == "color"
        && fields[15] == "plot"
        && fields[20] == "weight"
    {
        if fields[3] != "-" {
            layer.parent = Some(DocumentIdV2(fields[3].to_owned()));
        }
        layer.visible = fields[5] != "false";
        layer.locked = fields[7] == "true";
        layer.expanded = fields[9] != "false";
        for i in 0..4 {
            if let Ok(v) = fields[11 + i].parse() {
                layer.color[i] = v;
            }
            if let Ok(v) = fields[16 + i].parse() {
                layer.plot_color[i] = v;
            }
        }
        if let Ok(v) = fields[21].parse::<f64>() {
            if v.is_finite() {
                layer.plot_weight_mm = v;
            }
        }
    }
    Ok(layer)
}
fn preferred_unit(d: &Data) -> R<u32> {
    if let Some(u) = declared_unit(d)? {
        return Ok(u);
    }
    let mut units = BTreeSet::new();
    for v in d.0.values() {
        let Val::Call(k, a) = v else { continue };
        if [
            "ADVANCED_BREP_SHAPE_REPRESENTATION",
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            WIRE,
        ]
        .contains(&k.as_str())
            && a.len() == 3
        {
            if let Ok(scale) = d.scale(a[2].id()?) {
                if let Some(unit) = [1, 2, 3, 4, 5, 8, 9]
                    .into_iter()
                    .find(|u| native_document_unit_factor(*u) == Some(scale))
                {
                    units.insert(unit);
                }
            }
        }
    }
    Ok(if units.len() == 1 {
        *units.iter().next().unwrap()
    } else {
        4
    })
}

pub fn read_workbench_step(bytes: &[u8]) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    let text =
        std::str::from_utf8(bytes).map_err(|_| err("STEP file is not valid Part 21 text"))?;
    let d = parse(text)?;
    let unit = preferred_unit(&d)?;
    let mut graph = DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: unit,
        metres_per_unit: native_document_unit_factor(unit).unwrap(),
        source_omissions: vec![],
        layers: vec![],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    };
    for v in d.0.values() {
        let entries: &[Val] = if let Val::List(parts) = v {
            parts
        } else {
            std::slice::from_ref(v)
        };
        for row in entries {
            if let Val::Call(k, _) = row {
                check(
                    !matches!(
                        k.as_str(),
                        "ASSEMBLY_COMPONENT_USAGE"
                            | "MAKE_FROM_USAGE_OPTION_WITH_REFERENCE_DESIGNATOR"
                            | "MULTI_LEVEL_REFERENCE_DESIGNATOR"
                            | "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
                            | "PROMISSORY_USAGE_OCCURRENCE"
                            | "QUANTIFIED_ASSEMBLY_COMPONENT_USAGE"
                            | "SPECIFIED_HIGHER_USAGE_OCCURRENCE"
                            | "PRODUCT_DEFINITION_OCCURRENCE"
                            | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE"
                            | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE_WITH_LOCAL_REPRESENTATION"
                            | "PRODUCT_DEFINITION_SPECIFIED_OCCURRENCE"
                            | "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
                    ) && (!k.contains("REPRESENTATION_RELATIONSHIP")
                        || k == "SHAPE_REPRESENTATION_RELATIONSHIP"),
                    "STEP assembly occurrences require a native linked-definition importer",
                )?;
            }
        }
    }
    let links: Vec<_> =
        d.0.iter()
            .filter(|(_, v)| v.is("SHAPE_DEFINITION_REPRESENTATION"))
            .map(|(id, _)| *id)
            .collect();
    let mut used = BTreeSet::new();
    let mut next = 1;
    let mut layer_map = BTreeMap::new();
    for (&id, v) in &d.0 {
        if v.is("PRESENTATION_LAYER_ASSIGNMENT") {
            let layer = layer_from(&d, id, &mut used, &mut next)?;
            for item in d.args(id, "PRESENTATION_LAYER_ASSIGNMENT", 3)?[2].refs()? {
                if let Some(old) = layer_map.insert(item, layer.id.clone()) {
                    check(
                        old == layer.id,
                        "one STEP item has multiple object-layer assignments",
                    )?;
                }
            }
            graph.layers.push(layer);
        }
    }
    let mut default_layer = graph
        .layers
        .iter()
        .find(|l| l.name == "Default" && l.parent.is_none())
        .map(|l| l.id.clone());
    if links.is_empty() {
        let body = read_step(text)?;
        let id = body.id.0.clone();
        let body_item =
            d.0.iter()
                .find(|(_, v)| {
                    [
                        "MANIFOLD_SOLID_BREP",
                        "BREP_WITH_VOIDS",
                        "SHELL_BASED_SURFACE_MODEL",
                    ]
                    .iter()
                    .any(|k| v.is(k))
                })
                .map(|(id, _)| *id);
        let layer = body_item
            .and_then(|id| layer_map.get(&id).cloned())
            .unwrap_or_else(|| {
                default_layer
                    .get_or_insert_with(|| new_id(&mut used, &mut next, None))
                    .clone()
            });
        if !graph.layers.iter().any(|l| l.id == layer) {
            graph
                .layers
                .push(make_layer(layer.clone(), "Default".into()));
        }
        graph.objects.push(DocumentObjectV2 {
            id: new_id(&mut used, &mut next, None),
            name: id.clone(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer,
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: EntityIdV2(id) },
        });
        return Ok((graph, vec![KernelEntityV2::Body { body }]));
    }
    // Resolve all independent products. Unowned geometry or a shared body
    // representation is not silently discarded as an independent part.
    let mut products = BTreeMap::<u64, DocumentIdV2>::new();
    let mut entity_ids = BTreeSet::new();
    let mut covered_items = BTreeSet::new();
    let mut entities = Vec::new();
    for sdr in &links {
        let p = product(&d, *sdr)?;
        check(
            covered_items.insert(p.item),
            "shared STEP body representation requires an assembly importer",
        )?;
        let closure = product_scope(&d, *sdr)?;
        let is_wire = d.get(p.rep)?.is(WIRE);
        let e = if is_wire {
            read_wire(&d, p)?
        } else {
            let part = Data(closure.iter().map(|&id| (id, d.0[&id].clone())).collect());
            KernelEntityV2::Body {
                body: if links.len() == 1 {
                    read_step(text)?
                } else {
                    reader::read_step_data(part)?
                },
            }
        };
        let eid = e.id();
        check(
            entity_ids.insert(eid.clone()),
            "STEP products have duplicate native geometry IDs",
        )?;
        let prod = d.args(p.product, "PRODUCT", 4)?;
        let id = new_id(&mut used, &mut next, Some(prod[0].string()?));
        let name = prod[1].string()?.to_owned();
        let layer = match layer_map.get(&p.item).or_else(|| layer_map.get(&p.rep)) {
            Some(id) => id.clone(),
            None => default_layer
                .get_or_insert_with(|| new_id(&mut used, &mut next, None))
                .clone(),
        };
        products.insert(p.pd, id.clone());
        products.insert(p.product, id.clone());
        products.insert(p.item, id.clone());
        products.insert(p.rep, id.clone());
        graph.objects.push(DocumentObjectV2 {
            id,
            name,
            owner: DocumentOwnerV2::Model,
            mode: read_mode(prod[2].string().unwrap_or("")),
            layer,
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: eid },
        });
        entities.push(e);
    }
    if let Some(id) = default_layer {
        if !graph.layers.iter().any(|l| l.id == id) {
            graph.layers.push(make_layer(id, "Default".into()));
        }
    }
    for (&id, v) in &d.0 {
        if native_item(v) {
            check(covered_items.contains(&id), "unowned STEP geometric item")?;
        }
    }
    let mut group_rows = BTreeMap::new();
    for (&id, v) in &d.0 {
        if v.is("GROUP") {
            let a = v.args("GROUP", 2)?;
            group_rows.insert(id, graph.groups.len());
            graph.groups.push(DocumentGroupV2 {
                id: new_id(&mut used, &mut next, a[1].string().ok()),
                name: a[0].string()?.to_owned(),
                members: vec![],
            });
        }
    }
    for v in d.0.values().filter(|v| v.is("APPLIED_GROUP_ASSIGNMENT")) {
        let a = v.args("APPLIED_GROUP_ASSIGNMENT", 2)?;
        let idx = *group_rows
            .get(&a[0].id()?)
            .ok_or_else(|| err("missing STEP group"))?;
        let members = a[1]
            .refs()?
            .into_iter()
            .map(|id| {
                products
                    .get(&id)
                    .cloned()
                    .or_else(|| group_rows.get(&id).map(|i| graph.groups[*i].id.clone()))
                    .ok_or_else(|| err("STEP group member is not an imported object"))
            })
            .collect::<R<Vec<_>>>()?;
        graph.groups[idx].members.extend(members);
    }
    Ok((graph, entities))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        fillet::planar_wall_opening::cut_planar_wall_opening_mm,
        primitives::{create_box, create_cylinder, create_sphere},
        sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    };
    fn uid(n: u32) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0000-4000-8000-{n:012x}"))
    }
    fn body(b: BrepBodyV2) -> KernelEntityV2 {
        KernelEntityV2::Body { body: b }
    }
    fn fixture(unit: u32) -> (KernelSessionV2, DocumentGraphV2, Vec<KernelEntityV2>) {
        let xy = RigidPlacement::try_from(Plane::xy()).unwrap();
        let (s, c) = std::f64::consts::FRAC_PI_6.sin_cos();
        let placed = RigidPlacement::try_from(Plane {
            origin: Vec3::new(0.15, 0.23, 1.),
            x_axis: Vec3::new(c, s, 0.),
            y_axis: Vec3::new(-s, c, 0.),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let rot = create_box(BodyId("rotated-box".into()), placed, 2., 3., 4.).unwrap();
        let outline = [[0., 0.], [7., 1.], [8., 6.], [4., 3.], [2., 9.], [-1., 4.]];
        let outer = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(|(&start, &end)| ProfileSegment::Line { start, end })
            .collect();
        let prism = create_extrude_profile(
            BodyId("oblique-notch".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer,
                holes: vec![],
            },
            Vec3::new(0., 0., 3.),
            1e-9,
        )
        .unwrap();
        let wall = create_box(BodyId("W0".into()), xy, 8., 0.2, 3.6).unwrap();
        let wall = cut_planar_wall_opening_mm(
            &wall,
            &FaceId("f3".into()),
            &FaceId("f2".into()),
            &[[900, 1200], [2400, 1200], [2400, 2700], [900, 2700]],
            LoopId("W0-window".into()),
            1e-9,
        )
        .unwrap()
        .body;
        let cylinder = create_cylinder(BodyId("column".into()), xy, 0.5, 3.).unwrap();
        let sphere = create_sphere(BodyId("sphere".into()), xy, 2.).unwrap();
        let spline = crate::NurbsCurve::new(
            2,
            vec![0., 0., 0., 1., 1., 1.],
            vec![
                crate::ControlPoint::new(Vec3::new(1., 2., 0.), 1.),
                crate::ControlPoint::new(Vec3::new(2., 3., 1.), 0.75),
                crate::ControlPoint::new(Vec3::new(4., 5., 2.), 1.),
            ],
            false,
        )
        .unwrap();
        let closed = crate::NurbsCurve::from_polyline(
            &[
                Vec3::zero(),
                Vec3::new(1., 0., 0.),
                Vec3::new(1., 1., 0.),
                Vec3::new(0., 1., 0.),
            ],
            true,
        );
        let entities = vec![
            body(rot),
            body(prism),
            body(wall),
            body(cylinder),
            body(sphere),
            KernelEntityV2::Curve {
                id: EntityIdV2("rational-spline".into()),
                curve: Curve3D::NurbsCurve { curve: spline },
            },
            KernelEntityV2::Curve {
                id: EntityIdV2("closed-polyline".into()),
                curve: Curve3D::NurbsCurve { curve: closed },
            },
            KernelEntityV2::Curve {
                id: EntityIdV2("line".into()),
                curve: Curve3D::Line {
                    start: Vec3::zero(),
                    end: Vec3::new(3., 4., 0.),
                },
            },
            KernelEntityV2::Curve {
                id: EntityIdV2("circle".into()),
                curve: Curve3D::Circle {
                    frame: Plane::xy(),
                    radius: 2.,
                },
            },
            KernelEntityV2::Curve {
                id: EntityIdV2("arc".into()),
                curve: Curve3D::Arc {
                    frame: Plane::xy(),
                    radius: 2.,
                    angles: ParameterRange { min: 0.1, max: 1.2 },
                },
            },
            KernelEntityV2::Point {
                id: EntityIdV2("datum".into()),
                point: Vec3::new(3., 4., 1.),
            },
        ];
        let l1 = make_layer(uid(1), "建筑".into());
        let mut l2 = make_layer(uid(2), "Facade".into());
        l2.parent = Some(uid(1));
        l2.color = [20, 30, 40, 0];
        l2.locked = true;
        let l3 = make_layer(uid(3), "Empty layer".into());
        let objects: Vec<_> = entities
            .iter()
            .enumerate()
            .map(|(i, e)| DocumentObjectV2 {
                id: uid(100 + i as u32),
                name: format!("构件 {} {}", i, e.id().0),
                owner: DocumentOwnerV2::Model,
                mode: if i == 1 {
                    DocumentObjectModeV2::Hidden
                } else {
                    DocumentObjectModeV2::Normal
                },
                layer: if i % 2 == 0 { uid(1) } else { uid(2) },
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
            })
            .collect();
        let graph = DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: unit,
            metres_per_unit: native_document_unit_factor(unit).unwrap(),
            source_omissions: vec![],
            layers: vec![l1, l2, l3],
            materials: vec![],
            groups: vec![
                DocumentGroupV2 {
                    id: uid(20),
                    name: "Floor 1".into(),
                    members: vec![uid(100), uid(101), uid(102)],
                },
                DocumentGroupV2 {
                    id: uid(21),
                    name: "Building".into(),
                    members: vec![uid(20), uid(103), uid(104)],
                },
            ],
            definitions: vec![],
            objects,
            instances: vec![],
        };
        let mut session = KernelSessionV2::new("step-building").unwrap();
        session
            .execute_at(
                0,
                crate::brep::v2::command::KernelCommandV2::ImportExchangeDocument {
                    graph: graph.clone(),
                    entities: entities.clone(),
                },
            )
            .unwrap();
        (session, graph, entities)
    }

    #[test]
    fn standard_multi_product_roundtrip_all_native_geometry_and_named_groups() {
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            for unit in [2, 3, 4, 8, 9] {
                let (s, original, entities) = fixture(unit);
                let bytes = write_workbench_step(&s, schema).unwrap();
                let raw = std::str::from_utf8(&bytes).unwrap();
                assert_eq!(
                    raw.matches("SHAPE_DEFINITION_REPRESENTATION(").count(),
                    entities.len()
                );
                assert_eq!(raw.matches("PRESENTATION_LAYER_ASSIGNMENT(").count(), 3);
                assert_eq!(raw.matches("APPLIED_GROUP_ASSIGNMENT(").count(), 2);
                assert!(!raw.contains("FACETED_BREP"));
                let (g, rebuilt) = read_workbench_step(&bytes).unwrap();
                assert_eq!(g.layers, original.layers);
                assert_eq!(g.groups, original.groups);
                assert_eq!(g.unit_system, original.unit_system);
                assert_eq!(g.metres_per_unit, original.metres_per_unit);
                for o in &original.objects {
                    assert!(g.objects.contains(o), "missing authored object {o:?}");
                }
                for e in &entities {
                    assert!(rebuilt.contains(e), "missing native entity {}", e.id().0);
                }
                let mut cold = KernelSessionV2::new("cold-step").unwrap();
                cold.execute_at(
                    0,
                    crate::brep::v2::command::KernelCommandV2::ImportExchangeDocument {
                        graph: g,
                        entities: rebuilt,
                    },
                )
                .unwrap();
                assert_eq!(cold.entities().count(), entities.len());
                if unit == 4 && schema == StepSchema::Ap242 {
                    if let Some(dir) = std::env::var_os("TOMO_TEST_STEP_ARTIFACTS") {
                        std::fs::write(
                            std::path::Path::new(&dir).join("pack-b3-building.step"),
                            &bytes,
                        )
                        .unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn legacy_single_body_step_and_standalone_curves_are_native() {
        let (s, _, _) = fixture(4);
        let body = s
            .entity(&EntityIdV2("rotated-box".into()))
            .unwrap()
            .body()
            .unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let legacy = write_step(body, schema).unwrap();
            let (g, entities) = read_workbench_step(legacy.as_bytes()).unwrap();
            assert_eq!(entities, vec![KernelEntityV2::Body { body: body.clone() }]);
            assert_eq!(g.objects[0].name, body.id.0);
        }
    }
    #[test]
    fn external_conversion_based_foot_and_inch_measure_native_metres() {
        for (unit, name, factor) in [(9, "FOOT", "0.3048"), (8, "INCH", "0.0254")] {
            let e = KernelEntityV2::Curve {
                id: EntityIdV2("external-line".into()),
                curve: Curve3D::Line {
                    start: Vec3::zero(),
                    end: Vec3::unit_x(),
                },
            };
            let mut d = wire_part(&e, StepSchema::Ap242).unwrap();
            let mu =
                *d.0.iter()
                    .find(|(_, v)| {
                        v.list()
                            .is_ok_and(|p| p.iter().any(|x| x.is("LENGTH_UNIT")))
                    })
                    .unwrap()
                    .0;
            let m = d.0[&mu].clone();
            let base = alloc(&mut d, m);
            let f = alloc(
                &mut d,
                call(
                    "LENGTH_MEASURE_WITH_UNIT",
                    vec![
                        call("LENGTH_MEASURE", vec![Val::Atom(factor.into())]),
                        r(base),
                    ],
                ),
            );
            d.0.insert(
                mu,
                Val::List(vec![
                    call("CONVERSION_BASED_UNIT", vec![st(name), r(f)]),
                    call("LENGTH_UNIT", vec![]),
                    call("NAMED_UNIT", vec![Val::Atom("*".into())]),
                ]),
            );
            let raw = format_file(&d, StepSchema::Ap242).unwrap();
            let (g, entities) = read_workbench_step(raw.as_bytes()).unwrap();
            assert_eq!(g.unit_system, unit);
            let expected = factor.parse::<f64>().unwrap();
            assert_eq!(
                entities,
                vec![KernelEntityV2::Curve {
                    id: EntityIdV2("external-line".into()),
                    curve: Curve3D::Line {
                        start: Vec3::zero(),
                        end: Vec3::new(expected, 0., 0.)
                    }
                }]
            );
        }
    }
}
