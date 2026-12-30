use super::*;

pub(super) fn document_id(mut raw: [u8; 16]) -> DocumentIdV2 {
    // OpenNURBS is little-endian for GUID Data1/Data2/Data3 only.
    raw[..4].reverse();
    raw[4..6].reverse();
    raw[6..8].reverse();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut id = String::with_capacity(36);
    for (i, byte) in raw.into_iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            id.push('-');
        }
        id.push(char::from(HEX[(byte >> 4) as usize]));
        id.push(char::from(HEX[(byte & 0x0f) as usize]));
    }
    DocumentIdV2(id)
}

fn optional_document_id(raw: [u8; 16]) -> Option<DocumentIdV2> {
    (raw != [0; 16]).then(|| document_id(raw))
}

fn material_document_row(m: &Native3dmMaterial) -> DocumentMaterialV2 {
    DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: document_id(m.id),
        name: m.name.clone(),
        plugin_id: optional_document_id(m.plugin_id),
        ambient: m.ambient,
        diffuse: m.diffuse,
        emission: m.emission,
        specular: m.specular,
        reflection: m.reflection,
        transparent: m.transparent,
        ior: m.ior,
        reflectivity: m.reflectivity,
        shine: m.shine,
        transparency: m.transparency,
        shareable: m.shareable,
        disable_lighting: m.disable_lighting,
        fresnel: m.fresnel,
        reflection_glossiness: m.reflection_glossiness,
        refraction_glossiness: m.refraction_glossiness,
        fresnel_ior: m.fresnel_ior,
        render_material_id: optional_document_id(m.render_material_id),
        use_texture_alpha: m.use_texture_alpha,
    }
}

pub(super) fn map_native_document(
    native: &Native3dmGeometryFile,
) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    if !(1..=MAX_DOCUMENT_OBJECT_RECORDS).contains(&native.objects.len()) {
        return Err(unsupported(&format!(
            "native document requires 1 to {MAX_DOCUMENT_OBJECT_RECORDS} geometry/occurrence records",
        )));
    }
    let metres_per_unit = brep_import::unit_scale(native.unit_system)?;
    let layer_ids: BTreeMap<_, _> = native
        .layers
        .iter()
        .map(|l| (l.index, document_id(l.id)))
        .collect();
    let materials: Vec<_> = native
        .metadata
        .materials
        .iter()
        .map(material_document_row)
        .collect();
    let material_rows: BTreeMap<_, _> = native
        .metadata
        .materials
        .iter()
        .zip(&materials)
        .map(|(native, document)| (native.index, &document.id))
        .collect();
    let material_id = |index: Option<i32>| {
        index
            .map(|i| {
                material_rows
                    .get(&i)
                    .map(|id| (*id).clone())
                    .ok_or_else(|| bad("missing assigned material"))
            })
            .transpose()
    };
    let layers = native
        .layers
        .iter()
        .map(|l| {
            Ok(DocumentLayerV2 {
                id: document_id(l.id),
                name: l.name.clone(),
                parent: optional_document_id(l.parent_id),
                material: material_id(l.material_index)?,
                color: l.color,
                plot_color: l.plot_color,
                plot_weight_mm: l.plot_weight_mm,
                visible: l.visible,
                locked: l.locked,
                expanded: l.expanded,
            })
        })
        .collect::<R<_>>()?;

    let mut groups: Vec<_> = native
        .metadata
        .groups
        .iter()
        .map(|g| DocumentGroupV2 {
            id: document_id(g.id),
            name: g.name.clone(),
            members: Vec::new(),
        })
        .collect();
    let group_rows: BTreeMap<_, _> = native
        .metadata
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| (g.index, i))
        .collect();

    let mut member_owners = BTreeMap::new();
    let definitions = native
        .metadata
        .blocks
        .iter()
        .map(|b| {
            let id = document_id(b.id);
            let members = b
                .members
                .iter()
                .map(|&raw| {
                    if member_owners.insert(raw, id.clone()).is_some() {
                        return Err(bad("definition member has two owners"));
                    }
                    Ok(document_id(raw))
                })
                .collect::<R<_>>()?;
            Ok(DocumentDefinitionV2 {
                id,
                name: b.name.clone(),
                description: b.description.clone(),
                url: b.url.clone(),
                url_tag: b.url_tag.clone(),
                units: b.units,
                metres_per_unit: b.metres_per_unit,
                custom_unit_name: b.custom_unit_name.clone(),
                members,
            })
        })
        .collect::<R<_>>()?;

    let mut objects = Vec::new();
    let mut instances = Vec::new();
    let mut model_entities = Vec::new();
    for o in &native.objects {
        let id = document_id(o.id);
        let layer = layer_ids
            .get(&o.layer_index)
            .ok_or_else(|| bad("missing object layer"))?
            .clone();
        let material = material_id(o.attributes.material_index)?;
        let material_source = match o.attributes.material_source {
            Native3dmMaterialSource::Layer => DocumentMaterialSourceV2::Layer,
            Native3dmMaterialSource::Object => DocumentMaterialSourceV2::Object,
            Native3dmMaterialSource::Parent => DocumentMaterialSourceV2::Parent,
        };
        let (mode, owner) = match (o.attributes.mode, member_owners.get(&o.id)) {
            (0, None) => (DocumentObjectModeV2::Normal, DocumentOwnerV2::Model),
            (1, None) => (DocumentObjectModeV2::Hidden, DocumentOwnerV2::Model),
            (2, None) => (DocumentObjectModeV2::Locked, DocumentOwnerV2::Model),
            (3, Some(definition)) => (
                DocumentObjectModeV2::DefinitionMember,
                DocumentOwnerV2::Definition {
                    id: definition.clone(),
                },
            ),
            _ => return Err(bad("invalid document object ownership")),
        };
        // The canonical document records membership per group, not an
        // object's ordered Rhino group stack (whose last item is TopGroup).
        // Round-trip only the stacks representable in group-table order;
        // the raw native reader still exposes the original vector.
        let mut previous_group = None;
        for g in &o.attributes.group_indices {
            let &i = group_rows
                .get(g)
                .ok_or_else(|| bad("missing assigned group"))?;
            if previous_group.is_some_and(|prior| prior >= i) {
                return Err(unsupported(
                    "object group stack order cannot be preserved by the canonical document",
                ));
            }
            groups[i].members.push(id.clone());
            previous_group = Some(i);
        }
        let name = o.attributes.name.clone();
        if let Native3dmGeometry::Instance(i) = &o.geometry {
            instances.push(DocumentInstanceV2 {
                id,
                owner,
                definition: document_id(i.definition_id),
                layer,
                material,
                material_source,
                mode,
                name,
                native_transform: i.archive_transform,
                metre_transform: i.transform,
            });
        } else {
            let entity = o.session_geometry()?;
            let geometry = if matches!(owner, DocumentOwnerV2::Model) {
                let id = entity.id();
                model_entities.push(entity);
                DocumentGeometryV2::SessionEntity { id }
            } else {
                DocumentGeometryV2::DefinitionEntity { entity: entity.into() }
            };
            objects.push(DocumentObjectV2 {
                id,
                owner,
                layer,
                material,
                material_source,
                mode,
                name,
                geometry,
            });
        }
    }
    Ok((
        DocumentGraphV2 {
            schema: DocumentGraphSchemaV2::V1,
            unit_system: native.unit_system,
            metres_per_unit,
            source_omissions: native
                .omitted_tables
                .iter()
                .map(|table| DocumentSourceOmissionV2 {
                    type_code: table.type_code,
                    byte_length: table.byte_length,
                })
                .collect(),
            layers,
            materials,
            groups,
            definitions,
            objects,
            instances,
        },
        model_entities,
    ))
}

/// Read an admitted native model and prepare one exact geometry and document graph
/// transaction. Definition geometry is kept inside its definition, with separate
/// occurrence UUIDs and transforms. No instance is expanded or baked.
pub fn prepare_native_3dm_document(bytes: &[u8]) -> R<(DocumentGraphV2, Vec<KernelEntityV2>)> {
    map_native_document(&read_native_3dm(bytes)?)
}

/// Commit the native graph and every eligible model entity together. The retained
/// graph participates in checkpoint/Undo/Redo. The returned native DTO separately
/// retains original source trim charts, cached bounds and the omitted-table inventory;
/// callers should keep the original bytes for native features not represented here.
pub fn import_native_3dm_document_at(
    bytes: &[u8],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<(Native3dmGeometryFile, KernelReplyV2), KernelSessionErrorV2> {
    let native = read_native_3dm(bytes)?;
    let (graph, entities) = map_native_document(&native)?;
    let receipt = session.import_document_atomic_at(expected_revision, graph, entities)?;
    Ok((native, receipt))
}

/// Review-only geometry reference admission. The calling host must retain the
/// entire original 3DM; the fresh native graph preserves a warning even when
/// Settings is the only unrepresented table. No opaque content is installed
/// into the native document or interpreted as execution instructions.
pub fn import_native_3dm_reference_at(
    bytes: &[u8],
    session: &mut KernelSessionV2,
    expected_revision: u64,
) -> Result<(Native3dmGeometryFile, KernelReplyV2, Native3dmTableCoverage), KernelSessionErrorV2> {
    let coverage = inspect_native_3dm_reference_metadata(bytes)?;
    let mut native = read_native_3dm(bytes)?;
    // Nonempty other ancillary data is not part of this reference profile.
    // The native parser has already traversed every table's end marker.
    if native
        .omitted_tables
        .iter()
        .any(|o| !matches!(o.type_code, 0x10000014 | 0x10000017) && o.byte_length != 12)
    {
        return Err(unsupported(
            "native geometry reference has nonempty unsupported ancillary data",
        )
        .into());
    }
    // Only the unit enum/scale is installed in DocumentGraphV2, not the
    // full Settings record (tolerances, view settings, etc.). Keep its
    // source warning in the cold native graph as well as the coverage index.
    if let Some(settings) = coverage
        .focus_tables
        .iter()
        .find(|t| t.type_code == 0x10000015)
    {
        native.omitted_tables.push(Native3dmOmittedTable {
            type_code: settings.type_code,
            byte_length: settings.byte_length,
        });
    }
    let (graph, entities) = map_native_document(&native)?;
    let receipt = session.import_document_atomic_at(expected_revision, graph, entities)?;
    Ok((native, receipt, coverage))
}
