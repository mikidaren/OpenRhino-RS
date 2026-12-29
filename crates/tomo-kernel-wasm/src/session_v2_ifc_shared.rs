//! The strict semantic reader consumes each representation once. Expand only
//! the temporary validation input, then immediately rebind the occurrence paths
//! to the same native definition. The live graph never contains these copies.
use super::*;
use std::collections::BTreeSet;
use tomo_nurbs::brep::v2::session_document::DocumentOwnerV2;

type Rows = BTreeMap<usize, String>;

// Restore one representation map per repeated native leaf after the native
// writer has validated each placement independently. Never group by bounds.
pub(super) fn restore(text: String, doc: &FactorizedIfcDocument) -> Result<String, String> {
    let mut grouped: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for p in &doc.products {
        if let [part] = p.parts.as_slice() {
            grouped
                .entry(&part.native_object_id)
                .or_default()
                .push(p.global_id.as_str());
        }
    }
    grouped.retain(|_, v| v.len() > 1);
    if grouped.is_empty() {
        return Ok(text);
    }
    let mut table = rows(&text);
    let shapes: BTreeMap<_, _> = table
        .values()
        .filter_map(|s| {
            let guid = s.split_once("('")?.1.split_once("'")?.0;
            let r = refs(s);
            if guid.len() != 22 || r.len() < 2 {
                return None;
            }
            let pds = r[1];
            if !table.get(&pds)?.starts_with("IFCPRODUCTDEFINITIONSHAPE(") {
                return None;
            }
            Some((guid.to_owned(), pds))
        })
        .collect();
    for group in grouped.values() {
        let mut map = None;
        for &guid in group {
            let pds = shapes.get(guid).ok_or("Missing shared product shape")?;
            let [rep] = refs(&table[pds])[..] else {
                return Err("Ambiguous shared representation".into());
            };
            let context = *refs(&table[&rep]).first().ok_or("Missing context")?;
            let origin = put(&mut table, "IFCCARTESIANPOINT((0.,0.,0.));".into())?;
            let mapped = if let Some(m) = map {
                for k in closure(&table, rep)? {
                    table.remove(&k);
                }
                m
            } else {
                let pt = put(&mut table, "IFCCARTESIANPOINT((0.,0.,0.));".into())?;
                let z = put(&mut table, "IFCDIRECTION((0.,0.,1.));".into())?;
                let x = put(&mut table, "IFCDIRECTION((1.,0.,0.));".into())?;
                let axis = put(&mut table, format!("IFCAXIS2PLACEMENT3D(#{pt},#{z},#{x});"))?;
                let m = put(&mut table, format!("IFCREPRESENTATIONMAP(#{axis},#{rep});"))?;
                map = Some(m);
                m
            };
            let op = put(
                &mut table,
                format!("IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#{origin},1.,$);"),
            )?;
            let item = put(&mut table, format!("IFCMAPPEDITEM(#{mapped},#{op});"))?;
            let shape = put(
                &mut table,
                format!(
                    "IFCSHAPEREPRESENTATION(#{context},'Body','MappedRepresentation',(#{item}));"
                ),
            )?;
            table.insert(*pds, format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));"));
        }
    }
    let out = emit(&text, table)?;
    let cold = admission(&out)?;
    if cold.products.len() != doc.products.len() || cold.leaf_body_count != doc.leaf_body_count {
        return Err("Lost shared representation".into());
    }
    Ok(out)
}
fn refs(line: &str) -> Vec<usize> {
    let mut quoted = false;
    let mut it = line.chars().peekable();
    let mut result = vec![];
    while let Some(c) = it.next() {
        if c == '\'' {
            quoted = !quoted;
        }
        if c == '#' && !quoted {
            let digits: String =
                std::iter::from_fn(|| it.next_if(|v| v.is_ascii_digit())).collect();
            if let Ok(n) = digits.parse() {
                result.push(n);
            }
        }
    }
    result
}
fn rows(text: &str) -> Rows {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().strip_prefix('#')?.split_once('=')?;
            Some((k.trim().parse().ok()?, v.trim().into()))
        })
        .collect()
}
fn closure(rows: &Rows, start: usize) -> Result<BTreeSet<usize>, String> {
    let mut set = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(k) = todo.pop() {
        let line = rows.get(&k).ok_or("Missing mapped row")?;
        if line.starts_with("IFCGEOMETRICREPRESENTATIONCONTEXT(") || !set.insert(k) {
            continue;
        }
        todo.extend(refs(line));
    }
    Ok(set)
}
fn put(rows: &mut Rows, s: String) -> Result<usize, String> {
    let n = rows
        .last_key_value()
        .ok_or("Empty IFC")?
        .0
        .checked_add(1)
        .ok_or("Row limit")?;
    if rows.len() >= 1_000_000 {
        return Err("IFC expansion limit".into());
    }
    rows.insert(n, s);
    Ok(n)
}
fn emit(text: &str, rows: Rows) -> Result<String, String> {
    let mut out = text.split_once("DATA;").ok_or("Missing DATA")?.0.to_owned();
    out.push_str("DATA;\n");
    for (n, s) in rows {
        out.push_str(&format!("#{n}={s}\n"));
        if out.len() > super::super::MAX_FILE {
            return Err("IFC expansion budget".into());
        }
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(out)
}
pub(super) fn admission(text: &str) -> Result<FactorizedIfcDocument, String> {
    let first = match read_factorized_ifc_document(text) {
        Ok(doc) => return Ok(doc),
        Err(e) => e.to_string(),
    };
    if !text.contains("IFCMAPPEDITEM(") {
        return Err(first);
    }
    let mut table = rows(text);
    // Do not attempt rewriting arbitrary multi-line STEP or unparsed records.
    let original = text
        .split_once("DATA;")
        .and_then(|v| v.1.split_once("ENDSEC;"))
        .ok_or("Invalid IFC data")?
        .0;
    if original.lines().filter(|l| !l.trim().is_empty()).count() != table.len() {
        return Err(first);
    }
    let items: Vec<_> = table
        .iter()
        .filter(|(_, v)| v.starts_with("IFCMAPPEDITEM("))
        .map(|(k, _)| *k)
        .collect();
    let mut used = BTreeSet::new();
    let mut aliases = BTreeMap::new();
    let mut bytes = text.len();
    for item in items {
        let [map, transform] = refs(&table[&item])[..] else {
            return Err(first);
        };
        let [axis, rep] = refs(table.get(&map).ok_or("Missing mapping")?)[..] else {
            return Err(first);
        };
        if used.insert(rep) {
            continue;
        }
        let mut changes = BTreeMap::new();
        for k in closure(&table, rep)? {
            let len = table[&k].len();
            bytes += len + 16;
            if bytes > super::super::MAX_FILE {
                return Err("Shared representation budget".into());
            }
            changes.insert(k, put(&mut table, String::new())?);
        }
        for (&k, &copy) in &changes {
            let row = &table[&k];
            if row.contains('\'') && !row.starts_with("IFCSHAPEREPRESENTATION(") {
                return Err(first);
            }
            let mut s = String::new();
            let mut chunks = row.split('#');
            s.push_str(chunks.next().unwrap());
            for chunk in chunks {
                let end = chunk.bytes().take_while(u8::is_ascii_digit).count();
                let n = chunk[..end].parse::<usize>().map_err(|e| e.to_string())?;
                s.push_str(&format!(
                    "#{}{}",
                    changes.get(&n).unwrap_or(&n),
                    &chunk[end..]
                ));
            }
            table.insert(copy, s);
        }
        let copy = changes[&rep];
        aliases.insert(copy, rep);
        let fresh = put(
            &mut table,
            format!("IFCREPRESENTATIONMAP(#{axis},#{copy});"),
        )?;
        table.insert(item, format!("IFCMAPPEDITEM(#{fresh},#{transform});"));
    }
    if aliases.is_empty() {
        return Err(first);
    }
    let mut doc = read_factorized_ifc_document(&emit(text, table)?).map_err(|e| e.to_string())?;
    let original = KernelSessionV2::import_checkpoint_json("mapped-proof", &doc.checkpoint)
        .map_err(|e| e.to_string())?;
    let mut g = original
        .document_graph()
        .ok_or("Missing mapped graph")?
        .clone();
    let defs = g
        .objects
        .iter()
        .filter_map(|o| match &o.owner {
            DocumentOwnerV2::Definition { id } => Some((o.id.clone(), id.clone())),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let leaves = doc
        .products
        .iter()
        .flat_map(|p| &p.parts)
        .map(|p| {
            (
                p.source_shape_representation_row,
                (p.native_object_id.clone(), p.native_body_id.clone()),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let mut redirects = BTreeMap::new();
    for p in doc.products.iter_mut().flat_map(|p| &mut p.parts) {
        if let Some(&target) = aliases.get(&p.source_shape_representation_row) {
            let (object, body) = leaves.get(&target).ok_or("Missing shared leaf")?;
            redirects.insert(defs[&p.native_object_id].clone(), defs[object].clone());
            p.native_object_id = object.clone();
            p.native_body_id = body.clone();
            p.source_shape_representation_row = target;
        }
    }
    for i in &mut g.instances {
        if let Some(target) = redirects.get(&i.definition) {
            i.definition = target.clone();
        }
    }
    g.definitions.retain(|d| !redirects.contains_key(&d.id));
    g.objects.retain(|o| !redirects.contains_key(&defs[&o.id]));
    let mut live = KernelSessionV2::new("shared").map_err(|e| e.to_string())?;
    live.import_document_atomic_at(0, g, vec![])
        .map_err(|e| e.to_string())?;
    doc.checkpoint = live.export_checkpoint_json().map_err(|e| e.to_string())?;
    doc.leaf_body_count -= redirects.len();
    Ok(doc)
}
