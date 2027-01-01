use serde_json::{json, Value};
use tomo_blueprint::{
    apply_parameter_overrides, describe_parameter_surface,
    evaluator::brep_v2_bridge::evaluate_exact_node, BlueprintGraph, NodeInstance,
    ParameterOverride, PinValue, Wire, PARAMETER_SURFACE_SCHEMA,
};
use tomo_nurbs::brep::v2::{measure::volume_centroid, validate, BodyId, ShellKind};

fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        params: params
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect(),
        label: None,
    }
}

fn fixture() -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Public parameters test".into(),
        description: String::new(),
        nodes: vec![
            node(
                "width",
                "input.float_literal",
                &[("value", PinValue::Float(2.))],
            ),
            node(
                "box",
                "solid.box",
                &[
                    ("depth", PinValue::Float(3.)),
                    ("height", PinValue::Float(4.)),
                ],
            ),
            node("integer", "input.int_literal", &[]),
            node(
                "enabled",
                "input.bool_toggle",
                &[("value", PinValue::Bool(true))],
            ),
            node("math", "math.add", &[]),
        ],
        wires: vec![Wire {
            id: "width-wire".into(),
            from_node: "width".into(),
            from_pin: "value".into(),
            to_node: "box".into(),
            to_pin: "width".into(),
        }],
    }
}

fn public(
    id: &str,
    key: &str,
    node: &str,
    param: &str,
    direction: &str,
    ty: &str,
    control: &str,
) -> Value {
    json!({
        "id":id, "key":key, "label":key, "scope":"global",
        "target":{"nodeId":node,"paramKey":param,"pinDirection":direction},
        "pinType":ty,"control":control,
    })
}

fn authored(graph: &BlueprintGraph, parameters: Vec<Value>) -> Value {
    let mut raw = serde_json::to_value(graph).unwrap();
    raw["parameterSurface"] = json!({"schema":PARAMETER_SURFACE_SCHEMA,"parameters":parameters});
    raw
}

fn override_with(parameter: &str, value: PinValue) -> ParameterOverride {
    ParameterOverride {
        parameter: parameter.into(),
        value,
    }
}

fn width_public() -> Value {
    public(
        "pw",
        "building.width",
        "width",
        "value",
        "Output",
        "Float",
        "number",
    )
}
fn height_public() -> Value {
    public(
        "ph",
        "building.height",
        "box",
        "height",
        "Input",
        "Float",
        "slider",
    )
}

fn volume(graph: &BlueprintGraph) -> f64 {
    let shape = evaluate_exact_node(graph, "box", BodyId("parameter-proof".into())).unwrap();
    validate::validate(&shape, 1e-9).unwrap();
    assert_eq!(shape.shells[0].kind, ShellKind::Outer);
    assert_eq!(
        (shape.vertices.len(), shape.edges.len(), shape.faces.len()),
        (8, 12, 6)
    );
    volume_centroid(&shape, 1e-9).unwrap().volume
}

#[test]
fn authored_global_and_cluster_controls_change_real_native_shape_without_source_edit() {
    let graph = fixture();
    let original = graph.clone();
    let mut width = width_public();
    width["label"] = json!("建筑宽度");
    width["group"] = json!("总体");
    width["order"] = json!(0);
    width["storageUnit"] = json!("m");
    width["displayUnit"] = json!("mm");
    width["defaultValue"] = json!({"kind":"Float","value":1.5});
    width["min"] = json!(1.0);
    width["max"] = json!(3.0);
    width["step"] = json!(0.1);
    let mut height = height_public();
    height["scope"] = json!("cluster");
    height["clusterId"] = json!("module");
    height["storageUnit"] = json!("m");
    height["min"] = json!(2.0);
    height["max"] = json!(6.0);
    let mut raw = authored(&graph, vec![width, height]);
    raw["clusters"] =
        json!([{"id":"module","name":"Core","nodeIds":["box"],"ports":[],"position":[0,0]}]);
    let original_raw = raw.clone();

    let described = describe_parameter_surface(&graph, &raw).unwrap();
    assert!(described.has_parameter_surface);
    assert_eq!(described.parameters.len(), 2);
    assert_eq!(described.parameters[0].current, PinValue::Float(2.));
    assert_eq!(described.parameters[1].current, PinValue::Float(4.));
    assert_eq!(
        described.parameters[0].parameter.default_value,
        Some(PinValue::Float(1.5))
    );
    let wire_shape = serde_json::to_value(&described).unwrap();
    assert_eq!(wire_shape["parameters"][0]["storageUnit"], "m");
    assert_eq!(wire_shape["parameters"][0]["displayUnit"], "mm");
    assert_eq!(
        wire_shape["parameters"][0]["current"],
        json!({"kind":"Float","value":2.})
    );
    assert_eq!(wire_shape["parameters"][1]["clusterId"], "module");
    assert!((volume(&graph) - 24.).abs() < 1e-8);

    // Width 3.5m intentionally exceeds the soft authoring recommendation.
    let edited = apply_parameter_overrides(
        &graph,
        &raw,
        &[
            override_with("building.width", PinValue::Float(3.5)),
            override_with("ph", PinValue::Float(5.0)),
        ],
    )
    .unwrap();
    assert!(edited.applied[0].outside_recommended_range);
    assert!(!edited.applied[1].outside_recommended_range);
    assert!((volume(&edited.graph) - 52.5).abs() < 1e-8);
    assert_eq!(
        edited.graph.nodes[1].params.get("depth"),
        Some(&PinValue::Float(3.))
    );
    assert_eq!(edited.graph.wires, graph.wires);
    assert_eq!(graph, original);
    assert_eq!(raw, original_raw);
}

#[test]
fn no_metadata_old_graph_and_unknown_version_do_not_gate_ordinary_exact_geometry() {
    let graph = fixture();
    let legacy = serde_json::to_value(&graph).unwrap();
    let result = describe_parameter_surface(&graph, &legacy).unwrap();
    assert!(!result.has_parameter_surface && result.parameters.is_empty());
    assert_eq!(
        apply_parameter_overrides(
            &graph,
            &legacy,
            &[override_with("width", PinValue::Float(8.))]
        )
        .unwrap_err()
        .code,
        "missing_surface"
    );

    let mut future = authored(&graph, vec![width_public()]);
    future["parameterSurface"]["schema"] = json!("tomo.blueprint.parameter-surface/2");
    assert_eq!(
        describe_parameter_surface(&graph, &future)
            .unwrap_err()
            .code,
        "unsupported_surface_schema"
    );
    let typed: BlueprintGraph = serde_json::from_value(future).unwrap();
    assert!((volume(&typed) - 24.).abs() < 1e-8);
}

#[test]
fn real_catalog_defaults_and_strict_scalar_type_are_used() {
    let graph = fixture();
    let raw = authored(
        &graph,
        vec![
            public(
                "p1",
                "integer.value",
                "integer",
                "value",
                "Output",
                "Int",
                "number",
            ),
            public(
                "p2",
                "enabled.value",
                "enabled",
                "value",
                "Output",
                "Bool",
                "toggle",
            ),
        ],
    );
    let desc = describe_parameter_surface(&graph, &raw).unwrap();
    assert_eq!(desc.parameters[0].current, PinValue::Int(0)); // genuine catalog default
    assert_eq!(desc.parameters[1].current, PinValue::Bool(true));
    let edited = apply_parameter_overrides(
        &graph,
        &raw,
        &[
            override_with("p1", PinValue::Int(7)),
            override_with("enabled.value", PinValue::Bool(false)),
        ],
    )
    .unwrap();
    assert_eq!(edited.graph.nodes[2].params["value"], PinValue::Int(7));
    assert_eq!(edited.graph.nodes[3].params["value"], PinValue::Bool(false));
    assert!(graph.nodes[2].params.is_empty());
    assert_eq!(
        apply_parameter_overrides(&graph, &raw, &[override_with("p1", PinValue::Float(7.))])
            .unwrap_err()
            .code,
        "invalid_override"
    );
    assert_eq!(
        apply_parameter_overrides(
            &graph,
            &raw,
            &[override_with("p1", PinValue::Int(i64::MAX))]
        )
        .unwrap_err()
        .code,
        "invalid_override"
    );
}

#[test]
fn wired_computed_stale_or_wrongly_typed_targets_never_become_controls() {
    let graph = fixture();
    for p in [
        public("p", "connected", "box", "width", "Input", "Float", "number"),
        public(
            "p", "computed", "math", "result", "Output", "Float", "number",
        ),
        public(
            "p",
            "stale",
            "not-in-graph",
            "width",
            "Input",
            "Float",
            "number",
        ),
        public(
            "p",
            "wrong-type",
            "width",
            "value",
            "Output",
            "Int",
            "number",
        ),
        public(
            "p",
            "unsupported",
            "box",
            "center",
            "Input",
            "Vec3",
            "number",
        ),
    ] {
        assert_eq!(
            describe_parameter_surface(&graph, &authored(&graph, vec![p]))
                .unwrap_err()
                .code,
            "invalid_parameter"
        );
    }
    let mut wired = graph.clone();
    wired.wires.push(Wire {
        id: "bad-wire".into(),
        from_node: "integer".into(),
        from_pin: "value".into(),
        to_node: "width".into(),
        to_pin: "value".into(),
    });
    assert!(describe_parameter_surface(&wired, &authored(&wired, vec![width_public()])).is_err());
}

#[test]
fn aliases_same_backing_parameter_and_cluster_membership_are_unambiguous() {
    let graph = fixture();
    let mut conflict = height_public();
    conflict["key"] = json!("pw");
    assert!(
        describe_parameter_surface(&graph, &authored(&graph, vec![width_public(), conflict]))
            .is_err()
    );
    let mut conflict = width_public();
    conflict["id"] = json!("duplicate");
    conflict["key"] = json!("another");
    assert!(
        describe_parameter_surface(&graph, &authored(&graph, vec![width_public(), conflict]))
            .is_err()
    );
    let mut scoped = height_public();
    scoped["scope"] = json!("cluster");
    scoped["clusterId"] = json!("other");
    let mut raw = authored(&graph, vec![scoped]);
    raw["clusters"] = json!([{"id":"other","nodeIds":["width"]}]);
    assert!(describe_parameter_surface(&graph, &raw).is_err());
    raw["clusters"] = json!([{"id":"other","nodeIds":["box"]}]);
    assert!(describe_parameter_surface(&graph, &raw).is_ok());
    raw["clusters"] = json!([{"id":"other","nodeIds":["box"]},{"id":"another","nodeIds":["box"]}]);
    assert_eq!(
        describe_parameter_surface(&graph, &raw).unwrap_err().code,
        "invalid_clusters"
    );
    raw["clusters"] = json!([{"id":"other","nodeIds":["box","missing"]}]);
    assert_eq!(
        describe_parameter_surface(&graph, &raw).unwrap_err().code,
        "invalid_clusters"
    );
}

#[test]
fn overrides_are_all_or_nothing_and_accept_neither_unexposed_keys_nor_duplicate_aliases() {
    let graph = fixture();
    let before = graph.clone();
    let raw = authored(&graph, vec![width_public(), height_public()]);
    for (second, code) in [
        (
            override_with("pw", PinValue::Float(5.)),
            "duplicate_override",
        ),
        (
            override_with("box.depth", PinValue::Float(5.)),
            "unknown_parameter",
        ),
        (
            override_with("ph", PinValue::Bool(false)),
            "invalid_override",
        ),
        (
            override_with("ph", PinValue::Float(f64::INFINITY)),
            "invalid_override",
        ),
    ] {
        assert_eq!(
            apply_parameter_overrides(
                &graph,
                &raw,
                &[override_with("building.width", PinValue::Float(5.)), second]
            )
            .unwrap_err()
            .code,
            code
        );
        assert_eq!(graph, before);
    }
}

#[test]
fn enum_choices_are_typed_ordered_and_current_is_not_silently_reset() {
    let graph = fixture();
    let mut item = width_public();
    item["control"] = json!("enum");
    item["options"] = json!([
        {"label":"Narrow","value":{"kind":"Float","value":1.}},
        {"label":"Wide","value":{"kind":"Float","value":3.}},
    ]);
    item["defaultValue"] = json!({"kind":"Float","value":1.});
    let raw = authored(&graph, vec![item.clone()]);
    let desc = describe_parameter_surface(&graph, &raw).unwrap();
    assert_eq!(desc.parameters[0].current, PinValue::Float(2.));
    assert_eq!(desc.parameters[0].current_in_options, Some(false));
    assert_eq!(
        desc.parameters[0].parameter.options.as_ref().unwrap()[0].label,
        "Narrow"
    );
    assert!(
        apply_parameter_overrides(&graph, &raw, &[override_with("pw", PinValue::Float(3.))])
            .is_ok()
    );
    assert!(
        apply_parameter_overrides(&graph, &raw, &[override_with("pw", PinValue::Float(2.))])
            .is_err()
    );
    item["defaultValue"] = json!({"kind":"Float","value":4.});
    assert!(describe_parameter_surface(&graph, &authored(&graph, vec![item.clone()])).is_err());
    item["defaultValue"] = json!({"kind":"Float","value":1.});
    item["options"][1]["value"] = json!({"kind":"Float","value":1.});
    assert!(describe_parameter_surface(&graph, &authored(&graph, vec![item])).is_err());
}

#[test]
fn units_and_soft_domains_are_validated_without_guessing_dimensions_or_clamping() {
    let graph = fixture();
    let mut valid = width_public();
    valid["storageUnit"] = json!("m");
    valid["displayUnit"] = json!("mm");
    valid["min"] = json!(3.0);
    valid["max"] = json!(4.0);
    valid["step"] = json!(0.5);
    let raw = authored(&graph, vec![valid.clone()]);
    assert!(
        describe_parameter_surface(&graph, &raw).unwrap().parameters[0].outside_recommended_range
    );
    let applied =
        apply_parameter_overrides(&graph, &raw, &[override_with("pw", PinValue::Float(2.3))])
            .unwrap();
    assert_eq!(applied.graph.nodes[0].params["value"], PinValue::Float(2.3));
    assert!(applied.applied[0].outside_recommended_range);
    for (field, value) in [
        ("displayUnit", json!("deg")),
        ("min", json!(5.)),
        ("step", json!(0.)),
    ] {
        let mut bad = valid.clone();
        bad[field] = value;
        assert!(describe_parameter_surface(&graph, &authored(&graph, vec![bad])).is_err());
    }
    let mut toggle = public(
        "p", "enabled", "enabled", "value", "Output", "Bool", "toggle",
    );
    toggle["min"] = json!(0.);
    assert!(describe_parameter_surface(&graph, &authored(&graph, vec![toggle])).is_err());
}

#[test]
fn value_backed_sliders_and_unicode_string_inputs_are_catalog_controls() {
    let mut graph = fixture();
    graph.nodes.extend([
        node(
            "slider",
            "input.float_slider",
            &[("value", PinValue::Float(1.5))],
        ),
        node("int_slider", "input.int_slider", &[]),
        node("sink", "output.viewport", &[]),
    ]);
    let raw = authored(
        &graph,
        vec![
            public(
                "slider_id",
                "slider.key",
                "slider",
                "value",
                "Output",
                "Float",
                "slider",
            ),
            public(
                "int_slider_id",
                "intSlider.key",
                "int_slider",
                "value",
                "Output",
                "Int",
                "slider",
            ),
            public(
                "label_id",
                "display.label",
                "sink",
                "name",
                "Input",
                "String",
                "text",
            ),
        ],
    );
    let desc = describe_parameter_surface(&graph, &raw).unwrap();
    assert_eq!(desc.parameters[0].current, PinValue::Float(1.5));
    assert_eq!(desc.parameters[1].current, PinValue::Int(0));
    assert_eq!(desc.parameters[2].current, PinValue::String(String::new()));
    let result = apply_parameter_overrides(
        &graph,
        &raw,
        &[
            override_with("slider.key", PinValue::Float(4.25)),
            override_with("intSlider.key", PinValue::Int(12)),
            override_with("label_id", PinValue::String("主立面 Δ".into())),
        ],
    )
    .unwrap();
    assert_eq!(result.graph.nodes[5].params["value"], PinValue::Float(4.25));
    assert_eq!(result.graph.nodes[6].params["value"], PinValue::Int(12));
    assert_eq!(
        result.graph.nodes[7].params["name"],
        PinValue::String("主立面 Δ".into())
    );
    assert!(graph.nodes[7].params.is_empty());
}

#[test]
fn legacy_pyramid_aliases_resolve_existing_current_and_reject_wired_canonical_control() {
    let mut graph = fixture();
    graph.nodes.push(node(
        "legacy",
        "solid.truncated_pyramid",
        &[
            ("sides", PinValue::Int(5)),
            ("bottom_radius", PinValue::Float(2.4)),
            ("top_radius", PinValue::Float(0.5)),
            ("height", PinValue::Float(4.2)),
        ],
    ));
    let controls = vec![
        public(
            "r", "radius", "legacy", "radius", "Input", "Float", "number",
        ),
        public(
            "d",
            "topRadius",
            "legacy",
            "distance",
            "Input",
            "Float",
            "number",
        ),
        public("n", "sides", "legacy", "count", "Input", "Int", "number"),
    ];
    let raw = authored(&graph, controls.clone());
    let desc = describe_parameter_surface(&graph, &raw).unwrap();
    assert_eq!(desc.parameters[0].current, PinValue::Float(2.4));
    assert_eq!(desc.parameters[1].current, PinValue::Float(0.5));
    assert_eq!(desc.parameters[2].current, PinValue::Int(5));

    let exact_volume = |graph: &BlueprintGraph| {
        let body = evaluate_exact_node(graph, "legacy", BodyId("legacy-proof".into())).unwrap();
        validate::validate(&body, 1e-9).unwrap();
        volume_centroid(&body, 1e-9).unwrap().volume
    };
    let expected = |r: f64| {
        (5.0 * (std::f64::consts::TAU / 5.0).sin() / 2.0) * 4.2 / 3.0 * (r * r + r * 0.5 + 0.25)
    };
    let original = graph.clone();
    assert!((exact_volume(&graph) - expected(2.4)).abs() < 1e-8);
    let edited = apply_parameter_overrides(
        &graph,
        &raw,
        &[override_with("radius", PinValue::Float(3.2))],
    )
    .unwrap();
    assert!((exact_volume(&edited.graph) - expected(3.2)).abs() < 1e-8);
    assert_eq!(
        edited.graph.nodes.last().unwrap().params["bottom_radius"],
        PinValue::Float(2.4)
    );
    assert_eq!(
        edited.graph.nodes.last().unwrap().params["radius"],
        PinValue::Float(3.2)
    );
    assert_eq!(graph, original);

    graph.wires.push(Wire {
        id: "legacy-radius-wire".into(),
        from_node: "width".into(),
        from_pin: "value".into(),
        to_node: "legacy".into(),
        to_pin: "bottom_radius".into(),
    });
    assert_eq!(
        describe_parameter_surface(&graph, &authored(&graph, controls))
            .unwrap_err()
            .code,
        "invalid_parameter"
    );
}

#[test]
fn legacy_paraboloid_current_uses_exact_normalized_defaults_without_rewriting_graph() {
    let mut graph = fixture();
    graph.nodes.extend([
        node("center", "input.vec3", &[("x", PinValue::Float(2.0))]),
        node("old_paraboloid", "solid.paraboloid", &[]),
    ]);
    graph.wires.push(Wire {
        id: "old-center".into(),
        from_node: "center".into(),
        from_pin: "vec".into(),
        to_node: "old_paraboloid".into(),
        to_pin: "center".into(),
    });
    let raw = authored(
        &graph,
        vec![
            public(
                "r",
                "radius",
                "old_paraboloid",
                "radius",
                "Input",
                "Float",
                "number",
            ),
            public(
                "h",
                "height",
                "old_paraboloid",
                "height",
                "Input",
                "Float",
                "number",
            ),
        ],
    );
    let desc = describe_parameter_surface(&graph, &raw).unwrap();
    assert_eq!(desc.parameters[0].current, PinValue::Float(5.0));
    assert_eq!(desc.parameters[1].current, PinValue::Float(3.0));
    let original =
        evaluate_exact_node(&graph, "old_paraboloid", BodyId("legacy-paraboloid".into())).unwrap();
    let edited = apply_parameter_overrides(
        &graph,
        &raw,
        &[override_with("height", PinValue::Float(4.0))],
    )
    .unwrap();
    let changed = evaluate_exact_node(
        &edited.graph,
        "old_paraboloid",
        BodyId("legacy-paraboloid".into()),
    )
    .unwrap();
    assert_eq!(original.placement, changed.placement);
    assert_ne!(original, changed);
    assert!(graph.nodes.last().unwrap().params.is_empty());
    assert_eq!(graph.wires, edited.graph.wires);
}

#[test]
fn legacy_inbound_wire_canonical_pin_is_never_publicly_overridden() {
    let mut graph = fixture();
    graph.nodes.push(node(
        "legacy",
        "solid.truncated_pyramid",
        &[("bottom_radius", PinValue::Float(2.4))],
    ));
    graph.wires.push(Wire {
        id: "legacy-radius-wire".into(),
        from_node: "width".into(),
        from_pin: "value".into(),
        to_node: "legacy".into(),
        to_pin: "bottom_radius".into(),
    });
    let raw = authored(
        &graph,
        vec![public(
            "r", "radius", "legacy", "radius", "Input", "Float", "number",
        )],
    );
    assert_eq!(
        describe_parameter_surface(&graph, &raw).unwrap_err().code,
        "invalid_parameter"
    );
    assert!(apply_parameter_overrides(
        &graph,
        &raw,
        &[override_with("radius", PinValue::Float(8.0))]
    )
    .is_err());
}

fn formula_fixture() -> (BlueprintGraph, Value) {
    let mut g=fixture();
    g.nodes[0].params.insert("value".into(), PinValue::Float(4.));
    g.nodes[1].params.insert("depth".into(), PinValue::Float(2.));
    g.nodes.push(node("thickness", "input.float_literal", &[("value", PinValue::Float(200.))]));
    g.nodes.push(node("base", "input.float_literal", &[("value", PinValue::Float(2.8))]));
    g.nodes.push(node("gap", "input.float_literal", &[("value", PinValue::Float(0.))]));
    let mut width=width_public(); width["storageUnit"]=json!("m");
    let mut height=height_public(); height["storageUnit"]=json!("m");
    height["formula"]=json!("building.base + thickness + gap");
    height["max"]=json!(3.0); // recommendation, not a formula clamp
    let mut thickness=public("thickness-id","thickness","thickness","value","Output","Float","number");
    thickness["storageUnit"]=json!("mm"); thickness["displayUnit"]=json!("m");
    let mut base=public("base-id","building.base","base","value","Output","Float","number"); base["storageUnit"]=json!("m");
    let mut gap=public("gap-id","gap","gap","value","Output","Float","number"); gap["storageUnit"]=json!("m");
    let raw=authored(&g,vec![height,width,thickness,base,gap]);
    (g,raw)
}

#[test]
fn derived_parameter_controls_change_real_native_box_atomically_in_storage_units() {
    let (graph, raw)=formula_fixture(); let source=graph.clone(); let authored_source=raw.clone();
    let d=describe_parameter_surface(&graph,&raw).unwrap();
    assert_eq!(d.parameters[0].current,PinValue::Float(3.));
    assert_eq!(d.parameters[0].parameter.formula.as_deref(),Some("building.base + thickness + gap"));
    let initial=apply_parameter_overrides(&graph,&raw,&[]).unwrap();
    assert!((volume(&initial.graph)-24.).abs()<1e-9);
    assert_eq!(initial.applied.len(),1);
    let edit=apply_parameter_overrides(&graph,&raw,&[override_with("thickness-id", PinValue::Float(400.))]).unwrap();
    assert!((volume(&edit.graph)-25.6).abs()<1e-9);
    assert_eq!(edit.applied.len(),2);
    assert_eq!(edit.applied[0].key,"thickness");
    assert!(edit.applied[1].outside_recommended_range);
    let materialized=describe_parameter_surface(&edit.graph,&raw).unwrap();
    let PinValue::Float(current) = &materialized.parameters[0].current else { panic!("expected derived height") };
    assert!((*current-3.2).abs()<1e-9);
    assert_eq!(graph,source); assert_eq!(raw,authored_source);
    let e=apply_parameter_overrides(&graph,&raw,&[override_with("building.height",PinValue::Float(9.))]).unwrap_err();
    assert_eq!(e.code,"derived_parameter"); assert_eq!(graph,source);
}

#[test]
fn formula_errors_and_literal_override_precedence_never_write_source() {
    let (graph,raw)=formula_fixture(); let original=graph.clone();
    for (formula,needle) in [("building.width+30deg","matching dimensions"),("unknown+1m","unknown public parameter"),
        ("1m/0","division by zero"),("building.height+1m","cyclic parameter")]{
        let mut bad=raw.clone();bad["parameterSurface"]["parameters"][0]["formula"]=json!(formula);
        let e=apply_parameter_overrides(&graph,&bad,&[override_with("thickness",PinValue::Float(300.))]).unwrap_err();
        assert_eq!(e.code,"invalid_formula");assert!(e.message.contains(needle),"{e:?}");assert_eq!(graph,original);
    }
    let mut divisor=raw.clone();divisor["parameterSurface"]["parameters"][0]["formula"]=json!("1m / (gap / 1m)");
    assert_eq!(describe_parameter_surface(&graph,&divisor).unwrap_err().code,"invalid_formula");
    let fixed=apply_parameter_overrides(&graph,&divisor,&[override_with("gap",PinValue::Float(0.5))]).unwrap();
    assert!((volume(&fixed.graph)-16.).abs()<1e-9);
    assert_eq!(graph,original);
    let mut int=public("int","count","integer","value","Output","Int","number");int["formula"]=json!("2.5");
    let bad=authored(&graph,vec![int]);assert!(describe_parameter_surface(&graph,&bad).unwrap_err().message.contains("integral"));
}

#[test]
fn explicit_global_surface_checks_unique_real_cluster_members_without_nesting(){
    let graph=fixture();
    let mut raw=authored(&graph,vec![width_public(),height_public()]);
    assert_eq!(describe_parameter_surface(&graph,&raw).unwrap().parameters.len(),2);
    raw["clusters"]=json!([{"id":"one","nodeIds":["width"]},{"id":"two","nodeIds":["box","integer"]}]);
    assert_eq!(describe_parameter_surface(&graph,&raw).unwrap().parameters.len(),2);
    let valid=raw.clone();
    raw["clusters"][1]["nodeIds"]=json!(["box","width"]);
    assert_eq!(describe_parameter_surface(&graph,&raw).unwrap_err().code,"invalid_clusters");
    let mut formula=valid.clone();
    formula["parameterSurface"]["parameters"][1]["formula"]=json!("building.width+1");
    assert_eq!(describe_parameter_surface(&graph,&formula).unwrap().parameters[1].current,PinValue::Float(3.));
    formula["clusters"][1]["nodeIds"]=json!(["box","width"]);
    assert_eq!(apply_parameter_overrides(&graph,&formula,&[]).unwrap_err().code,"invalid_clusters");
    raw["clusters"][1]["nodeIds"]=json!(["one","box"]);
    assert_eq!(describe_parameter_surface(&graph,&raw).unwrap_err().code,"invalid_clusters");
}
