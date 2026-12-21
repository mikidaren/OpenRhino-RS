//! Exercise the exchange writer through public parsing/edit/re-import, not
//! textual source matching. Full cross-reader audit is additionally run with
//! ezdxf on a generated native R2018 drawing.
use tomo_cad::{export_drawing_to_dxf, parse_dxf_str, CadEntity, DxfExchangeDrawing};

fn drawing() -> String {
    // Deliberately not tessellated: nested BLOCKs, a block-local ARC, MTEXT
    // with grouped chunks, a rational quadratic spline and a bulged polyline.
    let mut out = String::from(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n",
    );
    out += "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\n门窗\n70\n16\n62\n3\n6\nDASHED\n0\nENDTAB\n0\nENDSEC\n";
    out += "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nLeaf\n10\n2\n20\n3\n30\n4\n0\nARC\n5\nA1\n8\n0\n10\n1\n20\n2\n30\n3\n40\n4\n50\n20\n51\n140\n0\nENDBLK\n0\nBLOCK\n2\nTree\n10\n0\n20\n0\n30\n0\n0\nINSERT\n5\nA2\n2\nLeaf\n8\n0\n10\n0\n20\n0\n30\n0\n0\nENDBLK\n0\nENDSEC\n";
    out += "0\nSECTION\n2\nENTITIES\n0\nINSERT\n5\nB1\n2\nTree\n8\n门窗\n10\n20\n20\n30\n30\n0\n0\nMTEXT\n5\nB2\n8\n门窗\n10\n0\n20\n0\n30\n0\n40\n2\n3\nBlock:\n1\n Leaf\n";
    out += "0\nLWPOLYLINE\n5\nB3\n8\n门窗\n90\n3\n70\n1\n10\n0\n20\n0\n42\n0.5\n10\n10\n20\n0\n10\n10\n20\n10\n42\n-1\n";
    out += "0\nSPLINE\n5\nB4\n8\n门窗\n70\n4\n71\n2\n72\n6\n73\n3\n74\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n41\n1\n41\n0.75\n41\n1\n10\n0\n20\n0\n30\n0\n10\n5\n20\n2\n30\n0\n10\n10\n20\n0\n30\n0\n0\nENDSEC\n0\nEOF\n";
    out
}

#[test]
fn edited_layer_block_arc_and_reference_survive_document_reimport() {
    let mut drawing = DxfExchangeDrawing::parse(&drawing()).unwrap();
    drawing.set_layer_state("门窗", false, true, true).unwrap();
    drawing.set_radius("a1", 6.5).unwrap();
    drawing
        .set_insert_transform("B1", [1., 2., 3.], [-2., 4., 1.], 33.)
        .unwrap();
    let out = export_drawing_to_dxf(&drawing).unwrap();
    assert_eq!(DxfExchangeDrawing::parse(&out).unwrap(), drawing);
    let doc = parse_dxf_str(&out).unwrap();
    let layer = doc.layers.iter().find(|l| l.name == "门窗").unwrap();
    assert_eq!(
        (
            layer.aci_color,
            layer.visible,
            layer.frozen,
            layer.locked,
            &*layer.linetype
        ),
        (-3, false, true, true, "DASHED")
    );
    assert_eq!(doc.units.to_insunits(), 4);
    let b = &doc.blocks["Leaf"];
    assert_eq!(b.base_point, [2., 3., 4.]);
    assert!(
        matches!(&b.entities[0], CadEntity::Arc{ radius, start_deg, end_deg, .. } if (*radius,*start_deg,*end_deg)==(6.5,20.,140.))
    );
    assert!(
        matches!(&doc.entities[0], CadEntity::Insert{ block_name, insertion, scale, rotation_deg, .. }
        if block_name == "Tree" && *insertion == [1.,2.,3.] && *scale == [-2.,4.,1.] && *rotation_deg == 33.)
    );
}

#[test]
fn edited_bulges_poles_and_chunked_mtext_survive_reimport() {
    let mut d = DxfExchangeDrawing::parse(&drawing()).unwrap();
    let message = "工程分层标注".repeat(70);
    d.set_text_content("B2", &message).unwrap();
    d.set_polyline_bulge("B3", 1, -0.5).unwrap();
    d.set_spline_control_point("B4", 1, [5., 6., 1.]).unwrap();
    let output = export_drawing_to_dxf(&d).unwrap();
    let model = parse_dxf_str(&output).unwrap();
    assert!(model
        .entities
        .iter()
        .any(|v| matches!(v, CadEntity::Text{text,..} if text == &message)));
    assert!(model.entities.iter().any(
        |v| matches!(v, CadEntity::Spline{control_points,..} if control_points[1]==[5.,6.,1.])
    ));
    let lw = model
        .entities
        .iter()
        .find_map(|v| match v {
            CadEntity::Polyline { points, .. } => Some(points),
            _ => None,
        })
        .unwrap();
    assert!(lw
        .iter()
        .any(|p| p[0] < 10. && p[0] > 5. && p[1] > 1. && p[1] < 9.));
    assert_eq!(DxfExchangeDrawing::parse(&output).unwrap(), d);
}

#[test]
fn failed_edits_are_atomic_and_do_not_change_any_records() {
    let mut d = DxfExchangeDrawing::parse(&drawing()).unwrap();
    let before = d.clone();
    assert!(d.set_radius("A1", f64::NAN).is_err());
    assert!(d.set_radius("B1", 1.).is_err());
    assert!(d
        .set_insert_transform("B1", [0.; 3], [1., 0., 1.], 0.)
        .is_err());
    assert!(d.set_text_content("B2", "bad\n0\nEOF").is_err());
    assert!(d.set_spline_control_point("B4", 4, [3.; 3]).is_err());
    assert!(d.set_polyline_bulge("B3", 4, 1.).is_err());
    assert!(d.set_layer_state("missing", false, false, false).is_err());
    assert_eq!(d, before);
}

#[test]
fn rejects_truncated_envelopes_duplicate_sections_and_invalid_numeric_streams() {
    for s in [
        "0\nSECTION\n2\n",
        "0\nSECTION\n2\nENTITIES\n0\nEOF\n",
        "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n",
        "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nNaN\n0\nENDSEC\n0\nEOF\n",
        "0\nSECTION\n2\nENTITIES\nx\n1\n0\nENDSEC\n0\nEOF\n",
        "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n0\nLINE\n",
    ] {
        assert!(DxfExchangeDrawing::parse(s).is_err(), "accepted {s:?}");
    }
}

#[test]
fn author_new_curves_into_model_and_block_without_flattening_or_handle_collision() {
    use tomo_cad::DxfAuthoredCurve;
    let input = drawing()
        .replace("9\n$INSUNITS", "9\n$HANDSEED\n5\n50\n9\n$INSUNITS")
        .replace("0\nENDTAB\n0\nENDSEC", "0\nENDTAB\n0\nTABLE\n2\nBLOCK_RECORD\n0\nBLOCK_RECORD\n5\n20\n2\n*Model_Space\n0\nBLOCK_RECORD\n5\n21\n2\nLeaf\n0\nENDTAB\n0\nENDSEC")
        .replace("0\nBLOCK\n2\nLeaf", "0\nBLOCK\n330\n21\n2\nLeaf");
    let mut d = DxfExchangeDrawing::parse(&input).unwrap();
    let circle = DxfAuthoredCurve::Circle {
        center_ocs: [1., 2., 3.],
        normal: [0., 0., 1.],
        radius: 7.,
    };
    let ellipse = DxfAuthoredCurve::Ellipse {
        center: [5., 1., 2.],
        major_axis: [3., 4., 0.],
        normal: [0., 0., 1.],
        minor_ratio: 0.25,
        start: 0.5,
        end: 2.,
    };
    let a = d.append_curve(None, "门窗", &circle).unwrap();
    let b = d.append_curve(Some("Leaf"), "门窗", &ellipse).unwrap();
    assert_eq!(a, "B5");
    assert_eq!(b, "B6"); // stale source seed must not collide
    let snapshot = d.clone();
    assert!(d.append_curve(Some("missing"), "门窗", &circle).is_err());
    assert!(d
        .append_curve(
            None,
            "门窗",
            &DxfAuthoredCurve::Circle {
                center_ocs: [0.; 3],
                normal: [0.; 3],
                radius: 3.
            }
        )
        .is_err());
    assert_eq!(d, snapshot);
    let out = export_drawing_to_dxf(&d).unwrap();
    let model = parse_dxf_str(&out).unwrap();
    assert!(matches!(model.entities.last().unwrap(),CadEntity::Circle{radius,..} if *radius==7.));
    assert!(
        matches!(model.blocks["Leaf"].entities.last().unwrap(),CadEntity::Ellipse{minor_ratio,start_param,end_param,..} if (*minor_ratio,*start_param,*end_param)==(0.25,0.5,2.))
    );
    let mut reread = DxfExchangeDrawing::parse(&out).unwrap();
    assert_eq!(reread, d);
    assert_eq!(reread.append_curve(None, "门窗", &circle).unwrap(), "B7");
}

#[test]
fn stale_attribute_transforms_and_ambiguous_handles_are_atomic_errors() {
    let input = drawing().replace("5\nB1\n2\nTree", "5\nB1\n66\n1\n2\nTree");
    let mut d = DxfExchangeDrawing::parse(&input).unwrap();
    let original = d.clone();
    assert!(d
        .set_insert_transform("B1", [2.; 3], [-1.; 3], 45.)
        .is_err());
    assert_eq!(d, original);
    let bad = drawing().replace("5\nA2\n", "5\nA1\n");
    let mut d = DxfExchangeDrawing::parse(&bad).unwrap();
    let original = d.clone();
    assert!(d.set_radius("A1", 2.).is_err());
    assert_eq!(d, original);
}

#[test]
fn checked_mtext_respects_encoding_and_blocks_retain_dependent_records() {
    let mut d = DxfExchangeDrawing::parse(&drawing().replace("AC1032", "AC1015")).unwrap();
    d.set_text_content("B2", "窗门").unwrap();
    d.set_entity_layer("A1", "门窗").unwrap();
    assert!(d.set_entity_layer("B2", "not defined").is_err());
    let s = export_drawing_to_dxf(&d).unwrap();
    // Read serialized record values, not Vue/Rust source. R2000 group data
    // cannot store UTF-8-in-ANSI or literal CR/LF.
    let pairs: Vec<_> = s
        .lines()
        .collect::<Vec<_>>()
        .chunks_exact(2)
        .map(|p| (p[0], p[1]))
        .collect();
    assert!(pairs.contains(&("1", "\\U+7A97\\U+95E8")));
    let model = parse_dxf_str(&s).unwrap();
    assert_eq!(model.blocks["Leaf"].entities[0].layer(), "门窗");
}

#[test]
fn escaped_chinese_layer_names_resolve_without_replacing_stored_spelling() {
    let input = drawing()
        .replace("AC1032", "AC1015")
        .replace("门窗", "\\U+95E8\\U+7A97");
    let mut d = DxfExchangeDrawing::parse(&input).unwrap();
    d.set_layer_state("门窗", false, true, true).unwrap();
    d.set_entity_layer("A1", "门窗").unwrap();
    let output = export_drawing_to_dxf(&d).unwrap();
    assert_eq!(DxfExchangeDrawing::parse(&output).unwrap(), d);
    let doc = parse_dxf_str(&output).unwrap();
    assert!(doc
        .layers
        .iter()
        .any(|l| l.name == "门窗" && !l.visible && l.frozen && l.locked));
    assert_eq!(doc.blocks["Leaf"].entities[0].layer(), "门窗");
    assert!(output
        .lines()
        .collect::<Vec<_>>()
        .chunks_exact(2)
        .any(|p| p == ["8", "\\U+95E8\\U+7A97"]));
}

#[test]
fn checked_scene_writer_preserves_small_z_layer_flags_and_scaled_text_height() {
    use tomo_cad::{
        try_export_scene_to_dxf, CadExportOptions, CadSceneCurve, CadSceneLayer, CadSceneText,
    };
    let curve = CadSceneCurve {
        id: "C".into(),
        name: "section".into(),
        kind: "polyline".into(),
        layer: "结构".into(),
        color: [10, 20, 30],
        points: vec![[0., 0., 0.], [3., 0., 1e-8], [6., 0., 0.]],
        closed: false,
    };
    let layer = CadSceneLayer {
        name: "结构".into(),
        color: [255, 0, 0],
        visible: false,
        frozen: true,
        locked: true,
    };
    let txt = CadSceneText {
        id: "T".into(),
        name: "note".into(),
        kind: "text".into(),
        layer: "结构".into(),
        color: [255; 3],
        position: [0.; 3],
        text: "剖面注".into(),
        height: 2.,
        rotation_deg: 45.,
    };
    let opts = CadExportOptions {
        unit_scale: 1000.,
        ..Default::default()
    };
    let out = try_export_scene_to_dxf(
        std::slice::from_ref(&curve),
        &[],
        std::slice::from_ref(&txt),
        std::slice::from_ref(&layer),
        &opts,
    )
    .unwrap();
    assert!(out.is_ascii());
    let doc = parse_dxf_str(&out).unwrap();
    let l = doc.layers.iter().find(|l| l.name == "结构").unwrap();
    assert!(l.frozen && l.locked && !l.visible);
    assert!(matches!(&doc.entities[0],CadEntity::Polyline{points,..} if points[1][2]==1e-8*1000.));
    assert!(
        matches!(&doc.entities[1],CadEntity::Text{text,height,..} if text=="剖面注" && *height==2000.)
    );
    let mut bad = curve.clone();
    bad.points[1][0] = f64::NAN;
    assert!(try_export_scene_to_dxf(&[bad], &[], &[], &[], &opts).is_err());
    let mut bad_text = txt;
    bad_text.text = "A\n0\nENDSEC".into();
    assert!(try_export_scene_to_dxf(&[], &[], &[bad_text], &[], &opts).is_err());
}
