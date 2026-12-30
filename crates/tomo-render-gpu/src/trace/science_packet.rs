//! TS01: binary desktop bridge. Lengths are bytes. Replies concatenate little-endian
//! f64 hits, view factors and beam values in input order on a single shared BVH.
use super::{parallel::workers, Still};
use crate::{FINISH_BYTES, TILE_STRIDE};
use glam::Mat4;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (data, rest) = self
            .0
            .split_at_checked(n)
            .ok_or("Truncated science packet")?;
        self.0 = rest;
        Ok(data)
    }
    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn bytes(&mut self) -> Result<&'a [u8], String> {
        let size = self.word()?;
        self.take(size as usize)
    }
    fn floats(&mut self) -> Result<Vec<f32>, String> {
        let (words, tail) = self.bytes()?.as_chunks::<4>();
        if !tail.is_empty() {
            return Err("Misaligned science array".into());
        }
        words
            .iter()
            .map(|word| {
                let f = f32::from_le_bytes(*word);
                if f.is_finite() {
                    Ok(f)
                } else {
                    Err("Nonfinite science data".into())
                }
            })
            .collect()
    }
}

fn validate_runs(mut data: &[f32], vertex_count: usize) -> Result<(), String> {
    let mut next = None;
    while !data.is_empty() {
        let header = data.get(..4).ok_or("Missing placement header")?;
        if header[..3].iter().any(|&n| n < 0. || n.fract() != 0.) {
            return Err("Invalid placement header".into());
        }
        let start = header[0] as usize;
        let count = header[1] as usize;
        let copies = header[2] as usize;
        if start % 3 != 0
            || count == 0
            || count % 3 != 0
            || start > vertex_count
            || count > vertex_count - start
            || next.is_some_and(|offset| start != offset)
            || copies == 0
            || copies > (data.len() - 4) / 16
        {
            return Err("Invalid placement range".into());
        }
        let end = 4 + copies * 16;
        for m in data[4..end].chunks_exact(16) {
            if !Mat4::from_cols_slice(m).inverse().is_finite() {
                return Err("Singular placement".into());
            }
        }
        next = Some(start + count);
        data = &data[end..];
    }
    Ok(())
}

pub fn solve(packet: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = Reader(packet);
    let version = input.take(4)?;
    let radiation = version == b"TS03";
    let series = match version {
        b"TS01" | b"TS03" => false,
        b"TS02" => true,
        _ => return Err("Unsupported science packet".into()),
    };
    let samples = input.word()?;
    let base = input.word()? as usize;
    let dni = f64::from_le_bytes(input.take(8)?.try_into().unwrap());
    let vertices = input.floats()?;
    let placements = input.floats()?;
    let labels = input.bytes()?;
    let tiles = input.floats()?;
    let maps = input.bytes()?;
    let rays = input.floats()?;
    let probes = input.floats()?;
    let sun = input.floats()?;
    // TS02 appends the time resolution, reporting interval and sun/DNI series.
    let schedule = if series {
        Some((input.word()?, input.word()?, input.floats()?))
    } else {
        None
    };
    let flux = if radiation {
        Some((input.floats()?, input.floats()?))
    } else {
        None
    };
    let faces = vertices.len() / 36;
    if !input.0.is_empty()
        || vertices.len() % 36 != 0
        || labels.len() != faces
        || (!tiles.is_empty() && tiles.len() != faces * TILE_STRIDE)
        || maps.len() % FINISH_BYTES != 0
        || base > maps.len() / FINISH_BYTES
        || (!sun.is_empty() && sun.len() != 3)
        || (probes.is_empty() && (samples != 0 || !sun.is_empty() || series))
        || (rays.is_empty() && samples == 0 && sun.is_empty() && !series)
    {
        return Err("Invalid science packet dimensions".into());
    }
    validate_runs(&placements, vertices.len() / 12)?;
    for tile in tiles.chunks_exact(TILE_STRIDE) {
        // Unmasked finishes carry UV metadata but need no texture atlas for visibility.
        if tile[9] == 0. {
            continue;
        }
        let layer = tile[0];
        if layer.fract() != 0.
            || layer > base as f32
            || -layer > (maps.len() / FINISH_BYTES - base) as f32
        {
            return Err("Invalid science texture layer".into());
        }
    }
    let mut scene = Still::placed(&vertices, vec![0; 4], 1, &[0.; 28], &placements);
    drop(vertices);
    drop(placements);
    scene.textures(tiles, maps.to_vec(), base);
    let limit = workers();
    let mut output = Vec::new();
    let mut append =
        |values: Vec<f64>| output.extend(values.into_iter().flat_map(f64::to_le_bytes));
    if !rays.is_empty() {
        append(scene.science_rays(&rays, limit)?);
    }
    if samples != 0 {
        append(scene.view_factors(&probes, labels, samples, limit)?);
    }
    if !sun.is_empty() {
        append(scene.direct_beam(&probes, &sun, dni, limit)?);
    }
    if let Some((steps, hours, weather)) = schedule {
        append(scene.solar_series(&probes, &weather, steps, hours, limit)?);
    }
    if let Some((environment, surfaces)) = flux {
        append(scene.radiant_flux(&probes, &surfaces, &environment, samples, limit)?);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(alpha: f32) -> Vec<u8> {
        let mut data = b"TS01".to_vec();
        data.extend(1024_u32.to_le_bytes());
        data.extend(0_u32.to_le_bytes());
        data.extend(900_f64.to_le_bytes());
        let mut add = |v: &[u8]| {
            data.extend((v.len() as u32).to_le_bytes());
            data.extend(v);
        };
        let floats = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        let mut vertices = vec![];
        for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
            vertices.extend([x, y, 0., 0., 0., 1., 1., 1., 1., 1., 0., 1.]);
        }
        add(&floats(&vertices));
        let mut runs = vec![0., 3., 2., 0.];
        for x in [0., 4.] {
            runs.extend(Mat4::from_translation(glam::Vec3::new(x, 0., 3.)).to_cols_array());
        }
        add(&floats(&runs));
        add(&[1]);
        let mut mask = [0.; TILE_STRIDE];
        mask[9] = 0.5;
        mask[10..].fill(alpha);
        add(&floats(&mask));
        add(&[]);
        let probes = floats(&[
            0., 0., 1., 0., 0., 2., 4., 0., 1., 0., 0., 1., 8., 0., 1., 0., 0., 1.,
        ]);
        add(&probes);
        add(&probes);
        add(&floats(&[0., 0., 1.]));
        data
    }

    #[test]
    fn two_instances_mask_and_ordered_point_queries() {
        for alpha in [0., 1.] {
            let bytes = solve(&packet(alpha)).unwrap();
            let v: Vec<_> = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|b| f64::from_le_bytes(*b))
                .collect();
            assert_eq!(v.len(), 42);
            let d = if alpha == 0. { -1. } else { 2. };
            assert_eq!([v[0], v[5], v[10]], [d, d, -1.]);
            let flux = if alpha == 0. { 900. } else { 0. };
            assert_eq!(&v[39..], &[flux, flux, 900.]);
            for p in v[15..39].chunks_exact(8) {
                assert_eq!(p[0] + p[1], 1.);
                assert_eq!(p[4] + p[5], 1.);
                if alpha == 0. {
                    assert_eq!(p[0], 1.);
                }
            }
            assert_eq!(v[16] > 0., alpha > 0.);
        }
    }

    #[test]
    fn radiation_uses_shared_cutout_and_keeps_beam_offsets() {
        let mut bytes = packet(1.);
        bytes[3] = b'3';
        for data in [
            &[0f32, 0., 1., 900., 0., 20., 20., 0.7, 0.97][..],
            &[0., 1., 20.],
        ] {
            bytes.extend((data.len() as u32 * 4).to_le_bytes());
            for x in data {
                bytes.extend(x.to_le_bytes());
            }
        }
        let out = solve(&bytes).unwrap();
        assert_eq!(out.len(), (42 + 3 * 25) * 8);
        for (i, expected) in [0., 0., 900.].into_iter().enumerate() {
            let start = (42 + i * 25 + 16) * 8;
            assert_eq!(
                f64::from_le_bytes(out[start..start + 8].try_into().unwrap()),
                expected
            );
        }
        bytes.pop();
        assert!(solve(&bytes).is_err());
    }

    #[test]
    fn schedule_extends_the_same_masked_snapshot() {
        let mut bytes = packet(1.);
        bytes[3] = b'2';
        for n in [1u32, 1, 16] {
            bytes.extend(n.to_le_bytes());
        }
        for n in [0f32, 0., 1., 900.] {
            bytes.extend(n.to_le_bytes());
        }
        let out = solve(&bytes).unwrap();
        let rows: Vec<_> = out[42 * 8..]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| f64::from_le_bytes(*v))
            .collect();
        assert_eq!(rows, [0., 0., 0., 0., 1., 0.9]);
        bytes.pop();
        assert!(solve(&bytes).is_err());
    }

    #[test]
    fn unmasked_finish_does_not_require_an_atlas() {
        let mut bytes = packet(1.);
        let tile_start = 20 + (4 + 36 * 4) * 2 + 4 + 1 + 4;
        bytes[tile_start..tile_start + 4].copy_from_slice(&2_f32.to_le_bytes());
        assert!(solve(&bytes).is_err());
        bytes[tile_start + 36..tile_start + 40].fill(0);
        assert_eq!(solve(&bytes), solve(&packet(1.)));
    }

    #[test]
    fn malformed_packets_never_reach_unchecked_instance_or_texture_indices() {
        let bytes = packet(1.);
        for n in 0..bytes.len() {
            assert!(solve(&bytes[..n]).is_err());
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(solve(&extra).is_err());
        for (offset, value) in [(172, 3_f32), (180, 100.), (325, -1.), (24, f32::NAN)] {
            let mut bad = bytes.clone();
            bad[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(solve(&bad).is_err());
        }
    }
}
