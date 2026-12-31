pub(crate) fn packed_rows(vertices: &[f32], tiles: &[f32], emission: &[f32], range: std::ops::Range<usize>) -> Vec<f32> {
    let mut stream = Vec::with_capacity(range.len() * 22);
    for i in range {
        let row = &vertices[i * 12..i * 12 + 12];
        stream.extend_from_slice(row);
        let tile = i / 3 * crate::TILE_STRIDE;
        let uv = tile + 1 + (i % 3) * 2;
        stream.push(tiles[tile]);
        stream.extend_from_slice(&tiles[uv..uv + 2]);
        let radiance = i / 3 * 3;
        stream.extend_from_slice(if emission.is_empty() {
            &[0.; 3]
        } else {
            &emission[radiance..radiance + 3]
        });
        stream.extend_from_slice(&tiles[tile + 7..tile + 10]);
        stream.push(tiles[tile + 10 + i % 3]);
    }
    stream
}
#[test]
fn dirty_rows_match_full_vertex_stream_including_uv_radiance_and_cutouts() {
    let mut vertices: Vec<f32> = (0..72).map(|v| v as f32).collect();
    let mut tiles: Vec<f32> = (0..26).map(|v| (v as f32) / 10.).collect();
    let emission = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6];
    let mut retained = packed_rows(&vertices, &tiles, &emission, 0..6);
    vertices[36..72].iter_mut().for_each(|v| *v += 2.5);
    tiles[13..26].iter_mut().for_each(|v| *v += 0.5);
    let dirty = packed_rows(&vertices, &tiles, &emission, 3..6);
    retained[66..132].copy_from_slice(&dirty);
    assert_eq!(retained, packed_rows(&vertices, &tiles, &emission, 0..6));
}
