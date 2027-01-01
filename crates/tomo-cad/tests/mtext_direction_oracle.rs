use tomo_cad::exact_curves::ExactDxfUnitPolicy;
use tomo_cad::exact_dxf_profile::label_locator::inspect_dxf_label_locators;
use tomo_cad::{CadEntity, CadImportOptions, import_dxf_to_scene, inspect_dxf};

fn drawing(blocks: &str, entities: &str) -> String {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
    )
}
fn mtext(id: &str, text: &str, fields: &str) -> String {
    format!(
        "0\nMTEXT\n5\n{id}\n8\n0\n100\nAcDbMText\n10\n1\n20\n2\n30\n0\n40\n1\n1\n{text}\n{fields}"
    )
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}
fn same_direction(v: [f64; 3], expected: [f64; 3]) {
    for (a, b) in v.into_iter().zip(expected) {
        close(a, b);
    }
}
#[test]
fn mtext_degrees_and_direction_precedence_agree_across_preview_and_locator() {
    // Same cases as the pinned independent ezdxf R2013 differential fixture:
    // scalar degrees, redundant vector before angle, negative and default.
    let entities = mtext("30", "rotation 90", "50\n90\n")
        + &mtext("31", "direction vector", "11\n1\n21\n1\n31\n0\n50\n20\n")
        + &mtext("32", "negative rotation", "50\n-30\n")
        + &mtext("33", "default", "")
        + "0\nLINE\n5\n34\n8\n0\n10\n0\n20\n0\n30\n0\n11\n10\n21\n10\n31\n0\n"
        + "0\nTEXT\n5\n35\n8\n0\n10\n1\n20\n2\n30\n0\n40\n1\n1\nplain text\n50\n60\n";
    let dxf = drawing("", &entities);
    let doc = inspect_dxf(&dxf).unwrap();
    let scene = import_dxf_to_scene(&dxf, &CadImportOptions::default()).unwrap();
    let labels =
        inspect_dxf_label_locators(dxf.as_bytes(), ExactDxfUnitPolicy::RequireInsunits, 0, 32)
            .unwrap();
    assert_eq!(doc.entities.len(), 6);
    assert_eq!(scene.curves.len(), 1);
    assert_eq!(scene.texts.len(), 5);
    for (text, angle) in [
        ("rotation 90", 90.),
        ("direction vector", 45.),
        ("negative rotation", -30.),
        ("default", 0.),
        ("plain text", 60.),
    ] {
        let item = doc
            .entities
            .iter()
            .find_map(|e| match e {
                CadEntity::Text {
                    text: t,
                    rotation_deg,
                    ..
                } if t == text => Some(*rotation_deg),
                _ => None,
            })
            .unwrap();
        close(item, angle);
        let preview = scene.texts.iter().find(|r| r.text == text).unwrap();
        close(preview.rotation_deg, angle);
        let label = labels
            .rows
            .iter()
            .find(|r| r.raw_text.as_deref() == Some(text))
            .unwrap();
        let expected = [
            f64::cos(angle.to_radians()),
            f64::sin(angle.to_radians()),
            0.,
        ];
        same_direction(
            label
                .direction_evidence
                .as_ref()
                .unwrap()
                .world_text_or_baseline_direction
                .unwrap(),
            expected,
        );
        assert_eq!(label.source_world_anchor_xyz, Some([1., 2., 0.]));
    }
    assert_eq!(
        labels
            .rows
            .iter()
            .find(|r| r.source.handle.as_deref() == Some("31"))
            .unwrap()
            .direction_evidence
            .as_ref()
            .unwrap()
            .raw_group50_values,
        vec![20.]
    );
    assert!(doc.entities.iter().any(
        |e| matches!(e,CadEntity::Line{start,end,..} if *start==[0.,0.,0.]&&*end==[10.,10.,0.])
    ));
}
#[test]
fn mtext_ocs_nonunit_normal_and_reflected_rotated_occurrence_use_existing_placement() {
    let block_text = mtext("11", "inside", "11\n1\n21\n1\n31\n0\n50\n20\n");
    let blocks = format!(
        "0\nBLOCK\n5\n10\n8\n0\n2\nLabel\n10\n0\n20\n0\n30\n0\n{block_text}0\nENDBLK\n5\n12\n"
    );
    let entities = mtext("20", "nonunit -Z", "210\n0\n220\n0\n230\n-2\n50\n30\n")
        + "0\nINSERT\n5\n30\n8\n0\n2\nLabel\n10\n10\n20\n20\n30\n0\n41\n-2\n42\n3\n43\n1\n50\n90\n";
    let dxf = drawing(&blocks, &entities);
    let labels =
        inspect_dxf_label_locators(dxf.as_bytes(), ExactDxfUnitPolicy::RequireInsunits, 0, 32)
            .unwrap();
    let get = |text: &str| {
        labels
            .rows
            .iter()
            .find(|r| r.raw_text.as_deref() == Some(text))
            .unwrap()
    };
    // OCS -Z uses -X,+Y; authored degree angle thirty.
    let normal = get("nonunit -Z");
    same_direction(
        normal
            .direction_evidence
            .as_ref()
            .unwrap()
            .world_text_or_baseline_direction
            .unwrap(),
        [-3f64.sqrt() / 2., 0.5, 0.],
    );
    let nested = get("inside");
    let length = 13f64.sqrt();
    same_direction(
        nested
            .direction_evidence
            .as_ref()
            .unwrap()
            .world_text_or_baseline_direction
            .unwrap(),
        [-3. / length, -2. / length, 0.],
    );
    assert_eq!(nested.source_world_anchor_xyz, Some([4., 18., 0.]));
    let scene = import_dxf_to_scene(&dxf, &CadImportOptions::default()).unwrap();
    for text in ["nonunit -Z", "inside"] {
        let angle = scene
            .texts
            .iter()
            .find(|r| r.text == text)
            .unwrap()
            .rotation_deg
            .to_radians();
        same_direction(
            [angle.cos(), angle.sin(), 0.],
            get(text)
                .direction_evidence
                .as_ref()
                .unwrap()
                .world_text_or_baseline_direction
                .unwrap(),
        );
    }
}
#[test]
fn malformed_mtext_direction_does_not_fabricate_source_evidence() {
    let dxf = drawing(
        "",
        &(mtext("30", "zero vector", "11\n0\n21\n0\n31\n0\n50\n90\n")
            + &mtext("31", "duplicate angles", "50\n10\n50\n20\n")
            + &mtext("32", "column data", "75\n2\n50\n12\n")),
    );
    let labels =
        inspect_dxf_label_locators(dxf.as_bytes(), ExactDxfUnitPolicy::RequireInsunits, 0, 32)
            .unwrap();
    assert_eq!(labels.rows.len(), 3);
    assert!(labels.rows.iter().all(|r| {
        r.direction_evidence
            .as_ref()
            .unwrap()
            .world_text_or_baseline_direction
            .is_none()
    }));
}

#[test]
fn embedded_column_height_group50_does_not_override_primary_mtext_orientation() {
    // Embedded column metadata may contain duplicate vectors and group 50
    // values; it is not the entity's primary orientation.
    let a = mtext(
        "30",
        "column with angle",
        "50\n90\n101\nEmbedded Object\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n50\n15\n50\n20\n",
    );
    let b = mtext(
        "31",
        "column with vector",
        "11\n1\n21\n1\n31\n0\n50\n20\n101\nEmbedded Object\n50\n8\n",
    );
    let dxf = drawing("", &(a + &b));
    let labels =
        inspect_dxf_label_locators(dxf.as_bytes(), ExactDxfUnitPolicy::RequireInsunits, 0, 32)
            .unwrap();
    same_direction(
        labels.rows[0]
            .direction_evidence
            .as_ref()
            .unwrap()
            .world_text_or_baseline_direction
            .unwrap(),
        [0., 1., 0.],
    );
    same_direction(
        labels.rows[1]
            .direction_evidence
            .as_ref()
            .unwrap()
            .world_text_or_baseline_direction
            .unwrap(),
        [2f64.sqrt() / 2., 2f64.sqrt() / 2., 0.],
    );
    assert_eq!(
        labels.rows[0]
            .direction_evidence
            .as_ref()
            .unwrap()
            .raw_group50_values,
        vec![90., 15., 20.]
    );
    assert_eq!(
        labels.rows[1]
            .direction_evidence
            .as_ref()
            .unwrap()
            .raw_group50_values,
        vec![20., 8.]
    );
    let doc = inspect_dxf(&dxf).unwrap();
    for (e, expected) in doc.entities.iter().zip([90., 45.]) {
        let CadEntity::Text { rotation_deg, .. } = e else {
            panic!("expected text")
        };
        close(*rotation_deg, expected);
    }
}
