//! Authored, source-only text metadata on an independently certified IFC2X3
//! wall/proxy. Not quantities, material, editable properties or geometry.
use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct IfcSourceLabel {
    pub property_row: usize,
    pub name: String,
    /// Explicit IFCLABEL; retain the authored string, including an empty value.
    pub ifc_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IfcSourceLabelSet {
    pub product_row: usize,
    pub body_id: BodyId,
    pub relation_row: usize,
    pub relation_uuid: String,
    pub set_row: usize,
    pub set_uuid: String,
    pub name: String,
    pub properties: Vec<IfcSourceLabel>,
}

pub(super) fn check_relation_scope(
    d: &SpfDocument,
    relation: usize,
    child: usize,
    def: &V,
) -> R<()> {
    let set = rf(def)?;
    let target = &d.rows.get(&child).ok_or_else(bad)?.keyword;
    let definition = &d.rows.get(&set).ok_or_else(bad)?.keyword;
    if !matches!(target.as_str(), "IFCWALL" | "IFCBUILDINGELEMENTPROXY")
        || definition != "IFCPROPERTYSET"
    {
        return Err(Ifc4Error::Ifc2x3PropertyScope {
            relation,
            child,
            child_kind: target.clone(),
            set,
            set_kind: definition.clone(),
        });
    }
    Ok(())
}

pub(super) fn read_set(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    ids: &mut BTreeSet<u128>,
    product_row: usize,
    body: &BodyId,
    relation_row: usize,
    label_count: &mut usize,
) -> R<IfcSourceLabelSet> {
    let r = row(d, u, relation_row, "IFCRELDEFINESBYPROPERTIES", 6)?;
    check_relation_scope(d, relation_row, product_row, &r[5])?;
    let relation_uuid = common(d, u, r, ids)?;
    null(&r[2])?;
    null(&r[3])?;
    let [V::Ref(member)] = list(&r[4])? else {
        return Err(bad());
    };
    if *member != product_row {
        return Err(bad());
    }
    let set_row = rf(&r[5])?;
    let p = row(d, u, set_row, "IFCPROPERTYSET", 5)?;
    let set_uuid = common(d, u, p, ids)?;
    let name = txt(&p[2])?;
    null(&p[3])?;
    let fields = list(&p[4])?;
    if fields.is_empty() {
        return Err(bad());
    }
    if fields.len() > MAX_OBJECTS - *label_count {
        return Err(Ifc4Error::ResourceLimit);
    }
    *label_count += fields.len();
    let mut properties = Vec::with_capacity(fields.len());
    let mut names = BTreeSet::new();
    for f in fields {
        let property_row = rf(f)?;
        let a = row(d, u, property_row, "IFCPROPERTYSINGLEVALUE", 4)?;
        let key = txt(&a[0])?;
        if !names.insert(key.clone()) {
            return Err(bad());
        }
        null(&a[1])?;
        null(&a[3])?;
        let V::Typed(ty, vals) = &a[2] else {
            return Err(bad());
        };
        let [V::String(s)] = vals.as_slice() else {
            return Err(bad());
        };
        if ty != "IFCLABEL" || s.chars().count() > 255 || s.chars().any(char::is_control) {
            return Err(Ifc4Error::Ifc2x3Profile(
                "only bounded, unitless IFCLABEL source properties are certified",
            ));
        }
        properties.push(IfcSourceLabel {
            property_row,
            name: key,
            ifc_label: s.clone(),
        });
    }
    Ok(IfcSourceLabelSet {
        product_row,
        body_id: body.clone(),
        relation_row,
        relation_uuid,
        set_row,
        set_uuid,
        name,
        properties,
    })
}
