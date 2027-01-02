//! Canonical checkpoint codec and checked timeline replay.
use super::*;
    use serde::{
        de::{value::MapAccessDeserializer, MapAccess, Visitor},
        Deserialize, Deserializer, Serialize,
    };

    const SCHEMA: &str = "tomo.session-history/1";
    const CURVE_SCHEMA: &str = "tomo.session-history/2";
    const ANALYTIC_CURVE_SCHEMA: &str = "tomo.session-history/3";
    const POINT_SCHEMA: &str = "tomo.session-history/5";
    const WITNESS_SCHEMA: &str = "tomo.session-history/6";
    const DOCUMENT_SCHEMA: &str = "tomo.session-history/4";
    const COMPACT_SCHEMA: &str = "tomo.session-history/7";
    const DERIVED_RESERVATIONS_SCHEMA: &str = "tomo.session-history/8";

    #[path = "session_compact_checkpoint.rs"]
    mod compact;
    fn is_false(v: &bool) -> bool { !*v }
    fn present_true<'de,D: Deserializer<'de>>(d:D)->std::result::Result<bool,D::Error> {
        if bool::deserialize(d)? { Ok(true) }
        else { Err(serde::de::Error::custom("document mutation marker must be true")) }
    }
    fn present_document_reservations<'de,D:Deserializer<'de>>(d:D)->std::result::Result<Option<Vec<session_document::DocumentIdV2>>,D::Error> {
        use serde::de::{SeqAccess, Error};
        struct Ids;
        impl<'de> Visitor<'de> for Ids {
            type Value = Vec<session_document::DocumentIdV2>;
            fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result { f.write_str("bounded document UUID reservation array") }
            fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->std::result::Result<Self::Value,A::Error> {
                let mut ids=Vec::new();
                while let Some(id)=a.next_element()? {
                    if ids.len()==131_072 { return Err(A::Error::custom("document UUID reservation budget")); }
                    ids.push(id);
                }
                Ok(ids)
            }
        }
        d.deserialize_seq(Ids).map(Some)
    }

    /// Struct derives also accept positional arrays. Check the format at each
    /// map boundary instead of round-tripping the archive through JSON Values.
    #[derive(Serialize, Default)]
    #[serde(transparent)]
    struct Named<T>(T);

    impl<'de, T: Deserialize<'de>> Deserialize<'de> for Named<T> {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            struct NamedVisitor<T>(std::marker::PhantomData<T>);

            impl<'de, T: Deserialize<'de>> Visitor<'de> for NamedVisitor<T> {
                type Value = Named<T>;

                fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.write_str("a named checkpoint record")
                }

                fn visit_map<M: MapAccess<'de>>(
                    self,
                    map: M,
                ) -> std::result::Result<Self::Value, M::Error> {
                    T::deserialize(MapAccessDeserializer::new(map)).map(Named)
                }
            }

            d.deserialize_map(NamedVisitor(std::marker::PhantomData))
        }
    }

    // Unlike the implicit Option rule, this field must exist, even when null.
    fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
        d: D,
    ) -> std::result::Result<Option<T>, D::Error> {
        Option::deserialize(d)
    }

    // Use the same named serde schema for owned replay and borrowed export.
    // Export does not duplicate the document graph retained by each history edit.
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields, bound(deserialize = "G: Deserialize<'de>, S: Deserialize<'de>"))]
    struct Archive<G = DocumentGraphV2, S = Snapshot> {
        schema: String,
        revision: u64,
        /// Chronological edit count applied to produce the current scene.
        cursor: usize,
        snapshots: Vec<Named<S>>,
        edits: Vec<Named<Edit<G>>>,
        current: Vec<usize>,
        /// Canonical indexed positions; even stripping one of several proof
        /// payloads must not silently fall through to legacy graph rules.
        #[serde(default,skip_serializing_if="Vec::is_empty")]
        witnessed: Vec<usize>,
        allocated: Vec<EntityIdV2>,
        /// /1–/7 enumerate all reservations. /8 enumerates only reservations
        /// absent from retained native root geometry in the timeline.
        #[serde(deserialize_with = "read_refs")]
        allocated_topology: Vec<TopologyRef>,
        #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with="present_document_reservations")]
        allocated_document: Option<Vec<session_document::DocumentIdV2>>,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
    enum Snapshot {
        /// Original wire bytes go through the same strict streaming reader
        /// as ImportBrep; never erase duplicate/missing nested body fields.
        Body { archive: String },
        Point { id: EntityIdV2, point: [f64;3] },
        Line {
            id: EntityIdV2,
            start: [f64; 3],
            end: [f64; 3],
        },
        NurbsCurve {
            id: EntityIdV2,
            degree: usize,
            knots: Vec<f64>,
            controls: Vec<[f64; 4]>,
            closed: bool,
        },
        Circle {
            id: EntityIdV2,
            frame: [[f64; 3]; 4],
            radius: f64,
        },
        Arc {
            id: EntityIdV2,
            frame: [[f64; 3]; 4],
            radius: f64,
            angles: [f64; 2],
        },
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields, bound(deserialize = "G: Deserialize<'de>"))]
    struct Edit<G = DocumentGraphV2> {
        records: Vec<Named<Delta>>,
        #[serde(deserialize_with = "read_evolution")]
        evolution: Option<TopologyEvolution>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present_document"
        )]
        document: Option<Named<G>>,
        #[serde(default,skip_serializing_if="Vec::is_empty")]
        ifc: Vec<session_document::IfcAssignment>,
        // Tagged extension within /4: unchanged wrapper dispatches this
        // schema to the canonical reader. Old imports omit the marker.
        #[serde(default, skip_serializing_if = "is_false", deserialize_with="present_true")]
        document_mutation: bool,
        #[serde(default, skip_serializing_if="is_false",deserialize_with="present_true")]
        document_batch: bool,
        // Structured exchange may admit real, validated nested groups. Old
        // imported archives without this marker keep their legacy contract.
        #[serde(default, skip_serializing_if="is_false",deserialize_with="present_true")]
        exchange_group_import: bool,
        #[serde(default, skip_serializing_if="Option::is_none", deserialize_with="present_witness")]
        mixed_witness: Option<Named<mixed_witness::MixedWitness>>,
    }

    fn present_witness<'de, D:Deserializer<'de>>(d:D)->std::result::Result<Option<Named<mixed_witness::MixedWitness>>,D::Error> {
        Named::deserialize(d).map(Some)
    }

    fn present_document<'de, D: Deserializer<'de>, G: Deserialize<'de>>(
        d: D,
    ) -> std::result::Result<Option<Named<G>>, D::Error> {
        Named::deserialize(d).map(Some)
    }

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Delta {
        id: EntityIdV2,
        #[serde(deserialize_with = "nullable")]
        before: Option<usize>,
        #[serde(deserialize_with = "nullable")]
        after: Option<usize>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadRef {
        body: BodyId,
        entity: Named<TopologyId>,
    }

    impl From<Named<ReadRef>> for TopologyRef {
        fn from(Named(r): Named<ReadRef>) -> Self {
            Self {
                body: r.body,
                entity: r.entity.0,
            }
        }
    }

    fn read_ref<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<TopologyRef, D::Error> {
        Named::<ReadRef>::deserialize(d).map(Into::into)
    }

    fn read_refs<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Vec<TopologyRef>, D::Error> {
        Vec::<Named<ReadRef>>::deserialize(d).map(|rows| rows.into_iter().map(Into::into).collect())
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadPreserved {
        #[serde(deserialize_with = "read_ref")]
        from: TopologyRef,
        #[serde(deserialize_with = "read_ref")]
        to: TopologyRef,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadSplit {
        #[serde(deserialize_with = "read_ref")]
        from: TopologyRef,
        #[serde(deserialize_with = "read_refs")]
        into: Vec<TopologyRef>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadMerged {
        #[serde(deserialize_with = "read_refs")]
        from: Vec<TopologyRef>,
        #[serde(deserialize_with = "read_ref")]
        into: TopologyRef,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ReadEvolution {
        preserved: Vec<Named<ReadPreserved>>,
        split: Vec<Named<ReadSplit>>,
        merged: Vec<Named<ReadMerged>>,
        #[serde(deserialize_with = "read_refs")]
        created: Vec<TopologyRef>,
        #[serde(deserialize_with = "read_refs")]
        deleted: Vec<TopologyRef>,
    }

    fn read_evolution<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Option<TopologyEvolution>, D::Error> {
        nullable::<D, Named<ReadEvolution>>(d).map(|e| {
            e.map(|Named(e)| TopologyEvolution {
                preserved: e
                    .preserved
                    .into_iter()
                    .map(|Named(p)| PreservedTopology {
                        from: p.from,
                        to: p.to,
                    })
                    .collect(),
                split: e
                    .split
                    .into_iter()
                    .map(|Named(p)| SplitTopology {
                        from: p.from,
                        into: p.into,
                    })
                    .collect(),
                merged: e
                    .merged
                    .into_iter()
                    .map(|Named(p)| MergedTopology {
                        from: p.from,
                        into: p.into,
                    })
                    .collect(),
                created: e.created,
                deleted: e.deleted,
            })
        })
    }

    fn invalid(reason: &str) -> KernelSessionErrorV2 {
        BrepV2Error::InvalidParameter {
            field: "history checkpoint",
            reason: reason.into(),
        }
        .into()
    }

    fn check(condition: bool, reason: &str) -> Result<()> {
        if condition {
            Ok(())
        } else {
            Err(invalid(reason))
        }
    }

    fn frame_components(frame: &tomo_geom::Plane) -> [[f64; 3]; 4] {
        [frame.origin, frame.x_axis, frame.y_axis, frame.normal]
            .map(|v| [v.x, v.y, v.z])
    }

    fn analytic_frame(components: [[f64; 3]; 4]) -> tomo_geom::Plane {
        let [origin, x_axis, y_axis, normal] = components.map(|[x, y, z]| Vec3::new(x, y, z));
        tomo_geom::Plane { origin, x_axis, y_axis, normal }
    }

    fn snapshot_schema(snapshots: &[Named<Snapshot>]) -> &'static str {
        if snapshots.iter().any(|s| matches!(s.0, Snapshot::Point { .. })) { return POINT_SCHEMA; }
        let mut ordinary_nurbs = false;
        for s in snapshots {
            match s.0 {
                Snapshot::Circle { .. } | Snapshot::Arc { .. } => return ANALYTIC_CURVE_SCHEMA,
                Snapshot::NurbsCurve { .. } => ordinary_nurbs = true,
                _ => {}
            }
        }
        if ordinary_nurbs { CURVE_SCHEMA } else { SCHEMA }
    }

    impl Snapshot {
        fn encode(entity: &KernelEntityV2) -> Result<Self> {
            let xyz = |p: &Vec3| [p.x, p.y, p.z];
            match entity {
                KernelEntityV2::Point { id, point } => Ok(Self::Point { id: id.clone(), point: xyz(point) }),
                KernelEntityV2::Body { body } => Ok(Self::Body {
                    archive: serde_json::to_string(body).map_err(BrepV2Error::from)?,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Line { start, end },
                } => Ok(Self::Line {
                    id: id.clone(),
                    start: xyz(start),
                    end: xyz(end),
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::NurbsCurve { curve },
                } => Ok(Self::NurbsCurve {
                    id: id.clone(),
                    degree: curve.degree,
                    knots: curve.knots.clone(),
                    controls: curve
                        .control_points
                        .iter()
                        .map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight])
                        .collect(),
                    closed: curve.closed,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Circle { frame, radius },
                } => Ok(Self::Circle {
                    id: id.clone(),
                    frame: frame_components(frame),
                    radius: *radius,
                }),
                KernelEntityV2::Curve {
                    id,
                    curve: Curve3D::Arc { frame, radius, angles },
                } => Ok(Self::Arc {
                    id: id.clone(),
                    frame: frame_components(frame),
                    radius: *radius,
                    angles: [angles.min, angles.max],
                }),
                KernelEntityV2::Curve { .. } => Err(invalid("unsupported standalone curve")),
            }
        }
        fn decode(self) -> Result<StoredEntity> {
            let entity = match self {
                Self::Point { id, point: [x,y,z] } => {
                    let point = Vec3::new(x,y,z);
                    checked_point(point)?;
                    KernelEntityV2::Point { id, point }
                }
                Self::Body { archive } => {
                    let body = migrate::decode_v2_json(&archive)?;
                    checked_placement(body.placement)?;
                    validate::validate(&body, GEOMETRY_TOLERANCE)?;
                    KernelEntityV2::Body { body }
                }
                Self::Line {
                    id,
                    start: [x, y, z],
                    end: [u, v, w],
                } => {
                    let (start, end) = (Vec3::new(x, y, z), Vec3::new(u, v, w));
                    check(
                        distance(start, end)? > GEOMETRY_TOLERANCE,
                        "collapsed line snapshot",
                    )?;
                    KernelEntityV2::Curve {
                        id,
                        curve: Curve3D::Line { start, end },
                    }
                }
                Self::NurbsCurve {
                    id,
                    degree,
                    knots,
                    controls,
                    closed,
                } => {
                    let curve = crate::curve::NurbsCurve::unchecked(
                        degree,
                        knots,
                        controls
                            .into_iter()
                            .map(|[x, y, z, w]| {
                                crate::curve::ControlPoint::new(Vec3::new(x, y, z), w)
                            })
                            .collect(),
                        closed,
                    );
                    let curve = Curve3D::NurbsCurve { curve };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
                Self::Circle { id, frame, radius } => {
                    let curve = Curve3D::Circle { frame: analytic_frame(frame), radius };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
                Self::Arc { id, frame, radius, angles: [min, max] } => {
                    let curve = Curve3D::Arc {
                        frame: analytic_frame(frame),
                        radius,
                        angles: crate::brep::v2::ParameterRange { min, max },
                    };
                    checked_import_curve(&curve)?;
                    KernelEntityV2::Curve { id, curve }
                }
            };
            valid_id(&entity.id().0, "snapshot entity")?;
            Ok(Arc::new(entity))
        }
    }

    /// Definition members have the identical strict geometry wire contract as
    /// editable session snapshots. In particular, body strings must pass the
    /// V2 streaming decoder; inline curve fields are named, not loose serde.
    pub(super) mod document_entity_codec {
        use super::*;
        use serde::{de::Error as _, ser::Error as _, Serializer};
        pub(in crate::brep::v2::session) fn serialize<S: Serializer>(
            entity: &KernelEntityV2,
            out: S,
        ) -> std::result::Result<S::Ok, S::Error> {
            Snapshot::encode(entity).map_err(S::Error::custom)?.serialize(out)
        }
        pub(in crate::brep::v2::session) fn deserialize<'de, D: Deserializer<'de>>(
            input: D,
        ) -> std::result::Result<KernelEntityV2, D::Error> {
            let entity = super::document_shared_entity_codec::deserialize(input)?;
            Arc::try_unwrap(entity).map_err(|_| D::Error::custom("unexpected shared definition snapshot"))
        }
    }

    /// The graph owns immutable shared entities, while individual command
    /// payloads still own their values. Both retain the old wire shape.
    pub(super) mod document_shared_entity_codec {
        use super::*;
        use serde::de::Error as _;
        pub(in crate::brep::v2::session) use super::document_entity_codec::serialize;

        pub(in crate::brep::v2::session) fn deserialize<'de, D: Deserializer<'de>>(
            input: D,
        ) -> std::result::Result<Arc<KernelEntityV2>, D::Error> {
            let Named(snapshot) = Named::<Snapshot>::deserialize(input)?;
            snapshot.decode().map_err(D::Error::custom)
        }
    }

    impl KernelSessionV2 {
        /// Serializes committed entities, both history directions, the revision,
        /// and lifetime ID reservations, including discarded redo branches.
        /// An uncommitted preview is deliberately not saved.
        pub fn export_checkpoint_json(&self) -> Result<String> {
            let mut bytes = Vec::new();
            self.write_checkpoint_json(&mut bytes)?;
            String::from_utf8(bytes).map_err(|_| invalid("checkpoint encoder returned invalid UTF-8"))
        }

        /// Write the retained timeline directly to a host-owned sink. The
        /// host may enforce its transport limit before allocating a full String.
        pub fn write_checkpoint_json(&self, out: impl std::io::Write) -> Result<()> {
            if compact::prefers_compact(self) {
                // Keep existing small project framing stable, but do not
                // repeat the large live/history topology ID catalogue.
                let derived = self.allocated_topology.len() >= 131_072;
                compact::write(self, out, derived)
            } else {
                self.write_legacy_checkpoint_json(out)
            }
        }

        /// Force the packed /7 representation without dropping Undo/Redo,
        /// reserved IDs, or any exact geometry from the committed timeline.
        pub fn export_checkpoint_json_compact(&self) -> Result<String> {
            let mut bytes = Vec::new();
            compact::write(self, &mut bytes, false)?;
            String::from_utf8(bytes).map_err(|_| invalid("checkpoint encoder returned invalid UTF-8"))
        }

        /// Force /8 lossless reservation derivation. Existing /7 callers
        /// can continue to use `export_checkpoint_json_compact`.
        pub fn export_checkpoint_json_derived_reservations(&self) -> Result<String> {
            let mut bytes = Vec::new();
            compact::write(self, &mut bytes, true)?;
            String::from_utf8(bytes).map_err(|_| invalid("checkpoint encoder returned invalid UTF-8"))
        }

        /// Explicit interoperability path for a pinned consumer that only
        /// understands /1–/6. This preserves the full history but does not
        /// benefit from /7 packing. Ordinary project saves use the automatic
        /// codec choice and never silently fall back to this larger encoding.
        pub fn export_checkpoint_json_legacy(&self) -> Result<String> {
            let mut bytes = Vec::new();
            self.write_legacy_checkpoint_json(&mut bytes)?;
            String::from_utf8(bytes).map_err(|_| invalid("checkpoint encoder returned invalid UTF-8"))
        }

        fn write_legacy_checkpoint_json(&self, out: impl std::io::Write) -> Result<()> {
            let mut snapshots = Vec::new();
            let mut indices = BTreeMap::new();
            let mut intern = |entity: &StoredEntity| -> Result<usize> {
                if let Some(&i) = indices.get(&Arc::as_ptr(entity)) {
                    return Ok(i);
                }
                let i = snapshots.len();
                snapshots.push(Named(Snapshot::encode(entity.as_ref())?));
                indices.insert(Arc::as_ptr(entity), i);
                Ok(i)
            };
            let mut edits = Vec::new();
            let mut witness_work=0;
            let mut live_count:usize=0;
            for edit in self.undo.iter().chain(self.redo.iter().rev()) {
                if let Some(w)=&edit.mixed_witness {
                    w.charge(live_count,self.allocated_document.len(),edit.records.len(),&mut witness_work)?;
                }
                live_count+=edit.records.iter().filter(|r|r.before.is_none()).count();
                live_count=live_count.checked_sub(edit.records.iter().filter(|r|r.after.is_none()).count()).ok_or_else(||invalid("invalid live count"))?;
                let mut records = Vec::new();
                for row in &edit.records {
                    records.push(Named(Delta {
                        id: row.id.clone(),
                        before: row.before.as_ref().map(&mut intern).transpose()?,
                        after: row.after.as_ref().map(&mut intern).transpose()?,
                    }));
                }
                edits.push(Named(Edit {
                    records,
                    evolution: edit.authored_evolution.clone(),
                    document: edit.document.as_deref().map(|doc| Named(doc.graph())),
                    ifc: edit.ifc_changes(),
                    document_mutation: edit.document_mutation,
                    document_batch: edit.document_batch,
                    exchange_group_import: !edit.document_mutation && edit.document.as_ref().is_some_and(|g| session_document::graph_has_nested_groups(g.graph())),
                    mixed_witness: edit.mixed_witness.clone().map(Named),
                }));
            }
            let current = self
                .entities
                .values()
                .map(&mut intern)
                .collect::<Result<_>>()?;
            let witnessed:Vec<_>=edits.iter().enumerate().filter_map(|(i,Named(e))|e.mixed_witness.as_ref().map(|_|i)).collect();
            serde_json::to_writer(out, &Archive {
                schema: if !witnessed.is_empty(){ WITNESS_SCHEMA } else if edits.iter().any(|Named(edit)| edit.document.is_some()) {
                    DOCUMENT_SCHEMA
                } else {
                    snapshot_schema(&snapshots)
                }
                .into(),
                revision: self.revision,
                cursor: self.undo.len(),
                snapshots,
                edits,
                current,
                witnessed,
                allocated: self.allocated.iter().cloned().collect(),
                allocated_topology: self.allocated_topology.iter().map(topology_ref).collect(),
                allocated_document: self.document_mutation_seen.then(|| self.allocated_document.iter().cloned().collect()),
            })
            .map_err(|e| BrepV2Error::from(e).into())
        }

        /// Validate every snapshot and replay the retained timeline before
        /// returning a new document. Errors leave the caller's session alone.
        /// The host must supply a fresh incarnation, as for `new`; preview
        /// leases are neither serialized nor accepted from the old document.
        pub fn import_checkpoint_json(new_session: impl Into<String>, src: &str) -> Result<Self> {
            let session = Self::new(new_session)?;
            if compact::is_compact(src)? {
                return compact::read(session, src);
            }
            let Named(archive): Named<Archive> =
                serde_json::from_str(src).map_err(BrepV2Error::from)?;
            check(
                archive.schema == DOCUMENT_SCHEMA || archive.schema == WITNESS_SCHEMA
                    || archive.schema == snapshot_schema(&archive.snapshots),
                "checkpoint schema does not match its snapshot kinds",
            )?;
            check(
                (archive.schema == DOCUMENT_SCHEMA || archive.schema == WITNESS_SCHEMA)
                    == archive.edits.iter().any(|Named(e)| e.document.is_some()),
                "native graph checkpoint schema mismatch",
            )?;
            Self::replay_checkpoint(session, archive, Snapshot::decode, |graph, _, _, _| Ok(graph))
        }

        fn replay_checkpoint<G,S>(
            mut session: Self,
            archive: Archive<G,S>,
            decode_snapshot: impl FnMut(S) -> Result<StoredEntity>,
            mut decode_document: impl FnMut(G, Option<&DocumentGraphV2>, &[StoredEntity], &mut [bool]) -> Result<DocumentGraphV2>,
        ) -> Result<Self> {
            let derived = archive.schema == DERIVED_RESERVATIONS_SCHEMA;
            let compact = archive.schema == COMPACT_SCHEMA || derived;
            let marked:Vec<_>=archive.edits.iter().enumerate().filter_map(|(i,Named(e))|e.mixed_witness.as_ref().map(|_|i)).collect();
            check(marked==archive.witnessed && (compact || (archive.schema==WITNESS_SCHEMA)==!marked.is_empty()),
                "exact replay witness index/schema mismatch")?;
            let doc_reservations = archive.allocated_document;
            let has_mutations = archive.edits.iter().any(|Named(e)| e.document_mutation);
            check(!has_mutations || doc_reservations.is_some(), "missing live document UUID reservations")?;
            if let Some(ids) = doc_reservations.as_ref() {
                check(ids.len() <= 131_072, "document UUID reservation budget")?;
                for id in ids {
                    check(session_document::good_uuid(id) && session.allocated_document.insert(id.clone()),
                        "invalid or duplicate document UUID reservation")?;
                }
                session.document_mutation_seen = true;
            }
            let count = archive.edits.len();
            check(archive.cursor <= count, "cursor out of bounds")?;
            let min_revision = (count as u64)
                .checked_add((count - archive.cursor) as u64)
                .ok_or_else(|| invalid("history count overflow"))?;
            check(
                (min_revision..=MAX_WIRE_COUNTER).contains(&archive.revision)
                    && archive.revision % 2 == archive.cursor as u64 % 2
                    && (count != 0 || archive.revision == 0),
                "revision inconsistent with history",
            )?;
            for id in archive.allocated {
                valid_id(&id.0, "allocated entity")?;
                check(session.allocated.insert(id), "duplicate allocated entity")?;
            }
            for TopologyRef { body, entity } in archive.allocated_topology {
                let name = match &entity {
                    TopologyId::Body(id) => {
                        check(id == &body, "body reservation owner mismatch")?;
                        &id.0
                    }
                    TopologyId::Shell(id) => &id.0,
                    TopologyId::Face(id) => &id.0,
                    TopologyId::Loop(id) => &id.0,
                    TopologyId::Coedge(id) => &id.0,
                    TopologyId::Edge(id) => &id.0,
                    TopologyId::Vertex(id) => &id.0,
                };
                // Topology names come from authored bodies. Match the exact
                // B-Rep validator's rules rather than narrowing valid documents.
                check(!name.trim().is_empty(), "empty topology identifier")?;
                check(
                    session.allocated.contains(&EntityIdV2::from(&body)),
                    "unreserved topology owner",
                )?;
                check(
                    session.allocated_topology.insert((body, entity)),
                    "duplicate topology reservation",
                )?;
            }
            let pool: Vec<_> = archive
                .snapshots
                .into_iter()
                .map(|Named(snapshot)| snapshot)
                .map(decode_snapshot)
                .collect::<Result<_>>()?;
            if derived {
                // Explicit extras must be disjoint from all actually retained
                // root snapshots. Do not infer from definition-only pool rows.
                let retired = std::mem::take(&mut session.allocated_topology);
                let mut root_slots = vec![false;pool.len()];
                for slot in archive.edits.iter().flat_map(|Named(edit)| &edit.records)
                    .filter_map(|Named(row)| row.after)
                {
                    let seen = root_slots.get_mut(slot).ok_or_else(|| invalid("invalid root snapshot slot"))?;
                    if std::mem::replace(seen,true) { continue; }
                    if let Some(body) = pool[slot].body() {
                        check(session.allocated.contains(&EntityIdV2::from(&body.id)), "unreserved derived topology owner")?;
                        session.allocated_topology.extend(body_topology_ids(body).map(|id|(body.id.clone(),id)));
                    }
                }
                for key in retired {
                    check(session.allocated_topology.insert(key), "explicit topology reservation duplicates retained topology")?;
                }
            }
            for (owner, _) in &session.allocated_topology {
                check(
                    session
                        .allocated_topology
                        .contains(&(owner.clone(), TopologyId::Body(owner.clone()))),
                    "missing owner body reservation",
                )?;
            }
            let certified = compact.then(|| pool.iter().map(Arc::as_ptr).collect());
            let topo: Vec<_> = pool
                .iter()
                .map(|e| e.body().map(topology_refs).unwrap_or_default())
                .collect();
            let mut used = vec![false; pool.len()];
            let mut live: BTreeMap<EntityIdV2, usize> = BTreeMap::new();
            let mut seen = BTreeSet::new();
            let mut seen_topo = BTreeSet::new();
            let mut timeline = Vec::new();
            let mut at_cursor = BTreeMap::new();
            let mut document_at_cursor = None;
            let mut live_document: Option<Arc<ValidatedDocumentV2>> = None;
            let mut seen_document = BTreeSet::new();
            let mut live_document_mutated = false;
            let mut replay_units=0usize;
            for (idx, Named(edit)) in archive.edits.into_iter().enumerate() {
                let ifc_edit = !edit.ifc.is_empty();
                let mut doc = edit.document
                    .map(|Named(g)| {
                        let graph = decode_document(
                            g, live_document.as_deref().map(ValidatedDocumentV2::graph), &pool, &mut used,
                        )?;
                        match &certified {
                            Some(pool) => ValidatedDocumentV2::build_from_certified_pool(graph, pool),
                            None => ValidatedDocumentV2::build(graph),
                        }
                    })
                    .transpose()?
                    .map(Arc::new);
                if let (Some(old),Some(new)) = (&live_document,&mut doc) {
                    Arc::make_mut(new).inherit_ifc(old);
                }
                if ifc_edit {
                    check(edit.document_mutation && !edit.document_batch && edit.records.is_empty()
                        && edit.mixed_witness.is_none(), "invalid IFC transaction")?;
                    if let (Some(old),Some(new)) = (&live_document,&mut doc) {
                        check(old.graph()==new.graph(), "IFC edit changed geometry bindings")?;
                        Arc::make_mut(new).assign_ifc(edit.ifc)?;
                        check(old.ifc!=new.ifc,"unchanged IFC edit")?;
                    } else {check(false,"missing IFC graph")?;}
                }
                check(!edit.records.is_empty() || doc.is_some(), "empty transaction")?;
                let before_document = live_document.clone();
                check(!edit.document_mutation || doc.is_some(), "document edit has no graph")?;
                check(!edit.document_batch || edit.document_mutation, "invalid graph batch marker")?;
                check(!edit.exchange_group_import || (!edit.document_mutation && live_document.is_none()
                    && doc.as_ref().is_some_and(|g|session_document::graph_has_nested_groups(g.graph()))),
                    "invalid structured exchange group marker")?;
                if let Some(Named(w)) = &edit.mixed_witness {
                    check(edit.document_mutation && !edit.document_batch
                        && edit.evolution.is_some() == w.authors_topology_graph()
                        && w.base_revision >= idx as u64 && w.base_revision < archive.revision,
                        "invalid mixed exact-edit witness context")?;
                    let prev=before_document.as_ref();
                    check(prev.is_some() || w.is_bind_and_block(), "mixed witness has no prior graph")?;
                    let graph=doc.as_ref().ok_or_else(||invalid("mixed witness has no candidate graph"))?;
                    // Snapshot slot bounds and current identity are checked before
                    // invoking any geometry operation on a restored scene.
                    let decoded=edit.records.iter().map(|Named(r)| {
                        check(live.get(&r.id).copied()==r.before,"mixed witness source snapshot mismatch")?;
                        let slot=|n:usize|pool.get(n).cloned().ok_or_else(||invalid("mixed witness bad slot"));
                        Ok(RecordDelta{id:r.id.clone(),before:r.before.map(slot).transpose()?,after:r.after.map(slot).transpose()?})
                    }).collect::<Result<Vec<_>>>()?;
                    mixed_witness::verify(w,&session,timeline.last(),prev,graph,&live,&pool,&decoded,edit.evolution.as_ref(),&mut replay_units)?;
                }
                if let Some(graph) = &doc {
                    let prior_ids = live_document.as_ref().map(|g| session_document::graph_ids(g.graph())).unwrap_or_default();
                    let next_ids = session_document::graph_ids(graph.graph());
                    for id in next_ids.difference(&prior_ids) {
                        check(seen_document.insert(id.clone()), "reused retired document UUID")?;
                        if doc_reservations.is_some() {
                            check(session.allocated_document.contains(id), "unreserved document UUID")?;
                        }
                    }
                    check(edit.evolution.is_none()
                        || edit.mixed_witness.as_ref().is_some_and(|Named(w)| w.authors_topology_graph()),
                        "document graph cannot author unrelated topology evolution")?;
                    if edit.document_mutation {
                        if edit.document_batch && live_document.as_ref().is_none_or(|old| old.graph().layers != graph.graph().layers) {
                            let inserted = edit.records.iter().filter(|Named(r)| r.before.is_none() && r.after.is_some()).map(|Named(r)| r.id.clone()).collect();
                            let removed = edit.records.iter().filter(|Named(r)| r.before.is_some() && r.after.is_none()).map(|Named(r)| r.id.clone()).collect();
                            let updated = edit.records.iter().filter(|Named(r)| r.before.is_some() && r.after.is_some()).map(|Named(r)| r.id.clone()).collect();
                            session_document::validate_layer_provision_transition(live_document.as_deref(), graph, &inserted, &removed, &updated)?;
                        } else if let Some(previous) = &live_document {
                            let old = previous.graph();
                            let new = graph.graph();
                            check((ifc_edit || old != new) && old.schema == new.schema
                                && old.unit_system == new.unit_system
                                && old.metres_per_unit.to_bits() == new.metres_per_unit.to_bits()
                                && old.source_omissions == new.source_omissions,
                                "invalid live document metadata transition")?;
                            if edit.document_batch {
                                let inserted=edit.records.iter().filter(|Named(r)|r.before.is_none()&&r.after.is_some()).map(|Named(r)|r.id.clone()).collect();
                                let removed=edit.records.iter().filter(|Named(r)|r.before.is_some()&&r.after.is_none()).map(|Named(r)|r.id.clone()).collect();
                                let updated=edit.records.iter().filter(|Named(r)|r.before.is_some()&&r.after.is_some()).map(|Named(r)|r.id.clone()).collect();
                                session_batch::validate_batch_document_transition(previous,graph,&inserted,&removed,&updated)?;
                            } else if edit.mixed_witness.is_none() {
                            check(previous.model_ids.difference(&graph.model_ids).cloned().collect::<BTreeSet<_>>()
                                == edit.records.iter().filter(|Named(r)| r.before.is_some() && r.after.is_none()).map(|Named(r)| r.id.clone()).collect(),
                                "document mutation removed a binding without geometry delta")?;
                            check(edit.records.iter().all(|Named(r)| match (r.before, r.after) {
                                (Some(_), None) => previous.model_ids.contains(&r.id) && !graph.model_ids.contains(&r.id),
                                (None, Some(_)) => !previous.model_ids.contains(&r.id) && graph.model_ids.contains(&r.id),
                                _ => false,
                            }), "document geometry delta is not linked to graph transition")?;
                            }

                        } else if !edit.mixed_witness.as_ref().is_some_and(|Named(w)| w.is_bind_and_block()) {
                            // A first BindAndBlock is the sole nonempty initial
                            // graph mutation certified by exact command replay above.
                            let g = graph.graph();
                            let ungrouped = g.layers.len() == 1
                                && g.unit_system == 4 && g.source_omissions.is_empty()
                                && g.groups.is_empty() && g.definitions.is_empty() && g.instances.is_empty()
                                && ((g.materials.is_empty() && g.objects.is_empty())
                                    || session_document::initial_bound_mode_graph(g, |id| live.contains_key(id))
                                    || (g.materials.len() == 1
                                        && g.objects.iter().all(|o| matches!(&o.geometry,
                                            session_document::DocumentGeometryV2::SessionEntity { id } if live.contains_key(id)))
                                        && (g.layers[0].material.as_ref() == Some(&g.materials[0].id)
                                            || g.objects.iter().any(|o| o.material.as_ref() == Some(&g.materials[0].id))
                                            || !g.materials[0].face_bindings.is_empty())));
                            check(edit.records.is_empty()
                                && (ungrouped || session_document::initial_bound_group_graph(g, |id| live.contains_key(id))
                                    || session_document::initial_bound_default_layer_graph(g, live.len(), |id| live.contains_key(id))),
                                "initial graph mutation must initialize one layer")?;
                        }
                    } else {
                        check(live_document.is_none(), "document graph cannot be overwritten by import")?;
                        check(!session_document::graph_has_nested_groups(graph.graph()) || edit.exchange_group_import,
                            "import checkpoint cannot contain nested authored groups without structured exchange")?;
                        check(
                            edit.records.iter().all(|Named(r)| r.before.is_none() && r.after.is_some())
                                && edit.records.iter().map(|Named(r)| r.id.clone()).collect::<BTreeSet<_>>() == graph.model_ids,
                            "document graph and imported root geometry disagree",
                        )?;
                    }
                }
                let mut ids = BTreeSet::new();
                let mut records = Vec::new();
                for Named(row) in &edit.records {
                    check(ids.insert(&row.id), "duplicate entity in transaction")?;
                    check(
                        live.get(&row.id).copied() == row.before,
                        "broken history chain",
                    )?;
                    check(
                        session.allocated.contains(&row.id),
                        "unreserved history entity",
                    )?;
                    check(row.before.is_some() || row.after.is_some(), "empty record")?;
                    check(
                        row.after.is_some() || edit.document_mutation || !live_document.as_ref().is_some_and(|d| d.model_ids.contains(&row.id)),
                        "checkpoint removed a native document-linked object",
                    )?;
                    if let Some(g) = &live_document {
                        if row.before.is_some() && (live_document_mutated || edit.document_mutation) {
                            check(!session_document::linked_geometry_locked(g.graph(), &row.id)?,
                                "checkpoint edits locked document geometry")?;
                        } else if row.before.is_none() && !edit.document_mutation {
                            check(!g.has_embedded_geometry(&row.id),
                                "checkpoint collides with definition geometry")?;
                        }
                    }
                    if row.before.is_none() {
                        check(seen.insert(row.id.clone()), "reused retired entity")?;
                    }
                    for slot in [row.before, row.after].into_iter().flatten() {
                        let entity = pool
                            .get(slot)
                            .ok_or_else(|| invalid("dangling snapshot index"))?;
                        check(entity.id() == row.id, "record identity mismatch")?;
                        used[slot] = true;
                    }
                    if let Some(after) = row.after {
                        if let Some(before) = row.before {
                            check(
                                std::mem::discriminant(pool[before].as_ref()) == std::mem::discriminant(pool[after].as_ref()),
                                "changed entity kind",
                            )?;
                        }
                        for key in &topo[after] {
                            check(
                                session.allocated_topology.contains(key),
                                "unreserved topology",
                            )?;
                            if !row.before.is_some_and(|before| topo[before].contains(key)) {
                                check(seen_topo.insert(key.clone()), "reused retired topology")?;
                            }
                        }
                    }
                    records.push(RecordDelta {
                        id: row.id.clone(),
                        before: row.before.map(|i| pool[i].clone()),
                        after: row.after.map(|i| pool[i].clone()),
                    });
                }
                // Multi-operand edits may retain an unchanged participant for
                // ancestry, but a whole no-op must not advance the revision.
                check(
                    doc.is_some() || records.iter().any(|r| r.before != r.after),
                    "no-op transaction",
                )?;
                if let Some(e) = &edit.evolution {
                    let same_kind = |a: &TopologyRef, b: &TopologyRef| {
                        std::mem::discriminant(&a.entity) == std::mem::discriminant(&b.entity)
                    };
                    check(
                        e.preserved.iter().all(|v| same_kind(&v.from, &v.to))
                            && e.split.iter().all(|v| {
                                v.into.len() >= 2 && v.into.iter().all(|to| same_kind(&v.from, to))
                            })
                            && e.merged.iter().all(|v| {
                                v.from.len() >= 2
                                    && v.from.iter().all(|from| same_kind(from, &v.into))
                            }),
                        "invalid topology evolution kinds or cardinality",
                    )?;
                    let before: BTreeSet<_> = edit
                        .records
                        .iter()
                        .filter_map(|Named(r)| r.before)
                        .flat_map(|i| topo[i].iter().cloned())
                        .collect();
                    let mut from = BTreeSet::new();
                    for r in e
                        .preserved
                        .iter()
                        .map(|p| &p.from)
                        .chain(e.split.iter().map(|p| &p.from))
                        .chain(e.merged.iter().flat_map(|p| &p.from))
                        .chain(&e.deleted)
                    {
                        let key = (r.body.clone(), r.entity.clone());
                        check(
                            live.get(&EntityIdV2::from(&r.body))
                                .is_some_and(|i| topo[*i].contains(&key))
                                && from.insert(key),
                            "unknown or duplicate source in topology evolution",
                        )?;
                    }
                    if from != before {
                        // Copy is the one existing authored operation that
                        // names a read-only participant. Prove the relationship
                        // instead of trusting extra references in the archive.
                        let [Named(r)] = edit.records.as_slice() else {
                            return Err(invalid("foreign source in topology evolution"));
                        };
                        let source = e
                            .preserved
                            .first()
                            .and_then(|v| live.get(&EntityIdV2::from(&v.from.body)))
                            .and_then(|i| pool[*i].body());
                        let Some((old, new)) = source.zip(r.after.and_then(|i| pool[i].body()))
                        else {
                            return Err(invalid("missing source topology in evolution"));
                        };
                        check(r.before.is_none(), "foreign source in topology evolution")?;
                        let copy = transform::copy_body(old, new.id.clone(), GEOMETRY_TOLERANCE)?;
                        check(
                            &copy.body == new && &copy.evolution == e,
                            "invalid copy topology evolution",
                        )?;
                    }
                }
                for Named(row) in &edit.records {
                    if let Some(i) = row.after {
                        live.insert(row.id.clone(), i);
                    } else {
                        live.remove(&row.id);
                    }
                }
                if let Some(e) = &edit.evolution {
                    let after: BTreeSet<_> = edit
                        .records
                        .iter()
                        .filter_map(|Named(r)| r.after)
                        .flat_map(|i| topo[i].iter().cloned())
                        .collect();
                    let mut to = BTreeSet::new();
                    for r in e
                        .preserved
                        .iter()
                        .map(|p| &p.to)
                        .chain(e.split.iter().flat_map(|p| &p.into))
                        .chain(e.merged.iter().map(|p| &p.into))
                        .chain(&e.created)
                    {
                        let key = (r.body.clone(), r.entity.clone());
                        check(to.insert(key), "duplicate result in topology evolution")?;
                    }
                    check(
                        to == after,
                        "unexpected or missing result in topology evolution",
                    )?;
                }
                if let Some(g) = &doc {
                    session_document::verify_live_bindings(g, &live.keys().cloned().collect())?;
                    live_document = Some(Arc::clone(g));
                }
                live_document_mutated |= edit.document_mutation;
                if idx + 1 == archive.cursor {
                    at_cursor = live.clone();
                    document_at_cursor = live_document.clone();
                }
                timeline.push(EntityEdit {
                    records,
                    authored_evolution: edit.evolution,
                    document: doc,
                    document_before: if edit.document_mutation { before_document } else { None },
                    document_mutation: edit.document_mutation,
                    document_batch: edit.document_batch,
                    mixed_witness: edit.mixed_witness.map(|Named(w)|w),
                });
            }
            if doc_reservations.is_none() {
                session.allocated_document = seen_document;
            } else if archive.revision == min_revision {
                check(seen_document == session.allocated_document, "orphan document UUID reservation without discarded branch")?;
            }
            check(used.iter().all(|used| *used), "unreferenced snapshot")?;
            // With no extra undo/redo transitions there cannot have been
            // a discarded branch with additional reserved handles.
            if archive.revision == min_revision {
                check(
                    seen == session.allocated && seen_topo == session.allocated_topology,
                    "orphan allocation without a discarded branch",
                )?;
            }
            check(
                archive
                    .current
                    .iter()
                    .copied()
                    .eq(at_cursor.values().copied()),
                "current scene disagrees with history cursor",
            )?;
            session.stroke_index = Default::default();
            session.entities = at_cursor
                .into_iter()
                .map(|(k, i)| (k, pool[i].clone()))
                .collect();
            session.document = document_at_cursor;
            session.redo = timeline.split_off(archive.cursor);
            session.redo.reverse();
            session.undo = timeline;
            session.revision = archive.revision;
            Ok(session)
        }
    }

#[cfg(test)]
mod borrowed_document_archive_tests {
    use super::*;
    use crate::brep::v2::session_document::{
        AuthoredLayerCreateV2, AuthoredPrimitiveV2, DocumentEditV2, DocumentIdV2,
        DocumentLayerV2,
    };

    #[test]
    fn borrowed_graph_export_is_byte_equal_to_owned_archive_serialization() {
        let mut session = KernelSessionV2::new("borrowed-checkpoint").unwrap();
        let id = |n| DocumentIdV2(format!("a129503a-44af-4f59-a724-{n:012x}"));
        let layer = DocumentLayerV2 {
            id: id(1), name: "Survey".into(), parent: None, material: None,
            color: [0;4], plot_color:[0;4], plot_weight_mm:0.,
            visible:true, locked:false, expanded:true,
        };
        session.execute(KernelCommandV2::DocumentEdit{edit:DocumentEditV2::Initialize(layer)}).unwrap();
        for n in 0..3 {
            session.execute(KernelCommandV2::DocumentEdit{
                edit:DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2{
                    layer:id(1),object_id:id(n+2),
                    geometry:AuthoredPrimitiveV2::Point{id:EntityIdV2(format!("datum-{n}")),
                        point:Vec3::new(n as f64,0.,0.)},
                }),
            }).unwrap();
        }
        session.execute(KernelCommandV2::Undo{}).unwrap();
        let bytes=session.export_checkpoint_json().unwrap();
        let owned:Named<Archive<DocumentGraphV2>>=serde_json::from_str(&bytes).unwrap();
        assert_eq!(serde_json::to_string(&owned).unwrap(),bytes);
        let cold=KernelSessionV2::import_checkpoint_json("borrowed-cold",&bytes).unwrap();
        assert_eq!(cold.history_depths(),session.history_depths());
        assert_eq!(cold.document_graph(),session.document_graph());
        assert_eq!(cold.export_checkpoint_json().unwrap(),bytes);
    }
}

#[cfg(test)]
#[path = "session_compact_checkpoint_tests.rs"]
mod compact_checkpoint_tests;
