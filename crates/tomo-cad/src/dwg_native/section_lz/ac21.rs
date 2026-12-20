//! AC21/R2007 compression payload only. No DWG header, physical mapping,
//! protection or recovery logic. The caller supplies verified compression
//! metadata and an exact, already-clear slice; this never autodetects a codec.
//!
//! Wire specification: ODA §5.10, pp.55–59:
//! https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf#page=55

use super::{fit, Input, PageWriter, Result, SectionLzError as Error, MAX_INPUT, MAX_OUTPUT};

// Sequence of (first source index, width) blocks from ODA's literal table.
// Widths 2 and 3 read backward; 16 exchanges its two 8-byte halves.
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
        // Only called on a chunks_exact(32) block or its remainder.
        _ => &[(16, 16), (0, 16)],
    }
}

fn copy_block(mut emit: impl FnMut(&[u8]) -> Result<()>, block: &[u8]) -> Result<()> {
    match block.len() {
        2 => emit(&[block[1], block[0]]),
        3 => emit(&[block[2], block[1], block[0]]),
        16 => {
            emit(&block[8..])?;
            emit(&block[..8])
        }
        _ => emit(block),
    }
}

fn reorder_literals(mut emit: impl FnMut(&[u8]) -> Result<()>, src: &[u8]) -> Result<()> {
    let blocks = src.chunks_exact(32);
    let tail = blocks.remainder();
    for block in blocks {
        copy_block(&mut emit, &block[16..])?;
        copy_block(&mut emit, &block[..16])?;
    }
    for &(from, width) in literal_tail(tail.len()) {
        copy_block(&mut emit, &tail[from..from + width])?;
    }
    Ok(())
}

fn literal_size(input: &mut Input<'_>, opcode: u8, at: usize, remaining: usize) -> Result<usize> {
    let mut count = fit(opcode as usize, 8, remaining, at)?;
    if opcode != 15 {
        return Ok(count);
    }
    let more = input.byte()?;
    count = fit(count, more as usize, remaining, at)?;
    if more != 255 {
        return Ok(count);
    }
    loop {
        let next = u16::from_le_bytes([input.byte()?, input.byte()?]);
        count = fit(count, next as usize, remaining, at)?;
        if next != u16::MAX {
            return Ok(count);
        }
    }
}

struct Match {
    length: usize,
    distance: usize,
    literals: usize,
}

fn read_match(input: &mut Input<'_>, opcode: u8) -> Result<Match> {
    let nibble = usize::from(opcode & 15);
    let (length, distance, tail) = match opcode >> 4 {
        0 => {
            let low = usize::from(input.byte()?);
            let tail = usize::from(input.byte()?);
            (
                19 + nibble + ((tail >> 3) & 16),
                1 + low + ((tail & 0x78) << 5),
                tail,
            )
        }
        1 => {
            let low = usize::from(input.byte()?);
            let tail = usize::from(input.byte()?);
            (3 + nibble, 1 + low + ((tail & 0xf8) << 5), tail)
        }
        2 => {
            let distance = usize::from(u16::from_le_bytes([input.byte()?, input.byte()?]));
            let low = nibble & 7;
            if nibble & 8 == 0 {
                let tail = usize::from(input.byte()?);
                (low + (tail & 0xf8), distance, tail)
            } else {
                let middle = usize::from(input.byte()?);
                let tail = usize::from(input.byte()?);
                (
                    256 + low + (middle << 3) + ((tail & 0xf8) << 8),
                    distance + 1,
                    tail,
                )
            }
        }
        high => {
            let tail = usize::from(input.byte()?);
            (usize::from(high), 1 + nibble + ((tail & 0xf8) << 1), tail)
        }
    };
    Ok(Match {
        length,
        distance,
        literals: tail & 7,
    })
}

fn read_ac21_start(compressed: &[u8], expected_size: usize) -> Result<(Input<'_>, &[u8])> {
    if compressed.len() > MAX_INPUT {
        return Err(Error::InputLimit);
    }
    if expected_size > MAX_OUTPUT {
        return Err(Error::OutputLimit);
    }
    let mut input = Input {
        data: compressed,
        at: 0,
    };
    let opcode = input.byte()?;
    let count = if opcode >> 4 == 2 {
        // Short opening literal instruction, not metadata from a file header.
        let operands = input.run(3)?;
        let n = usize::from(operands[2] & 7);
        if n == 0 {
            return Err(Error::InvalidOpcode {
                offset: 0,
                value: opcode,
            });
        }
        fit(n, 0, expected_size, 0)?
    } else {
        literal_size(&mut input, opcode, 0, expected_size)?
    };
    let first = input.run(count)?;
    Ok((input, first))
}

/// Decode only an admitted AC21 payload into a fresh allocation. Unlike AC18,
/// exact end of slice terminates the stream; no terminator or padding is inferred.
#[cfg(test)]
pub(crate) fn decompress_ac21_segment(compressed: &[u8], expected_size: usize) -> Result<Vec<u8>> {
    let (input, first) = read_ac21_start(compressed, expected_size)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(expected_size)
        .map_err(|_| Error::Allocation)?;
    decode_ac21(
        input,
        first,
        PageWriter::new(&mut bytes, expected_size, expected_size)?,
    )?;
    Ok(bytes)
}

/// Append one independently clear AC21 page to a pre-reserved section.
pub(crate) fn append_ac21_page(
    compressed: &[u8],
    expected_size: usize,
    section_end: usize,
    bytes: &mut Vec<u8>,
) -> Result<()> {
    let (input, first) = read_ac21_start(compressed, expected_size)?;
    let writer = PageWriter::new(bytes, expected_size, section_end)?;
    decode_ac21(input, first, writer)
}

fn decode_ac21(mut input: Input<'_>, first: &[u8], mut out: PageWriter<'_>) -> Result<()> {
    reorder_literals(|block| out.extend(block, 0), first)?;
    loop {
        if input.at == input.data.len() {
            return out.finish();
        }
        let mut at = input.at;
        let mut opcode = input.byte()?;
        loop {
            let remaining = out.remaining();
            if remaining == 0 {
                return Err(Error::TrailingData { offset: at });
            }
            let m = read_match(&mut input, opcode)?;
            if m.length == 0 {
                return Err(Error::InvalidOpcode {
                    offset: at,
                    value: opcode,
                });
            }
            out.check_distance(m.distance, at)?;
            fit(m.length, m.literals, remaining, at)?;
            // If the match carries inline literal bytes, consume them before any
            // writes. A claimed literal count at end is not a successful page.
            let follow = input.run(m.literals)?;
            out.copy(m.length, m.distance, at)?;
            if !follow.is_empty() {
                reorder_literals(|block| out.extend(block, at), follow)?;
                break;
            }
            if input.at == input.data.len() {
                return out.finish();
            }
            at = input.at;
            opcode = input.byte()?;
            if opcode >> 4 == 0 {
                let count = literal_size(&mut input, opcode, at, out.remaining())?;
                reorder_literals(|block| out.extend(block, at), input.run(count)?)?;
                break;
            }
            if opcode >> 4 == 15 {
                // In the match-chain state alone, this selects extended case 0.
                opcode &= 15;
            }
        }
    }
}

#[cfg(test)]
#[path = "ac21_tests.rs"]
mod tests;
