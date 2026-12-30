//! Continuity of authored references across certified native edits.
//! Edges are command receipts, not inferred from shape similarity or ID churn.
//! Projections never rewrite the authored brief, IFC evidence, or bundle anchors.
use crate::{
    ifc4::ProgramSpatialCatalog,
    profession_container::ProfessionAnchor,
    program_brief::{
        evaluate_program_brief, validate_program_brief, ProgramBinding, ProgramBrief,
        ProgramNativeKind, ProgramNativeSelector, ProgramReport, ProgramSpatialRef, ProgramStatus,
    },
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::{session::KernelSessionV2, session_document::IfcAssignment};

const SCHEMA: &str = "tomo.reference-lineage/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageLedger {
    schema: String,
    edges: Vec<LineageEdge>,
    abandoned_revisions: BTreeSet<u64>,
    decisions: Vec<LineageDecision>,
    #[serde(default)]
    program_births: Vec<ProgramBirth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    gaps: Vec<LineageGap>,
}

impl Default for LineageLedger {
    fn default() -> Self {
        Self {
            schema: SCHEMA.into(),
            edges: Vec::new(),
            abandoned_revisions: BTreeSet::new(),
            decisions: Vec::new(),
            program_births: Vec::new(),
            gaps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BindingBirth {
    revision: u64,
    undo_depth: usize,
}
impl BindingBirth {
    fn through_revision(revision: u64) -> Self {
        Self {
            revision,
            undo_depth: usize::MAX,
        }
    }
    fn precedes(self, revision: u64, undo_depth: usize) -> bool {
        revision > self.revision || undo_depth > self.undo_depth
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProgramBindingKey {
    brief_id: String,
    item_id: String,
    role: LineageProgramRole,
    kind: ProgramNativeKind,
    native_id: String,
    body_id: Option<String>,
    ifc_key: Option<(u8, String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProgramBirth {
    selector: ProgramBindingKey,
    birth: BindingBirth,
}

impl ProgramBindingKey {
    fn of(
        brief_id: &str,
        item_id: &str,
        role: LineageProgramRole,
        binding: &ProgramBinding,
    ) -> Option<Self> {
        let native = binding.native.as_ref()?;
        Some(Self {
            brief_id: brief_id.into(),
            item_id: item_id.into(),
            role,
            kind: native.kind,
            native_id: native.id.clone(),
            body_id: native.body_id.clone(),
            ifc_key: binding
                .ifc
                .as_ref()
                .map(|r| (r.class as u8, r.source_sha256.clone(), r.global_id.clone())),
        })
    }
}

fn program_binding_keys(brief: &ProgramBrief) -> BTreeSet<ProgramBindingKey> {
    let mut keys = BTreeSet::new();
    let mut add = |item_id: &str, role, bindings: &[ProgramBinding]| {
        keys.extend(
            bindings
                .iter()
                .filter_map(|b| ProgramBindingKey::of(&brief.id, item_id, role, b)),
        );
    };
    for row in &brief.requirements {
        add(&row.id, LineageProgramRole::Numerator, &row.bindings);
        add(
            &row.id,
            LineageProgramRole::Denominator,
            &row.denominator_bindings,
        );
    }
    for space in &brief.space_registry {
        add(&space.id, LineageProgramRole::Space, &space.bindings);
    }
    keys
}

/// A valid edit for which the native receipt cannot support a complete mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageGap {
    pub revision: u64,
    pub undo_depth: usize,
    pub diagnostic: String,
    pub touched_ids: Vec<String>,
}

impl LineageGap {
    fn validate(&self) -> Result<(), String> {
        if self.revision == 0
            || self.undo_depth == 0
            || !valid_text(&self.diagnostic)
            || self.touched_ids.iter().any(|id| !valid_text(id))
        {
            return Err("invalid native observation gap".into());
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageEventId {
    pub revision: u64,
    pub component: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageEdge {
    pub revision: u64,
    #[serde(default)]
    pub component: u32,
    pub undo_depth: usize,
    pub kind: LineageKind,
    pub sources: Vec<LineageGeometry>,
    pub targets: Vec<LineageGeometry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub face_links: Vec<LineageFaceLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageFaceLink {
    pub source_body_id: String,
    pub source_face_id: String,
    pub target_body_id: String,
    pub target_face_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineageKind {
    Split,
    Merge,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageGeometry {
    pub entity_id: String,
    pub body_id: Option<String>,
    pub object_id: Option<String>,
    /// Native surface area, absent if the kernel cannot certify a scalar.
    pub area_m2: Option<f64>,
    pub volume_m3: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ifc_assignment: Option<IfcAssignment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineageBasis {
    Area,
    Volume,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LineageDecision {
    pub revision: u64,
    #[serde(default)]
    pub component: u32,
    pub actor: String,
    pub reason: String,
    pub resolution: LineageResolution,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum LineageResolution {
    Assign { target_id: String },
    SplitProportionally { basis: LineageBasis },
    ConfirmMerge,
    ConfirmMergeWithAssignment { source_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineageAnchorEndpoint {
    Source,
    Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineageProgramRole {
    Numerator,
    Denominator,
    Space,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum LineageReference {
    Program {
        brief_id: String,
        item_id: String,
        role: LineageProgramRole,
        original_native_id: String,
        native_kind: ProgramNativeKind,
        source_body_id: Option<String>,
        ifc: Option<ProgramSpatialRef>,
    },
    IfcAssignment {
        assignment: IfcAssignment,
        original_native_id: String,
    },
    Anchor {
        id: String,
        endpoint: LineageAnchorEndpoint,
        original_native_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageTarget {
    pub native_id: String,
    pub native_kind: ProgramNativeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_id: Option<String>,
    pub share: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageReferenceState {
    pub reference: LineageReference,
    pub targets: Vec<LineageTarget>,
    pub unresolved_revisions: Vec<u64>,
    pub unresolved_edges: Vec<LineageEventId>,
    /// Empty targets without unresolved edges can be an explicit supersession.
    pub superseded: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageCandidate {
    pub geometry: LineageGeometry,
    /// Fraction of the total native measured *output* surface area.
    pub area_fraction: Option<f64>,
    /// Fraction of the total native measured output volume.
    pub volume_fraction: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbiguousReference {
    pub revision: u64,
    #[serde(default)]
    pub component: u32,
    pub kind: LineageKind,
    pub candidates: Vec<LineageCandidate>,
    pub affected_references: Vec<LineageReference>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineageReport {
    pub schema: String,
    pub active_revisions: Vec<u64>,
    pub active_edges: Vec<LineageEventId>,
    pub decisions: Vec<LineageDecision>,
    pub references: Vec<LineageReferenceState>,
    pub ambiguities: Vec<AmbiguousReference>,
    pub gaps: Vec<LineageGap>,
}

fn valid_text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(char::is_control)
}

impl LineageGeometry {
    fn identifier(&self, kind: ProgramNativeKind) -> Option<&str> {
        match kind {
            ProgramNativeKind::Entity => Some(&self.entity_id),
            ProgramNativeKind::Object => self.object_id.as_deref(),
            ProgramNativeKind::Body => self.body_id.as_deref(),
            _ => None,
        }
    }

    fn value(&self, basis: LineageBasis) -> Option<f64> {
        match basis {
            LineageBasis::Area => self.area_m2,
            LineageBasis::Volume => self.volume_m3,
        }
    }
}

fn total(geometry: &[LineageGeometry], basis: LineageBasis) -> Option<f64> {
    let sum = geometry.iter().try_fold(0., |sum, part| {
        let sum = sum + part.value(basis)?;
        sum.is_finite().then_some(sum)
    })?;
    (sum > 0.).then_some(sum)
}

impl LineageEdge {
    fn key(&self) -> LineageEventId {
        LineageEventId {
            revision: self.revision,
            component: self.component,
        }
    }

    fn validate(&self) -> Result<(), String> {
        if self.revision == 0
            || self.undo_depth == 0
            || !match self.kind {
                LineageKind::Split => self.sources.len() == 1 && self.targets.len() >= 2,
                LineageKind::Merge => self.sources.len() >= 2 && self.targets.len() == 1,
                LineageKind::Replace => self.sources.len() == 1 && self.targets.len() == 1,
            }
        {
            return Err("invalid native lineage cardinality or history coordinate".into());
        }
        for side in [&self.sources, &self.targets] {
            let mut aliases = BTreeMap::new();
            for g in side {
                for id in std::iter::once(&g.entity_id)
                    .chain(&g.body_id)
                    .chain(&g.object_id)
                {
                    if !valid_text(id)
                        || aliases
                            .insert(id, &g.entity_id)
                            .is_some_and(|a| a != &g.entity_id)
                    {
                        return Err("invalid or ambiguous native lineage identity".into());
                    }
                }
                if g.area_m2
                    .into_iter()
                    .chain(g.volume_m3)
                    .any(|v| !v.is_finite() || v < 0.)
                {
                    return Err("invalid native lineage quantity".into());
                }
            }
            if side.iter().any(|g| {
                g.ifc_assignment
                    .as_ref()
                    .is_some_and(|a| g.object_id.as_deref() != Some(a.id.0.as_str()))
            }) {
                return Err("IFC assignment is not anchored to its witnessed native object".into());
            }
            let entities: BTreeSet<_> = side.iter().map(|g| &g.entity_id).collect();
            if entities.len() != side.len() {
                return Err("repeated native lineage entity".into());
            }
        }
        let sides = |side: &[LineageGeometry]| -> BTreeSet<String> {
            side.iter().filter_map(|g| g.body_id.clone()).collect()
        };
        let sources = sides(&self.sources);
        let targets = sides(&self.targets);
        let mut unique = BTreeSet::new();
        if self.face_links.iter().any(|link| {
            !sources.contains(&link.source_body_id)
                || !targets.contains(&link.target_body_id)
                || !valid_text(&link.source_face_id)
                || !valid_text(&link.target_face_id)
                || !unique.insert(link)
        }) {
            return Err("invalid or duplicate native face lineage link".into());
        }
        Ok(())
    }

    fn direct_ifc_conflict(&self) -> bool {
        self.sources
            .iter()
            .filter_map(|g| g.ifc_assignment.as_ref())
            .map(ifc_semantics)
            .collect::<BTreeSet<_>>()
            .len()
            > 1
    }

    fn candidates(&self) -> Vec<LineageCandidate> {
        let area = total(&self.targets, LineageBasis::Area);
        let volume = total(&self.targets, LineageBasis::Volume);
        self.targets
            .iter()
            .map(|g| LineageCandidate {
                geometry: g.clone(),
                area_fraction: g.area_m2.zip(area).map(|(v, sum)| v / sum),
                volume_fraction: g.volume_m3.zip(volume).map(|(v, sum)| v / sum),
            })
            .collect()
    }
}

fn ifc_semantics(a: &IfcAssignment) -> (&Option<String>, &Option<String>, &Option<String>) {
    (&a.class, &a.predefined, &a.storey)
}

impl LineageDecision {
    fn key(&self) -> LineageEventId {
        LineageEventId {
            revision: self.revision,
            component: self.component,
        }
    }

    fn validate(&self, edge: &LineageEdge) -> Result<(), String> {
        if !valid_text(&self.actor) || !valid_text(&self.reason) {
            return Err("lineage decision requires a named actor and reason".into());
        }
        match (&self.resolution, edge.kind) {
            (LineageResolution::Assign { target_id }, LineageKind::Split)
                if edge.targets.iter().any(|g| g.entity_id == *target_id) =>
            {
                Ok(())
            }
            (LineageResolution::SplitProportionally { basis }, LineageKind::Split)
                if total(&edge.targets, *basis).is_some()
                    && edge
                        .targets
                        .iter()
                        .all(|g| g.value(*basis).is_some_and(|v| v > 0.)) =>
            {
                Ok(())
            }
            (LineageResolution::ConfirmMerge, LineageKind::Merge) if !edge.direct_ifc_conflict() => Ok(()),
            (LineageResolution::ConfirmMergeWithAssignment { source_id }, LineageKind::Merge)
                if edge.sources.iter().any(|g| g.entity_id == *source_id) => Ok(()),
            (LineageResolution::ConfirmMerge, LineageKind::Merge) =>
                Err("merged objects have different IFC assignments; choose the source assignment explicitly".into()),
            _ => Err(
                "decision does not match the lineage candidates or measured allocation basis"
                    .into(),
            ),
        }
    }
}

fn check_component_aliases(
    edge: &LineageEdge,
    sources: &mut BTreeSet<String>,
    targets: &mut BTreeSet<String>,
) -> Result<(), String> {
    for (geometry, seen) in [(&edge.sources, sources), (&edge.targets, targets)] {
        let aliases: BTreeSet<&str> = geometry
            .iter()
            .flat_map(|g| {
                [
                    Some(g.entity_id.as_str()),
                    g.body_id.as_deref(),
                    g.object_id.as_deref(),
                ]
                .into_iter()
                .flatten()
            })
            .collect();
        if aliases.iter().any(|id| seen.contains(*id)) {
            return Err("native alias belongs to multiple lineage components in one edit".into());
        }
        seen.extend(aliases.into_iter().map(str::to_owned));
    }
    Ok(())
}

impl LineageLedger {
    pub fn is_empty(&self) -> bool {
        self.edges.is_empty() && self.gaps.is_empty() && self.program_births.is_empty()
    }

    pub fn edges(&self) -> &[LineageEdge] {
        &self.edges
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err("invalid reference lineage schema".into());
        }
        if self
            .program_births
            .windows(2)
            .any(|pair| pair[0].selector >= pair[1].selector)
            || self.program_births.iter().any(|p| {
                !valid_text(&p.selector.brief_id)
                    || !valid_text(&p.selector.item_id)
                    || !valid_text(&p.selector.native_id)
            })
        {
            return Err("invalid or duplicate program binding birth".into());
        }
        let mut by_edge = BTreeMap::new();
        let mut revisions = BTreeSet::new();
        let mut last = None::<&LineageEdge>;
        let mut last_depth = 0;
        let mut source_aliases = BTreeSet::new();
        let mut target_aliases = BTreeSet::new();
        for edge in &self.edges {
            edge.validate()?;
            let same_edit = last.is_some_and(|prev| prev.revision == edge.revision);
            if same_edit {
                let prev = last.ok_or("missing native lineage component")?;
                if prev.component.checked_add(1) != Some(edge.component)
                    || prev.undo_depth != edge.undo_depth
                {
                    return Err("unordered or mismatched native lineage components".into());
                }
            } else {
                if edge.component != 0 || last.is_some_and(|prev| prev.revision >= edge.revision) {
                    return Err("non-monotonic native lineage revisions".into());
                }
                if !self.abandoned_revisions.contains(&edge.revision) {
                    if edge.undo_depth <= last_depth {
                        return Err("non-monotonic active native lineage history".into());
                    }
                    last_depth = edge.undo_depth;
                }
                source_aliases.clear();
                target_aliases.clear();
            }
            check_component_aliases(edge, &mut source_aliases, &mut target_aliases)?;
            last = Some(edge);
            revisions.insert(edge.revision);
            by_edge.insert(edge.key(), edge);
        }
        let mut previous_gap = None::<&LineageGap>;
        for gap in &self.gaps {
            gap.validate()?;
            if previous_gap.is_some_and(|g| gap.revision <= g.revision) {
                return Err("non-monotonic native observation gaps".into());
            }
            previous_gap = Some(gap);
            revisions.insert(gap.revision);
        }
        if !self.abandoned_revisions.is_subset(&revisions) {
            return Err("unknown abandoned native lineage revision".into());
        }
        let mut resolved = BTreeSet::new();
        for decision in &self.decisions {
            let edge = by_edge
                .get(&decision.key())
                .ok_or("decision refers to unknown lineage edge")?;
            if !resolved.insert(decision.key()) {
                return Err("repeated immutable lineage decision".into());
            }
            decision.validate(edge)?;
        }
        Ok(())
    }

    /// Check whether a persisted ledger can refer to this decoded checkpoint.
    /// Only the trusted capture adapter can attest the original edit receipt.
    pub fn validate_for_session(&self, session: &KernelSessionV2) -> Result<(), String> {
        self.validate()?;
        let (undo, redo) = session.history_depths();
        if self
            .program_births
            .iter()
            .any(|p| p.birth.revision > session.revision())
            || self
                .edges
                .iter()
                .map(|e| (e.revision, e.undo_depth))
                .chain(self.gaps.iter().map(|g| (g.revision, g.undo_depth)))
                .any(|(revision, depth)| {
                    revision > session.revision()
                        || (!self.abandoned_revisions.contains(&revision)
                            && depth > undo.saturating_add(redo))
                })
        {
            return Err("reference lineage lies outside the native checkpoint history".into());
        }
        Ok(())
    }

    /// Observe successful native publication only. Undo and Redo instead select
    /// a cursor through replay. A new edit retires the old redo tail even when
    /// the new edit itself has no topology lineage.
    pub fn record_edit(
        &mut self,
        prior_undo_depth: usize,
        edge: Option<LineageEdge>,
    ) -> Result<(), String> {
        self.record_batch(prior_undo_depth, edge.into_iter().collect())
    }

    pub fn record_batch(
        &mut self,
        prior_undo_depth: usize,
        edges: Vec<LineageEdge>,
    ) -> Result<(), String> {
        if let Some(first) = edges.first() {
            if prior_undo_depth.checked_add(1) != Some(first.undo_depth)
                || self
                    .edges
                    .last()
                    .is_some_and(|last| last.revision >= first.revision)
            {
                return Err("native lineage batch is not the next published edit".into());
            }
            let mut sources = BTreeSet::new();
            let mut targets = BTreeSet::new();
            for (component, edge) in edges.iter().enumerate() {
                edge.validate()?;
                if edge.revision != first.revision
                    || edge.undo_depth != first.undo_depth
                    || usize::try_from(edge.component).ok() != Some(component)
                {
                    return Err(
                        "native lineage components must share one edit and be ordered".into(),
                    );
                }
                check_component_aliases(edge, &mut sources, &mut targets)?;
            }
        }
        self.abandoned_revisions.extend(
            self.edges
                .iter()
                .filter(|e| e.undo_depth > prior_undo_depth)
                .map(|e| e.revision),
        );
        self.abandoned_revisions.extend(
            self.gaps
                .iter()
                .filter(|g| g.undo_depth > prior_undo_depth)
                .map(|g| g.revision),
        );
        self.edges.extend(edges);
        Ok(())
    }

    pub fn record_gap(&mut self, prior_undo_depth: usize, gap: LineageGap) -> Result<(), String> {
        gap.validate()?;
        if prior_undo_depth.checked_add(1) != Some(gap.undo_depth)
            || self.edges.last().is_some_and(|e| e.revision > gap.revision)
            || self.gaps.last().is_some_and(|g| g.revision >= gap.revision)
        {
            return Err("observation gap is not part of the next published native edit".into());
        }
        self.abandoned_revisions.extend(
            self.edges
                .iter()
                .filter(|e| e.undo_depth > prior_undo_depth && e.revision != gap.revision)
                .map(|e| e.revision),
        );
        self.abandoned_revisions.extend(
            self.gaps
                .iter()
                .filter(|g| g.undo_depth > prior_undo_depth)
                .map(|g| g.revision),
        );
        self.gaps.push(gap);
        Ok(())
    }

    /// The host observed an out-of-band history revision, but cannot prove
    /// whether it was a forward publication, Undo, or Redo. Do not rewrite
    /// the previous branch audit based on an unknown observation.
    pub fn record_unverified_history(&mut self, gap: LineageGap) -> Result<(), String> {
        gap.validate()?;
        if self.edges.last().is_some_and(|e| e.revision > gap.revision)
            || self.gaps.last().is_some_and(|g| g.revision >= gap.revision)
        {
            return Err("unverified history observation is older than existing lineage".into());
        }
        self.gaps.push(gap);
        Ok(())
    }

    fn active_gaps(&self, undo_depth: usize) -> impl Iterator<Item = &LineageGap> {
        self.gaps.iter().filter(move |g| {
            g.undo_depth <= undo_depth && !self.abandoned_revisions.contains(&g.revision)
        })
    }

    /// Keep existing selector ancestry when only titles, thresholds, or other
    /// bindings change. Newly authored selectors start at the currently active
    /// native history cursor, not at the last global revision alone.
    pub fn record_program_bindings(
        &mut self,
        prior: Option<&ProgramBrief>,
        next: &ProgramBrief,
        revision: u64,
        undo_depth: usize,
    ) -> Result<(), String> {
        validate_program_brief(next)?;
        let before = prior.map(program_binding_keys).unwrap_or_default();
        let indexed = self
            .program_births
            .iter()
            .map(|p| (&p.selector, p.birth))
            .collect::<BTreeMap<_, _>>();
        let birth = BindingBirth {
            revision,
            undo_depth,
        };
        self.program_births = program_binding_keys(next)
            .into_iter()
            .filter_map(|selector| {
                let birth = if before.contains(&selector) {
                    indexed.get(&selector).copied()?
                } else {
                    birth
                };
                Some(ProgramBirth { selector, birth })
            })
            .collect();
        Ok(())
    }

    fn program_birth(
        &self,
        brief_id: &str,
        item_id: &str,
        role: LineageProgramRole,
        binding: &ProgramBinding,
    ) -> BindingBirth {
        ProgramBindingKey::of(brief_id, item_id, role, binding)
            .and_then(|k| {
                self.program_births
                    .binary_search_by(|p| p.selector.cmp(&k))
                    .ok()
            })
            .map(|i| self.program_births[i].birth)
            .unwrap_or_default()
    }

    pub fn resolve(&mut self, undo_depth: usize, decision: LineageDecision) -> Result<(), String> {
        self.validate()?;
        let edge = self
            .active(undo_depth)
            .find(|e| e.key() == decision.key())
            .ok_or("cannot decide lineage outside the current native history")?;
        if self.decisions.iter().any(|d| d.key() == decision.key()) {
            return Err("lineage decision already recorded".into());
        }
        if edge.kind == LineageKind::Merge {
            let inherited = self.effective_merge_ifc(edge)?;
            let classes: BTreeSet<_> = inherited
                .values()
                .flat_map(|assignments| assignments.iter().map(ifc_semantics))
                .collect();
            match &decision.resolution {
                LineageResolution::ConfirmMerge if classes.len() > 1 =>
                    return Err("merged objects have different IFC assignments; choose the source assignment explicitly".into()),
                LineageResolution::ConfirmMergeWithAssignment { source_id }
                    if inherited.get(source_id).is_none_or(|v| v.len() != 1) =>
                    return Err("the selected merge source does not have one unambiguous IFC assignment".into()),
                _ => {}
            }
        }
        decision.validate(edge)?;
        self.decisions.push(decision);
        Ok(())
    }

    fn effective_merge_ifc(
        &self,
        merge: &LineageEdge,
    ) -> Result<BTreeMap<String, Vec<IfcAssignment>>, String> {
        let replay = Replay::new(self, merge.undo_depth - 1)?;
        let mut witnesses = BTreeMap::<String, Vec<IfcAssignment>>::new();
        for edge in &replay.edges {
            for source in &edge.sources {
                let Some(assignment) = &source.ifc_assignment else {
                    continue;
                };
                let seed = ProgramNativeSelector {
                    kind: ProgramNativeKind::Object,
                    id: assignment.id.0.clone(),
                    body_id: None,
                };
                let (targets, _) = replay.apply(
                    &seed,
                    false,
                    BindingBirth::through_revision(edge.revision - 1),
                    true,
                );
                for destination in &merge.sources {
                    if destination.ifc_assignment.is_none()
                        && targets.iter().any(|p| {
                            destination.identifier(p.selector.kind) == Some(p.selector.id.as_str())
                        })
                    {
                        let assignments =
                            witnesses.entry(destination.entity_id.clone()).or_default();
                        if !assignments
                            .iter()
                            .any(|a| ifc_semantics(a) == ifc_semantics(assignment))
                        {
                            assignments.push(assignment.clone());
                        }
                    }
                }
            }
        }
        for source in &merge.sources {
            if let Some(assignment) = &source.ifc_assignment {
                witnesses.insert(source.entity_id.clone(), vec![assignment.clone()]);
            }
        }
        Ok(witnesses)
    }

    fn active(&self, undo_depth: usize) -> impl Iterator<Item = &LineageEdge> {
        self.edges.iter().filter(move |e| {
            e.undo_depth <= undo_depth && !self.abandoned_revisions.contains(&e.revision)
        })
    }
}

#[derive(Clone)]
struct Projected {
    selector: ProgramNativeSelector,
    share: Option<f64>,
    tentative: bool,
    produced_at: u64,
}

struct Replay<'a> {
    edges: Vec<&'a LineageEdge>,
    decisions: BTreeMap<LineageEventId, &'a LineageResolution>,
}

impl<'a> Replay<'a> {
    fn new(ledger: &'a LineageLedger, undo_depth: usize) -> Result<Self, String> {
        ledger.validate()?;
        Ok(Self {
            edges: ledger.active(undo_depth).collect(),
            decisions: ledger
                .decisions
                .iter()
                .map(|d| (d.key(), &d.resolution))
                .collect(),
        })
    }

    fn apply(
        &self,
        selector: &ProgramNativeSelector,
        generic: bool,
        birth: BindingBirth,
        live_ifc: bool,
    ) -> (Vec<Projected>, Vec<LineageEventId>) {
        let mut result = vec![Projected {
            selector: selector.clone(),
            share: Some(1.),
            tentative: false,
            produced_at: 0,
        }];
        let mut unresolved = Vec::new();
        for edge in self
            .edges
            .iter()
            .filter(|e| birth.precedes(e.revision, e.undo_depth))
        {
            let mut next: Vec<Projected> = Vec::new();
            let resolve = self.decisions.get(&edge.key()).copied();
            let split_allocation = match resolve {
                Some(LineageResolution::SplitProportionally { basis }) => {
                    total(&edge.targets, *basis).map(|sum| (*basis, sum))
                }
                _ => None,
            };
            for entry in result {
                if entry.produced_at == edge.revision {
                    next.push(entry);
                    continue;
                }
                if entry.selector.kind == ProgramNativeKind::Face {
                    let body_id = entry.selector.body_id.as_deref();
                    if !edge
                        .sources
                        .iter()
                        .any(|g| g.body_id.is_some() && g.body_id.as_deref() == body_id)
                    {
                        next.push(entry);
                        continue;
                    }
                    let links: Vec<_> = edge
                        .face_links
                        .iter()
                        .filter(|link| {
                            Some(link.source_body_id.as_str()) == body_id
                                && link.source_face_id == entry.selector.id
                                && !matches!(resolve, Some(LineageResolution::Assign { target_id })
                                if !edge.targets.iter().any(|g| &g.entity_id == target_id
                                    && g.body_id.as_deref() == Some(&link.target_body_id)))
                        })
                        .collect();
                    let pending = links.is_empty() || (links.len() > 1 && resolve.is_none());
                    if pending && unresolved.last() != Some(&edge.key()) {
                        unresolved.push(edge.key());
                    }
                    // Native topology proves membership, not a particular
                    // per-face allocation percentage.
                    let fraction = if links.len() > 1 { None } else { entry.share };
                    for link in links {
                        next.push(Projected {
                            selector: ProgramNativeSelector {
                                kind: ProgramNativeKind::Face,
                                id: link.target_face_id.clone(),
                                body_id: Some(link.target_body_id.clone()),
                            },
                            share: fraction,
                            tentative: pending || entry.tentative,
                            produced_at: edge.revision,
                        });
                    }
                    continue;
                }
                let kind = [
                    ProgramNativeKind::Entity,
                    ProgramNativeKind::Body,
                    ProgramNativeKind::Object,
                ]
                .into_iter()
                .filter(|k| generic || *k == entry.selector.kind)
                .find(|k| {
                    edge.sources
                        .iter()
                        .any(|g| g.identifier(*k) == Some(&entry.selector.id))
                });
                let Some(kind) = kind else {
                    next.push(entry);
                    continue;
                };
                if live_ifc
                    && matches!(resolve, Some(LineageResolution::ConfirmMergeWithAssignment { source_id })
                    if !edge.sources.iter().any(|g| &g.entity_id == source_id
                        && g.identifier(kind) == Some(entry.selector.id.as_str())))
                {
                    continue;
                }
                let pending = edge.kind != LineageKind::Replace && resolve.is_none();
                if pending && unresolved.last() != Some(&edge.key()) {
                    unresolved.push(edge.key());
                }
                let tentative = entry.tentative || pending;
                // Follow possible descendants for impact reporting, but never
                // publish a tentative branch as a confirmed assignment.
                for successor in &edge.targets {
                    if matches!(resolve, Some(LineageResolution::Assign { target_id }) if *target_id != successor.entity_id)
                    {
                        continue;
                    }
                    let fraction = split_allocation
                        .and_then(|(basis, sum)| successor.value(basis).map(|value| value / sum))
                        .unwrap_or(1.);
                    let (kind, id) = successor
                        .identifier(kind)
                        .map(|id| (kind, id))
                        .unwrap_or((ProgramNativeKind::Entity, &successor.entity_id));
                    let share = entry.share.map(|share| share * fraction);
                    if let Some(prior) = next.iter_mut().find(|p| {
                        p.selector.kind == kind
                            && p.selector.id == id
                            && p.tentative == tentative
                            && p.produced_at == edge.revision
                    }) {
                        prior.share = prior.share.zip(share).map(|(a, b)| a + b);
                    } else {
                        next.push(Projected {
                            selector: ProgramNativeSelector {
                                kind,
                                id: id.into(),
                                body_id: None,
                            },
                            share,
                            tentative,
                            produced_at: edge.revision,
                        });
                    }
                }
            }
            result = next;
        }
        result.retain(|p| !p.tentative);
        (result, unresolved)
    }
}

fn push_state(
    report: &mut LineageReport,
    ambiguities: &mut BTreeMap<LineageEventId, AmbiguousReference>,
    replay: &Replay<'_>,
    reference: LineageReference,
    selector: &ProgramNativeSelector,
    generic: bool,
    birth: BindingBirth,
) {
    let live_ifc = matches!(&reference, LineageReference::IfcAssignment { .. });
    let (projected, unresolved_edges) = replay.apply(selector, generic, birth, live_ifc);
    let superseded = live_ifc && projected.is_empty() && unresolved_edges.is_empty();
    for key in &unresolved_edges {
        if let Some(edge) = replay.edges.iter().find(|e| e.key() == *key) {
            let ambiguity = ambiguities
                .entry(*key)
                .or_insert_with(|| AmbiguousReference {
                    revision: key.revision,
                    component: key.component,
                    kind: edge.kind,
                    candidates: edge.candidates(),
                    affected_references: Vec::new(),
                });
            if !ambiguity.affected_references.contains(&reference) {
                ambiguity.affected_references.push(reference.clone());
            }
        }
    }
    report.references.push(LineageReferenceState {
        reference,
        targets: projected
            .into_iter()
            .map(|p| LineageTarget {
                native_id: p.selector.id,
                native_kind: p.selector.kind,
                body_id: p.selector.body_id,
                share: p.share,
            })
            .collect(),
        unresolved_revisions: unresolved_edges
            .iter()
            .map(|key| key.revision)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        unresolved_edges,
        superseded,
    });
}

impl LineageLedger {
    pub fn report(
        &self,
        undo_depth: usize,
        brief: Option<&ProgramBrief>,
        anchors: &[ProfessionAnchor],
        project_id: &str,
    ) -> Result<LineageReport, String> {
        let replay = Replay::new(self, undo_depth)?;
        let revisions: BTreeSet<_> = replay.edges.iter().map(|e| e.revision).collect();
        let mut report = LineageReport {
            schema: "tomo.reference-lineage-report/1".into(),
            active_edges: replay.edges.iter().map(|edge| edge.key()).collect(),
            active_revisions: revisions.iter().copied().collect(),
            decisions: self
                .decisions
                .iter()
                .filter(|d| revisions.contains(&d.revision))
                .cloned()
                .collect(),
            references: Vec::new(),
            ambiguities: Vec::new(),
            gaps: self.active_gaps(undo_depth).cloned().collect(),
        };
        let mut ambiguities = BTreeMap::new();
        if let Some(brief) = brief {
            validate_program_brief(brief)?;
            let mut program = |item_id: &str, role, bindings: &[ProgramBinding]| {
                for binding in bindings {
                    if let Some(native) = &binding.native {
                        push_state(
                            &mut report,
                            &mut ambiguities,
                            &replay,
                            LineageReference::Program {
                                brief_id: brief.id.clone(),
                                item_id: item_id.into(),
                                role,
                                original_native_id: native.id.clone(),
                                native_kind: native.kind,
                                source_body_id: native.body_id.clone(),
                                ifc: binding.ifc.clone(),
                            },
                            native,
                            false,
                            self.program_birth(&brief.id, item_id, role, binding),
                        );
                    }
                }
            };
            for r in &brief.requirements {
                program(&r.id, LineageProgramRole::Numerator, &r.bindings);
                program(
                    &r.id,
                    LineageProgramRole::Denominator,
                    &r.denominator_bindings,
                );
            }
            for space in &brief.space_registry {
                program(&space.id, LineageProgramRole::Space, &space.bindings);
            }
        }
        let mut witnessed_ifc = BTreeSet::new();
        for edge in &replay.edges {
            for source in &edge.sources {
                if let Some(assignment) = &source.ifc_assignment {
                    let id = assignment.id.0.clone();
                    if witnessed_ifc.insert((id.clone(), ifc_semantics(assignment))) {
                        push_state(
                            &mut report,
                            &mut ambiguities,
                            &replay,
                            LineageReference::IfcAssignment {
                                assignment: assignment.clone(),
                                original_native_id: id.clone(),
                            },
                            &ProgramNativeSelector {
                                kind: ProgramNativeKind::Object,
                                id,
                                body_id: None,
                            },
                            false,
                            BindingBirth::through_revision(edge.revision - 1),
                        );
                    }
                }
            }
        }
        for anchor in anchors {
            for (owner, id, endpoint) in [
                (
                    &anchor.source_project_id,
                    anchor.source_native_id.as_deref(),
                    LineageAnchorEndpoint::Source,
                ),
                (
                    &anchor.target_project_id,
                    Some(anchor.target_native_id.as_str()),
                    LineageAnchorEndpoint::Target,
                ),
            ] {
                if owner == project_id {
                    if let Some(id) = id {
                        push_state(
                            &mut report,
                            &mut ambiguities,
                            &replay,
                            LineageReference::Anchor {
                                id: anchor.id.clone(),
                                endpoint,
                                original_native_id: id.into(),
                            },
                            &ProgramNativeSelector {
                                kind: ProgramNativeKind::Entity,
                                id: id.into(),
                                body_id: None,
                            },
                            true,
                            BindingBirth::default(),
                        );
                    }
                }
            }
        }
        report.ambiguities = ambiguities.into_values().collect();
        Ok(report)
    }
}

fn project_bindings(
    replay: &Replay<'_>,
    bindings: &mut Vec<ProgramBinding>,
    birth_for: impl Fn(&ProgramBinding) -> BindingBirth,
) -> BTreeSet<LineageEventId> {
    let mut projected = Vec::with_capacity(bindings.len());
    let mut unresolved = BTreeSet::new();
    for binding in std::mem::take(bindings) {
        let Some(native) = &binding.native else {
            projected.push(binding);
            continue;
        };
        let (targets, pending) = replay.apply(native, false, birth_for(&binding), false);
        if !pending.is_empty() {
            unresolved.extend(pending);
            // Retain the IFC source even without an allocated native object.
            if binding.ifc.is_some() {
                projected.push(ProgramBinding {
                    native: None,
                    ifc: binding.ifc.clone(),
                });
            }
        }
        projected.extend(targets.into_iter().map(|p| ProgramBinding {
            native: Some(p.selector),
            ifc: binding.ifc.clone(),
        }));
    }
    let mut seen = BTreeSet::new();
    projected.retain(|binding| {
        let native = binding
            .native
            .as_ref()
            .map(|n| (n.kind as u8, n.id.clone(), n.body_id.clone()));
        let ifc = binding
            .ifc
            .as_ref()
            .map(|s| (s.class as u8, s.source_sha256.clone(), s.global_id.clone()));
        seen.insert((native, ifc))
    });
    *bindings = projected;
    unresolved
}

/// Recompute the Pack 5 ledger against current native geometry. Allocations
/// associate real fragments and preserve their evidence shares; they do not
/// multiply an already-partitioned fragment's quantity by its share again.
pub fn evaluate_program_brief_with_lineage(
    session: &KernelSessionV2,
    brief: &ProgramBrief,
    catalogs: &[ProgramSpatialCatalog],
    lineage: &LineageLedger,
) -> Result<ProgramReport, String> {
    validate_program_brief(brief)?;
    lineage.validate_for_session(session)?;
    let replay = Replay::new(lineage, session.history_depths().0)?;
    let gaps: Vec<_> = lineage.active_gaps(session.history_depths().0).collect();
    let mut observed_gaps = BTreeMap::new();
    for r in &brief.requirements {
        let bindings = r
            .bindings
            .iter()
            .map(|b| (b, LineageProgramRole::Numerator))
            .chain(
                r.denominator_bindings
                    .iter()
                    .map(|b| (b, LineageProgramRole::Denominator)),
            );
        let relevant: Vec<_> = gaps
            .iter()
            .filter(|gap| {
                bindings.clone().any(|(b, role)| {
                    let Some(native) = &b.native else {
                        return false;
                    };
                    let birth = lineage.program_birth(&brief.id, &r.id, role, b);
                    birth.precedes(gap.revision, gap.undo_depth)
                        && (gap.touched_ids.is_empty()
                            || gap.touched_ids.contains(&native.id)
                            || native
                                .body_id
                                .as_ref()
                                .is_some_and(|id| gap.touched_ids.contains(id))
                            || replay
                                .apply(native, false, birth, false)
                                .0
                                .iter()
                                .any(|p| gap.touched_ids.contains(&p.selector.id)))
                })
            })
            .copied()
            .collect();
        if !relevant.is_empty() {
            observed_gaps.insert(r.id.clone(), relevant);
        }
    }
    let mut brief = brief.clone();
    let mut unresolved = BTreeMap::new();
    for r in &mut brief.requirements {
        let mut issues = project_bindings(&replay, &mut r.bindings, |b| {
            lineage.program_birth(&brief.id, &r.id, LineageProgramRole::Numerator, b)
        });
        issues.extend(project_bindings(
            &replay,
            &mut r.denominator_bindings,
            |b| lineage.program_birth(&brief.id, &r.id, LineageProgramRole::Denominator, b),
        ));
        if !issues.is_empty() {
            unresolved.insert(r.id.clone(), issues);
        }
    }
    for space in &mut brief.space_registry {
        project_bindings(&replay, &mut space.bindings, |b| {
            lineage.program_birth(&brief.id, &space.id, LineageProgramRole::Space, b)
        });
    }
    let mut report = evaluate_program_brief(session, &brief, catalogs)?;
    for row in &mut report.rows {
        if let Some(gaps) = observed_gaps.get(&row.requirement_id) {
            row.issues.extend(gaps.iter().map(|g| {
                format!(
                    "Unverified lineage at native edit revision {}: {}",
                    g.revision, g.diagnostic
                )
            }));
            row.status = ProgramStatus::Unverified;
            row.measured = None;
            row.difference = None;
        }
        if let Some(revisions) = unresolved.get(&row.requirement_id) {
            row.issues.extend(revisions.iter().map(|r| format!(
                "AmbiguousReference at native edit revision {} component {}; allocate the reference before assessing compliance", r.revision, r.component
            )));
            row.status = ProgramStatus::Unverified;
            row.measured = None;
            row.difference = None;
        }
    }
    report
        .unlanded_requirements
        .retain(|r| !unresolved.contains_key(r) && !observed_gaps.contains_key(r));
    Ok(report)
}

#[cfg(test)]
#[path = "reference_lineage_tests.rs"]
mod tests;
