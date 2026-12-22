//! IFC2X3 TC1 owner graph admission, not IFC4 null-owner normalization.
//! The file bundle retains the exact source records; no owner or application
//! values are synthesized into the editable geometry model.
use super::read_spf::{SpfDocument, SpfValue as V};
use super::{spf::string, Ifc4Error, R};
use std::collections::BTreeSet;

fn owner_refusal() -> Ifc4Error {
    Ifc4Error::Ifc2x3Profile("requires supported IFC2X3 owner history and actor records")
}

fn row<'a>(
    doc: &'a SpfDocument,
    consumed: &mut BTreeSet<usize>,
    v: &V,
    keyword: &str,
    arity: usize,
) -> R<&'a [V]> {
    let V::Ref(id) = v else {
        return Err(owner_refusal());
    };
    let record = doc.rows.get(id).ok_or_else(owner_refusal)?;
    if record.keyword != keyword || record.args.len() != arity {
        return Err(owner_refusal());
    }
    // Owner, person and organization declarations are shared, unlike
    // the exclusively consumed product and geometry rows.
    consumed.insert(*id);
    Ok(&record.args)
}

fn label(v: &V, optional: bool) -> R<()> {
    match v {
        V::Null if optional => Ok(()),
        V::String(s) => string(s).map(|_| ()).map_err(|_| owner_refusal()),
        _ => Err(owner_refusal()),
    }
}

fn all_null(xs: &[V]) -> R<()> {
    if xs.iter().all(|v| matches!(v, V::Null)) {
        Ok(())
    } else {
        Err(owner_refusal())
    }
}

fn organization(doc: &SpfDocument, consumed: &mut BTreeSet<usize>, v: &V) -> R<()> {
    let org = row(doc, consumed, v, "IFCORGANIZATION", 5)?;
    label(&org[0], true)?;
    label(&org[1], false)?;
    label(&org[2], true)?;
    all_null(&org[3..])
}

pub(super) fn owner_history(doc: &SpfDocument, consumed: &mut BTreeSet<usize>, v: &V) -> R<()> {
    let owner = row(doc, consumed, v, "IFCOWNERHISTORY", 8)?;
    // Admit a snapshot, not change instructions or collections of unrelated
    // actor records. Modified/deleted state and writable ownership are not inferred.
    all_null(&owner[2..3])?;
    all_null(&owner[4..7])?;
    if !matches!(&owner[3], V::Enum(s) if matches!(s.as_str(), "ADDED" | "NOCHANGE"))
        || !matches!(owner[7], V::Integer(t) if t >= 0)
    {
        return Err(owner_refusal());
    }
    let user = row(doc, consumed, &owner[0], "IFCPERSONANDORGANIZATION", 3)?;
    all_null(&user[2..])?;
    let person = row(doc, consumed, &user[0], "IFCPERSON", 8)?;
    for v in &person[..3] {
        label(v, true)?;
    }
    if all_null(&person[1..3]).is_ok() {
        return Err(owner_refusal());
    }
    all_null(&person[3..])?;
    organization(doc, consumed, &user[1])?;
    let app = row(doc, consumed, &owner[1], "IFCAPPLICATION", 4)?;
    organization(doc, consumed, &app[0])?;
    for v in &app[1..] {
        label(v, false)?;
    }
    Ok(())
}
