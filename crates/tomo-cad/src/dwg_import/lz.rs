//! Clean-room AC18/AC21 LZ77 decompression and R2007 Reed-Solomon de-interleaving
//! per the public Open Design Specification for .dwg files (§4.7, §5.10).
//! Lenient on trailing zero alignment padding so real-world writers load cleanly.

const MAX_OUTPUT: usize = 256 * 1024 * 1024;

#[inline]
fn long_length(src: &[u8], pos: &mut usize, base: usize, remaining: usize) -> Result<usize, String> {
    let mut len = base;
    loop {
        let b = *src.get(*pos).ok_or_else(|| "truncated LZ length".to_string())?;
        *pos += 1;
        let add = if b == 0 { 255usize } else { b as usize };
        len = len
            .checked_add(add)
            .filter(|&v| v <= remaining)
            .ok_or_else(|| "LZ run exceeds declared output".to_string())?;
        if b != 0 {
            return Ok(len);
        }
    }
}

#[inline]
fn read_ac18_literals(src: &[u8], pos: &mut usize, max: usize) -> Result<usize, String> {
    let Some(&head) = src.get(*pos) else {
        return Ok(0);
    };
    match head {
        0 => {
            *pos += 1;
            long_length(src, pos, 18, max)
        }
        1..=15 => {
            *pos += 1;
            let n = head as usize + 3;
            Ok(n.min(max))
        }
        _ => Ok(0),
    }
}

#[inline]
fn copy_overlap(out: &mut Vec<u8>, distance: usize, length: usize) -> Result<(), String> {
    if distance == 0 || distance > out.len() {
        return Err(format!("invalid LZ distance {distance} at {}", out.len()));
    }
    for _ in 0..length {
        let b = out[out.len() - distance];
        out.push(b);
    }
    Ok(())
}

/// Decompress one AC18 (R2004/R2010/R2013/R2018) LZ77 page payload.
pub(crate) fn decompress_ac18(src: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    if expected_len > MAX_OUTPUT {
        return Err("DWG page exceeds output limit".into());
    }
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|_| "cannot allocate DWG page buffer".to_string())?;

    let mut pos = 0usize;
    let initial = read_ac18_literals(src, &mut pos, expected_len)?;
    if initial > 0 {
        let end = pos
            .checked_add(initial)
            .filter(|&e| e <= src.len())
            .ok_or_else(|| "truncated AC18 initial literal run".to_string())?;
        out.extend_from_slice(&src[pos..end]);
        pos = end;
    }

    while out.len() < expected_len && pos < src.len() {
        let opcode = src[pos];
        pos += 1;
        let remaining = expected_len - out.len();
        let (length, distance, trailing) = match opcode {
            0x11 => {
                // End-of-stream marker; ignore any trailing zero alignment bytes.
                break;
            }
            0x10..=0x1f => {
                let count = (opcode & 7) as usize;
                let length = if count == 0 {
                    long_length(src, &mut pos, 9, remaining)?
                } else {
                    (count + 2).min(remaining)
                };
                let lo = *src.get(pos).ok_or("truncated AC18 offset")? as usize;
                let hi = *src.get(pos + 1).ok_or("truncated AC18 offset")? as usize;
                pos += 2;
                let disp = (hi << 6) | (lo >> 2);
                (length, 0x4000 + (((opcode & 8) as usize) << 11) + disp, lo & 3)
            }
            0x20..=0x3f => {
                let count = (opcode & 31) as usize;
                let length = if count == 0 {
                    long_length(src, &mut pos, 33, remaining)?
                } else {
                    (count + 2).min(remaining)
                };
                let lo = *src.get(pos).ok_or("truncated AC18 offset")? as usize;
                let hi = *src.get(pos + 1).ok_or("truncated AC18 offset")? as usize;
                pos += 2;
                let disp = (hi << 6) | (lo >> 2);
                (length, disp + 1, lo & 3)
            }
            0x40..=0xff => {
                let length = ((opcode >> 4) as usize - 1).min(remaining);
                let next = *src.get(pos).ok_or("truncated AC18 short offset")? as usize;
                pos += 1;
                let distance = (next << 2) + (((opcode >> 2) & 3) as usize) + 1;
                (length, distance, (opcode & 3) as usize)
            }
            _ => return Err(format!("invalid AC18 opcode {opcode:#04x} at {}", pos - 1)),
        };

        copy_overlap(&mut out, distance, length)?;
        let left = expected_len - out.len();
        if left == 0 {
            break;
        }
        let n = if trailing == 0 {
            read_ac18_literals(src, &mut pos, left)?
        } else {
            trailing.min(left)
        };
        if n > 0 {
            let end = pos
                .checked_add(n)
                .filter(|&e| e <= src.len())
                .ok_or_else(|| "truncated AC18 literal run".to_string())?;
            out.extend_from_slice(&src[pos..end]);
            pos = end;
        }
    }

    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    Ok(out)
}

/// Encode arbitrary bytes as a valid AC18 literal-only LZ77 stream (used by tests).
#[cfg(test)]
pub(crate) fn compress_ac18_literals(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 32);
    if data.len() <= 18 && data.len() >= 4 {
        out.push((data.len() - 3) as u8);
    } else {
        out.push(0);
        let mut extra = data.len().saturating_sub(18);
        while extra > 255 {
            out.push(0);
            extra -= 255;
        }
        out.push(extra as u8);
    }
    out.extend_from_slice(data);
    out.extend_from_slice(&[0x11, 0x00, 0x00]);
    out
}

// ---------------------------------------------------------------------------
// AC21 (R2007) LZ77 decompression (ODA §5.10)
// ---------------------------------------------------------------------------

type Block = (usize, usize);
fn literal_tail(size: usize) -> &'static [Block] {
    match size {
        0 => &[],
        1 => &[(0, 1)],
        2 => &[(0, 2)],
        3 => &[(0, 3)],
        4 => &[(0, 4)],
        5 => &[(4, 1), (0, 4)],
        6 => &[(5, 1), (1, 4), (0, 1)],
        7 => &[(5, 2), (1, 4), (0, 1)],
        8 => &[(0, 8)],
        9 => &[(8, 1), (0, 8)],
        10 => &[(9, 1), (1, 8), (0, 1)],
        11 => &[(9, 2), (1, 8), (0, 1)],
        12 => &[(8, 4), (0, 8)],
        13 => &[(12, 1), (8, 4), (0, 8)],
        14 => &[(13, 1), (9, 4), (1, 8), (0, 1)],
        15 => &[(13, 2), (9, 4), (1, 8), (0, 1)],
        16 => &[(0, 16)],
        17 => &[(9, 8), (8, 1), (0, 8)],
        18 => &[(17, 1), (1, 16), (0, 1)],
        19 => &[(16, 3), (0, 16)],
        20 => &[(16, 4), (0, 16)],
        21 => &[(20, 1), (16, 4), (0, 16)],
        22 => &[(20, 2), (16, 4), (0, 16)],
        23 => &[(20, 3), (16, 4), (0, 16)],
        24 => &[(16, 8), (0, 16)],
        25 => &[(17, 8), (16, 1), (0, 16)],
        26 => &[(25, 1), (17, 8), (16, 1), (0, 16)],
        27 => &[(25, 2), (17, 8), (16, 1), (0, 16)],
        28 => &[(24, 4), (16, 8), (0, 16)],
        29 => &[(28, 1), (24, 4), (16, 8), (0, 16)],
        30 => &[(28, 2), (24, 4), (16, 8), (0, 16)],
        31 => &[(30, 1), (26, 4), (18, 8), (2, 16), (0, 2)],
        _ => &[(16, 16), (0, 16)],
    }
}

fn copy_ac21_block(out: &mut Vec<u8>, block: &[u8]) {
    match block.len() {
        2 => out.extend_from_slice(&[block[1], block[0]]),
        3 => out.extend_from_slice(&[block[2], block[1], block[0]]),
        16 => {
            out.extend_from_slice(&block[8..]);
            out.extend_from_slice(&block[..8]);
        }
        _ => out.extend_from_slice(block),
    }
}

fn reorder_ac21_literals(out: &mut Vec<u8>, src: &[u8], remaining: usize) {
    let mut tmp = Vec::with_capacity(src.len());
    let chunks = src.chunks_exact(32);
    let tail = chunks.remainder();
    for block in chunks {
        copy_ac21_block(&mut tmp, &block[16..]);
        copy_ac21_block(&mut tmp, &block[..16]);
    }
    for &(from, width) in literal_tail(tail.len()) {
        copy_ac21_block(&mut tmp, &tail[from..from + width]);
    }
    let take = tmp.len().min(remaining);
    out.extend_from_slice(&tmp[..take]);
}

fn ac21_literal_size(src: &[u8], pos: &mut usize, opcode: u8) -> Result<usize, String> {
    let mut count = (opcode as usize) + 8;
    if opcode != 15 {
        return Ok(count);
    }
    let more = *src.get(*pos).ok_or("truncated AC21 literal size")?;
    *pos += 1;
    count += more as usize;
    if more != 255 {
        return Ok(count);
    }
    loop {
        let lo = *src.get(*pos).ok_or("truncated AC21 extended literal size")?;
        let hi = *src.get(*pos + 1).ok_or("truncated AC21 extended literal size")?;
        *pos += 2;
        let next = u16::from_le_bytes([lo, hi]);
        count = count
            .checked_add(next as usize)
            .filter(|&v| v <= MAX_OUTPUT)
            .ok_or("AC21 literal size overflow")?;
        if next != u16::MAX {
            return Ok(count);
        }
    }
}

/// Decompress one AC21 (R2007) LZ77 payload.
pub(crate) fn decompress_ac21(src: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    if expected_len > MAX_OUTPUT {
        return Err("DWG AC21 page exceeds output limit".into());
    }
    let mut out = Vec::new();
    out.try_reserve_exact(expected_len)
        .map_err(|_| "cannot allocate AC21 page buffer".to_string())?;
    let mut pos = 0usize;
    let first_op = *src.get(pos).ok_or("empty AC21 stream")?;
    pos += 1;
    let first_len = if first_op >> 4 == 2 {
        let op2 = *src.get(pos + 2).ok_or("truncated AC21 short literal")?;
        pos += 3;
        usize::from(op2 & 7)
    } else {
        ac21_literal_size(src, &mut pos, first_op)?
    };
    let end = pos
        .checked_add(first_len)
        .filter(|&e| e <= src.len())
        .ok_or("truncated AC21 initial literals")?;
    reorder_ac21_literals(&mut out, &src[pos..end], expected_len);
    pos = end;

    while pos < src.len() && out.len() < expected_len {
        let mut opcode = src[pos];
        pos += 1;
        loop {
            if out.len() >= expected_len {
                break;
            }
            let nibble = usize::from(opcode & 15);
            let (length, distance, tail) = match opcode >> 4 {
                0 => {
                    let low = usize::from(*src.get(pos).ok_or("truncated AC21 match")?);
                    let tail = usize::from(*src.get(pos + 1).ok_or("truncated AC21 match")?);
                    pos += 2;
                    (
                        19 + nibble + ((tail >> 3) & 16),
                        1 + low + ((tail & 0x78) << 5),
                        tail,
                    )
                }
                1 => {
                    let low = usize::from(*src.get(pos).ok_or("truncated AC21 match")?);
                    let tail = usize::from(*src.get(pos + 1).ok_or("truncated AC21 match")?);
                    pos += 2;
                    (3 + nibble, 1 + low + ((tail & 0xf8) << 5), tail)
                }
                2 => {
                    let lo = *src.get(pos).ok_or("truncated AC21 match")?;
                    let hi = *src.get(pos + 1).ok_or("truncated AC21 match")?;
                    pos += 2;
                    let dist = usize::from(u16::from_le_bytes([lo, hi]));
                    let low = nibble & 7;
                    if nibble & 8 == 0 {
                        let tail = usize::from(*src.get(pos).ok_or("truncated AC21 match")?);
                        pos += 1;
                        (low + (tail & 0xf8), dist, tail)
                    } else {
                        let mid = usize::from(*src.get(pos).ok_or("truncated AC21 match")?);
                        let tail = usize::from(*src.get(pos + 1).ok_or("truncated AC21 match")?);
                        pos += 2;
                        (256 + low + (mid << 3) + ((tail & 0xf8) << 8), dist + 1, tail)
                    }
                }
                high => {
                    let tail = usize::from(*src.get(pos).ok_or("truncated AC21 match")?);
                    pos += 1;
                    (usize::from(high), 1 + nibble + ((tail & 0xf8) << 1), tail)
                }
            };
            let copy_len = length.min(expected_len - out.len());
            copy_overlap(&mut out, distance, copy_len)?;
            let lits = tail & 7;
            if lits > 0 {
                let end = pos
                    .checked_add(lits)
                    .filter(|&e| e <= src.len())
                    .ok_or("truncated AC21 trailing literals")?;
                let rem = expected_len - out.len();
                reorder_ac21_literals(&mut out, &src[pos..end], rem);
                pos = end;
                break;
            }
            if pos >= src.len() || out.len() >= expected_len {
                break;
            }
            opcode = src[pos];
            pos += 1;
            if opcode >> 4 == 0 {
                let n = ac21_literal_size(src, &mut pos, opcode)?;
                let end = pos
                    .checked_add(n)
                    .filter(|&e| e <= src.len())
                    .ok_or("truncated AC21 literals")?;
                let rem = expected_len - out.len();
                reorder_ac21_literals(&mut out, &src[pos..end], rem);
                pos = end;
                break;
            }
            if opcode >> 4 == 15 {
                opcode &= 15;
            }
        }
    }
    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    Ok(out)
}

/// R2007 Reed-Solomon de-interleaver (extracts data symbols from interleaved RS blocks).
/// `block_data_len` is 239 for header RS(255,239) or 251 for data pages RS(255,251).
pub(crate) fn rs_deinterleave(
    src: &[u8],
    factor: usize,
    block_data_len: usize,
    out_len: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(out_len);
    for blk in 0..factor {
        for i in 0..block_data_len {
            if out.len() >= out_len {
                return out;
            }
            let idx = i * factor + blk;
            if let Some(&b) = src.get(idx) {
                out.push(b);
            } else {
                return out;
            }
        }
    }
    out
}
