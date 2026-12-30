//! Read-only source evidence for task brief associations. The catalog proves
//! authored IFC4 spatial labels and explicit aggregation paths, not geometry.
use super::{
    read_spf::{parse_spf, SpfValue as V},
    Ifc4Error, R,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramSpatialClass {
    #[serde(rename = "IFCPROJECT")]
    Project,
    #[serde(rename = "IFCSITE")]
    Site,
    #[serde(rename = "IFCBUILDING")]
    Building,
    #[serde(rename = "IFCBUILDINGSTOREY")]
    Storey,
    #[serde(rename = "IFCSPACE")]
    Space,
}
impl ProgramSpatialClass {
    fn from_keyword(keyword: &str) -> Option<(Self, usize)> {
        Some(match keyword {
            "IFCPROJECT" => (Self::Project, 9),
            "IFCSITE" => (Self::Site, 14),
            "IFCBUILDING" => (Self::Building, 12),
            "IFCBUILDINGSTOREY" => (Self::Storey, 10),
            "IFCSPACE" => (Self::Space, 11),
            _ => return None,
        })
    }
    fn rank(self) -> usize {
        match self {
            Self::Project => 0,
            Self::Site => 1,
            Self::Building => 2,
            Self::Storey => 3,
            Self::Space => 4,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramSpatialEntry {
    pub global_id: String,
    pub class: ProgramSpatialClass,
    pub parent_global_id: Option<String>,
    pub name: Option<String>,
    pub source_row: usize,
    pub aggregation_row: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProgramSpatialCatalog {
    /// Trusted host-computed SHA-256 of the complete SPF bytes (including whitespace).
    pub source_sha256: String,
    pub entries: Vec<ProgramSpatialEntry>,
}

fn invalid(reason: &'static str) -> Ifc4Error {
    Ifc4Error::Invalid(reason)
}
fn guid(value: Option<&V>) -> R<&str> {
    match value {
        Some(V::String(s))
            if s.len() == 22
                && matches!(s.as_bytes().first(), Some(b'0'..=b'3'))
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$') =>
        {
            Ok(s)
        }
        _ => Err(invalid("invalid spatial or aggregation GlobalId")),
    }
}
fn reference(v: &V) -> R<usize> {
    match v {
        V::Ref(n) => Ok(*n),
        _ => Err(invalid("expected spatial aggregation entity reference")),
    }
}

/// Extract only authored IfcProject/Site/Building/BuildingStorey/Space and
/// their explicit IfcRelAggregates ownership. Unaggregated nodes retain a
/// null parent, never a guessed relation. This is not IFC geometry import or
/// EXPRESS validation of unrelated product/representation schemas.
/// The trusted caller must compute `actual_source_sha256` over these same
/// bytes and pin it against the retained attachment (if any). CAD validates
/// the digest's canonical syntax; it does not recompute the cryptographic hash.
pub fn read_program_spatial_catalog(
    bytes: &[u8],
    actual_source_sha256: &str,
) -> R<ProgramSpatialCatalog> {
    if actual_source_sha256.len() != 64
        || !actual_source_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err(invalid("invalid spatial source SHA-256 pin"));
    }
    let input = std::str::from_utf8(bytes).map_err(|_| invalid("invalid SPF text"))?;
    let doc = parse_spf(input)?;
    let mut entries = BTreeMap::new();
    let mut guids = BTreeSet::new();
    for (&row_id, row) in &doc.rows {
        let Some((class, arity)) = ProgramSpatialClass::from_keyword(&row.keyword) else {
            continue;
        };
        if row.args.len() != arity {
            return Err(invalid("unexpected IFC4 spatial entity arity"));
        }
        let id = guid(row.args.first())?;
        if !guids.insert(id.to_owned()) {
            return Err(invalid("duplicate spatial GlobalId"));
        }
        let name = match &row.args[2] {
            V::Null => None,
            V::String(s) => Some(s.clone()),
            _ => return Err(invalid("invalid IFC4 spatial Name")),
        };
        entries.insert(
            row_id,
            ProgramSpatialEntry {
                global_id: id.to_owned(),
                class,
                name,
                source_row: row_id,
                parent_global_id: None,
                aggregation_row: None,
            },
        );
    }
    let mut parents = BTreeMap::new();
    for (&relation_id, row) in &doc.rows {
        if row.keyword != "IFCRELAGGREGATES" {
            continue;
        }
        let [identity, _, _, _, parent, V::List(children)] = row.args.as_slice() else {
            return Err(invalid("invalid IFC4 aggregation attributes"));
        };
        if !guids.insert(guid(Some(identity))?.to_owned()) || children.is_empty() {
            return Err(invalid("duplicate aggregation GlobalId or empty child set"));
        }
        let parent_id = reference(parent)?;
        let mut distinct_children = BTreeSet::new();
        for child in children {
            let child_id = reference(child)?;
            if !distinct_children.insert(child_id) || parent_id == child_id {
                return Err(invalid("duplicate or self aggregation child"));
            }
            let Some(child) = entries.get(&child_id) else {
                continue;
            };
            let parent = entries
                .get(&parent_id)
                .ok_or_else(|| invalid("spatial aggregate parent has unknown spatial class"))?;
            // IFC4 supports same-class spatial decomposition (e.g. complex
            // spaces) and does not require every intermediate rank. Require
            // forward/same rank and then check ownership cycles explicitly.
            if child.class == ProgramSpatialClass::Project
                || parent.class.rank() > child.class.rank()
            {
                return Err(invalid("invalid spatial aggregation direction"));
            }
            if parents.insert(child_id, (parent_id, relation_id)).is_some() {
                return Err(invalid("multiple spatial aggregation parents"));
            }
        }
    }
    // Iterative ownership walk, O(N log N) even with very deep same-class
    // decomposition. No recursion over externally provided graph depth.
    let mut settled = BTreeSet::new();
    for &id in entries.keys() {
        let mut trail = BTreeSet::new();
        let mut at = id;
        while !settled.contains(&at) {
            if !trail.insert(at) {
                return Err(invalid("cyclic spatial aggregation"));
            }
            let Some(&(parent, _)) = parents.get(&at) else {
                break;
            };
            at = parent;
        }
        settled.extend(trail);
    }
    for (child, (parent, relation)) in parents {
        let parent_id = entries
            .get(&parent)
            .ok_or_else(|| invalid("missing spatial parent"))?
            .global_id
            .clone();
        let entry = entries
            .get_mut(&child)
            .ok_or_else(|| invalid("missing spatial child"))?;
        entry.parent_global_id = Some(parent_id);
        entry.aggregation_row = Some(relation);
    }
    Ok(ProgramSpatialCatalog {
        source_sha256: actual_source_sha256.to_owned(),
        entries: entries.into_values().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &str = include_str!("fixtures/h1-independent-two-products.ifc");
    fn fixture(extra: &str) -> String {
        SOURCE.replacen("DATA;", &format!("DATA;\n{extra}"), 1)
    }
    const SPACES: &str = "#900000=IFCSPACE('0000000000000000000010',$,'Office',$,$,$,$,$,.ELEMENT.,.INTERNAL.,$);\n        #900001=IFCRELAGGREGATES('0000000000000000000011',$,$,$,#4,(#900000));";
    // Actual positive fixture SHA-256, computed independently over its complete SPF.
    const PIN: &str = "b8ae579ffa9bf4c52774ba0813c29a137816decd48a2eca1252b5531f3d780b9";
    #[test]
    fn program_catalog_preserves_explicit_ifc_space_and_source_identity() {
        let source = fixture(SPACES);
        let result = read_program_spatial_catalog(source.as_bytes(), PIN).unwrap();
        assert_eq!(result.entries.len(), 5);
        let room = result
            .entries
            .iter()
            .find(|r| r.class == ProgramSpatialClass::Space)
            .unwrap();
        assert_eq!(room.global_id, "0000000000000000000010");
        assert_eq!(room.name.as_deref(), Some("Office"));
        assert_eq!(
            room.parent_global_id.as_deref(),
            Some("0tGSChrgLRaxS53vZJ4S2E")
        );
        assert_eq!(room.aggregation_row, Some(900001));
        assert_eq!(result.source_sha256, PIN);
        assert!(read_program_spatial_catalog(source.as_bytes(), "bad").is_err());
    }
    #[test]
    fn program_catalog_refuses_dangling_nonsystem_duplicate_and_cyclic_links() {
        for bad in [
            SPACES.replace("#4,(#900000)", "#999999,(#900000)"),
            SPACES.replace("#4,(#900000)", "#5,(#900000)"),
            SPACES.replace("#4,(#900000)", "#4,(#900000,#900000)"),
            SPACES.replace("#4,(#900000)", "#900000,(#900000)"),
            SPACES.replace("0000000000000000000010", "bad"),
            format!(
                "{SPACES}\n#900002=IFCRELAGGREGATES('0000000000000000000012',$,$,$,#3,(#900000));"
            ),
        ] {
            assert!(read_program_spatial_catalog(fixture(&bad).as_bytes(), PIN).is_err());
        }
        let cycle = "#900000=IFCSPACE('0000000000000000000010',$,$,$,$,$,$,$,.ELEMENT.,.INTERNAL.,$);\n            #900001=IFCSPACE('0000000000000000000011',$,$,$,$,$,$,$,.ELEMENT.,.INTERNAL.,$);\n            #900002=IFCRELAGGREGATES('0000000000000000000012',$,$,$,#900000,(#900001));\n            #900003=IFCRELAGGREGATES('0000000000000000000013',$,$,$,#900001,(#900000));";
        assert!(read_program_spatial_catalog(fixture(cycle).as_bytes(), PIN).is_err());
    }
}
