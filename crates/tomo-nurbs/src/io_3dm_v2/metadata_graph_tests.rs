    use super::*;
    const FILE: &[u8] = include_bytes!("../brep/v2/testdata/p2b_native_metadata.3dm");
    // A parent that contains a child-block occurrence is valid, but the same
    // relationship in reverse would make an infinite definition graph.
    #[test]
    fn p2b_3dm_meta_validates_nested_block_dependencies_without_recursion() {
        let mut f = read_native_3dm(FILE).unwrap();
        let bid = f.metadata.blocks[0].id;
        let mut parent = f.metadata.blocks[0].clone();
        parent.id = [88; 16];
        parent.index = 1;
        let oi = f
            .objects
            .iter()
            .position(|o| matches!(o.geometry, Native3dmGeometry::Instance(_)))
            .unwrap();
        f.objects[oi].attributes.mode = 3;
        parent.members = vec![f.objects[oi].id];
        f.metadata.blocks.push(parent.clone());
        let validate = |f: &Native3dmGeometryFile| {
            let mut ids = f
                .layers
                .iter()
                .map(|l| l.id)
                .chain(f.objects.iter().map(|o| o.id))
                .collect();
            document_metadata::validate(&f.metadata, &f.layers, &f.objects, &mut ids)
        };
        validate(&f).unwrap();
        let mut circular = f.objects[oi].clone();
        circular.id = [42; 16];
        let Native3dmGeometry::Instance(ref mut inst) = circular.geometry else {
            unreachable!()
        };
        inst.definition_id = parent.id;
        f.metadata
            .blocks
            .iter_mut()
            .find(|b| b.id == bid)
            .unwrap()
            .members
            .push(circular.id);
        f.objects.push(circular);
        assert!(matches!(
            validate(&f),
            Err(BrepV2Error::InvalidParameter { .. })
        ));
    }
