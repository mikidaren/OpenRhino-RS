//! Write newly authored analytic entities into existing CAD object databases.
use super::{invalid, same_symbol, CadError, DxfExchangeDrawing, DxfRecord, DxfTags};

/// Authored exact CAD curve for a new DXF model-space record. Scalar source
/// units are those of the drawing; ARC/CIRCLE centers use DXF OCS, ELLIPSE
/// center/major vector and NURBS poles use WCS. Existing drawings do not need
/// conversion to this enum to be preserved by the exchange writer.
pub enum DxfAuthoredCurve {
    Arc {
        center_ocs: [f64; 3],
        normal: [f64; 3],
        radius: f64,
        start_degrees: f64,
        end_degrees: f64,
    },
    Circle {
        center_ocs: [f64; 3],
        normal: [f64; 3],
        radius: f64,
    },
    Ellipse {
        center: [f64; 3],
        major_axis: [f64; 3],
        normal: [f64; 3],
        minor_ratio: f64,
        start: f64,
        end: f64,
    },
    Spline(tomo_nurbs::NurbsCurve),
}

fn push_xyz(tags: &mut DxfTags, code: i32, point: [f64; 3]) {
    for (i, v) in point.into_iter().enumerate() {
        tags.push((code + 10 * i as i32, v.to_string()));
    }
}

impl DxfAuthoredCurve {
    fn record(&self) -> Result<DxfRecord, CadError> {
        let (kind, class) = match self {
            Self::Arc { .. } => ("ARC", "AcDbCircle"),
            Self::Circle { .. } => ("CIRCLE", "AcDbCircle"),
            Self::Ellipse { .. } => ("ELLIPSE", "AcDbEllipse"),
            Self::Spline(_) => ("SPLINE", "AcDbSpline"),
        };
        let mut fields = vec![(100, class.to_owned())];
        match *self {
            Self::Arc {
                center_ocs,
                normal,
                radius,
                ..
            }
            | Self::Circle {
                center_ocs,
                normal,
                radius,
            } => {
                push_xyz(&mut fields, 10, center_ocs);
                fields.push((40, radius.to_string()));
                push_xyz(&mut fields, 210, normal);
                if let Self::Arc {
                    start_degrees,
                    end_degrees,
                    ..
                } = self
                {
                    fields.extend([
                        (100, "AcDbArc".into()),
                        (50, start_degrees.to_string()),
                        (51, end_degrees.to_string()),
                    ]);
                }
            }
            Self::Ellipse {
                center,
                major_axis,
                normal,
                minor_ratio,
                start,
                end,
            } => {
                push_xyz(&mut fields, 10, center);
                push_xyz(&mut fields, 11, major_axis);
                push_xyz(&mut fields, 210, normal);
                fields.extend([
                    (40, minor_ratio.to_string()),
                    (41, start.to_string()),
                    (42, end.to_string()),
                ]);
            }
            Self::Spline(ref c) => {
                let rational = c.control_points.iter().any(|p| p.weight != 1.);
                fields.extend([
                    (
                        70,
                        (i32::from(c.closed) | (i32::from(rational) << 2)).to_string(),
                    ),
                    (71, c.degree.to_string()),
                    (72, c.knots.len().to_string()),
                    (73, c.control_points.len().to_string()),
                    (74, "0".into()),
                ]);
                for u in &c.knots {
                    fields.push((40, u.to_string()));
                }
                if rational {
                    for p in &c.control_points {
                        fields.push((41, p.weight.to_string()));
                    }
                }
                for p in &c.control_points {
                    push_xyz(&mut fields, 10, [p.pos.x, p.pos.y, p.pos.z]);
                }
            }
        }
        crate::exact_curves::read_exact_dxf_curve(kind, &fields, 1.)
            .map_err(|e| invalid(format!("invalid authored {kind}: {e}")))?;
        Ok(DxfRecord {
            kind: kind.into(),
            fields,
        })
    }
}

impl DxfExchangeDrawing {
    /// Add a genuinely new analytic entity to an existing R2000+ model-space
    /// or named BLOCK definition, with a fresh handle, correct owner and
    /// HANDSEED. Refuses an incomplete database or externally owned block
    /// rather than inventing dangling handles or exploding the references.
    pub fn append_curve(
        &mut self,
        block: Option<&str>,
        layer: &str,
        definition: &DxfAuthoredCurve,
    ) -> Result<String, CadError> {
        let mut rec = definition.record()?;
        let table = self
            .sections
            .iter()
            .find(|s| s.name == "TABLES")
            .ok_or_else(|| invalid("missing TABLES section"))?;
        let mut layers = table
            .records
            .iter()
            .filter(|r| r.kind == "LAYER")
            .filter_map(|r| r.value(2))
            .filter(|n| same_symbol(n, layer));
        let name = layers
            .next()
            .ok_or_else(|| invalid(format!("unknown layer {layer}")))?
            .to_string();
        if layers.next().is_some() {
            return Err(invalid("ambiguous layer"));
        }
        let owner_name = block.unwrap_or("*Model_Space");
        if block.is_some() && owner_name.starts_with('*') {
            return Err(invalid(
                "cannot author into layout or generated anonymous block",
            ));
        }
        let mut records = table.records.iter().filter(|r| {
            r.kind == "BLOCK_RECORD" && r.value(2).is_some_and(|v| same_symbol(v, owner_name))
        });
        let owner = records
            .next()
            .and_then(|r| r.value(5))
            .ok_or_else(|| invalid("missing BLOCK_RECORD owner handle"))?
            .trim()
            .to_owned();
        if records.next().is_some() || u64::from_str_radix(&owner, 16).ok().is_none_or(|v| v == 0) {
            return Err(invalid("invalid or duplicate BLOCK_RECORD owner"));
        }
        let section_index = self
            .sections
            .iter()
            .position(|s| {
                s.name
                    == if block.is_some() {
                        "BLOCKS"
                    } else {
                        "ENTITIES"
                    }
            })
            .ok_or_else(|| invalid("missing destination section"))?;
        let target = &self.sections[section_index];
        let insert_at = if block.is_some() {
            let mut matches = target.records.iter().enumerate().filter(|(_, r)| {
                r.kind == "BLOCK" && r.value(2).is_some_and(|v| same_symbol(v, owner_name))
            });
            let (i, b) = matches
                .next()
                .ok_or_else(|| invalid("missing block definition"))?;
            let flags = b
                .value(70)
                .unwrap_or("0")
                .trim()
                .parse::<u16>()
                .map_err(|_| invalid("invalid block flags"))?;
            if matches.next().is_some()
                || flags & (1 | 4 | 8 | 16) != 0
                || !b
                    .value(330)
                    .is_some_and(|o| o.trim().eq_ignore_ascii_case(&owner))
            {
                return Err(invalid("invalid, external or generated block definition"));
            }
            let (j, end) = target.records[i + 1..]
                .iter()
                .enumerate()
                .find(|(_, r)| r.kind == "ENDBLK" || r.kind == "BLOCK")
                .ok_or_else(|| invalid("unclosed block definition"))?;
            if end.kind != "ENDBLK" {
                return Err(invalid("unclosed block definition"));
            }
            i + 1 + j
        } else {
            target.records.len()
        };
        let header_index = self
            .sections
            .iter()
            .position(|s| s.name == "HEADER")
            .ok_or_else(|| invalid("missing HEADER"))?;
        let h = &self.sections[header_index].preamble;
        let versions: Vec<_> = h
            .windows(2)
            .filter(|p| p[0].0 == 9 && p[0].1.trim() == "$ACADVER")
            .collect();
        if versions.len() != 1
            || versions[0][1].0 != 1
            || !versions[0][1]
                .1
                .trim()
                .strip_prefix("AC")
                .and_then(|v| v.parse::<u16>().ok())
                .is_some_and(|v| v >= 1015)
        {
            return Err(invalid("authoring requires a single R2000+ ACADVER"));
        }
        if h.iter()
            .filter(|(c, v)| *c == 9 && v.trim() == "$HANDSEED")
            .count()
            != 1
        {
            return Err(invalid("missing or ambiguous HANDSEED"));
        }
        let (seed_index, seed) = h
            .windows(2)
            .enumerate()
            .find(|(_, p)| p[0].0 == 9 && p[0].1.trim() == "$HANDSEED" && p[1].0 == 5)
            .and_then(|(i, p)| {
                u64::from_str_radix(p[1].1.trim(), 16)
                    .ok()
                    .map(|n| (i + 1, n))
            })
            .ok_or_else(|| invalid("missing or invalid HANDSEED"))?;
        let max_used = self
            .sections
            .iter()
            .flat_map(|s| &s.records)
            .filter_map(|r| r.value(if r.kind == "DIMSTYLE" { 105 } else { 5 }))
            .map(|v| {
                u64::from_str_radix(v.trim(), 16)
                    .map_err(|_| invalid("invalid database object handle"))
            })
            .try_fold(0u64, |max, n| n.map(|n| max.max(n)))?;
        let fresh = seed.max(
            max_used
                .checked_add(1)
                .ok_or_else(|| invalid("exhausted handles"))?,
        );
        let next = fresh
            .checked_add(1)
            .ok_or_else(|| invalid("exhausted handles"))?;
        let handle = format!("{fresh:X}");
        let mut prefix = vec![
            (5, handle.clone()),
            (330, owner),
            (100, "AcDbEntity".into()),
            (8, name),
        ];
        prefix.append(&mut rec.fields);
        rec.fields = prefix;
        self.sections[section_index].records.insert(insert_at, rec);
        self.sections[header_index].preamble[seed_index].1 = format!("{next:X}");
        Ok(handle)
    }
}
