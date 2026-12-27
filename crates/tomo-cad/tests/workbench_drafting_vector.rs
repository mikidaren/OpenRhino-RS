//! Architectural drawing witnesses in metric model space; no display mesh.
use tomo_cad::{
    drafting_vector::{drawing_dxf, drawing_svg},
    parse_dxf_str, CadEntity, CadUnits,
};
use tomo_nurbs::brep::v2::workbench_drafting::{DrawingLayer, DrawingStroke, DrawingView};

fn elevation(name: &str) -> DrawingView {
    DrawingView {
        name: name.into(),
        strokes: vec![
            DrawingStroke {
                source: "wall".into(),
                edge: Some("sill".into()),
                layer: DrawingLayer::Visible,
                points: vec![[-1.234567890123, 0.42], [4.765432109877, 0.42]],
            },
            DrawingStroke {
                source: "wall".into(),
                edge: Some("back".into()),
                layer: DrawingLayer::Hidden,
                points: vec![[0., 2.], [2., 2.]],
            },
            DrawingStroke {
                source: "wall".into(),
                edge: None,
                layer: DrawingLayer::Section,
                points: vec![[0., 0.], [0., 3.], [3., 3.], [3., 0.], [0., 0.]],
            },
        ],
    }
}
fn witness(name: &str, content: &str) {
    if let Some(dir) = std::env::var_os("TOMO_WORKBENCH_VECTOR_WITNESSES") {
        std::fs::write(std::path::PathBuf::from(dir).join(name), content).unwrap();
    }
}

#[test]
fn five_units_preserve_six_metre_sill_in_model_space_at_every_paper_scale() {
    for (extension, unit) in [
        ("mm", CadUnits::Millimeters),
        ("cm", CadUnits::Centimeters),
        ("m", CadUnits::Meters),
        ("ft", CadUnits::Feet),
        ("in", CadUnits::Inches),
    ] {
        for scale in [1., 50., 100.] {
            let text = drawing_dxf(&[elevation("Front")], unit, scale).unwrap();
            let doc = parse_dxf_str(&text).unwrap();
            assert_eq!(doc.units, unit);
            assert_eq!(doc.entities.len(), 3);
            let CadEntity::Line {
                layer, start, end, ..
            } = &doc.entities[1]
            else {
                panic!("sill must remain a LINE")
            };
            assert_eq!(layer, "Make2D_Visible");
            for (actual, expected) in [
                (start[0], -1.234567890123),
                (end[0], 4.765432109877),
                (start[1], 0.42),
            ] {
                assert!((actual * unit.to_meters_factor() - expected).abs() < 1e-12);
            }
            let CadEntity::Polyline {
                layer,
                points,
                closed,
                ..
            } = &doc.entities[2]
            else {
                panic!("section loop lost")
            };
            assert!(closed);
            assert_eq!(layer, "Make2D_Section");
            assert_eq!(points.len(), 4);
            assert_eq!(
                doc.layers
                    .iter()
                    .find(|l| l.name == "Make2D_Hidden")
                    .unwrap()
                    .linetype,
                "MAKE2D_DASH"
            );
            if scale == 50. {
                witness(&format!("elevation-{extension}.dxf"), &text);
            }
        }
    }
}

#[test]
fn four_view_sheet_contains_four_complete_nonoverlapping_elevations() {
    let views = ["Top", "Front", "Right", "Isometric"].map(elevation);
    let out = drawing_dxf(&views, CadUnits::Meters, 50.).unwrap();
    let doc = parse_dxf_str(&out).unwrap();
    assert_eq!(doc.entities.len(), 12);
    let starts: Vec<_> = doc
        .entities
        .iter()
        .filter_map(|e| match e {
            CadEntity::Line {
                layer, start, end, ..
            } if layer == "Make2D_Visible" => {
                assert!((end[0] - start[0] - 6.).abs() < 1e-12);
                Some([start[0], start[1]])
            }
            _ => None,
        })
        .collect();
    assert_eq!(starts.len(), 4);
    for i in 0..4 {
        for j in 0..i {
            assert!(
                (starts[i][0] - starts[j][0]).abs() > 6.
                    || (starts[i][1] - starts[j][1]).abs() > 3.
            );
        }
    }
    witness("four.dxf", &out);
    witness("four.svg", &drawing_svg(&views, 50.).unwrap());
}

#[test]
fn svg_metric_port_and_single_horizontal_or_vertical_stroke_are_well_defined() {
    for (label, end) in [("horizontal", [6., 0.]), ("vertical", [0., 6.])] {
        let mut v = elevation("Drawing");
        v.strokes.truncate(1);
        v.strokes[0].points = vec![[0., 0.], end];
        let xml = drawing_svg(&[v], 50.).unwrap();
        assert!(xml.contains("<svg ") && !xml.contains("NaN") && !xml.contains("inf"));
        witness(&format!("{label}.svg"), &xml);
    }
    witness(
        "elevation.svg",
        &drawing_svg(&[elevation("Front")], 50.).unwrap(),
    );
}

#[test]
fn source_layers_survive_case_collision_and_xml_metadata() {
    use std::collections::BTreeMap;
    use tomo_cad::drafting_vector::{drawing_dxf_with_layers, drawing_svg_with_layers};
    let mut view = elevation("Front & End");
    let mut other = view.strokes[0].clone();
    other.source = "other".into();
    view.strokes.push(other);
    let layers = BTreeMap::from([
        ("wall".into(), "Walls::Loft & End".into()),
        ("other".into(), "Walls::LOFT & End".into()),
    ]);
    let output =
        drawing_dxf_with_layers(std::slice::from_ref(&view), CadUnits::Feet, 50., &layers).unwrap();
    let doc = parse_dxf_str(&output).unwrap();
    let (a, b) = (doc.entities[1].layer(), doc.entities[2].layer());
    assert!(a.starts_with("Make2D_Visible__") && b.starts_with("Make2D_Visible__"));
    assert_ne!(a.to_lowercase(), b.to_lowercase());
    witness("source-layers.dxf", &output);
    let xml = drawing_svg_with_layers(&[view], 50., &layers).unwrap();
    witness("source-layers.svg", &xml);
}

#[test]
fn end_on_curve_does_not_shift_the_other_views_into_the_empty_top_slot() {
    let mut views = ["Top", "Front", "Right", "Isometric"].map(elevation);
    views[0].strokes.clear(); // native projection of a vertical datum seen from above
    let doc = parse_dxf_str(&drawing_dxf(&views, CadUnits::Meters, 100.).unwrap()).unwrap();
    let points: Vec<_> = doc
        .entities
        .iter()
        .filter_map(|e| match e {
            CadEntity::Line { layer, start, .. } if layer == "Make2D_Visible" => Some(start),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 3);
    assert!(points[0][0] > points[1][0] && points[0][1] > points[1][1]);
}
