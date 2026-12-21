use tomo_cad::{inspect_dxf, CadAnnotationData, CadEntity};

fn dxf(blocks: &str, entities: &str) -> String {
    format!("0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
}

#[test]
fn mtext_joins_unicode_across_chunks_and_separates_exact_source_from_plain_label() {
    let drawing=dxf("","0\nMTEXT\n5\n1A\n8\n注记\n7\n宋体\n10\n1\n20\n2\n40\n3.5\n3\n {\\fSimSun;\\U+\n1\n5899}\\P\\L尺寸\\l\\~%%p5\\S1#2;\\{A\\} \n");
    let doc = inspect_dxf(&drawing).unwrap();
    let a = &doc.annotations[0];
    let CadAnnotationData::Text {
        multiline,
        raw_text,
        display_text,
        style,
    } = &a.data
    else {
        panic!("not text")
    };
    assert!(*multiline);
    assert_eq!(style.as_deref(), Some("宋体"));
    assert_eq!(
        raw_text,
        " {\\fSimSun;\\U+5899}\\P\\L尺寸\\l\\~%%p5\\S1#2;\\{A\\} "
    );
    assert_eq!(display_text, " 墙 尺寸 ±51/2{A} ");
    assert_eq!(a.handle.as_deref(), Some("1A"));
    let CadEntity::Text { text, .. } = &doc.entities[0] else {
        panic!("no scene text")
    };
    assert_eq!(text, display_text);
}

#[test]
fn single_line_text_handles_surrogates_but_preserves_literal_braces_and_backslash_commands() {
    let drawing = dxf(
        "",
        "0\nTEXT\n8\n\\U+95E8\n10\n0\n20\n0\n1\n{\\U+D83D\\U+DE00} %%d C:\\Project \\U+D800\n",
    );
    let doc = inspect_dxf(&drawing).unwrap();
    let a = &doc.annotations[0];
    assert_eq!(a.layer, "门");
    let CadEntity::Text { text, layer, .. } = &doc.entities[0] else {
        panic!("no scene text")
    };
    assert_eq!(layer, &a.layer);
    assert_eq!(text, "{😀} ° C:\\Project \\U+D800");
}

#[test]
fn dimension_preserves_suppressed_override_definition_block_space_and_points() {
    let ents="0\nDIMENSION\n5\nA1\n8\n轴网标注\n67\n1\n410\n一层平面\n70\n33\n2\n*D2\n3\n建筑毫米\n1\n \n10\n2.5\n20\n8\n11\n3\n21\n4\n31\n5\n42\n19.25\n";
    let doc = inspect_dxf(&dxf("", ents)).unwrap();
    let a = &doc.annotations[0];
    assert!(a.is_dimension_or_leader());
    assert!(a.paper_space);
    assert_eq!(a.layout.as_deref(), Some("一层平面"));
    assert!(a.block_name.is_none());
    let CadAnnotationData::Dimension {
        type_flags,
        graphics_block,
        style,
        text_override,
        actual_measurement,
        definition_point_wcs,
        text_midpoint_ocs,
    } = &a.data
    else {
        panic!("not a dimension")
    };
    assert_eq!(
        (
            *type_flags,
            graphics_block.as_deref(),
            style.as_deref(),
            text_override.as_deref()
        ),
        (33, Some("*D2"), Some("建筑毫米"), Some(" "))
    );
    assert_eq!(*actual_measurement, Some(19.25));
    assert_eq!(*definition_point_wcs, Some([2.5, 8., 0.]));
    assert_eq!(*text_midpoint_ocs, Some([3., 4., 5.]));
    assert!(doc.entities.is_empty());
    assert_eq!(
        doc.layers
            .iter()
            .find(|l| l.name == "轴网标注")
            .unwrap()
            .entity_count,
        1
    );
}

#[test]
fn leaders_keep_ordered_vertices_and_distinct_definition_ownership() {
    let leader="0\nLEADER\n5\nAA1\n8\n引线\n3\n标准\n71\n1\n72\n0\n76\n2\n10\n9\n20\n2\n30\n1\n10\n5\n20\n3\n30\n0\n340\n1FF\n";
    let blocks = format!("0\nBLOCK\n102\n{{VENDOR\n2\nnot-owner\n102\n}}\n2\n\\U+95E8\n10\n0\n20\n0\n{leader}0\nENDBLK\n");
    let doc = inspect_dxf(&dxf(&blocks, "")).unwrap();
    let a = &doc.annotations[0];
    assert_eq!(doc.annotations.len(), 1);
    assert_eq!(a.block_name.as_deref(), Some("门"));
    let CadAnnotationData::Leader {
        vertices_wcs,
        annotation_handle,
        arrow_enabled,
        path_type,
        style,
    } = &a.data
    else {
        panic!("not a leader")
    };
    assert_eq!(vertices_wcs, &[[9., 2., 1.], [5., 3., 0.]]);
    assert_eq!(
        (
            annotation_handle.as_deref(),
            *arrow_enabled,
            *path_type,
            style.as_deref()
        ),
        (Some("1FF"), Some(true), Some(0), Some("标准"))
    );
    assert_eq!(a.fields.iter().filter(|(code, _)| *code == 10).count(), 2);
}

#[test]
fn malformed_annotation_never_becomes_zero_geometry_or_partial_success() {
    for (kind, fields, group) in [
        ("DIMENSION", "70\nx\n", "70"),
        ("DIMENSION", "70\n32\n67\n3\n", "67"),
        ("LEADER", "72\n9\n10\n1\n20\n2\n10\n3\n20\n4\n", "72"),
        ("DIMENSION", "70\n32\n42\nNaN\n", "42"),
        ("LEADER", "76\n7\n10\n1\n20\n2\n10\n3\n20\n4\n", "76"),
        ("LEADER", "10\n0\n20\n2\n10\n3\n", "10"),
        ("LEADER", "10\n0\n20\n2\n10\n3\n20\ninf\n", "20"),
    ] {
        let drawing = dxf("", &format!("0\n{kind}\n5\n7B\n{fields}"));
        let e = inspect_dxf(&drawing).unwrap_err().to_string();
        assert!(
            e.contains(&format!("group {group}"))
                && ((e.contains(kind) && e.contains("7B")) || e.contains("at line")),
            "{e}"
        );
    }
}

#[test]
fn layer_state_keeps_signed_aci_and_truecolor_in_either_tag_order() {
    for attrs in ["420\n1122867\n62\n-4\n", "62\n-4\n420\n1122867\n"] {
        let text = format!("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\n\\U+5899\n70\n5\n6\nDASHED\n{attrs}0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n墙\n10\n0\n20\n0\n11\n1\n21\n0\n0\nENDSEC\n0\nEOF\n");
        let doc = inspect_dxf(&text).unwrap();
        let layer = doc.layers.iter().find(|l| l.name == "墙").unwrap();
        assert_eq!(
            (layer.aci_color, layer.visible, layer.frozen, layer.locked),
            (-4, false, true, true)
        );
        assert_eq!(layer.rgb, [0x11, 0x22, 0x33]);
        assert_eq!(layer.linetype, "DASHED");
        assert_eq!(layer.entity_count, 1);
    }
}

#[test]
fn application_owned_tags_are_retained_but_never_become_dimension_values() {
    let ents = "0\nDIMENSION\n5\n1A\n102\n{EXT_DATA\n8\nnot-a-layer\n1\nmisleading override\n10\n123\n20\n456\n70\n8\n102\n}\n8\n标注\n1\n<>\n10\n1\n20\n2\n70\n32\n1001\nMYAPP\n1000\nxdata\n";
    let doc = inspect_dxf(&dxf("", ents)).unwrap();
    let a = &doc.annotations[0];
    assert_eq!(a.layer, "标注");
    let CadAnnotationData::Dimension {
        type_flags,
        text_override,
        definition_point_wcs,
        ..
    } = &a.data
    else {
        panic!("not dimension")
    };
    assert_eq!(
        (*type_flags, text_override.as_deref(), *definition_point_wcs),
        (32, Some("<>"), Some([1., 2., 0.]))
    );
    assert!(a
        .fields
        .iter()
        .any(|(g, s)| *g == 1 && s == "misleading override"));
    assert!(a.fields.iter().any(|(g, s)| *g == 1000 && s == "xdata"));
    for control in ["102\n{MISSING_END\n", "102\n}\n"] {
        let err = inspect_dxf(&dxf("", &format!("0\nDIMENSION\n70\n32\n{control}"))).unwrap_err();
        assert!(err.to_string().contains("102"));
    }
}
