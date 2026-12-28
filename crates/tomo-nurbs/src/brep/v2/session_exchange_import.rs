//! Ordinary external-file import is a copy when source identities already
//! belong to the destination. The trusted preview append API is intentionally
//! unchanged: only user-initiated exchange import gets a fresh namespace.
use super::*;
use session_document::*;
use sha2::{Digest, Sha256};

fn uuid(seed: &str, n: u64) -> DocumentIdV2 {
    let digest = Sha256::digest(format!("tomo.exchange.copy/{seed}/{n}").as_bytes());
    let mut b: [u8; 16] = digest[..16].try_into().unwrap();
    b[6] = (b[6] & 15) | 0x50;
    b[8] = (b[8] & 63) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    DocumentIdV2(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}

struct Namespace {
    seed: String,
    next: u64,
    used_doc: BTreeSet<DocumentIdV2>,
    used_geo: BTreeSet<EntityIdV2>,
}
impl Namespace {
    fn doc(&mut self) -> DocumentIdV2 {
        loop {
            self.next += 1;
            let id = uuid(&self.seed, self.next);
            if self.used_doc.insert(id.clone()) {
                return id;
            }
        }
    }
    fn geometry(&mut self) -> EntityIdV2 {
        loop {
            self.next += 1;
            let id = EntityIdV2(format!("import-{}", uuid(&self.seed, self.next).0));
            if self.used_geo.insert(id.clone()) {
                return id;
            }
        }
    }
}

fn object_geometry(o: &DocumentObjectV2) -> EntityIdV2 {
    match &o.geometry {
        DocumentGeometryV2::SessionEntity { id } => id.clone(),
        DocumentGeometryV2::DefinitionEntity { entity } => entity.id(),
    }
}
fn copy_entity(entity: &mut KernelEntityV2, id: EntityIdV2) -> Result<BTreeMap<String, String>> {
    let mut faces = BTreeMap::new();
    match entity {
        KernelEntityV2::Body { body } => {
            let after = transform::copy_body(body, BodyId(id.0), GEOMETRY_TOLERANCE)?.body;
            for (old, new) in body.faces.iter().zip(&after.faces) {
                faces.insert(old.id.0.clone(), new.id.0.clone());
            }
            *body = after;
        }
        KernelEntityV2::Curve { id: old, .. } | KernelEntityV2::Point { id: old, .. } => *old = id,
    }
    Ok(faces)
}
fn remap(id: &mut DocumentIdV2, ids: &BTreeMap<DocumentIdV2, DocumentIdV2>) {
    if let Some(new) = ids.get(id) {
        *id = new.clone()
    }
}
fn remap_nullable(id: &mut Option<DocumentIdV2>, ids: &BTreeMap<DocumentIdV2, DocumentIdV2>) {
    if let Some(id) = id {
        remap(id, ids)
    }
}
fn remap_owner(owner: &mut DocumentOwnerV2, ids: &BTreeMap<DocumentIdV2, DocumentIdV2>) {
    if let DocumentOwnerV2::Definition { id } = owner {
        remap(id, ids)
    }
}

impl KernelSessionV2 {
    pub(super) fn prepare_exchange_import(
        &self,
        mut graph: DocumentGraphV2,
        entities: Vec<KernelEntityV2>,
    ) -> Result<EntityEdit> {
        let Some(dest) = self.document_graph() else {
            return self.prepare_document_edit_profile(graph, entities, true);
        };
        // Actual geometry already uses SI metres; only the native document
        // display unit and occurrence native translations need normalization.
        super::super::workbench_exchange::set_display_unit(&mut graph, dest.unit_system)?;
        let mut source = KernelSessionV2::new("exchange-import")?;
        source.execute_at(
            0,
            KernelCommandV2::ImportExchangeDocument { graph, entities },
        )?;
        let mut graph = source.document_graph().unwrap().clone();
        let mut entities: Vec<_> = source.entities().map(|(_, e)| e.clone()).collect();
        if self.rekey_exchange_collisions(&mut graph, &mut entities)? {
            let mut remapped = KernelSessionV2::new("exchange-import-copy")?;
            remapped.execute_at(
                0,
                KernelCommandV2::ImportExchangeDocument { graph, entities },
            )?;
            source = remapped;
        }
        self.prepare_append_document(&source, &BTreeSet::new())
    }

    fn rekey_exchange_collisions(
        &self,
        g: &mut DocumentGraphV2,
        entities: &mut [KernelEntityV2],
    ) -> Result<bool> {
        let dest = self.document_graph().unwrap();
        let mut taken_doc = self.allocated_document.clone();
        taken_doc.extend(graph_ids(dest));
        let mut taken_geo = self.allocated.clone();
        taken_geo.extend(dest.objects.iter().map(object_geometry));
        let mut ns = Namespace {
            seed: format!("{}/{}", self.session, self.revision),
            next: 0,
            used_doc: taken_doc.union(&graph_ids(g)).cloned().collect(),
            used_geo: taken_geo
                .iter()
                .cloned()
                .chain(g.objects.iter().map(object_geometry))
                .collect(),
        };
        let mut ids = BTreeMap::new();
        // Components, groups and definitions represent a separate copy on
        // append, never an implicit merge by display name or UUID.
        for id in g
            .objects
            .iter()
            .map(|o| &o.id)
            .chain(g.groups.iter().map(|o| &o.id))
            .chain(g.definitions.iter().map(|o| &o.id))
            .chain(g.instances.iter().map(|o| &o.id))
        {
            if taken_doc.contains(id) {
                ids.insert(id.clone(), ns.doc());
            }
        }
        let object_geometry_ids: BTreeMap<_, _> = g
            .objects
            .iter()
            .map(|o| (o.id.clone(), object_geometry(o)))
            .collect();
        // A retired definition member's geometry is not a loose entity in the
        // allocated root ledger. Its reserved object UUID still tells us this
        // is a copy and requires fresh embedded geometry as well.
        let copied_geometry: BTreeSet<_> = object_geometry_ids
            .iter()
            .filter(|(object, _)| ids.contains_key(*object))
            .map(|(_, entity)| entity.clone())
            .collect();
        let mut geo_ids = BTreeMap::new();
        let mut face_ids = BTreeMap::new();
        let mut rekey_geometry = |old: EntityIdV2, e: &mut KernelEntityV2| -> Result<()> {
            let new = ns.geometry();
            let faces = copy_entity(e, new.clone())?;
            geo_ids.insert(old.clone(), new);
            face_ids.insert(old, faces);
            Ok(())
        };
        for entity in entities.iter_mut() {
            let old = entity.id();
            if taken_geo.contains(&old) || copied_geometry.contains(&old) {
                rekey_geometry(old, entity)?;
            }
        }
        for object in &mut g.objects {
            if let DocumentGeometryV2::DefinitionEntity { entity } = &mut object.geometry {
                let old = entity.id();
                if taken_geo.contains(&old) || copied_geometry.contains(&old) {
                    rekey_geometry(old, Arc::make_mut(entity))?;
                }
            }
        }
        // Face painting belongs to the physical copy, not the previously
        // imported object. Reuse a material only when the complete row is
        // unchanged. Otherwise the copied material has its own new identity.
        let dest_materials: BTreeMap<_, _> = dest.materials.iter().map(|m| (&m.id, m)).collect();
        let mut resources_changed = false;
        for m in &mut g.materials {
            for (object, face) in &mut m.face_bindings {
                if let Some(new) = object_geometry_ids
                    .get(object)
                    .and_then(|id| face_ids.get(id))
                    .and_then(|faces| faces.get(face))
                {
                    *face = new.clone();
                }
                remap(object, &ids);
            }
            if taken_doc.contains(&m.id) && dest_materials.get(&m.id).copied() != Some(&*m) {
                let old = m.id.clone();
                m.id = ns.doc();
                ids.insert(old, m.id.clone());
                resources_changed = true;
            }
        }
        // Layer resources depend on their parent and material. Process the
        // validated layer DAG from parents to children (source order may be
        // arbitrary) so immutable identical layers remain shared.
        let dest_layers: BTreeMap<_, _> = dest.layers.iter().map(|l| (&l.id, l)).collect();
        let mut pending: BTreeSet<_> = (0..g.layers.len()).collect();
        let mut done = BTreeSet::new();
        while !pending.is_empty() {
            let ready: Vec<_> = pending
                .iter()
                .copied()
                .filter(|&i| g.layers[i].parent.as_ref().is_none_or(|p| done.contains(p)))
                .collect();
            debug_assert!(!ready.is_empty(), "validated layer DAG");
            for i in ready {
                let layer = &mut g.layers[i];
                let old = layer.id.clone();
                remap_nullable(&mut layer.parent, &ids);
                remap_nullable(&mut layer.material, &ids);
                if taken_doc.contains(&old) && dest_layers.get(&old).copied() != Some(&*layer) {
                    layer.id = ns.doc();
                    ids.insert(old.clone(), layer.id.clone());
                    resources_changed = true;
                }
                done.insert(old);
                pending.remove(&i);
            }
        }
        for o in &mut g.objects {
            remap(&mut o.id, &ids);
            remap_owner(&mut o.owner, &ids);
            remap(&mut o.layer, &ids);
            remap_nullable(&mut o.material, &ids);
            if let DocumentGeometryV2::SessionEntity { id } = &mut o.geometry {
                if let Some(new) = geo_ids.get(id) {
                    *id = new.clone();
                }
            }
        }
        for group in &mut g.groups {
            remap(&mut group.id, &ids);
            for member in &mut group.members {
                remap(member, &ids)
            }
        }
        for def in &mut g.definitions {
            remap(&mut def.id, &ids);
            for member in &mut def.members {
                remap(member, &ids)
            }
        }
        for instance in &mut g.instances {
            remap(&mut instance.id, &ids);
            remap_owner(&mut instance.owner, &ids);
            remap(&mut instance.definition, &ids);
            remap(&mut instance.layer, &ids);
            remap_nullable(&mut instance.material, &ids);
        }
        Ok(resources_changed || !ids.is_empty() || !geo_ids.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::{Plane, Vec3};
    fn uid(n: u32) -> DocumentIdV2 {
        DocumentIdV2(format!("00000000-0011-4000-8000-{n:012x}"))
    }
    fn entity(name: &str, width: f64) -> KernelEntityV2 {
        KernelEntityV2::Body {
            body: primitives::create_box(
                BodyId(name.into()),
                RigidPlacement::try_from(Plane::xy()).unwrap(),
                width,
                2.,
                3.,
            )
            .unwrap(),
        }
    }
    fn layer() -> DocumentLayerV2 {
        DocumentLayerV2 {
            id: uid(1),
            name: "Structure".into(),
            parent: None,
            material: Some(uid(10)),
            color: [160, 160, 160, 0],
            plot_color: [0; 4],
            plot_weight_mm: 0.,
            visible: true,
            locked: false,
            expanded: true,
        }
    }
    fn material(n: u32, name: &str) -> DocumentMaterialV2 {
        DocumentMaterialV2 {
            face_bindings: vec![],
            id: uid(n),
            name: name.into(),
            plugin_id: None,
            ambient: [0; 4],
            diffuse: [170, 70, 40, 0],
            emission: [0; 4],
            specular: [0; 4],
            reflection: [0; 4],
            transparent: [0; 4],
            ior: 1.5,
            reflectivity: 0.,
            shine: 0.,
            transparency: 0.,
            shareable: true,
            disable_lighting: false,
            fresnel: false,
            reflection_glossiness: 0.,
            refraction_glossiness: 0.,
            fresnel_ior: 1.5,
            render_material_id: None,
            use_texture_alpha: false,
        }
    }
    fn object(id: u32, name: &str, e: &KernelEntityV2) -> DocumentObjectV2 {
        DocumentObjectV2 {
            id: uid(id),
            name: name.into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity { id: e.id() },
        }
    }
    fn graph(unit: u32) -> DocumentGraphV2 {
        DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: unit,
            metres_per_unit: native_document_unit_factor(unit).unwrap(),
            source_omissions: vec![],
            layers: vec![layer()],
            materials: vec![material(10, "Brick")],
            groups: vec![],
            definitions: vec![],
            objects: vec![],
            instances: vec![],
        }
    }
    fn fixture() -> (DocumentGraphV2, Vec<KernelEntityV2>) {
        let a = entity("wall-a", 2.);
        let b = entity("wall-b", 4.);
        let curve = KernelEntityV2::Curve {
            id: EntityIdV2("datum-line".into()),
            curve: Curve3D::Line {
                start: Vec3::zero(),
                end: Vec3::new(1., 0., 0.),
            },
        };
        let mut g = graph(2);
        let mut paint = material(11, "Paint");
        paint
            .face_bindings
            .push((uid(20), a.body().unwrap().faces[0].id.0.clone()));
        g.materials.push(paint);
        g.objects = vec![
            object(20, "Wall A", &a),
            object(21, "Wall B", &b),
            object(22, "Datum", &curve),
        ];
        let panel = entity("panel-geometry", 1.);
        g.objects.push(DocumentObjectV2 {
            id: uid(31),
            name: "Panel".into(),
            owner: DocumentOwnerV2::Definition { id: uid(30) },
            mode: DocumentObjectModeV2::DefinitionMember,
            layer: uid(1),
            material: None,
            material_source: DocumentMaterialSourceV2::Parent,
            geometry: DocumentGeometryV2::DefinitionEntity { entity: panel.into() },
        });
        g.definitions.push(DocumentDefinitionV2 {
            id: uid(30),
            name: "Panel Type".into(),
            description: String::new(),
            url: String::new(),
            url_tag: String::new(),
            units: 2,
            metres_per_unit: 0.001,
            custom_unit_name: String::new(),
            members: vec![uid(31)],
        });
        g.instances.push(DocumentInstanceV2 {
            id: uid(32),
            name: "Panel Instance".into(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            definition: uid(30),
            layer: uid(1),
            material: Some(uid(10)),
            material_source: DocumentMaterialSourceV2::Object,
            native_transform: [
                [1., 0., 0., 1000.],
                [0., 1., 0., 0.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.],
            ],
            metre_transform: [
                [1., 0., 0., 1.],
                [0., 1., 0., 0.],
                [0., 0., 1., 0.],
                [0., 0., 0., 1.],
            ],
        });
        g.groups = vec![
            DocumentGroupV2 {
                id: uid(40),
                name: "Walls".into(),
                members: vec![uid(20), uid(21)],
            },
            DocumentGroupV2 {
                id: uid(41),
                name: "Assembly".into(),
                members: vec![uid(40), uid(22), uid(32)],
            },
        ];
        (g, vec![a, b, curve])
    }
    fn paste(s: &mut KernelSessionV2, g: &DocumentGraphV2, e: &[KernelEntityV2]) {
        s.execute(KernelCommandV2::ImportExchangeDocument {
            graph: g.clone(),
            entities: e.to_vec(),
        })
        .unwrap();
    }
    #[test]
    fn repeated_exchange_import_rekeys_native_roots_and_nested_links_in_one_undo() {
        let mut s = KernelSessionV2::new("repeat-mm-to-m").unwrap();
        let sentinel = entity("sentinel", 1.);
        let mut dest = graph(4);
        dest.objects.push(object(50, "Sentinel", &sentinel));
        paste(&mut s, &dest, &[sentinel.clone()]);
        let (g, entities) = fixture();
        paste(&mut s, &g, &entities);
        let before = s.document_graph().unwrap().clone();
        let before_geometry: Vec<_> = s.entities().map(|(_, e)| e.clone()).collect();
        assert_eq!(s.entities().count(), 4);
        assert_eq!(before.unit_system, 4);
        assert_eq!(before.layers.len(), 1);
        assert_eq!(before.instances[0].native_transform[0][3], 1.);
        paste(&mut s, &g, &entities);
        let after = s.document_graph().unwrap().clone();
        assert_eq!(s.history_depths(), (3, 0));
        assert_eq!(s.entities().count(), 7);
        assert_eq!(after.layers.len(), 1);
        assert_eq!(after.materials.len(), 3);
        assert_eq!(after.groups.len(), 4);
        assert_eq!(after.definitions.len(), 2);
        assert_eq!(after.instances.len(), 2);
        assert_eq!(after.layers, before.layers);
        for old in &before_geometry {
            assert_eq!(s.entity(&old.id()), Some(old));
        }
        for v in &after.instances {
            assert_eq!(v.native_transform[0][3], 1.);
            assert_eq!(v.metre_transform[0][3], 1.);
        }
        assert_ne!(after.instances[0].definition, after.instances[1].definition);
        for paint in after.materials.iter().filter(|m| m.name == "Paint") {
            let (object, face) = &paint.face_bindings[0];
            let o = after.objects.iter().find(|o| &o.id == object).unwrap();
            assert_eq!(o.name, "Wall A");
            let body = s.entity(&object_geometry(o)).unwrap().body().unwrap();
            assert!(
                body.faces.iter().any(|f| f.id.0 == *face),
                "face paint lost on copy"
            );
            assert_eq!(body.placement.frame(), Plane::xy());
        }
        let wall_volumes: Vec<_> = after
            .objects
            .iter()
            .filter(|o| o.name.starts_with("Wall"))
            .map(|o| {
                crate::brep::v2::measure::volume_centroid(
                    s.entity(&object_geometry(o)).unwrap().body().unwrap(),
                    1e-9,
                )
                .unwrap()
                .volume
            })
            .collect();
        assert_eq!(wall_volumes, vec![12., 24., 12., 24.]);
        let copied_ids: BTreeSet<_> = s
            .entities()
            .map(|(id, _)| id.clone())
            .filter(|id| !before_geometry.iter().any(|e| e.id() == *id))
            .collect();
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(s.document_graph(), Some(&before));
        assert_eq!(s.entities().count(), 4);
        s.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(s.document_graph(), Some(&after));
        assert_eq!(s.entities().count(), 7);
        let saved = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("repeat-cold", &saved).unwrap();
        assert_eq!(cold.document_graph(), Some(&after));
        assert_eq!(cold.entities().count(), 7);
        assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        paste(&mut cold, &g, &entities);
        let new_ids: BTreeSet<_> = cold
            .entities()
            .map(|(id, _)| id.clone())
            .filter(|id| !before_geometry.iter().any(|e| e.id() == *id))
            .collect();
        assert!(
            new_ids.is_disjoint(&copied_ids),
            "retired imported identity reused"
        );
        assert_eq!(cold.entities().count(), 7);
        // Undo both imports: the original embedded member is no longer a
        // live geometry record, but its object UUID is still reserved.
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 1);
        paste(&mut cold, &g, &entities);
        let panel = cold
            .document_graph()
            .unwrap()
            .objects
            .iter()
            .find(|o| o.name == "Panel")
            .unwrap();
        assert_ne!(object_geometry(panel), EntityIdV2("panel-geometry".into()));
        assert_eq!(cold.entities().count(), 4);
    }
}
