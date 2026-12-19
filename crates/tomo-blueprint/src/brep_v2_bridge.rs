//! Exact, side-effect-free evaluation of a selected solid node; baking is a
//! separate atomic KernelSession command. Body IDs come from the document,
//! not display labels, graph-local node IDs, or random IDs.
use super::Evaluator;
use crate::{BlueprintGraph, NodeInstance, PinType, PinValue};
use std::collections::HashSet;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelReplyV2},
    primitives,
    session::{KernelSessionErrorV2, KernelSessionV2},
    sweep_extrude::{self, PlanarProfile, ProfileSegment},
    validate, BodyId, BrepBodyV2, BrepV2Error, RigidPlacement,
};

#[derive(Debug, thiserror::Error)]
pub enum ExactNodeError {
    #[error("Blueprint node {node}: {message}")]
    Graph { node: String, message: String },
    #[error(transparent)]
    Geometry(#[from] BrepV2Error),
    #[error(transparent)]
    Session(#[from] KernelSessionErrorV2),
}
type Result<T> = std::result::Result<T, ExactNodeError>;

fn bad(node: &str, message: impl Into<String>) -> ExactNodeError {
    ExactNodeError::Graph {
        node: node.into(),
        message: message.into(),
    }
}

fn finite_point(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn number(value: &PinValue) -> Option<f64> {
    match value {
        PinValue::Float(n) if n.is_finite() => Some(*n),
        PinValue::Int(n) if (*n as f64) as i128 == i128::from(*n) => Some(*n as f64),
        _ => None,
    }
}

fn valid(value: &PinValue, ty: PinType) -> bool {
    match ty {
        PinType::Float => number(value).is_some(),
        PinType::Bool => matches!(value, PinValue::Bool(_)),
        PinType::Int => matches!(value, PinValue::Int(_)),
        PinType::Vec3 => matches!(value, PinValue::Vec3(v) if finite_point(*v)),
        _ => false,
    }
}

struct Resolution<'g> {
    engine: Evaluator<'g>,
    visiting: HashSet<String>,
    ambiguous: HashSet<(String, String)>,
}
impl<'g> Resolution<'g> {
    // Populate the genuine evaluator's cache in dependency order. In
    // particular this does not call its host-specific timing instrumentation
    // or any legacy geometry factory. The math implementations are shared.
    fn input(&mut self, n: &NodeInstance, pin: &str, ty: PinType) -> Result<PinValue> {
        if self.ambiguous.contains(&(n.id.clone(), pin.into())) {
            return Err(bad(&n.id, format!("multiple wires supply {pin}")));
        }
        if let Some(&w) = self.engine.incoming.get(&(n.id.clone(), pin.into())) {
            if !self
                .engine
                .cache
                .contains_key(&(w.from_node.clone(), w.from_pin.clone()))
            {
                self.numeric_source(&w.from_node)?;
            }
            if !self
                .engine
                .cache
                .contains_key(&(w.from_node.clone(), w.from_pin.clone()))
            {
                return Err(bad(
                    &n.id,
                    format!("{} has no output {}", w.from_node, w.from_pin),
                ));
            }
        }
        let v = self.engine.resolve_input(n, pin);
        if !valid(&v, ty) {
            return Err(bad(&n.id, format!("invalid {ty:?} input: {pin}")));
        }
        Ok(v)
    }
    fn numeric_source(&mut self, id: &str) -> Result<()> {
        if self.visiting.len() >= 64 || !self.visiting.insert(id.into()) {
            return Err(bad(id, "cyclic or over-depth numeric graph"));
        }
        let n = self
            .engine
            .node_clone(id)
            .ok_or_else(|| bad(id, "missing source"))?;
        let spec = self
            .engine
            .spec_clone(&n.kind)
            .ok_or_else(|| bad(id, "unknown source node kind"))?;
        match n.kind.as_str() {
            "input.float_slider" | "input.int_slider" | "input.bool_toggle" => {
                // Sliders declare value as an output/configuration parameter,
                // not an input. Reject hidden incoming wires on that port.
                if self
                    .engine
                    .incoming
                    .contains_key(&(id.to_owned(), "value".into()))
                {
                    return Err(bad(id, "slider value is not a data input"));
                }
                if let Some(value) = n.params.get("value") {
                    if !valid(value, spec.outputs[0].pin_type) {
                        return Err(bad(id, "invalid slider value"));
                    }
                }
            }
            "input.vec3" | "math.make_vec3" | "math.break_vec3" | "math.add" | "math.sub"
            | "math.mul" | "math.div" | "math.lerp" => {
                for pin in &spec.inputs {
                    self.input(&n, &pin.id, pin.pin_type)?;
                }
            }
            _ => {
                return Err(bad(
                    id,
                    format!("unsupported exact parameter source {}", n.kind),
                ))
            }
        }
        let before = self.engine.diagnostics.len();
        let outputs = self
            .engine
            .compute_math_node(&n)
            .ok_or_else(|| bad(id, "missing numeric evaluator"))?;
        if let Some(d) = self.engine.diagnostics.get(before) {
            return Err(bad(id, &d.message));
        }
        for (port, v) in outputs {
            let ty = spec
                .outputs
                .iter()
                .find(|p| p.id == port)
                .ok_or_else(|| bad(id, "unknown computed port"))?
                .pin_type;
            if !valid(&v, ty) {
                return Err(bad(id, format!("non-finite or invalid result on {port}")));
            }
            self.engine.cache.insert((n.id.clone(), port), v);
        }
        self.visiting.remove(id);
        Ok(())
    }
    fn profile(&mut self, source: &NodeInstance) -> Result<(Vec3, PlanarProfile)> {
        let center = self.point(source, "center")?;
        let outer = match source.kind.as_str() {
            "solid.plane" | "curve.rectangle" => {
                let x = self.dim(source, "width")? / 2.;
                let y = self.dim(source, "depth")? / 2.;
                let points = [[-x, -y], [x, -y], [x, y], [-x, y]];
                (0..4)
                    .map(|i| ProfileSegment::Line {
                        start: points[i],
                        end: points[(i + 1) % 4],
                    })
                    .collect()
            }
            "curve.circle" => vec![ProfileSegment::Arc {
                center: [0., 0.],
                radius: self.dim(source, "radius")?,
                start_angle: 0.,
                sweep_angle: std::f64::consts::TAU,
            }],
            _ => {
                return Err(bad(
                    &source.id,
                    "expected an exact circle or rectangle source",
                ))
            }
        };
        Ok((
            center,
            PlanarProfile {
                frame: Plane::xy(),
                outer,
                holes: vec![],
            },
        ))
    }
    fn extrude(&mut self, n: &NodeInstance, body_id: BodyId) -> Result<BrepBodyV2> {
        let key = (n.id.clone(), "curve".into());
        if self.ambiguous.contains(&key) {
            return Err(bad(&n.id, "multiple wires on profile"));
        }
        let w = self.engine.incoming.get(&key).copied().ok_or_else(|| {
            bad(
                &n.id,
                "missing exact profile wire; sampled or untyped profiles are not promoted",
            )
        })?;
        if w.from_pin != "curve" {
            return Err(bad(&n.id, "not a curve output"));
        }
        let source = self
            .engine
            .node_clone(&w.from_node)
            .ok_or_else(|| bad(&n.id, "unknown profile source"))?;
        if !matches!(source.kind.as_str(), "curve.rectangle" | "curve.circle") {
            return Err(bad(
                &n.id,
                "only exact rectangle and circle source profiles are supported",
            ));
        }
        if self.input(n, "cap", PinType::Bool)?.as_bool() != Some(true) {
            return Err(BrepV2Error::UnsupportedGeometry {
                operation: "blueprint_extrude",
                reason: "open extrusions are not certified".into(),
            }
            .into());
        }
        let direction = self.point(n, "direction")?;
        let (center, profile) = self.profile(&source)?;
        let mut body = sweep_extrude::create_extrude_profile(body_id, &profile, direction, 1e-9)?;
        body.placement = translation(center)?;
        validate::validate(&body, 1e-9)?;
        Ok(body)
    }
    fn dim(&mut self, node: &NodeInstance, pin: &str) -> Result<f64> {
        number(&self.input(node, pin, PinType::Float)?)
            .filter(|v| *v > 0.0)
            .ok_or_else(|| bad(&node.id, format!("{pin} must be positive")))
    }
    fn point(&mut self, node: &NodeInstance, pin: &str) -> Result<Vec3> {
        self.input(node, pin, PinType::Vec3)?
            .as_vec3()
            .ok_or_else(|| bad(&node.id, pin))
    }
}

fn translation(origin: Vec3) -> Result<RigidPlacement> {
    RigidPlacement::try_from(Plane {
        origin,
        ..Plane::xy()
    })
    .map_err(|e| BrepV2Error::from(e).into())
}

/// Evaluate one selected primitive. Only dependencies of its geometric inputs
/// are evaluated. Segment counts are display hints, never modelling inputs.
/// Unknown geometry or upstream evaluators fail explicitly.
pub fn evaluate_exact_node(
    graph: &BlueprintGraph,
    node_id: &str,
    body_id: BodyId,
) -> Result<BrepBodyV2> {
    let mut ids = HashSet::new();
    if let Some(n) = graph.nodes.iter().find(|n| !ids.insert(&n.id)) {
        return Err(bad(&n.id, "duplicate node id"));
    }
    let mut once = HashSet::new();
    let mut ambiguous = HashSet::new();
    for w in &graph.wires {
        let key = (w.to_node.clone(), w.to_pin.clone());
        if !once.insert(key.clone()) {
            ambiguous.insert(key);
        }
    }
    let mut r = Resolution {
        ambiguous,
        engine: Evaluator::new(graph),
        visiting: HashSet::new(),
    };
    let node = r
        .engine
        .node_clone(node_id)
        .ok_or_else(|| bad(node_id, "missing solid node"))?;
    let n = &node;
    let body = match n.kind.as_str() {
        "solid.extrude" => r.extrude(n, body_id)?,
        "solid.plane" => {
            let (center, profile) = r.profile(n)?;
            let mut body = sweep_extrude::create_planar_srf(body_id, &profile, 1e-9)?;
            body.placement = translation(center)?;
            validate::validate(&body, 1e-9)?;
            body
        }
        "solid.box" => {
            let (w, d, h) = (r.dim(n, "width")?, r.dim(n, "depth")?, r.dim(n, "height")?);
            let center = r.point(n, "center")?;
            let half = Vec3::new(w * 0.5, d * 0.5, h * 0.5);
            let corner = center - half;
            // The canonical box starts at a corner. Do not silently discard
            // its half extent when subtracting from a large survey coordinate.
            for (c, x, h) in [
                (center.x, corner.x, half.x),
                (center.y, corner.y, half.y),
                (center.z, corner.z, half.z),
            ] {
                if !x.is_finite() || ((c - x) - h).abs() > (1e-9 * h).min(1e-9) {
                    return Err(bad(node_id, "box center/corner conversion loses precision"));
                }
            }
            primitives::create_box(body_id, translation(corner)?, w, d, h)?
        }
        "solid.cylinder" | "solid.cone" => {
            let p = translation(r.point(n, "base")?)?;
            let (rad, h) = (r.dim(n, "radius")?, r.dim(n, "height")?);
            if n.kind == "solid.cylinder" {
                primitives::create_cylinder(body_id, p, rad, h)?
            } else {
                primitives::create_cone(body_id, p, rad, h)?
            }
        }
        "solid.sphere" => primitives::create_sphere(
            body_id,
            translation(r.point(n, "center")?)?,
            r.dim(n, "radius")?,
        )?,
        "solid.torus" => primitives::create_torus(
            body_id,
            translation(r.point(n, "center")?)?,
            r.dim(n, "major_radius")?,
            r.dim(n, "minor_radius")?,
        )?,
        other => {
            return Err(bad(
                node_id,
                format!("unsupported exact solid node {other}"),
            ))
        }
    };
    Ok(body)
}

/// Bake only on a matching document revision. Duplicate IDs, invalid geometry
/// and stale edits must leave the document/history unchanged. The resulting
/// session owns all persistent topology; there is no Blueprint geometry store.
pub fn bake_exact_node(
    graph: &BlueprintGraph,
    node_id: &str,
    body_id: BodyId,
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<KernelReplyV2> {
    let body = evaluate_exact_node(graph, node_id, body_id)?;
    let archive = serde_json::to_string(&body).map_err(BrepV2Error::from)?;
    Ok(session.execute_at(expected_revision, KernelCommandV2::ImportBrep { archive })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Wire;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelOutputV2, KernelStepSchemaV2},
        measure::measure,
        step_io::read_step,
        Surface3D,
    };
    fn node(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
        NodeInstance {
            id: id.into(),
            kind: kind.into(),
            position: [0., 0.],
            params: p.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
            label: None,
        }
    }
    fn wire(a: &str, out: &str, b: &str, pin: &str) -> Wire {
        Wire {
            id: format!("{a}.{out}/{b}.{pin}"),
            from_node: a.into(),
            from_pin: out.into(),
            to_node: b.into(),
            to_pin: pin.into(),
        }
    }
    fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1".into(),
            name: "Exact Blueprint".into(),
            description: String::new(),
            nodes,
            wires,
        }
    }
    fn id(s: &str) -> BodyId {
        BodyId(s.into())
    }

    #[test]
    fn exact_wired_box_bakes_once_roundtrips_step_undo_redo() {
        let g = graph(
            vec![
                node("a", "input.float_slider", &[("value", PinValue::Float(6.))]),
                node("b", "math.add", &[("b", PinValue::Int(2))]),
                node("d", "input.vec3", &[("y", PinValue::Float(5.))]),
                node(
                    "s",
                    "solid.box",
                    &[
                        ("width", PinValue::Float(99.)),
                        ("depth", PinValue::Float(3.)),
                    ],
                ),
            ],
            vec![
                wire("a", "value", "b", "a"),
                wire("b", "result", "s", "width"),
                wire("d", "vec", "s", "center"),
            ],
        );
        let key = EntityIdV2("baked:1".into());
        let mut s = KernelSessionV2::new("scene").unwrap();
        let body = evaluate_exact_node(&g, "s", id(&key.0)).unwrap();
        let props = measure(&body).unwrap();
        assert_eq!(props.volume, 48.);
        assert_eq!(props.centroid, Vec3::new(0., 5., 0.));
        assert_eq!(s.entities().count(), 0);
        let receipt = bake_exact_node(&g, "s", id(&key.0), &mut s, 0).unwrap();
        assert_eq!((receipt.base_revision, receipt.revision), (0, 1));
        assert_eq!(s.history_depths(), (1, 0));
        assert_eq!(s.body(&key).unwrap(), &body);
        assert!(bake_exact_node(&g, "s", id(&key.0), &mut s, 1).is_err()); // cannot overwrite
        assert!(bake_exact_node(&g, "s", id("new"), &mut s, 0).is_err()); // stale
        assert_eq!(
            (s.revision(), s.entities().count(), s.history_depths()),
            (1, 1, (1, 0))
        );
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let out = s
                .execute(KernelCommandV2::ExportStep {
                    entity: key.clone(),
                    schema,
                })
                .unwrap()
                .output;
            let KernelOutputV2::Step { text } = out else {
                panic!("no STEP")
            };
            assert!(text.contains("ADVANCED_FACE"));
            assert!(!text.contains("FACETED_BREP"));
            assert_eq!(measure(&read_step(&text).unwrap()).unwrap().volume, 48.);
        }
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.entity(&key).is_none());
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.body(&key).unwrap(), &body);
    }

    #[test]
    fn exact_native_primitive_surfaces_and_segment_independence() {
        for kind in [
            "solid.cylinder",
            "solid.cone",
            "solid.sphere",
            "solid.torus",
        ] {
            let mut g = graph(vec![node("s", kind, &[])], vec![]);
            let body = evaluate_exact_node(&g, "s", id("round")).unwrap();
            assert!(body.faces.iter().any(|f| matches!(
                (&f.surface, kind),
                (Surface3D::Cylinder { .. }, "solid.cylinder")
                    | (Surface3D::Cone { .. }, "solid.cone")
                    | (Surface3D::Sphere { .. }, "solid.sphere")
                    | (Surface3D::Torus { .. }, "solid.torus")
            )));
            for k in ["segments", "u_segments", "v_segments"] {
                g.nodes[0].params.insert(k.into(), PinValue::Int(3));
            }
            assert_eq!(body, evaluate_exact_node(&g, "s", id("round")).unwrap());
            let mut session = KernelSessionV2::new("rounds").unwrap();
            bake_exact_node(&g, "s", id("round"), &mut session, 0).unwrap();
            let entity = EntityIdV2("round".into());
            assert_eq!(session.body(&entity).unwrap(), &body);
            for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
                let KernelOutputV2::Step { text } = session
                    .execute(KernelCommandV2::ExportStep {
                        entity: entity.clone(),
                        schema,
                    })
                    .unwrap()
                    .output
                else {
                    panic!("expected STEP from {kind}")
                };
                assert_eq!(read_step(&text).unwrap(), body, "{kind}");
            }
        }
    }

    #[test]
    fn exact_profile_extrusion_keeps_the_authored_source_and_validates_closed_geometry() {
        for (kind, volume) in [
            ("curve.rectangle", 30.),
            ("curve.circle", 12. * std::f64::consts::PI),
        ] {
            let center = Vec3::new(3., -5., 8.);
            let mut g = graph(
                vec![
                    node(
                        "profile",
                        kind,
                        &[
                            ("center", PinValue::Vec3(center)),
                            ("width", PinValue::Float(2.)),
                            ("depth", PinValue::Float(5.)),
                            ("radius", PinValue::Float(2.)),
                            ("segments", PinValue::Int(3)),
                        ],
                    ),
                    node(
                        "ex",
                        "solid.extrude",
                        &[("direction", PinValue::Vec3(Vec3::new(0., 0., -3.)))],
                    ),
                ],
                vec![wire("profile", "curve", "ex", "curve")],
            );
            let mut session = KernelSessionV2::new("extrude").unwrap();
            let body = evaluate_exact_node(&g, "ex", id("out")).unwrap();
            let mass = measure(&body).unwrap();
            assert!((mass.volume - volume).abs() < 1e-10);
            assert!((mass.centroid - Vec3::new(3., -5., 6.5)).length() < 1e-10);
            bake_exact_node(&g, "ex", id("out"), &mut session, 0).unwrap();
            if kind == "curve.circle" {
                assert!(body.edges.iter().any(|e| matches!(
                    e.curve,
                    tomo_nurbs::brep::v2::Curve3D::Arc { .. }
                        | tomo_nurbs::brep::v2::Curve3D::Circle { .. }
                )));
            }
            g.nodes[1]
                .params
                .insert("cap".into(), PinValue::Bool(false));
            assert!(bake_exact_node(&g, "ex", id("second"), &mut session, 1).is_err());
            assert_eq!(session.history_depths(), (1, 0));
        }
        let g = graph(vec![node("face", "solid.plane", &[])], vec![]);
        let body = evaluate_exact_node(&g, "face", id("open")).unwrap();
        assert_eq!(body.faces.len(), 1);
        assert_eq!(body.shells[0].kind, tomo_nurbs::brep::v2::ShellKind::Open);
    }

    #[test]
    fn invalid_parameters_and_upstream_graph_never_bake_a_substitute() {
        let mut s = KernelSessionV2::new("scene").unwrap();
        let solid = || node("s", "solid.box", &[]);
        for g in [
            graph(
                vec![node("s", "solid.box", &[("width", PinValue::Float(-1.))])],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("height", PinValue::Float(f64::NAN))],
                )],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("width", PinValue::Int(9_007_199_254_740_993))],
                )],
                vec![],
            ),
            graph(
                vec![node(
                    "s",
                    "solid.box",
                    &[("center", PinValue::Vec3(Vec3::new(1e22, 0., 0.)))],
                )],
                vec![],
            ),
            graph(vec![solid(), solid()], vec![]),
            graph(vec![solid()], vec![wire("missing", "foo", "s", "width")]),
            graph(
                vec![solid(), node("a", "math.mul", &[])],
                vec![
                    wire("a", "result", "a", "a"),
                    wire("a", "result", "s", "width"),
                ],
            ),
            graph(
                vec![solid(), node("a", "math.add", &[])],
                vec![wire("a", "typo", "s", "width")],
            ),
            graph(
                vec![
                    solid(),
                    node(
                        "a",
                        "input.float_slider",
                        &[("value", PinValue::Bool(true))],
                    ),
                ],
                vec![wire("a", "value", "s", "width")],
            ),
            graph(
                vec![
                    solid(),
                    node("a", "input.float_slider", &[("value", PinValue::Float(2.))]),
                ],
                vec![wire("a", "value", "s", "center")],
            ),
            graph(vec![node("s", "solid.chamfer_box", &[])], vec![]),
        ] {
            assert!(
                bake_exact_node(&g, "s", id("bad"), &mut s, 0).is_err(),
                "{g:?}"
            );
            assert_eq!(
                (s.revision(), s.entities().count(), s.history_depths()),
                (0, 0, (0, 0))
            );
        }
    }
}
