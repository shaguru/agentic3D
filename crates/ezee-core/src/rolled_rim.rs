//! A single explicit, quarter-round extension of a free sheet edge.
use crate::{ComponentId, EdgeRef, EzeeError, Face, Mesh, Result, TopologyChange, Vertex};
use glam::DVec2;
use std::collections::BTreeMap;

/// Object-local face winding determines the normal; input endpoint order does not.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RolledRimSide {
    AlongNormal,
    AgainstNormal,
}

/// Continue the edge's texel density along the unfolded arc, away from the
/// interior of the source UV polygon. Existing corner values stay untouched.
fn rim_uv(values: &[[f32; 2]], start: usize, length: f64, distance: f64) -> Result<[[f32; 2]; 2]> {
    let a = DVec2::from_array(values[start].map(f64::from));
    let b = DVec2::from_array(values[(start + 1) % values.len()].map(f64::from));
    let edge = b - a;
    let area: f64 = values
        .iter()
        .zip(values.iter().cycle().skip(1))
        .map(|(v, w)| {
            let v = DVec2::from_array(v.map(f64::from)) - a;
            let w = DVec2::from_array(w.map(f64::from)) - a;
            v.perp_dot(w)
        })
        .sum();
    if area == 0.0 || edge.length_squared() == 0.0 {
        return Err(EzeeError::InvalidArgument(
            "rolled rim requires a noncollapsed UV chart and edge on each mapped set".into(),
        ));
    }
    if values
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != start && *i != (start + 1) % values.len())
        .any(|(_, v)| {
            let v = DVec2::from_array(v.map(f64::from));
            edge.perp_dot(v - a) * area.signum() <= 0.0
        })
    {
        return Err(EzeeError::InvalidArgument(
            "rolled rim cannot extend across a folded or collinear UV edge".into(),
        ));
    }
    let offset = DVec2::new(edge.y, -edge.x) * (area.signum() * distance / length);
    Ok([
        (a + offset).as_vec2().to_array(),
        (b + offset).as_vec2().to_array(),
    ])
}

fn extend_map(
    map: &mut BTreeMap<ComponentId, Vec<[f32; 2]>>,
    source: ComponentId,
    strip: ComponentId,
    corner: usize,
    length: f64,
    distances: [f64; 2],
) -> Result<()> {
    if let Some(chart) = map.get(&source) {
        let [a, b] = rim_uv(chart, corner, length, distances[0])?;
        let [c, d] = rim_uv(chart, corner, length, distances[1])?;
        // Independent UVs can be very far from the origin; rounding to the
        // persisted f32 representation must not collapse the strip to a line.
        let corners = [b, a, c, d].map(|v| DVec2::from_array(v.map(f64::from)));
        let turns = std::array::from_fn::<_, 4, _>(|i| {
            (corners[(i + 1) % 4] - corners[i])
                .perp_dot(corners[(i + 2) % 4] - corners[(i + 1) % 4])
        });
        if turns.iter().any(|t| !t.is_finite() || *t * turns[0] <= 0.0) {
            return Err(EzeeError::InvalidArgument(
                "rolled rim UV strip collapses at the stored precision".into(),
            ));
        }
        map.insert(strip, vec![b, a, c, d]);
    }
    Ok(())
}

impl Mesh {
    /// Extend one straight boundary of a single planar face with an uncapped,
    /// quarter-round ribbon. Radius is measured in object-space units; only
    /// the candidate is edited until its geometry and attributes validate.
    pub fn roll_boundary_edge(
        &mut self,
        edge: EdgeRef,
        radius: f32,
        segments: u32,
        side: RolledRimSide,
    ) -> Result<TopologyChange> {
        if !radius.is_finite() || radius <= 1e-6 || !(1..=16).contains(&segments) {
            return Err(EzeeError::InvalidArgument(
                "rolled rim requires finite radius > 0.000001 and 1..16 segments".into(),
            ));
        }
        self.validate()?;
        let edge = EdgeRef::new(edge.from, edge.to)?;
        let [face] = self.faces.as_slice() else {
            return Err(EzeeError::InvalidArgument(
                "rolled rim currently requires a single planar sheet face".into(),
            ));
        };
        if self.vertices.len() != face.vertices.len() {
            return Err(EzeeError::InvalidArgument(
                "rolled rim does not support loose vertices".into(),
            ));
        }
        let i = face
            .vertices
            .iter()
            .enumerate()
            .position(|(i, a)| {
                let b = face.vertices[(i + 1) % face.vertices.len()];
                (*a == edge.from && b == edge.to) || (*a == edge.to && b == edge.from)
            })
            .ok_or(EzeeError::EdgeNotFound {
                from: edge.from.0,
                to: edge.to.0,
            })?;
        let mut previous = [
            face.vertices[i],
            face.vertices[(i + 1) % face.vertices.len()],
        ];
        let origin = previous
            .map(|id| {
                self.vertex(id)
                    .expect("validated face vertex")
                    .position
                    .map(f64::from)
            })
            .map(glam::DVec3::from_array);
        let tangent = origin[1] - origin[0];
        let length = tangent.length();
        let n = self.normal(face)?.as_dvec3().normalize();
        let outward = tangent.normalize().cross(n).normalize();
        // A supporting edge keeps the new strip outside the projected source.
        if self
            .vertices
            .iter()
            .filter(|v| !previous.contains(&v.id))
            .any(|v| {
                (glam::DVec3::from_array(v.position.map(f64::from)) - origin[0]).dot(outward) >= 0.0
            })
        {
            return Err(EzeeError::InvalidArgument(
                "rolled rim requires a supporting edge with the sheet strictly to its inner side"
                    .into(),
            ));
        }
        let signed = if side == RolledRimSide::AlongNormal {
            n
        } else {
            -n
        };
        let mut candidate = self.clone();
        let mut change = TopologyChange::default();
        let mut last_distance = 0.0;
        let mut last_points = origin;
        for row in 1..=segments {
            let angle = f64::from(row) / f64::from(segments) * std::f64::consts::FRAC_PI_2;
            let r = f64::from(radius);
            let offset = outward * (r * angle.sin()) + signed * (r * (1.0 - angle.cos()));
            let current = [candidate.allocate()?, candidate.allocate()?];
            for (end, (id, p)) in current.into_iter().zip(origin).enumerate() {
                let position = (p + offset).as_vec3();
                let advance = position.as_dvec3() - last_points[end];
                if !position.is_finite()
                    || advance.dot(outward) <= 0.0
                    || advance.dot(signed) <= 0.0
                {
                    return Err(EzeeError::InvalidArgument(
                        "rolled rim profile collapses at the stored precision".into(),
                    ));
                }
                last_points[end] = position.as_dvec3();
                candidate.vertices.push(Vertex {
                    id,
                    position: position.to_array(),
                });
                change.created_vertices.push(id);
            }
            let strip = candidate.allocate()?;
            candidate.faces.push(Face {
                id: strip,
                vertices: vec![previous[1], previous[0], current[0], current[1]],
                material_slot: face.material_slot,
            });
            change.created_faces.push(strip);
            let distances = [last_distance, r * angle];
            extend_map(&mut candidate.uv0, face.id, strip, i, length, distances)?;
            for set in candidate.uv_sets.values_mut() {
                extend_map(&mut set.faces, face.id, strip, i, length, distances)?;
            }
            last_distance = distances[1];
            previous = current;
        }
        change
            .selected_edges
            .push(EdgeRef::new(previous[0], previous[1])?);
        candidate.validate()?;
        *self = candidate;
        Ok(change)
    }
}
