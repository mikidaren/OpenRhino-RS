//! Legacy CLI evaluation of a stock Truss lineage exported from the desktop.
use tomo_blueprint::{evaluate_graph, BlueprintGraph};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::Curve3D;

const DIVIDE: &str = "19158677-f79d-4bde-9a17-6fe5f9b71685";
fn truss() -> BlueprintGraph {
    serde_json::from_str(include_str!("fixtures/truss-station-cli-legacy-witness.json")).unwrap()
}

#[test]
fn exported_stock_json_uses_native_stations_while_ordinary_tomo_still_counts_points() {
    let mut graph = truss();
    let stock = evaluate_graph(&graph);
    assert!(stock.diagnostics.iter().all(|d| d.severity != "error"), "{:?}", stock.diagnostics);
    assert_eq!(stock.curves.len(), 1);
    let curve = Curve3D::Line {
        start: Vec3::new(14.3, 2.1, 0.),
        end: Vec3::new(78.2, 2.09999999999999, 0.),
    };
    let native = curve.divide_points_by_count(20, true, 21).unwrap();
    assert_eq!(stock.curves[0].points, native);
    assert_eq!(stock.curves[0].points.len(), 21);

    graph.nodes.iter_mut().find(|n| n.id == DIVIDE).unwrap().params.remove("count_is_segments");
    let authored = evaluate_graph(&graph);
    assert!(authored.diagnostics.iter().all(|d| d.severity != "error"), "{:?}", authored.diagnostics);
    assert_eq!(authored.curves[0].points.len(), 20);
    assert!((authored.curves[0].points[1].x - 17.663157894736845).abs() < 1e-12);

    graph.wires.retain(|w| !(w.to_node == DIVIDE && w.to_pin == "count"));
    graph.nodes.iter_mut().find(|n| n.id == DIVIDE).unwrap().params.remove("count");
    let default = evaluate_graph(&graph);
    assert!(default.diagnostics.iter().all(|d| d.severity != "error"), "{:?}", default.diagnostics);
    assert_eq!(default.curves[0].points.len(), 10);
}

#[test]
fn cli_cannot_use_stock_normalized_fractions_as_native_gh_t_or_tangent() {
    for port in ["params", "gh_divide_parameters", "gh_divide_tangents"] {
        let mut graph = truss();
        graph.wires.iter_mut().find(|w| w.from_node == DIVIDE).unwrap().from_pin = port.to_owned();
        let result = evaluate_graph(&graph);
        assert!(result.diagnostics.iter().any(|d| d.node_id.as_deref()==Some(DIVIDE) &&
            d.severity == "error" && d.message.contains("source parameters")));
        assert!(result.curves.is_empty());
    }
}

const COMPAT_GHX: &str = include_str!("fixtures/stock-divide-ports-compatibility.ghx");
const GHX_DIVIDE: &str = "00000000-0000-0000-0000-000000000004";

#[test]
fn rust_ghx_import_preserves_c_n_k_and_the_three_distinct_stock_output_ports() {
    use tomo_blueprint::{parse_ghx_str, PinValue};
    let imported = parse_ghx_str(COMPAT_GHX).unwrap().graph;
    let divide = imported.nodes.iter().find(|n| n.id == GHX_DIVIDE).unwrap();
    assert_eq!(divide.kind, "list.curve_divide");
    assert_eq!(divide.params["count_is_segments"], PinValue::Bool(true));
    let incoming = imported.wires.iter().filter(|w| w.to_node == GHX_DIVIDE)
        .map(|w| (w.from_pin.as_str(), w.to_pin.as_str())).collect::<Vec<_>>();
    assert_eq!(incoming, [("curve","curve"),("value","count"),("value","gh_divide_kinks")]);
    let outgoing = imported.wires.iter().filter(|w| w.from_node == GHX_DIVIDE)
        .map(|w| w.from_pin.as_str()).collect::<Vec<_>>();
    assert_eq!(outgoing, ["points","gh_divide_tangents","gh_divide_parameters"]);
}

#[test]
fn rust_ghx_import_keeps_single_stored_count_and_kinks_without_fabricating_a_tree_value() {
    use tomo_blueprint::{parse_ghx_str, PinValue};
    let count_source = "<item name=\"Source\">00000000-0000-0000-0000-000000000066</item>";
    let kinks_source = "<item name=\"Source\">00000000-0000-0000-0000-000000000067</item>";
    let count_data = "<chunk name=\"PersistentData\"><chunk name=\"Branch\"><chunk name=\"Item\"><item name=\"Number\">12</item></chunk></chunk></chunk>";
    let kinks_data = "<item name=\"Value\">true</item>";
    let xml = COMPAT_GHX.replace(count_source,count_data).replace(kinks_source,kinks_data);
    let imported = parse_ghx_str(&xml).unwrap().graph;
    let divide = imported.nodes.iter().find(|n| n.id == GHX_DIVIDE).unwrap();
    assert_eq!(divide.params["count"],PinValue::Int(12));
    assert_eq!(divide.params["gh_divide_kinks"],PinValue::Bool(true));
    assert!(imported.wires.iter().all(|w| w.to_node != GHX_DIVIDE || w.to_pin == "curve"));

    let multi = xml.replace("<item name=\"Number\">12</item>", "<item name=\"Number\">12</item><item name=\"Number\">7</item>");
    let imported = parse_ghx_str(&multi).unwrap().graph;
    let divide = imported.nodes.iter().find(|n| n.id == GHX_DIVIDE).unwrap();
    assert!(matches!(divide.params["count"], PinValue::String(_)));
    assert!(evaluate_graph(&imported).diagnostics.iter().any(|d| d.node_id.as_deref()==Some(GHX_DIVIDE) &&
        d.severity=="error" && d.message.contains("positive integer count")));
}
