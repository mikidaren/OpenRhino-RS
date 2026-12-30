use super::*;
use crate::{
    profession_container::{ProfessionSection, MANIFEST_SCHEMA},
    reference_lineage::{LineageEdge, LineageGeometry, LineageKind},
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelLocalPlaneV2},
    measure::measure,
    BodyId, FaceId, RigidPlacement,
};

fn hash(c: char) -> String {
    str::repeat(&c.to_string(), 64)
}
fn project(p: Profession) -> String {
    format!("10000000-0000-4000-8000-{:012}", p as usize + 1)
}
fn box_at(s: &mut KernelSessionV2, id: &str, x: f64) {
    let mut plane = Plane::xy();
    plane.origin = Vec3::new(x, 0., 0.);
    s.execute(KernelCommandV2::Box {
        id: BodyId(id.into()),
        placement: RigidPlacement::try_from(plane).unwrap(),
        width: 4.,
        depth: 3.,
        height: 2.,
    })
    .unwrap();
}
fn fork(s: &KernelSessionV2) -> KernelSessionV2 {
    KernelSessionV2::import_checkpoint_json("candidate", &s.export_checkpoint_json().unwrap())
        .unwrap()
}
struct Fixture {
    sessions: Vec<KernelSessionV2>,
    manifest: ProfessionManifest,
}
impl Fixture {
    fn new() -> Self {
        let sessions = Profession::ALL
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let mut s = KernelSessionV2::new(format!("{p:?}")).unwrap();
                box_at(&mut s, "root", 20. * i as f64);
                s
            })
            .collect();
        let sections = Profession::ALL
            .into_iter()
            .enumerate()
            .map(|(i, p)| ProfessionSection {
                profession: p,
                project_id: project(p),
                byte_length: 100,
                sha256: hash(char::from(b'a' + i as u8)),
            })
            .collect();
        let manifest = ProfessionManifest {
            schema: MANIFEST_SCHEMA.into(),
            bundle_id: "10000000-0000-4000-8000-000000000099".into(),
            generation: 1,
            sections,
            anchors: vec![],
        };
        Self { sessions, manifest }
    }
    fn base(&self, p: Profession) -> DisciplineSnapshot<'_> {
        let s = &self.manifest.sections[p as usize];
        DisciplineSnapshot {
            profession: p,
            project_id: &s.project_id,
            section_sha256: &s.sha256,
            session: &self.sessions[p as usize],
            lineage: None,
            brief: None,
        }
    }
    fn bases(&self) -> Vec<DisciplineSnapshot<'_>> {
        Profession::ALL.into_iter().map(|p| self.base(p)).collect()
    }
    fn candidate<'a>(
        &'a self,
        p: Profession,
        s: &'a KernelSessionV2,
        h: &'a str,
        deps: Vec<String>,
        refs: Vec<DisciplineReference>,
        lineage: Option<&'a LineageLedger>,
    ) -> MergeCandidate<'a> {
        let base = self.base(p);
        let snapshot = DisciplineSnapshot {
            session: s,
            section_sha256: h,
            lineage,
            ..base
        };
        let commit =
            create_commit(&self.manifest, &hash('0'), &base, &snapshot, deps, refs).unwrap();
        // Unit-only deterministic hash stubs isolate core logic. Actual SHA
        // and managed-byte authentication are covered by native CLI/host tests.
        MergeCandidate {
            sha256: h.into(),
            commit,
            snapshot,
        }
    }
    fn preview(&self, candidates: &[MergeCandidate<'_>]) -> MergePreview {
        preview_merge(&self.manifest, &hash('0'), &self.bases(), candidates, |c| {
            Ok(c.result_section_sha256.clone())
        })
        .unwrap()
    }
}

#[test]
fn real_parallel_profession_changes_and_dependencies_are_read_only_and_deterministic() {
    let mut f = Fixture::new();
    f.manifest.anchors.push(ProfessionAnchor {
        id: "existing-anchor".into(),
        source_profession: Profession::Planning,
        source_project_id: project(Profession::Planning),
        source_native_id: None,
        target_profession: Profession::Landscape,
        target_project_id: project(Profession::Landscape),
        target_native_id: "root".into(),
    });
    let mut a = fork(&f.sessions[1]);
    let mut c = fork(&f.sessions[3]);
    box_at(&mut a, "office", 25.);
    box_at(&mut c, "temporary", 70.);
    let a_sha = hash('1');
    let c_sha = hash('2');
    let qa = f.candidate(Profession::Architecture, &a, &a_sha, vec![], vec![], None);
    let qc = f.candidate(
        Profession::Construction,
        &c,
        &c_sha,
        vec![a_sha.clone()],
        vec![DisciplineReference {
            profession: Profession::Architecture,
            project_id: project(Profession::Architecture),
            native_id: "office".into(),
        }],
        None,
    );
    let before = a.export_checkpoint_json().unwrap();
    let original = f.sessions[1].export_checkpoint_json().unwrap();
    let proposals = [qc, qa];
    let preview = f.preview(&proposals);
    assert!(preview.ready, "{:?}", preview.conflicts);
    assert_eq!(preview.merge_order, vec![a_sha.clone(), c_sha.clone()]);
    assert_eq!(preview.reference_reviews.len(), 2);
    let accepted = approved_manifest_anchors(&f.manifest, &proposals);
    assert_eq!(accepted[0], f.manifest.anchors[0]);
    assert_eq!(accepted[1].target_native_id, "office");
    assert_eq!(
        accepted[1].source_project_id,
        project(Profession::Construction)
    );
    assert!(preview
        .reference_reviews
        .iter()
        .all(|r| r.native_namespace_witnesses.len() == 1));
    assert_eq!(
        preview.reference_reviews[0].status,
        ReferenceStatus::Verified
    );
    assert_eq!(a.export_checkpoint_json().unwrap(), before);
    assert_eq!(f.sessions[1].export_checkpoint_json().unwrap(), original);
}

#[test]
fn actual_native_clash_and_missing_dependencies_and_same_entity_are_reported() {
    let f = Fixture::new();
    let mut a = fork(&f.sessions[1]);
    let mut b = fork(&f.sessions[1]);
    let mut c = fork(&f.sessions[3]);
    for (session, delta) in [(&mut a, 0.25), (&mut b, 0.75)] {
        session
            .execute(KernelCommandV2::Move {
                body: BodyId("root".into()),
                world_displacement: Vec3::new(delta, 0., 0.),
            })
            .unwrap();
    }
    box_at(&mut c, "clash", 20.5);
    let ah = hash('1');
    let bh = hash('2');
    let ch = hash('3');
    let qa = f.candidate(Profession::Architecture, &a, &ah, vec![], vec![], None);
    let qb = f.candidate(Profession::Architecture, &b, &bh, vec![], vec![], None);
    let qc = f.candidate(
        Profession::Construction,
        &c,
        &ch,
        vec![hash('9')],
        vec![],
        None,
    );
    let preview = f.preview(&[qc, qa, qb]);
    assert!(!preview.ready);
    assert!(preview.conflicts.iter().any(
        |c| matches!(&c.detail,MergeConflictKind::SameEntity{native_id,..} if native_id=="root")
    ));
    assert!(preview
        .conflicts
        .iter()
        .any(|c| matches!(&c.detail, MergeConflictKind::MissingDependency { .. })));
    assert!(preview.conflicts.iter().any(|c| matches!(
        &c.detail,
        MergeConflictKind::Spatial {
            unverified: false,
            ..
        }
    )));
}

#[test]
fn actual_split_ambiguity_flows_into_cross_profession_preview() {
    let mut f = Fixture::new();
    f.manifest.anchors.push(ProfessionAnchor {
        id: "opening-host".into(),
        source_profession: Profession::Construction,
        source_project_id: project(Profession::Construction),
        source_native_id: None,
        target_profession: Profession::Architecture,
        target_project_id: project(Profession::Architecture),
        target_native_id: "root".into(),
    });
    let mut edited = fork(&f.sessions[1]);
    let geo = |s: &KernelSessionV2, id: &str| {
        let b = s.body(&EntityIdV2(id.into())).unwrap();
        let m = measure(b).unwrap();
        LineageGeometry {
            entity_id: id.into(),
            body_id: Some(b.id.0.clone()),
            object_id: None,
            area_m2: Some(m.area),
            volume_m3: Some(m.volume),
            ifc_assignment: None,
        }
    };
    let source = geo(&edited, "root");
    edited
        .execute(KernelCommandV2::SplitPlane {
            body: BodyId("root".into()),
            local_plane: KernelLocalPlaneV2 {
                origin: Vec3::new(1., 0., 0.),
                x_axis: Vec3::unit_y(),
                y_axis: Vec3::unit_z(),
                normal: Vec3::unit_x(),
            },
            negative_body: BodyId("left".into()),
            positive_body: BodyId("right".into()),
            section_face: FaceId("section".into()),
        })
        .unwrap();
    let mut lineage = LineageLedger::default();
    lineage
        .record_edit(
            1,
            Some(LineageEdge {
                revision: edited.revision(),
                component: 0,
                undo_depth: 2,
                kind: LineageKind::Split,
                sources: vec![source],
                targets: vec![geo(&edited, "left"), geo(&edited, "right")],
                face_links: vec![],
            }),
        )
        .unwrap();
    let sha = hash('1');
    let candidate = f.candidate(
        Profession::Architecture,
        &edited,
        &sha,
        vec![],
        vec![],
        Some(&lineage),
    );
    let preview = f.preview(&[candidate]);
    assert!(!preview.ready);
    assert_eq!(
        preview.reference_reviews[0].status,
        ReferenceStatus::Ambiguous
    );
    assert!(preview.conflicts.iter().any(|c|matches!(&c.detail,MergeConflictKind::AmbiguousReference{evidence,..} if evidence.candidates.len()==2)));
}
