//! IFC relationship audit, independent of the bounded exact import profile.
use super::lint::{is_physical_product, LintIssue, Severity};
use super::read_spf::{SpfDocument, SpfValue as V};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct LintRelations {
    pub parents: BTreeMap<usize, Vec<usize>>,
    pub storeys: BTreeMap<usize, usize>,
    pub openings: BTreeMap<usize, Vec<usize>>,
}

fn issue(issues: &mut Vec<LintIssue>, row: usize, code: &str, message: impl Into<String>) {
    issues.push(LintIssue {
        severity: Severity::Invalid,
        code: code.into(),
        row: Some(row),
        message: message.into(),
    });
}
fn reference(v: Option<&V>) -> Option<usize> {
    match v {
        Some(V::Ref(n)) => Some(*n),
        _ => None,
    }
}
fn refs(v: Option<&V>) -> Option<Vec<usize>> {
    match v {
        Some(V::List(xs)) if !xs.is_empty() => xs.iter().map(|v| reference(Some(v))).collect(),
        _ => None,
    }
}
fn spatial_rank(k: &str) -> Option<usize> {
    match k {
        "IFCPROJECT" => Some(0),
        "IFCSITE" => Some(1),
        "IFCBUILDING" => Some(2),
        "IFCBUILDINGSTOREY" => Some(3),
        "IFCSPACE" => Some(4),
        _ => None,
    }
}
fn feature(k: &str) -> bool {
    matches!(k, "IFCOPENINGELEMENT" | "IFCOPENINGSTANDARDCASE")
}
fn type_kind(k: &str) -> bool {
    k.ends_with("TYPE") || matches!(k, "IFCDOORSTYLE" | "IFCWINDOWSTYLE")
}
fn matching_type(child: &str, ty: &str) -> bool {
    match ty {
        "IFCDOORSTYLE" => child == "IFCDOOR",
        "IFCWINDOWSTYLE" => child == "IFCWINDOW",
        _ => {
            let stem = child
                .strip_suffix("STANDARDCASE")
                .or_else(|| child.strip_suffix("ELEMENTEDCASE"))
                .unwrap_or(child);
            ty.strip_suffix("TYPE") == Some(stem)
                || matches!(
                    ty,
                    "IFCTYPEOBJECT"
                        | "IFCTYPEPRODUCT"
                        | "IFCELEMENTTYPE"
                        | "IFCBUILDINGELEMENTTYPE"
                )
        }
    }
}
fn parent_once(
    map: &mut BTreeMap<usize, usize>,
    child: usize,
    parent: usize,
    row: usize,
    what: &str,
    issues: &mut Vec<LintIssue>,
) {
    if let Some(old) = map.insert(child, parent) {
        issue(
            issues,
            row,
            "multiple_owners",
            format!("#{child} has multiple {what} relationships to #{old} and #{parent}"),
        );
    }
}

// Resolve functional decomposition paths iteratively and memoize. Missing
// parents/cycles don't lead to repeated unbounded walks at project scale.
fn resolve_storey(
    start: usize,
    direct: &BTreeMap<usize, usize>,
    owner: &BTreeMap<usize, usize>,
    d: &SpfDocument,
    memo: &mut BTreeMap<usize, Option<usize>>,
    issues: &mut Vec<LintIssue>,
) -> Option<usize> {
    let mut seen = BTreeSet::new();
    let mut path = Vec::new();
    let mut n = start;
    let result = loop {
        if let Some(v) = memo.get(&n) {
            break *v;
        }
        if !seen.insert(n) {
            issue(
                issues,
                n,
                "ownership_cycle",
                format!("ownership cycle through #{n}"),
            );
            break None;
        }
        path.push(n);
        if d.rows.get(&n).is_some_and(|r| r.keyword == "IFCBUILDINGSTOREY") {
            break Some(n);
        }
        // The aggregate hierarchy is authoritative for members. Direct
        // spatial containment, if present, is reconciled by the caller.
        if let Some(p) = owner.get(&n).or_else(|| direct.get(&n)) {
            n = *p;
        } else {
            break None;
        }
    };
    for n in path {
        memo.insert(n, result);
    }
    result
}
pub(super) fn check_relations(d: &SpfDocument, issues: &mut Vec<LintIssue>) -> LintRelations {
    // The parsed rows already form an ordered ID index. Reuse it instead of
    // constructing a second tree with every geometry/metadata record.
    let kind = |n| d.rows.get(&n).map(|r| r.keyword.as_str());
    let product = |n: usize| d.rows.get(&n).is_some_and(is_physical_product);
    let mut output = LintRelations::default();
    let mut aggregate = BTreeMap::new();
    let mut contained = BTreeMap::new();
    let mut opening_host = BTreeMap::new();
    let mut fill_opening = BTreeMap::new();
    let mut opening_fill = BTreeMap::new();
    let mut typed = BTreeMap::new();
    let mut mat = BTreeMap::new();
    for (&row, rel) in &d.rows {
        let k = rel.keyword.as_str();
        let (parent_slot, child_slot, single) = match k {
            "IFCRELAGGREGATES" | "IFCRELNESTS" => (4, 5, false),
            "IFCRELCONTAINEDINSPATIALSTRUCTURE"
            | "IFCRELDEFINESBYTYPE"
            | "IFCRELDEFINESBYPROPERTIES"
            | "IFCRELASSOCIATESMATERIAL" => (5, 4, false),
            "IFCRELVOIDSELEMENT" | "IFCRELFILLSELEMENT" => (4, 5, true),
            _ => continue,
        };
        let parent = reference(rel.args.get(parent_slot));
        let children = if single {
            reference(rel.args.get(child_slot)).map(|n| vec![n])
        } else {
            refs(rel.args.get(child_slot))
        };
        let (Some(parent), Some(children)) = (parent, children) else {
            issue(
                issues,
                row,
                "relation_arity",
                format!("{k} requires valid parent and nonempty child references"),
            );
            continue;
        };
        let Some(pk) = kind(parent) else {
            issue(
                issues,
                row,
                "dangling_relationship",
                format!("{k} parent #{parent} missing"),
            );
            continue;
        };
        let mut seen = BTreeSet::new();
        for child in children {
            let Some(ck) = kind(child) else {
                issue(
                    issues,
                    row,
                    "dangling_relationship",
                    format!("{k} child #{child} missing"),
                );
                continue;
            };
            if parent == child || !seen.insert(child) {
                issue(
                    issues,
                    row,
                    "invalid_relationship",
                    format!("{k} contains self/duplicate member #{child}"),
                );
                continue;
            }
            match k {
                "IFCRELAGGREGATES" | "IFCRELNESTS" => {
                    match (spatial_rank(pk), spatial_rank(ck)) {
                        (Some(a), Some(b)) if a + 1 == b => {
                            parent_once(&mut aggregate, child, parent, row, "decomposition", issues)
                        }
                        (None, None)
                            if product(parent)
                                && product(child)
                                && !feature(pk)
                                && !feature(ck) =>
                        {
                            parent_once(
                                &mut aggregate,
                                child,
                                parent,
                                row,
                                "decomposition",
                                issues,
                            );
                            output.parents.entry(parent).or_default().push(child);
                        }
                        // IFC decomposition also applies to non-product objects
                        // (e.g. tasks); do not impose the CAD subset on them.
                        (None, None) if !product(parent) && !product(child) => {}
                        _ => issue(
                            issues,
                            row,
                            "invalid_aggregate_classes",
                            format!("invalid decomposition {pk} #{parent} → {ck} #{child}"),
                        ),
                    }
                }
                "IFCRELCONTAINEDINSPATIALSTRUCTURE" => {
                    if spatial_rank(pk).is_some_and(|r| r >= 1) && product(child) && !feature(ck) {
                        parent_once(
                            &mut contained,
                            child,
                            parent,
                            row,
                            "spatial containment",
                            issues,
                        );
                    } else if !product(child)
                        && spatial_rank(ck).is_none()
                        && spatial_rank(pk).is_some_and(|r| r >= 1)
                    {
                        // Unrecognized product classes are not invalidated
                        // merely because the bounded CAD importer has no class.
                    } else {
                        issue(
                            issues,
                            row,
                            "invalid_containment_classes",
                            format!("{pk} #{parent} cannot contain {ck} #{child}"),
                        );
                    }
                }
                "IFCRELVOIDSELEMENT" => {
                    if !product(parent) || feature(pk) || !feature(ck) {
                        issue(
                            issues,
                            row,
                            "invalid_void_classes",
                            format!("invalid host/opening {pk} #{parent} → {ck} #{child}"),
                        );
                        continue;
                    }
                    parent_once(&mut opening_host, child, parent, row, "void host", issues);
                    output.openings.entry(parent).or_default().push(child);
                }
                "IFCRELFILLSELEMENT" => {
                    if !feature(pk) || !product(child) || feature(ck) {
                        issue(
                            issues,
                            row,
                            "invalid_fill_classes",
                            format!("invalid opening/filling {pk} #{parent} → {ck} #{child}"),
                        );
                        continue;
                    }
                    parent_once(
                        &mut fill_opening,
                        child,
                        parent,
                        row,
                        "filling opening",
                        issues,
                    );
                    parent_once(
                        &mut opening_fill,
                        parent,
                        child,
                        row,
                        "filling element",
                        issues,
                    );
                }
                "IFCRELDEFINESBYTYPE" => {
                    if !type_kind(pk) || type_kind(ck) || spatial_rank(ck) == Some(0) {
                        issue(
                            issues,
                            row,
                            "invalid_type_relationship",
                            format!("invalid typing {pk} #{parent} → {ck} #{child}"),
                        );
                    } else if product(child) && !matching_type(ck, pk) {
                        issue(
                            issues,
                            row,
                            "invalid_type_relationship",
                            format!("type {pk} is incompatible with {ck} #{child}"),
                        );
                    } else {
                        parent_once(&mut typed, child, parent, row, "type", issues);
                    }
                }
                "IFCRELDEFINESBYPROPERTIES" => {
                    if !matches!(
                        pk,
                        "IFCPROPERTYSET"
                            | "IFCELEMENTQUANTITY"
                            | "IFCPREDEFINEDPROPERTYSET"
                            | "IFCDOORLININGPROPERTIES"
                            | "IFCDOORPANELPROPERTIES"
                            | "IFCWINDOWLININGPROPERTIES"
                            | "IFCWINDOWPANELPROPERTIES"
                    ) && !pk.ends_with("PROPERTIES")
                    {
                        issue(
                            issues,
                            row,
                            "invalid_property_relationship",
                            format!("unsupported/non-property definition {pk} #{parent}"),
                        );
                    }
                    if type_kind(ck) || feature(ck) && ck.ends_with("TYPE") {
                        issue(
                            issues,
                            row,
                            "invalid_property_relationship",
                            format!("occurrence property relation cannot define type #{child}"),
                        );
                    }
                }
                "IFCRELASSOCIATESMATERIAL" => {
                    if !pk.starts_with("IFCMATERIAL") {
                        issue(
                            issues,
                            row,
                            "invalid_material_relationship",
                            format!("material definition expected at #{parent}, got {pk}"),
                        );
                    } else {
                        parent_once(&mut mat, child, parent, row, "material", issues);
                    }
                }
                _ => {}
            }
        }
    }
    let projects = d.rows
        .iter()
        .filter(|(_, row)| row.keyword == "IFCPROJECT")
        .map(|(n, _)| *n)
        .collect::<Vec<_>>();
    if projects.len() != 1 {
        issues.push(LintIssue {
            severity: Severity::Invalid,
            code: "spatial_project_count".into(),
            row: projects.first().copied(),
            message: format!("expected one project; got {}", projects.len()),
        });
    }
    for required in ["IFCSITE", "IFCBUILDING", "IFCBUILDINGSTOREY"] {
        if !d.rows.values().any(|row| row.keyword == required) {
            issues.push(LintIssue {
                severity: Severity::Invalid,
                code: "missing_spatial_hierarchy".into(),
                row: projects.first().copied(),
                message: format!("{required} missing from project hierarchy"),
            });
        }
    }
    // Check the complete ownership graph, including spatial-only cycles.
    let mut ownership = aggregate.clone();
    for (&n, &h) in &opening_host {
        ownership.insert(n, h);
    }
    // Enforce void/fill closure separately; inherit fill storey when omitted.
    for (&n, &o) in &fill_opening {
        if !opening_host.contains_key(&o) {
            issue(
                issues,
                n,
                "orphan_filling",
                format!("filling #{n} points to opening #{o} without host"),
            );
        }
        if !ownership.contains_key(&n) {
            ownership.insert(n, o);
        }
    }
    let mut memo = BTreeMap::<usize, Option<usize>>::new();
    for (&n, row) in &d.rows {
        let k = row.keyword.as_str();
        if let Some(rank) = spatial_rank(k) {
            if rank > 0 && !aggregate.contains_key(&n) {
                issue(
                    issues,
                    n,
                    "orphan_spatial",
                    format!("{k} #{n} has no spatial parent"),
                );
            }
        }
        if feature(k) && !opening_host.contains_key(&n) {
            issue(
                issues,
                n,
                "orphan_opening",
                format!("opening #{n} has no void host"),
            );
        }
        if !is_physical_product(row) {
            continue;
        }
        let s = resolve_storey(n, &contained, &ownership, d, &mut memo, issues);
        if let Some(storey) = s {
            output.storeys.insert(n, storey);
        }
        if let Some(&direct) = contained.get(&n) {
            if let Some(other) =
                resolve_storey(direct, &contained, &ownership, d, &mut memo, issues)
            {
                if s.is_some_and(|v| v != other) {
                    issue(
                        issues,
                        n,
                        "conflicting_containment",
                        format!("direct and inherited storey differ for #{n}"),
                    );
                }
            }
        }
        if s.is_none()
            && !contained.contains_key(&n)
            && !aggregate.contains_key(&n)
            && matches!(
                k,
                "IFCMEMBER" | "IFCMEMBERSTANDARDCASE" | "IFCPLATE" | "IFCBUILDINGELEMENTPART"
            )
        {
            issue(
                issues,
                n,
                "orphan_member",
                format!("{k} #{n} has neither a valid assembly nor storey"),
            );
        }
        let landing = k == "IFCSLAB"
            && matches!(d.rows[&n].args.get(8),Some(V::Enum(s)) if s=="LANDING"||s==".LANDING.");
        if landing && aggregate.get(&n).and_then(|p| kind(*p)) != Some("IFCSTAIR") {
            issue(
                issues,
                n,
                "landing_owner",
                format!("LANDING slab #{n} has no stair decomposition parent"),
            );
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::super::{read_spf::SpfRow, IfcSourceSchema};
    use super::*;
    fn doc(entries: &[(usize, &str, Vec<V>)]) -> SpfDocument {
        SpfDocument {
            schema: IfcSourceSchema::Ifc4,
            rows: entries
                .iter()
                .map(|(n, k, args)| {
                    (
                        *n,
                        SpfRow {
                            keyword: k.to_string(),
                            args: args.clone(),
                        },
                    )
                })
                .collect(),
        }
    }
    fn aggregate(parent: usize, children: &[usize]) -> Vec<V> {
        vec![
            V::Null,
            V::Null,
            V::Null,
            V::Null,
            V::Ref(parent),
            V::List(children.iter().copied().map(V::Ref).collect()),
        ]
    }
    fn contains(parent: usize, children: &[usize]) -> Vec<V> {
        let mut a = aggregate(parent, children);
        a.swap(4, 5);
        a
    }
    fn baseline() -> Vec<(usize, &'static str, Vec<V>)> {
        vec![
            (1, "IFCPROJECT", vec![]),
            (2, "IFCSITE", vec![]),
            (3, "IFCBUILDING", vec![]),
            (4, "IFCBUILDINGSTOREY", vec![]),
            (11, "IFCRELAGGREGATES", aggregate(1, &[2])),
            (12, "IFCRELAGGREGATES", aggregate(2, &[3])),
            (13, "IFCRELAGGREGATES", aggregate(3, &[4])),
        ]
    }
    #[test]
    fn stair_landing_and_direct_storey_member_are_valid() {
        let mut rows = baseline();
        let mut landing = vec![V::Null; 9];
        landing[8] = V::Enum("LANDING".into());
        rows.extend([
            (5, "IFCSTAIR", vec![]),
            (6, "IFCSLAB", landing),
            (7, "IFCMEMBER", vec![]),
            (8, "IFCSTAIRFLIGHT", vec![]),
            (
                14,
                "IFCRELCONTAINEDINSPATIALSTRUCTURE",
                contains(4, &[5, 7]),
            ),
            (15, "IFCRELAGGREGATES", aggregate(5, &[6, 8])),
        ]);
        let mut issues = vec![];
        let r = check_relations(&doc(&rows), &mut issues);
        assert!(issues.is_empty());
        assert_eq!(r.storeys[&6], 4);
        assert_eq!(r.storeys[&7], 4);
        assert_eq!(r.parents[&5], vec![6, 8]);
    }
    #[test]
    fn bad_opening_parent_and_orphan_member_are_located() {
        let mut rows = baseline();
        rows.extend([
            (5, "IFCOPENINGELEMENT", vec![]),
            (6, "IFCMEMBER", vec![]),
            (
                14,
                "IFCRELVOIDSELEMENT",
                vec![V::Null, V::Null, V::Null, V::Null, V::Ref(99), V::Ref(5)],
            ),
        ]);
        let mut issues = vec![];
        check_relations(&doc(&rows), &mut issues);
        for (n, code) in [
            (14, "dangling_relationship"),
            (5, "orphan_opening"),
            (6, "orphan_member"),
        ] {
            assert!(issues.iter().any(|i| i.row == Some(n) && i.code == code));
        }
    }
}
