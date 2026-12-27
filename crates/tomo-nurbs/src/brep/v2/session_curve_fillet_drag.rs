//! Interactive line and circular fillets. Analytic line/arc masters stay native; only
//! the final binary64 coincidence and tangency residuals use model precision.
use super::*;

impl Staged<'_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fillet_drag(
        &mut self,
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        radius: f64,
        extend: bool,
        rev_a: bool,
        rev_b: bool,
        chart: KernelLocalPlaneV2,
        connector_only: bool,
        join: bool,
    ) -> Result<()> {
        RigidPlacement::try_from(Plane {
            origin: chart.origin,
            x_axis: chart.x_axis,
            y_axis: chart.y_axis,
            normal: chart.normal,
        }).map_err(BrepV2Error::from)?;
        if incoming == outgoing || !radius.is_finite() || radius <= 0. {
            return Err(invalid("choose two distinct lines and a positive radius"));
        }
        let ends = |id, reverse| match self.source(id)? {
            Curve3D::Line { start, end } => Ok(if reverse {
                (*end, *start)
            } else {
                (*start, *end)
            }),
            _ => Err(invalid("choose two straight lines for this fillet")),
        };
        let (a0, a1) = ends(&incoming, rev_a)?;
        let (b0, b1) = ends(&outgoing, rev_b)?;
        let u = (a1 - a0).normalize();
        let v = (b1 - b0).normalize();
        let cross = u.cross(v);
        let sin = cross.length();
        if !(sin > 0. && sin.is_finite()) {
            return Err(invalid(
                "parallel lines have no fillet corner; choose intersecting supports",
            ));
        }
        let n = cross.normalize();
        let d = b0 - a0;
        let sa = d.cross(v).dot(n) / sin;
        let sb = d.cross(u).dot(n) / sin;
        let ca = a0 + u * sa;
        let cb = b0 + v * sb;
        let close = |a: Vec3, b: Vec3| a.distance(b) <= GEOMETRY_TOLERANCE;
        if !close(ca, cb) {
            return Err(invalid(
                "line supports do not meet; choose two coplanar lines",
            ));
        }
        if !extend && (sa > a0.distance(a1) || sb < 0.) {
            return Err(invalid(
                "the corner lies beyond an endpoint; enable line extension",
            ));
        }
        use crate::brep::v2::deterministic_curve_angles as angles;
        let cosine=u.dot(v);
        let (turn,half_tan)=if join {
            (angles::bearing(cosine,sin), if cosine>=0. {sin/(1.+cosine)} else {(1.-cosine)/sin})
        } else {
            let turn=sin.atan2(cosine);
            (turn,(turn/2.).tan())
        };
        let setback=radius*half_tan;
        if !(setback > 0. && setback < sa && setback < b0.distance(b1) - sb) {
            return Err(invalid(
                "radius does not fit the retained ends; drag closer or enter a smaller radius",
            ));
        }
        let a = ca - u * setback;
        let b = cb + v * setback;
        let x = u.cross(n).normalize();
        let center = a - x * radius;
        let (sn, cs) = if join {angles::sin_cos(turn)} else {turn.sin_cos()};
        let frame = Plane {
            origin: center,
            x_axis: x,
            y_axis: u,
            normal: n,
        };
        // Verify both native trimmed tangencies against the evaluated analytic
        // arc, not against independent rounded or sampled display coordinates.
        let disk_end = center + (x * cs + u * sn) * radius;
        let tangent_end = u * cs - x * sn;
        if !close(center + x * radius, a)
            || !close(disk_end, b)
            || (u - (a - a0).normalize()).length() > 1e-9
            || (tangent_end - (b1 - b).normalize()).length() > 1e-9
        {
            return Err(invalid("corner cannot be represented at model precision; move the geometry nearer the origin"));
        }
        let line = |start, end, reverse| {
            if reverse {
                Curve3D::Line {
                    start: end,
                    end: start,
                }
            } else {
                Curve3D::Line { start, end }
            }
        };
        self.publish_fillet(
            [incoming, outgoing],
            connector,
            [line(a0, a, rev_a), line(b, b1, rev_b)],
            Curve3D::Arc { frame, radius, angles: ParameterRange { min: 0., max: turn } },
            connector_only,
            join,
        )
    }

    pub(super) fn fillet_arcs_picked(
        &mut self,
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        radius: f64,
        picks: [Vec3; 2],
        connector_only: bool,
        join: bool,
    ) -> Result<()> {
        let result = crate::brep::v2::curve_2d::picked_fillet::fillet_picked_arcs(
            self.source(&incoming)?, self.source(&outgoing)?, picks, radius,
        )?;
        self.publish_fillet(
            [incoming, outgoing],
            connector,
            [result.first, result.second],
            result.connector,
            connector_only,
            join,
        )
    }

    fn publish_fillet(
        &mut self,
        [incoming, outgoing]: [EntityIdV2; 2],
        connector: EntityIdV2,
        [first, second]: [Curve3D; 2],
        rounded: Curve3D,
        connector_only: bool,
        join: bool,
    ) -> Result<()> {
        if join {
            return self.publish_joined_corner([incoming,outgoing],connector,&first,&rounded,&second);
        }
        let row_a = self.pick_row(&incoming)?;
        let row_b = self.pick_row(&outgoing)?;
        let owner = row_a.or(row_b).cloned();
        if !connector_only {
            self.replace(incoming, first)?;
            self.replace(outgoing, second)?;
        }
        self.create(connector.clone(), rounded)?;
        if let Some(mut src) = owner {
            src.name.clear();
            self.add_linked_pick(&src, connector, false)?;
        }
        Ok(())
    }
}
