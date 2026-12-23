//! Explicit source-layer and literal role binding, not construction semantics.
use super::*;

pub struct ArchiveRoleLayerClaim<'a> {
    pub role: &'a str,
    /// Match the exact archived short Layer name. No case folding, trimming,
    /// hierarchical path expansion, geometry matching or model inference.
    pub exact_layer_name: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Native3dmRoleObjectKind {
    LineCurve,
    PolylineCurve,
    NurbsSurface,
    /// Identifies an archive carrier; not a native TOMO3D body certificate.
    RawExtrusionCarrier,
    TextDot,
    OtherArchiveClass,
}

/// Local inventory of a carrier in a layer that was not included in
/// reviewed claims. No role inference, import eligibility or geometry proof.
pub struct ArchiveLocalUnboundMember {
    pub object_id: [u8; 16],
    pub layer_id: [u8; 16],
    pub kind: Native3dmRoleObjectKind,
}
pub struct Native3dmRoleObject {
    object_id: [u8; 16],
    object_table_ordinal: usize,
    geometry_class_id: [u8; 16],
    archive_object_kind: u64,
    kind: Native3dmRoleObjectKind,
}

impl Native3dmRoleObject {
    pub fn object_id(&self) -> [u8; 16] {
        self.object_id
    }
    pub fn object_table_ordinal(&self) -> usize {
        self.object_table_ordinal
    }
    pub fn geometry_class_id(&self) -> [u8; 16] {
        self.geometry_class_id
    }
    pub fn archive_object_kind(&self) -> u64 {
        self.archive_object_kind
    }
    pub fn kind(&self) -> Native3dmRoleObjectKind {
        self.kind
    }
}

pub struct Native3dmRoleLayerMatch {
    role: String,
    exact_layer_name: String,
    layer_index: i32,
    layer_id: [u8; 16],
    objects: Vec<Native3dmRoleObject>,
}

impl Native3dmRoleLayerMatch {
    pub fn role(&self) -> &str {
        &self.role
    }
    pub fn exact_layer_name(&self) -> &str {
        &self.exact_layer_name
    }
    pub fn layer(&self) -> (i32, [u8; 16]) {
        (self.layer_index, self.layer_id)
    }
    pub fn objects(&self) -> &[Native3dmRoleObject] {
        &self.objects
    }
}

/// Non-serializable proof bound to one in-process original source. A matching
/// role proves only that a caller-supplied layer claim and actual literal
/// object-attribute UserStrings agree; not BIM or construction role validity,
/// permission, compatibility, completeness, or N10 object independence.
pub struct Native3dmRoleLayerEvidence<'a> {
    source: &'a Native3dmLocalReference,
    source_sha256: [u8; 32],
    rows: Vec<Native3dmRoleLayerMatch>,
    unbound_layer_count: usize,
    unbound_object_count: usize,
}

impl<'a> Native3dmRoleLayerEvidence<'a> {
    pub(super) fn source(&self) -> &'a Native3dmLocalReference {
        self.source
    }
    pub fn source_sha256(&self) -> [u8; 32] {
        self.source_sha256
    }
    pub fn archive_version(&self) -> u32 {
        self.source.archive_version()
    }
    pub fn table_coverage(&self) -> &Native3dmTableCoverage {
        self.source.table_coverage()
    }
    pub fn matches(&self) -> &[Native3dmRoleLayerMatch] {
        &self.rows
    }
    pub fn unbound_layer_count(&self) -> usize {
        self.unbound_layer_count
    }
    pub fn unbound_object_count(&self) -> usize {
        self.unbound_object_count
    }
    /// Exact immutable source inventory, not inferred by subtraction. Local
    /// reference browsing only; an inconsistent index refuses the entire result.
    pub fn unbound_members(&self) -> R<Vec<ArchiveLocalUnboundMember>> {
        let bound: BTreeSet<_> = self.rows.iter().map(|r| r.layer_index).collect();
        let mut out = Vec::new();
        for o in self.source.source_index.objects() {
            if bound.contains(&o.layer_index) {
                continue;
            }
            let layer_id = *self
                .source
                .layer_ids
                .get(&o.layer_index)
                .ok_or_else(|| bad("unbound member missing exact layer"))?;
            out.push(ArchiveLocalUnboundMember {
                object_id: o.id,
                layer_id,
                kind: classify(o.class_id, o.kind),
            });
        }
        if out.len() != self.unbound_object_count {
            return Err(bad("unbound member inventory changed"));
        }
        Ok(out)
    }
}

impl Native3dmLocalReference {
    /// The trusted local host hashes the exact retained bytes. The expected
    /// pin must come from a trusted host selection, never a proposal/model.
    /// A selected layer is atomic: every object must carry the literal
    /// ObjectAttributes key "role" with the exact declared value.
    pub fn bind_archive_local_role_layers(
        &self,
        claims: &[ArchiveRoleLayerClaim<'_>],
        expected_source_sha256: [u8; 32],
        sha256: impl FnOnce(&[u8]) -> R<[u8; 32]>,
    ) -> R<Native3dmRoleLayerEvidence<'_>> {
        if expected_source_sha256 == [0; 32] || sha256(&self.original)? != expected_source_sha256 {
            return Err(bad(
                "archive-local role-layer source SHA-256 mismatch or missing pin",
            ));
        }
        let mut rows = match_claims(claims, &self.layer_names, &self.layer_ids)?;
        let row_by_layer: BTreeMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| (row.layer_index, i))
            .collect();

        // The secure reference intake already parsed and checked these lists.
        // Index ObjectAttributes once; no repeated full list scan per object.
        let mut literal_roles = BTreeMap::new();
        for text in self.standard_attribute_text_lists() {
            if let Some((_, role)) = text.local_entries().iter().find(|(k, _)| k == "role") {
                if literal_roles
                    .insert(text.owner_id, (text.class_id, role.as_str()))
                    .is_some()
                {
                    return Err(bad("duplicate archive-local attribute role owner"));
                }
            }
        }
        let unbound_object_count = assign_objects(
            self.source_index.objects(),
            &mut rows,
            &row_by_layer,
            &literal_roles,
        )?;
        if rows.iter().any(|r| r.objects.is_empty()) {
            return Err(unsupported(
                "claimed archive-local role layer has no objects",
            ));
        }
        Ok(Native3dmRoleLayerEvidence {
            source: self,
            source_sha256: expected_source_sha256,
            unbound_layer_count: self.layer_names.len() - rows.len(),
            unbound_object_count,
            rows,
        })
    }
}

fn match_claims(
    claims: &[ArchiveRoleLayerClaim<'_>],
    layers: &BTreeMap<i32, String>,
    ids: &BTreeMap<i32, [u8; 16]>,
) -> R<Vec<Native3dmRoleLayerMatch>> {
    if claims.is_empty() || claims.len() > 128 {
        return Err(unsupported("archive-local role-layer claim budget"));
    }
    let valid_text = |s: &str| {
        !s.chars().all(char::is_whitespace) && s.len() <= 1024 && !s.chars().any(char::is_control)
    };
    let mut exact_index = BTreeMap::new();
    for (&index, name) in layers {
        // Leave ambiguity in the index, and refuse it if claimed. Unbound
        // layers may legitimately share the same short name across branches.
        exact_index
            .entry(name.as_str())
            .and_modify(|v| *v = None)
            .or_insert(Some(index));
    }
    let mut roles = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut rows = Vec::with_capacity(claims.len());
    for c in claims {
        if !valid_text(c.role) || !valid_text(c.exact_layer_name) {
            return Err(bad("invalid or blank archive-local role-layer claim"));
        }
        if !roles.insert(c.role) || !names.insert(c.exact_layer_name) {
            return Err(bad("duplicate archive-local role or layer claim"));
        }
        let index = match exact_index.get(c.exact_layer_name) {
            Some(Some(i)) => *i,
            Some(None) => return Err(unsupported("ambiguous exact archive-local role layer name")),
            None => return Err(unsupported("exact archive-local role layer name not found")),
        };
        let layer_id = *ids
            .get(&index)
            .ok_or_else(|| bad("missing archive-local role layer UUID"))?;
        rows.push(Native3dmRoleLayerMatch {
            role: c.role.into(),
            exact_layer_name: c.exact_layer_name.into(),
            layer_index: index,
            layer_id,
            objects: Vec::new(),
        });
    }
    rows.sort_by(|a, b| a.role.cmp(&b.role));
    Ok(rows)
}

fn assign_objects(
    objects: &[reference_source_index::IndexedReferenceObject],
    rows: &mut [Native3dmRoleLayerMatch],
    row_by_layer: &BTreeMap<i32, usize>,
    roles: &BTreeMap<[u8; 16], ([u8; 16], &str)>,
) -> R<usize> {
    let mut unbound = 0usize;
    for (ordinal, obj) in objects.iter().enumerate() {
        if let Some(&i) = row_by_layer.get(&obj.layer_index) {
            let (text_class, role) = roles.get(&obj.id).ok_or_else(|| {
                unsupported("selected archive-local object lacks literal attribute role")
            })?;
            if *text_class != obj.class_id || *role != rows[i].role.as_str() {
                return Err(unsupported(
                    "archive-local object attribute role does not match exact layer claim",
                ));
            }
            rows[i].objects.push(Native3dmRoleObject {
                object_id: obj.id,
                object_table_ordinal: ordinal,
                geometry_class_id: obj.class_id,
                archive_object_kind: obj.kind,
                kind: classify(obj.class_id, obj.kind),
            });
        } else {
            unbound += 1;
        }
    }
    Ok(unbound)
}

fn classify(id: [u8; 16], kind: u64) -> Native3dmRoleObjectKind {
    use Native3dmRoleObjectKind::*;
    match (id, kind) {
        (
            [0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0],
            4,
        ) => LineCurve,
        (
            [0xe6, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0],
            4,
        ) => PolylineCurve,
        (UUID_SURFACE, 8) => NurbsSurface,
        (
            [0x75, 0x31, 0xf5, 0x36, 0xb8, 0x72, 0x47, 0x4d, 0xbf, 0x1f, 0xb4, 0xe6, 0xfc, 0x24, 0xf4, 0xb9],
            1073741824,
        ) => RawExtrusionCarrier,
        (
            [2, 0x83, 0x19, 0x74, 0xf4, 0xcd, 0x95, 0x4f, 0x96, 9, 0x6d, 0x68, 0x4f, 0x22, 0xab, 0x37],
            8192,
        ) => TextDot,
        _ => OtherArchiveClass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim<'a>(role: &'a str, exact_layer_name: &'a str) -> ArchiveRoleLayerClaim<'a> {
        ArchiveRoleLayerClaim {
            role,
            exact_layer_name,
        }
    }

    #[test]
    fn archive_role_layer_claims_require_unique_exact_text() {
        let layers = BTreeMap::from([
            (0, "构件_A".into()),
            (1, "named Layer".into()),
            (2, "duplicate".into()),
            (3, "duplicate".into()),
        ]);
        let ids = BTreeMap::from([(0, [1; 16]), (1, [2; 16]), (2, [3; 16]), (3, [4; 16])]);
        assert!(match_claims(
            &[claim("衬 板_2", "构件_A"), claim("other", "named Layer")],
            &layers,
            &ids
        )
        .is_ok());
        for claims in [
            vec![],
            vec![claim("", "构件_A")],
            vec![claim(" ", "构件_A")],
            vec![claim("one", "构件_a")],
            vec![claim("one", " named Layer")],
            vec![claim("one", "duplicate")],
            vec![claim("one", "构件_A"), claim("one", "named Layer")],
            vec![claim("one", "构件_A"), claim("two", "构件_A")],
        ] {
            assert!(match_claims(&claims, &layers, &ids).is_err());
        }
    }

    fn test_sha(data: &[u8]) -> R<[u8; 32]> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut p = Command::new("sha256sum")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(data).unwrap();
        let out = p.wait_with_output().unwrap();
        assert!(out.status.success());
        let h = std::str::from_utf8(&out.stdout)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        assert_eq!(h.len(), 64);
        Ok(std::array::from_fn(|i| {
            u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()
        }))
    }

    #[test]
    #[ignore = "requires independent public V7/V8 role-layer fixtures and sha256sum"]
    fn independently_authored_v7_v8_role_layer_claims_are_bound_to_literal_attrs() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_ROLE_LAYER_DIR").expect("fixture directory"),
        );
        let claim_rows = [claim("紧固 构件", "构件_A"), claim("封边_2", "边缘 B")];
        let mut earlier_sha = None;
        for version in [7, 8] {
            let raw = std::fs::read(dir.join(format!("matched-v{version}.3dm"))).unwrap();
            let sha = test_sha(&raw).unwrap();
            let file = open_native_3dm_local_reference(raw.clone()).unwrap();
            let result = file
                .bind_archive_local_role_layers(&claim_rows, sha, test_sha)
                .unwrap();
            assert_eq!(result.archive_version(), version * 10);
            assert_eq!(result.source_sha256(), sha);
            assert_eq!(result.matches().len(), 2);
            assert_eq!(result.unbound_object_count(), 1);
            assert_eq!(result.unbound_layer_count(), 2);
            let unbound = result.unbound_members().unwrap();
            assert_eq!(unbound.len(), 1);
            let raw_unbound = &file.source_index.objects()[2];
            assert_eq!(unbound[0].object_id, raw_unbound.id);
            assert_eq!(
                unbound[0].layer_id,
                file.layer_ids[&raw_unbound.layer_index]
            );
            assert!(result
                .matches()
                .iter()
                .all(|r| r.layer().1 != unbound[0].layer_id));
            for (role, layer_name, kind, ordinal) in [
                (
                    "紧固 构件",
                    "构件_A",
                    Native3dmRoleObjectKind::PolylineCurve,
                    0,
                ),
                (
                    "封边_2",
                    "边缘 B",
                    Native3dmRoleObjectKind::RawExtrusionCarrier,
                    1,
                ),
            ] {
                let row = result.matches().iter().find(|r| r.role() == role).unwrap();
                assert_eq!(row.exact_layer_name(), layer_name);
                assert_ne!(row.layer().1, [0; 16]);
                assert_eq!(row.objects().len(), 1);
                let object = &row.objects()[0];
                assert_ne!(object.object_id(), [0; 16]);
                assert_eq!(object.object_table_ordinal(), ordinal);
                assert_eq!(object.kind(), kind);
                assert_ne!(object.geometry_class_id(), [0; 16]);
            }
            if let Some(wrong) = earlier_sha {
                assert!(
                    matches!(file.bind_archive_local_role_layers(&claim_rows,wrong,test_sha),
                    Err(ref e) if e.to_string().contains("SHA-256"))
                );
            }
            earlier_sha = Some(sha);
            assert!(matches!(file.bind_archive_local_role_layers(
                &[claim("wrong","Empty role")],sha,test_sha,
            ), Err(ref e) if e.to_string().contains("has no objects")));
            for (variant, reason) in [
                ("mismatch", "does not match exact layer claim"),
                ("missing-attribute", "lacks literal attribute role"),
                ("ambiguous-layer", "ambiguous exact"),
            ] {
                let bad = std::fs::read(dir.join(format!("{variant}-v{version}.3dm"))).unwrap();
                let pin = test_sha(&bad).unwrap();
                let file = open_native_3dm_local_reference(bad).unwrap();
                assert!(
                    matches!(file.bind_archive_local_role_layers(&claim_rows,pin,test_sha),
                    Err(ref e) if e.to_string().contains(reason)),
                    "{variant}"
                );
            }
            assert!(file.into_original_archive() == raw);
            assert!(prepare_native_3dm_document(&raw).is_err());
        }
    }

    #[test]
    #[ignore = "requires operator-supplied local original-card/model directory, never uploads"]
    fn local_manifest_role_layers_match_original_cards_and_archive_attributes() {
        let root = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_LOCAL_ROLE_BINDING_DIR").expect("local fixture directory"),
        )
        .canonicalize()
        .unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("manifest.json")).unwrap()).unwrap();
        let raw_cards = std::fs::read_to_string(root.join("cards-01.jsonl")).unwrap();
        let mut cards = BTreeMap::new();
        for line in raw_cards.lines().filter(|s| !s.trim().is_empty()) {
            let card: serde_json::Value = serde_json::from_str(line).unwrap();
            let id = card["card_id"].as_str().unwrap().to_owned();
            assert!(cards.insert(id, card).is_none(), "duplicate source card");
        }
        let items = manifest["items"].as_array().unwrap();
        assert!(
            (1..=8).contains(&items.len()),
            "bounded local model manifest"
        );
        let mut paths = BTreeSet::new();
        for (idx, item) in items.iter().enumerate() {
            let card_id = item["card_id"].as_str().unwrap();
            let card = cards.get(card_id).expect("manifest requires original card");
            let roles: BTreeSet<_> = card["components"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["role"].as_str().unwrap())
                .collect();
            let role_layers = item["role_layers"].as_object().unwrap();
            let claims: Vec<_> = role_layers
                .iter()
                .map(|(role, layer)| {
                    assert!(
                        roles.contains(role.as_str()),
                        "literal manifest role absent in source card"
                    );
                    ArchiveRoleLayerClaim {
                        role: role.as_str(),
                        exact_layer_name: layer.as_str().unwrap(),
                    }
                })
                .collect();
            let name = std::path::Path::new(item["model_file"].as_str().unwrap())
                .file_name()
                .unwrap();
            let source_path = root.join(name).canonicalize().unwrap();
            assert!(
                source_path.parent() == Some(root.as_path()) && paths.insert(source_path.clone()),
                "unique local source path"
            );
            let source = std::fs::read(&source_path).unwrap();
            let sha = test_sha(&source).unwrap();
            let file = open_native_3dm_local_reference(source.clone()).unwrap();
            let proof = file
                .bind_archive_local_role_layers(&claims, sha, test_sha)
                .unwrap();
            assert!(proof.source_sha256() == sha, "source pin mismatch");
            assert_eq!(proof.matches().len(), claims.len());
            let mut count = 0;
            let mut known = 0;
            let mut raw_extrusion = 0;
            for row in proof.matches() {
                assert!(
                    claims
                        .iter()
                        .any(|c| c.role == row.role()
                            && c.exact_layer_name == row.exact_layer_name()),
                    "undeclared role match"
                );
                assert!(!row.objects().is_empty(), "empty claimed role");
                count += row.objects().len();
                for object in row.objects() {
                    match object.kind() {
                        Native3dmRoleObjectKind::LineCurve
                        | Native3dmRoleObjectKind::PolylineCurve
                        | Native3dmRoleObjectKind::NurbsSurface => known += 1,
                        Native3dmRoleObjectKind::RawExtrusionCarrier => raw_extrusion += 1,
                        _ => {}
                    }
                }
            }
            let unbound = proof.unbound_object_count();
            drop(proof);
            let mut wrong = sha;
            wrong[0] ^= 1;
            assert!(file
                .bind_archive_local_role_layers(&claims, wrong, test_sha)
                .is_err());
            let wrong_claims: Vec<_> = claims
                .iter()
                .enumerate()
                .map(|(i, c)| ArchiveRoleLayerClaim {
                    role: if i == 0 {
                        "__nonmatching_role_negative__"
                    } else {
                        c.role
                    },
                    exact_layer_name: c.exact_layer_name,
                })
                .collect();
            assert!(file
                .bind_archive_local_role_layers(&wrong_claims, sha, test_sha)
                .is_err());
            assert!(
                file.into_original_archive() == source
                    && test_sha(&std::fs::read(source_path).unwrap()).unwrap() == sha,
                "source bytes changed"
            );
            println!("sample {} exact_roles={} bound={} unbound={} known_curve_surface={} raw_extrusion={} reference_only=true project_write=false",idx+1,claims.len(),count,unbound,known,raw_extrusion);
        }
    }
}
