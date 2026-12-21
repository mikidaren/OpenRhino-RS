    use super::*;
    // Independently written and reopened with McNeel rhino3dm 9.2.0,
    // File3dm.ToByteArray(version=8); contains no local paths.
    const FILE: &[u8] = include_bytes!("../brep/v2/testdata/p2b_native_metadata.3dm");
    #[test]
    fn p2b_3dm_meta_preserves_material_group_definition_and_occurrence() {
        let f = read_native_3dm(FILE).unwrap();
        assert_eq!(
            (
                f.objects.len(),
                f.metadata.materials.len(),
                f.metadata.groups.len(),
                f.metadata.blocks.len()
            ),
            (3, 1, 1, 1)
        );
        let m = &f.metadata.materials[0];
        assert_eq!(
            (m.name.as_str(), m.diffuse, m.shine, m.transparency),
            ("Brick", [17, 85, 119, 0], 46., 0.25)
        );
        assert_eq!(f.layers[0].material_index, Some(m.index));
        let g = &f.metadata.groups[0];
        assert_eq!(g.name, "Facade");
        let prof = f
            .objects
            .iter()
            .find(|o| o.attributes.name == "Profile")
            .unwrap();
        assert_eq!(prof.attributes.group_indices, [g.index]);
        assert_eq!(prof.attributes.material_index, Some(m.index));
        assert_eq!(
            prof.attributes.material_source,
            Native3dmMaterialSource::Object
        );
        let b = &f.metadata.blocks[0];
        assert_eq!(
            (b.name.as_str(), b.description.as_str()),
            ("Unit", "Exact curve cell")
        );
        assert_eq!(
            b.members,
            [f.objects
                .iter()
                .find(|o| o.attributes.mode == 3)
                .unwrap()
                .id]
        );
        let o = f
            .objects
            .iter()
            .find(|o| o.attributes.name == "Cell occurrence")
            .unwrap();
        let Native3dmGeometry::Instance(i) = &o.geometry else {
            panic!("expected reference, not flattened geometry")
        };
        assert_eq!(i.definition_id, b.id);
        assert_eq!(
            i.transform,
            [
                [1., 0., 0., 7.],
                [0., 1., 0., 8.],
                [0., 0., 1., 9.],
                [0., 0., 0., 1.]
            ]
        );
    }
    #[test]
    fn p2b_3dm_meta_converts_instance_translation_not_basis_on_mm_import() {
        // Retag both the document unit code and its explicit standard scale, then recompute the native checksum.
        let mut bytes = FILE.to_vec();
        let mut r = Read(&FILE[32..]);
        r.expect(1).unwrap();
        let settings = loop {
            let t = r.chunk().unwrap();
            if t.tag == 0x10000015 {
                break t;
            }
        };
        let mut row = Read(settings.data);
        let u = loop {
            let c = row.chunk().unwrap();
            if c.tag == 0x20008031 {
                break c;
            }
        };
        let off = u.data.as_ptr() as usize - FILE.as_ptr() as usize;
        assert_eq!(
            u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()),
            4
        );
        bytes[off + 4..off + 8].copy_from_slice(&2u32.to_le_bytes());
        bytes[off + 40..off+48].copy_from_slice(&0.001f64.to_le_bytes());
        let end = off + u.data.len();
        let crc = crc32(&[&bytes[off..end]]);
        bytes[end..end + 4].copy_from_slice(&crc.to_le_bytes());
        let doc = read_native_3dm(&bytes).unwrap();
        let Native3dmGeometry::Instance(i) = &doc
            .objects
            .iter()
            .find(|o| o.attributes.name == "Cell occurrence")
            .unwrap()
            .geometry
        else {
            panic!("expected occurrence")
        };
        assert_eq!(i.archive_transform[0][3], 7.);
        assert_eq!(
            i.transform,
            [
                [1., 0., 0., 7. * 0.001],
                [0., 1., 0., 8. * 0.001],
                [0., 0., 1., 9. * 0.001],
                [0., 0., 0., 1.]
            ]
        );
    }
    // Replace fixed-size bytes within an object's leaf chunk, maintaining its
    // native CRC. Ancestors exclude nested chunk contents from their CRC.
    fn mutate_leaf(file: &[u8], old: &[u8], new: &[u8], tag: u32) -> Vec<u8> {
        assert_eq!(old.len(), new.len());
        let mut r = file.to_vec();
        let hits: Vec<_> = r
            .windows(old.len())
            .enumerate()
            .filter(|(_, w)| *w == old)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(hits.len(), 1);
        let o = hits[0];
        let marker = tag.to_le_bytes();
        let s = (0..o)
            .rev()
            .find(|i| {
                r.get(*i..*i + 4) == Some(marker.as_slice()) && {
                    let l = u64::from_le_bytes(r[*i + 4..*i + 12].try_into().unwrap());
                    l < (r.len() as u64) && *i + 12 + l as usize >= o + old.len() + 4
                }
            })
            .unwrap();
        let n = u64::from_le_bytes(r[s + 4..s + 12].try_into().unwrap()) as usize - 4;
        r[o..o + new.len()].copy_from_slice(new);
        let crc = crc32(&[&r[s + 12..s + 12 + n]]);
        r[s + 12 + n..s + 16 + n].copy_from_slice(&crc.to_le_bytes());
        r
    }
    #[test]
    fn p2b_3dm_meta_refuses_dangling_group_material_or_block_ref() {
        let id = read_native_3dm(FILE).unwrap().metadata.blocks[0].id;
        let mut original = vec![0x10];
        original.extend_from_slice(&id);
        let mut other = original.clone();
        other[3] ^= 1;
        for broken in [
            mutate_leaf(FILE, &original, &other, CLASS_DATA),
            mutate_leaf(
                FILE,
                &[16, 1, 18, 1, 0, 0, 0, 0, 0, 0, 0, 0],
                &[16, 1, 18, 1, 0, 0, 0, 7, 0, 0, 0, 0],
                0x02008072,
            ),
            mutate_leaf(
                FILE,
                &[4, 0, 0, 0, 0, 16, 1, 18, 1],
                &[4, 7, 0, 0, 0, 16, 1, 18, 1],
                0x02008072,
            ),
        ] {
            assert!(matches!(
                read_native_3dm(&broken),
                Err(BrepV2Error::InvalidParameter { .. })
            ));
        }
    }
    #[test]
    fn p2b_3dm_meta_refuses_singular_transform_without_flattening() {
        let id = read_native_3dm(FILE).unwrap().metadata.blocks[0].id;
        let mut key = vec![0x10];
        key.extend_from_slice(&id);
        key.extend_from_slice(&1f64.to_le_bytes());
        let mut zero = key.clone();
        zero[17..].fill(0);
        let f = mutate_leaf(FILE, &key, &zero, CLASS_DATA);
        assert!(matches!(
            read_native_3dm(&f),
            Err(BrepV2Error::UnsupportedInterchange(_))
        ));
    }
