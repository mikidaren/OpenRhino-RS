//! Bounded AC18 LZ77 decoder for a single already-clear section page payload.
//!
//! The caller must select the compression family and supply the exact payload
//! slice, excluding container alignment. This module has no file/header,
//! protection, page recovery, or format detection path. This is not AC21 LZ.
//!
//! Wire references: Open Design Specification for .dwg files, §4.7,
//! https://www.opendesign.com/files/guestdownloads/OpenDesign_Specification_for_.dwg_files.pdf#page=32
//! ODA's table is supplemented by the interoperable wire behavior in GNU
//! LibreDWG's AC18 literal/match and terminator handling (no reused code).

use std::fmt;

const MAX_INPUT: usize = 16 * 1024 * 1024;
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SectionLzError {
    InputLimit,
    OutputLimit,
    Allocation,
    Truncated { offset: usize },
    InvalidOpcode { offset: usize, value: u8 },
    InvalidDistance { offset: usize, distance: usize },
    ExcessOutput { offset: usize },
    OutputSize { expected: usize, actual: usize },
    TrailingData { offset: usize },
}

impl fmt::Display for SectionLzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InputLimit => f.write_str("DWG LZ compressed page exceeds input budget"),
            Self::OutputLimit => f.write_str("DWG LZ declared page size exceeds output budget"),
            Self::Allocation => f.write_str("cannot reserve the DWG LZ declared page size"),
            Self::Truncated { offset } => write!(f, "truncated DWG LZ stream at byte {offset}"),
            Self::InvalidOpcode { offset, value } => {
                write!(f, "invalid DWG LZ opcode {value:#04x} at byte {offset}")
            }
            Self::InvalidDistance { offset, distance } => {
                write!(f, "invalid DWG LZ distance {distance} at byte {offset}")
            }
            Self::ExcessOutput { offset } => {
                write!(f, "DWG LZ run at byte {offset} exceeds declared output")
            }
            Self::OutputSize { expected, actual } => {
                write!(
                    f,
                    "DWG LZ output length {actual} differs from declared {expected}"
                )
            }
            Self::TrailingData { offset } => {
                write!(
                    f,
                    "unexpected DWG LZ bytes after the terminator at {offset}"
                )
            }
        }
    }
}

impl std::error::Error for SectionLzError {}

type Result<T> = std::result::Result<T, SectionLzError>;

struct Input<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Input<'a> {
    fn peek(&self) -> Result<u8> {
        self.data
            .get(self.at)
            .copied()
            .ok_or(SectionLzError::Truncated { offset: self.at })
    }

    fn byte(&mut self) -> Result<u8> {
        let b = self.peek()?;
        self.at += 1;
        Ok(b)
    }

    fn run(&mut self, length: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(length)
            .ok_or(SectionLzError::Truncated { offset: self.at })?;
        let b = self
            .data
            .get(self.at..end)
            .ok_or(SectionLzError::Truncated {
                offset: self.data.len(),
            })?;
        self.at = end;
        Ok(b)
    }

    // Zero extends by 255; a nonzero byte terminates. Fail against the
    // remaining output budget at every step, not after reading the chain.
    fn long_size(&mut self, mut len: usize, remaining: usize) -> Result<usize> {
        let offset = self.at;
        loop {
            let b = self.byte()?;
            len = fit(
                len,
                if b == 0 { 255 } else { b as usize },
                remaining,
                offset,
            )?;
            if b != 0 {
                return Ok(len);
            }
        }
    }

    fn literal_count(&mut self, max: usize) -> Result<usize> {
        let header = self.peek()?;
        match header {
            0 => {
                self.byte()?;
                self.long_size(18, max)
            }
            1..=15 => {
                self.byte()?;
                fit(header as usize, 3, max, self.at - 1)
            }
            _ => Ok(0), // A match or the terminator; leave it for the next iteration.
        }
    }

    fn displacement(&mut self) -> Result<(usize, usize)> {
        let lo = self.byte()? as usize;
        let hi = self.byte()? as usize;
        Ok(((hi << 6) | (lo >> 2), lo & 3))
    }
}

fn fit(base: usize, extra: usize, max: usize, offset: usize) -> Result<usize> {
    base.checked_add(extra)
        .filter(|v| *v <= max)
        .ok_or(SectionLzError::ExcessOutput { offset })
}

// A pre-reserved output window. Only this page's bytes can refer backwards
// or be removed; borrowing the destination never exposes incomplete bytes.
struct PageWriter<'a> {
    out: &'a mut Vec<u8>,
    start: usize,
    end: usize,
    committed: bool,
}

const MAX_SECTION: usize = super::section_directory::MAX_DECODED_BYTES;

impl<'a> PageWriter<'a> {
    fn new(out: &'a mut Vec<u8>, expected: usize, limit: usize) -> Result<Self> {
        let start = out.len();
        let end = start
            .checked_add(expected)
            .filter(|&end| expected <= MAX_OUTPUT && end <= limit && limit <= MAX_SECTION)
            .ok_or(SectionLzError::OutputLimit)?;
        if end > out.capacity() {
            return Err(SectionLzError::Allocation);
        }
        Ok(Self {
            out,
            start,
            end,
            committed: false,
        })
    }

    fn remaining(&self) -> usize {
        self.end - self.out.len()
    }

    fn check_distance(&self, distance: usize, offset: usize) -> Result<()> {
        if distance == 0 || distance > self.out.len() - self.start {
            return Err(SectionLzError::InvalidDistance { offset, distance });
        }
        Ok(())
    }

    fn extend(&mut self, bytes: &[u8], offset: usize) -> Result<()> {
        fit(bytes.len(), 0, self.remaining(), offset)?;
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    fn copy(&mut self, length: usize, distance: usize, offset: usize) -> Result<()> {
        self.check_distance(distance, offset)?;
        fit(length, 0, self.remaining(), offset)?;
        for _ in 0..length {
            let next = self.out[self.out.len() - distance];
            self.out.push(next); // The following iteration may read this byte.
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        let actual = self.out.len() - self.start;
        let expected = self.end - self.start;
        if actual != expected {
            return Err(SectionLzError::OutputSize { expected, actual });
        }
        self.committed = true;
        Ok(())
    }
}

impl Drop for PageWriter<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.out.truncate(self.start);
        }
    }
}

fn read_ac18_start(compressed: &[u8], expected_size: usize) -> Result<(Input<'_>, &[u8])> {
    if compressed.len() > MAX_INPUT {
        return Err(SectionLzError::InputLimit);
    }
    if expected_size > MAX_OUTPUT {
        return Err(SectionLzError::OutputLimit);
    }
    let mut input = Input {
        data: compressed,
        at: 0,
    };
    let initial = input.literal_count(expected_size)?;
    let prefix = input.run(initial)?;
    Ok((input, prefix))
}

/// Decode one known AC18 payload into a fresh allocation.
#[cfg(test)]
pub(super) fn decompress_ac18_segment(compressed: &[u8], expected_size: usize) -> Result<Vec<u8>> {
    let (input, prefix) = read_ac18_start(compressed, expected_size)?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(expected_size)
        .map_err(|_| SectionLzError::Allocation)?;
    decode_ac18(
        input,
        prefix,
        PageWriter::new(&mut bytes, expected_size, expected_size)?,
    )?;
    Ok(bytes)
}

/// Append one independently clear AC18 page to a pre-reserved section.
pub(super) fn append_ac18_page(
    compressed: &[u8],
    expected_size: usize,
    section_end: usize,
    bytes: &mut Vec<u8>,
) -> Result<()> {
    let (input, prefix) = read_ac18_start(compressed, expected_size)?;
    let writer = PageWriter::new(bytes, expected_size, section_end)?;
    decode_ac18(input, prefix, writer)
}

fn decode_ac18(mut input: Input<'_>, prefix: &[u8], mut out: PageWriter<'_>) -> Result<()> {
    out.extend(prefix, 0)?;
    loop {
        let at = input.at;
        let opcode = input.byte()?;
        let remaining = out.remaining();
        let (length, distance, trailing) = match opcode {
            0x11 => {
                // §4.7 specifies the marker alone. Standard writers may include
                // its two zero operand bytes; they are not container padding.
                let tail = &input.data[input.at..];
                if !matches!(tail, [] | [0, 0]) {
                    return Err(SectionLzError::TrailingData { offset: input.at });
                }
                return out.finish();
            }
            0x10..=0x1f => {
                // In this family bit 3 extends the distance; it is not part
                // of the length. Distances are positive, not zero-based.
                let count = (opcode & 7) as usize;
                let length = if count == 0 {
                    input.long_size(9, remaining)?
                } else {
                    fit(count, 2, remaining, at)?
                };
                let (low, trailing) = input.displacement()?;
                (
                    length,
                    0x4000 + (((opcode & 8) as usize) << 11) + low,
                    trailing,
                )
            }
            0x20..=0x3f => {
                let count = (opcode & 31) as usize;
                let length = if count == 0 {
                    input.long_size(33, remaining)?
                } else {
                    fit(count, 2, remaining, at)?
                };
                let (low, trailing) = input.displacement()?;
                (length, low + 1, trailing)
            }
            0x40..=0xff => {
                let length = fit((opcode >> 4) as usize - 1, 0, remaining, at)?;
                let distance = ((input.byte()? as usize) << 2) + (((opcode >> 2) & 3) as usize) + 1;
                (length, distance, (opcode & 3) as usize)
            }
            _ => {
                return Err(SectionLzError::InvalidOpcode {
                    offset: at,
                    value: opcode,
                })
            }
        };

        out.check_distance(distance, at)?;
        let left = remaining - length;
        let n = if trailing == 0 {
            input.literal_count(left)?
        } else {
            fit(trailing, 0, left, at)?
        };
        // Secure all source bytes for this instruction before emitting anything.
        let literal = input.run(n)?;
        out.copy(length, distance, at)?;
        out.extend(literal, at)?;
    }
}

#[cfg(test)]
#[path = "section_lz_tests.rs"]
mod tests;

#[path = "section_lz/ac21.rs"]
mod ac21;
pub(super) use ac21::append_ac21_page;
#[cfg(test)]
pub(super) use ac21::decompress_ac21_segment;
