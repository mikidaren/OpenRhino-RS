//! Offsets into a single immutable, already verified local-reference archive.
//! No source geometry cloning, serialization, external pointers, or skips of
//! reference intake. A bounded chunk slice is decoded anew at selected use.
use super::*;

const OBJECT_TABLE: u32 = 0x1000_0013;
const LAYER_TABLE: u32 = 0x1000_0011;
const BLOCK_TABLE: u32 = 0x1000_0021;
const OBJECT_ROW: u32 = 0x2000_8070;
const ATTRIBUTES: u32 = 0x0200_8072;
const MAX_ROWS: usize = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    len: usize,
}

impl Span {
    fn next<'a>(source: &[u8], r: &mut Read<'a>) -> R<(Self, Chunk<'a>)> {
        let before = r.0;
        let c = r.chunk()?;
        let start = (before.as_ptr() as usize)
            .checked_sub(source.as_ptr() as usize)
            .ok_or_else(|| bad("native reference span origin"))?;
        let len = before.len() - r.0.len();
        let end = start
            .checked_add(len)
            .ok_or_else(|| bad("native reference span overflow"))?;
        if end > source.len() {
            return Err(bad("native reference span outside source"));
        }
        Ok((Self { start, len }, c))
    }

    fn read(self, source: &[u8], tag: u32) -> R<Chunk<'_>> {
        let end = self
            .start
            .checked_add(self.len)
            .ok_or_else(|| bad("native reference span overflow"))?;
        let mut r = Read(
            source
                .get(self.start..end)
                .ok_or_else(|| bad("native reference span outside source"))?,
        );
        let c = r.expect(tag)?;
        r.done()?;
        Ok(c)
    }
}

pub(super) struct IndexedReferenceObject {
    pub(super) id: [u8; 16],
    pub(super) layer_index: i32,
    pub(super) kind: u64,
    pub(super) class_id: [u8; 16],
    row: Span,
    class: Span,
    attrs: Span,
}

pub(super) struct ReferenceSourceIndex {
    source_len: usize,
    objects: Vec<IndexedReferenceObject>,
    object_ordinals: BTreeMap<[u8; 16], usize>,
    layer_rows: BTreeMap<[u8; 16], Span>,
    block_table: Option<Span>,
}

impl ReferenceSourceIndex {
    pub(super) fn build(source: &[u8], layers: &BTreeMap<i32, [u8; 16]>) -> R<Self> {
        let mut idx = Self {
            source_len: source.len(),
            objects: Vec::new(),
            object_ordinals: BTreeMap::new(),
            layer_rows: BTreeMap::new(),
            block_table: None,
        };
        let mut seen_tables = BTreeSet::new();
        let mut r = Read(source);
        r.take(32)?;
        r.expect(1)?;
        loop {
            let (span, t) = Span::next(source, &mut r)?;
            if t.tag == 0x7fff {
                break;
            }
            if !matches!(t.tag, OBJECT_TABLE | LAYER_TABLE | BLOCK_TABLE) {
                continue;
            }
            if !seen_tables.insert(t.tag) {
                return Err(bad("duplicate native reference indexed table"));
            }
            if t.tag == BLOCK_TABLE {
                // Notice presence only; N10 must still check the actual exact
                // marker when and if independence is requested.
                idx.block_table = Some(span);
                continue;
            }
            let mut body = Read(t.data);
            loop {
                let (row_span, row) = Span::next(source, &mut body)?;
                if row.tag == TABLE_END {
                    if row.value != 0 {
                        return Err(bad("invalid native reference indexed terminator"));
                    }
                    body.done()?;
                    break;
                }
                if idx.layer_rows.len() + idx.objects.len() >= MAX_ROWS {
                    return Err(unsupported("native reference row index budget"));
                }
                if t.tag == LAYER_TABLE {
                    let (layer, _) = decode_indexed_layer(row)?;
                    if layers.get(&layer.index) != Some(&layer.id)
                        || idx.layer_rows.insert(layer.id, row_span).is_some()
                    {
                        return Err(bad("native reference indexed layer identity mismatch"));
                    }
                } else {
                    let obj = decode_object_header(source, row_span, row)?;
                    if !layers.contains_key(&obj.layer_index)
                        || idx
                            .object_ordinals
                            .insert(obj.id, idx.objects.len())
                            .is_some()
                    {
                        return Err(bad(
                            "duplicate native reference indexed object or missing layer",
                        ));
                    }
                    idx.objects.push(obj);
                }
            }
        }
        if !seen_tables.contains(&OBJECT_TABLE)
            || !seen_tables.contains(&LAYER_TABLE)
            || idx.layer_rows.len() != layers.len()
        {
            return Err(bad(
                "missing or inconsistent native reference indexed table",
            ));
        }
        Ok(idx)
    }

    pub(super) fn objects(&self) -> &[IndexedReferenceObject] {
        &self.objects
    }
    pub(super) fn layer_count(&self) -> usize {
        self.layer_rows.len()
    }

    pub(super) fn checked_object<'a>(
        &self,
        source: &'a [u8],
        id: [u8; 16],
    ) -> R<(&IndexedReferenceObject, Chunk<'a>, Chunk<'a>)> {
        self.check_len(source)?;
        let n = self
            .object_ordinals
            .get(&id)
            .ok_or_else(|| unsupported("local reference object UUID not found"))?;
        let index = &self.objects[*n];
        let row = index.row.read(source, OBJECT_ROW)?;
        let actual = decode_object_header(source, index.row, row)?;
        if index.id != id
            || actual.id != id
            || index.layer_index != actual.layer_index
            || index.kind != actual.kind
            || index.class_id != actual.class_id
            || index.class != actual.class
            || index.attrs != actual.attrs
        {
            return Err(bad(
                "native reference selected object index disagrees with original",
            ));
        }
        Ok((
            index,
            index.class.read(source, CLASS)?,
            index.attrs.read(source, ATTRIBUTES)?,
        ))
    }

    pub(super) fn checked_layer<'a>(
        &self,
        source: &'a [u8],
        id: [u8; 16],
    ) -> R<(Native3dmLayer, &'a [u8])> {
        self.check_len(source)?;
        let span = self
            .layer_rows
            .get(&id)
            .ok_or_else(|| bad("missing archive-local parent layer"))?;
        let (layer, payload) = decode_indexed_layer(span.read(source, 0x2000_8050)?)?;
        if layer.id != id {
            return Err(bad(
                "native reference selected layer index disagrees with original",
            ));
        }
        Ok((layer, payload))
    }

    pub(super) fn checked_block_table<'a>(&self, source: &'a [u8]) -> R<Chunk<'a>> {
        self.check_len(source)?;
        self.block_table
            .ok_or_else(|| unsupported("missing archive-local independence block table"))?
            .read(source, BLOCK_TABLE)
    }

    fn check_len(&self, bytes: &[u8]) -> R<()> {
        if bytes.len() != self.source_len {
            return Err(bad(
                "native reference source length does not match original index",
            ));
        }
        Ok(())
    }
}

fn decode_object_header(source: &[u8], span: Span, row: Chunk<'_>) -> R<IndexedReferenceObject> {
    if row.tag != OBJECT_ROW {
        return Err(bad("native reference indexed object record"));
    }
    row.check(&[])?;
    let mut r = Read(row.data);
    let kind = r.expect(0x8200_0071)?.value;
    let (class_span, class) = Span::next(source, &mut r)?;
    if class.tag != CLASS {
        return Err(bad("native reference indexed object class header"));
    }
    let mut cr = Read(class.data);
    let cid = cr.expect(0x2fffb)?;
    cid.check(&[cid.data])?;
    let class_id = cid
        .data
        .try_into()
        .map_err(|_| bad("native reference indexed object class UUID"))?;
    cr.expect(CLASS_DATA)?;
    standard_user_strings::class_tail(&mut cr)?;
    let (attrs_span, attrs) = Span::next(source, &mut r)?;
    if attrs.tag != ATTRIBUTES {
        return Err(bad("native reference indexed object attributes header"));
    }
    attrs.check(&[attrs.data])?;
    let mut attrs = Read(attrs.data);
    if attrs.byte()? >> 4 != 2 {
        return Err(unsupported("native reference indexed attributes version"));
    }
    let id = attrs.bytes()?;
    let layer_index = attrs.i32()?;
    if id == [0; 16] {
        return Err(bad("missing native reference indexed object UUID"));
    }
    Ok(IndexedReferenceObject {
        id,
        layer_index,
        kind,
        class_id,
        row: span,
        class: class_span,
        attrs: attrs_span,
    })
}

fn decode_indexed_layer(row: Chunk<'_>) -> R<(Native3dmLayer, &[u8])> {
    if row.tag != 0x2000_8050 {
        return Err(bad("native reference indexed layer row"));
    }
    row.check(&[])?;
    let mut r = Read(row.data);
    let c = r.expect(CLASS)?;
    r.done()?;
    let mut p = Read(c.data);
    let id = p.expect(0x2fffb)?;
    id.check(&[id.data])?;
    let id = id
        .data
        .try_into()
        .map_err(|_| bad("native reference indexed layer class UUID"))?;
    let d = p.expect(CLASS_DATA)?;
    standard_user_strings::class_tail(&mut p)?;
    let bytes = d.data;
    Ok((decode_layer_class(id, d)?, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_source_span_requires_exact_bounded_chunk() {
        let mut known = 0x8200_0071u32.to_le_bytes().to_vec();
        known.extend(4u64.to_le_bytes());
        known.push(0);
        assert_eq!(
            Span { start: 0, len: 12 }
                .read(&known, 0x8200_0071)
                .unwrap()
                .value,
            4
        );
        assert!(Span { start: 0, len: 13 }
            .read(&known, 0x8200_0071)
            .is_err());
        assert!(Span { start: 1, len: 13 }
            .read(&known, 0x8200_0071)
            .is_err());
        assert!(Span {
            start: usize::MAX,
            len: 2
        }
        .read(&known, 0x8200_0071)
        .is_err());
        assert!(Span { start: 0, len: 12 }
            .read(&known, 0x8200_0072)
            .is_err());
    }

    #[test]
    #[ignore = "requires independent public V7/V8 multi-layer role fixtures"]
    fn independently_authored_v7_v8_reference_index_keeps_row_identity_and_crc() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_ROLE_LAYER_DIR").expect("fixture directory"),
        );
        for v in [7, 8] {
            let original = std::fs::read(dir.join(format!("matched-v{v}.3dm"))).unwrap();
            let reference = open_native_3dm_local_reference(original.clone()).unwrap();
            let idx = &reference.source_index;
            assert_eq!(idx.objects.len(), 3);
            assert_eq!(idx.layer_rows.len(), reference.layer_ids.len());
            assert_eq!(
                idx.objects.iter().map(|o| o.kind).collect::<Vec<_>>(),
                [4, 1073741824, 4]
            );
            for (i, obj) in idx.objects.iter().enumerate() {
                assert_eq!(idx.object_ordinals.get(&obj.id), Some(&i));
                let (same, class, attrs) = idx.checked_object(&original, obj.id).unwrap();
                assert_eq!(same.id, obj.id);
                assert_eq!(same.layer_index, obj.layer_index);
                let mut layer = [0; 16];
                layer.copy_from_slice(&reference.layer_ids[&obj.layer_index]);
                assert_eq!(idx.checked_layer(&original, layer).unwrap().0.id, layer);
                let mut forged = original.clone();
                forged[obj.attrs.start + obj.attrs.len - 1] ^= 1; // wrong CRC, identical length
                assert!(idx.checked_object(&forged, obj.id).is_err());
                let mut forged = original.clone();
                let uuid = Read(class.data).expect(0x2fffb).unwrap();
                let offset = uuid.data.as_ptr() as usize - original.as_ptr() as usize;
                forged[offset + uuid.data.len()] ^= 1;
                assert!(idx.checked_object(&forged, obj.id).is_err());
                assert_eq!(Read(attrs.data).byte().unwrap(), 0x2d);
            }
            assert!(idx.checked_object(&original, [0; 16]).is_err());
            assert!(idx
                .checked_object(&original[..original.len() - 1], idx.objects[0].id)
                .is_err());
            assert!(reference.into_original_archive() == original);
        }
    }
}
