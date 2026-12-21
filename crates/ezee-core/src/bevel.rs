//! Destructive selected-component bevels. All construction happens on a
//! candidate; callers only receive new geometry after complete validation.
use crate::{
    ComponentId, EdgeRef, EzeeError, Face, Mesh, MiterMode, Result, TopologyChange, Vertex,
};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

struct EdgeCut {
    edge: EdgeRef,
    normal: Vec3,
    plane: f32,
    faces: BTreeSet<ComponentId>,
}

/// Return whether a signed turn is small enough to be a f32 construction
/// residual on an otherwise straight boundary. Source polygons are validated
/// strictly before beveling, so this predicate is only used for clipped
/// construction faces whose exact geometry is convex.
fn bevel_roundoff_collinear(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    construction_normal: Vec3,
    original: &Mesh,
) -> Result<bool> {
    let first = b - a;
    let second = c - b;
    let edge_scale = first.length() * second.length();
    if !edge_scale.is_finite() || edge_scale <= 1.0e-12 || first.dot(second) <= 0.0 {
        return Ok(false);
    }
    let span = c.as_dvec3() - a.as_dvec3();
    let offset = b.as_dvec3() - a.as_dvec3();
    let fraction = offset.dot(span) / span.length_squared();
    if !fraction.is_finite() || fraction <= 0.0 || fraction >= 1.0 {
        return Ok(false);
    }
    // Clipping can revisit the same long source span several times. The
    // editable validator uses a scale-aware 1e-5 planarity window; combine
    // that positional bound with the angular bound above to choose an
    // explicit decomposition, leaving the final polygon predicate strict.
    let deviation = offset - span * fraction;
    if !deviation.is_finite() {
        return Ok(false);
    }
    if first.cross(second).length() <= 1.0e-4 * edge_scale
        && deviation.length() <= 1.0e-5 * span.length().max(1.0)
    {
        return Ok(true);
    }
    // At a shallow profile chord, the cut plane is almost parallel to its
    // incident source face. A point snapped within the clipping epsilon of
    // that plane can be several coordinate ULPs from the ideal intersection
    // line. Certify that line from an immutable source supporting plane,
    // and condition the existing clip/snap budget by the planes' angle.
    // This does not admit an arbitrary shallow concave corner: all three
    // points must still lie within f32 rounding of the same source plane.
    let spacing = [a, b, c]
        .into_iter()
        .flat_map(|point| point.to_array())
        .map(|coordinate| {
            let magnitude = coordinate.abs();
            f64::from(f32::from_bits(magnitude.to_bits() + 1)) - f64::from(magnitude)
        })
        .fold(0.0_f64, f64::max);
    if !spacing.is_finite() {
        return Ok(false);
    }
    let rounding = 4.0 * spacing;
    for source_face in &original.faces {
        let source_normal = original.normal(source_face)?.as_dvec3();
        let source_origin =
            Vec3::from(original.vertex(source_face.vertices[0])?.position).as_dvec3();
        if [a, b, c]
            .into_iter()
            .any(|point| (point.as_dvec3() - source_origin).dot(source_normal).abs() > rounding)
        {
            continue;
        }
        let sine = source_normal.cross(construction_normal.as_dvec3()).length();
        if sine > 1.0e-5 && deviation.length() <= (1.0e-6 + rounding) / sine {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Bounded analytic edge-profile contract shared by commands and modifiers.
pub(crate) fn validate_edge_bevel(width: f32, segments: u32, profile: f32) -> Result<()> {
    if !width.is_finite() || width <= 1e-6 {
        return Err(EzeeError::InvalidArgument(
            "bevel width must be finite and greater than 0.000001".into(),
        ));
    }
    if !(1..=16).contains(&segments) {
        return Err(EzeeError::InvalidArgument(
            "bevel segments must be in [1,16]".into(),
        ));
    }
    if !profile.is_finite() || !(0.05..=0.95).contains(&profile) {
        return Err(EzeeError::InvalidArgument(
            "bevel profile must be finite and in [0.05,0.95]".into(),
        ));
    }
    Ok(())
}

/// Validate an optional sampled custom profile. Each pair is a normalized
/// coefficient for the two incident-face setback vectors. The path starts on
/// face A at [1,0], ends on face B at [0,1], advances monotonically through the
/// convex wedge, and contains one sample per segment.
pub(crate) fn validate_profile_curve(
    segments: u32,
    profile_curve: Option<&[[f32; 2]]>,
) -> Result<()> {
    let Some(points) = profile_curve else {
        return Ok(());
    };
    if !(2..=17).contains(&points.len()) {
        return Err(EzeeError::InvalidArgument(
            "bevel profile_curve must contain 2..17 samples".into(),
        ));
    }
    if points.len() != segments as usize + 1 {
        return Err(EzeeError::InvalidArgument(
            "bevel profile_curve sample count must equal segments + 1".into(),
        ));
    }
    let first = points[0];
    let last = points[points.len() - 1];
    if first != [1.0, 0.0] || last != [0.0, 1.0] {
        return Err(EzeeError::InvalidArgument(
            "bevel profile_curve must start at [1,0] and end at [0,1]".into(),
        ));
    }
    for point in points {
        if point
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        {
            return Err(EzeeError::InvalidArgument(
                "bevel profile_curve factors must be finite in [0,1]".into(),
            ));
        }
    }
    for pair in points.windows(2) {
        if pair[0][0] - pair[1][0] <= 1e-6 || pair[1][1] - pair[0][1] <= 1e-6 {
            return Err(EzeeError::InvalidArgument(
                "bevel profile_curve must strictly decrease x and increase y".into(),
            ));
        }
    }
    for triple in points.windows(3) {
        let a = triple[1][0] - triple[0][0];
        let b = triple[1][1] - triple[0][1];
        let c = triple[2][0] - triple[1][0];
        let d = triple[2][1] - triple[1][1];
        // In coefficient space a valid bevel turns clockwise through the
        // convex wedge. Collinear interior samples are rejected so each
        // segment contributes one distinct clipping plane.
        if a * d - b * c >= -1e-6 {
            return Err(EzeeError::InvalidArgument(
                "bevel profile_curve must make strict clockwise convex turns".into(),
            ));
        }
    }
    Ok(())
}

/// Run the original source candidate at every width. Only explicitly typed
/// construction overlap errors may reduce the width; all invariant, target,
/// parameter and allocation errors retain their original failure.
pub(crate) fn clamp_bevel<T>(
    width: f32,
    clamp_overlap: bool,
    mut attempt: impl FnMut(f32) -> Result<T>,
) -> Result<(T, f32)> {
    let first_error = match attempt(width) {
        Ok(value) => return Ok((value, width)),
        Err(error @ (EzeeError::BevelOverlap(_) | EzeeError::BevelMeshOverlap(_)))
            if clamp_overlap =>
        {
            error
        }
        Err(error) => return Err(error),
    };
    let mut high = width;
    let mut low = width;
    let mut found = None;
    for _ in 0..128 {
        low *= 0.5;
        if low <= 1e-6 {
            break;
        }
        match attempt(low) {
            Ok(value) => {
                found = Some(value);
                break;
            }
            Err(EzeeError::BevelOverlap(_) | EzeeError::BevelMeshOverlap(_)) => high = low,
            Err(error) => return Err(error),
        }
    }
    let Some(mut value) = found else {
        return Err(first_error);
    };
    for _ in 0..20 {
        let middle = low + (high - low) * 0.5;
        if middle <= low || middle >= high {
            break;
        }
        match attempt(middle) {
            Ok(candidate) => {
                low = middle;
                value = candidate;
            }
            Err(EzeeError::BevelOverlap(_) | EzeeError::BevelMeshOverlap(_)) => high = middle,
            Err(error) => return Err(error),
        }
    }
    // Keep a numerical clearance from the collapse boundary. If precision
    // makes that conservative retry invalid, retain the last proven candidate.
    let inset = low * 0.999;
    if inset > 1e-6 {
        match attempt(inset) {
            Ok(candidate) => return Ok((candidate, inset)),
            Err(EzeeError::BevelOverlap(_) | EzeeError::BevelMeshOverlap(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok((value, low))
}

pub(crate) fn width_failure(error: EzeeError) -> EzeeError {
    match error {
        EzeeError::InvalidMesh(message) => EzeeError::BevelMeshOverlap(message),
        other => other,
    }
}

pub(crate) fn legacy_failure(error: EzeeError) -> EzeeError {
    match error {
        EzeeError::BevelOverlap(message) => EzeeError::InvalidArgument(message),
        EzeeError::BevelMeshOverlap(message) => EzeeError::InvalidMesh(message),
        other => other,
    }
}

impl Mesh {
    /// Bevel selected convex interior edges using source-derived profile chord
    /// planes. Connected cuts meet at planar miters. Each source fan is
    /// checked locally, so unrelated geometry is never clipped by a cut.
    pub fn bevel_edges(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
    ) -> Result<TopologyChange> {
        self.bevel_edges_miter(edges, width, segments, profile, MiterMode::Auto)
            .map_err(legacy_failure)
    }

    /// Bevel with an explicit miter and optional uniform overlap clamping.
    /// Every attempt starts from the immutable source so failed candidates do
    /// not consume IDs. The returned width is the width actually constructed.
    pub fn bevel_edges_with_options(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
        clamp_overlap: bool,
    ) -> Result<(TopologyChange, f32)> {
        self.bevel_edges_with_profile_curve(
            edges,
            width,
            segments,
            profile,
            miter,
            clamp_overlap,
            None,
        )
    }

    /// Bevel with an optional explicit normalized profile sample sequence.
    #[allow(clippy::too_many_arguments)]
    pub fn bevel_edges_with_profile_curve(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
        clamp_overlap: bool,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<(TopologyChange, f32)> {
        self.validate_bevel_edge_targets(edges, width, segments, profile, profile_curve)?;
        let source = self.clone();
        let ((mesh, change), effective_width) = clamp_bevel(width, clamp_overlap, |value| {
            let mut mesh = source.clone();
            let change = mesh.bevel_edges_miter_with_curve(
                edges,
                value,
                segments,
                profile,
                miter,
                profile_curve,
            )?;
            Ok((mesh, change))
        })?;
        *self = mesh;
        Ok((change, effective_width))
    }

    fn validate_bevel_edge_targets(
        &self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<()> {
        self.validate_bevel_edge_targets_mode(edges, width, segments, profile, profile_curve, false)
    }

    fn validate_bevel_edge_targets_mode(
        &self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        profile_curve: Option<&[[f32; 2]]>,
        allow_open: bool,
    ) -> Result<()> {
        validate_edge_bevel(width, segments, profile)?;
        validate_profile_curve(segments, profile_curve)?;
        if (!allow_open && self.validate()?.boundary_edges != 0) || self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "selected bevel requires a nonempty closed manifold mesh".into(),
            ));
        }
        if edges.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one edge to bevel".into(),
            ));
        }
        let half = self.half_edges()?;
        let mut targets = BTreeSet::new();
        for edge in edges {
            let edge = EdgeRef::new(edge.from, edge.to)?;
            if !targets.insert(edge) {
                return Err(EzeeError::InvalidArgument("duplicate bevel edges".into()));
            }
            let h = &half[self.edge_half_edge(edge)?];
            let twin = &half[h.twin.ok_or_else(|| {
                EzeeError::InvalidArgument("bevel edge needs two incident faces".into())
            })?];
            let direction = (Vec3::from(self.vertex(h.to)?.position)
                - Vec3::from(self.vertex(h.from)?.position))
            .normalize();
            let n = self.normal(self.face(h.face)?)?;
            let other_n = self.normal(self.face(twin.face)?)?;
            if (n + other_n).length_squared() < 1e-8 || other_n.dot(n.cross(direction)) >= -1e-5 {
                return Err(EzeeError::InvalidArgument(
                    "selected-edge bevel requires a convex non-coplanar edge".into(),
                ));
            }
        }
        Ok(())
    }

    /// Opt-in selected interior-edge bevel for open surfaces. Existing border
    /// paths are retained; a target still needs two convex non-coplanar faces.
    #[allow(clippy::too_many_arguments)]
    pub fn bevel_edges_open(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
        clamp_overlap: bool,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<(TopologyChange, f32)> {
        if self.validate()?.boundary_edges == 0 {
            return self.bevel_edges_with_profile_curve(
                edges,
                width,
                segments,
                profile,
                miter,
                clamp_overlap,
                profile_curve,
            );
        }
        self.validate_bevel_edge_targets_mode(
            edges,
            width,
            segments,
            profile,
            profile_curve,
            true,
        )?;
        let source = self.clone();
        let ((mesh, change), effective_width) = clamp_bevel(width, clamp_overlap, |value| {
            let mut mesh = source.clone();
            let change = mesh.bevel_edges_miter_mode(
                edges,
                value,
                segments,
                profile,
                miter,
                profile_curve,
                true,
            )?;
            Ok((mesh, change))
        })?;
        *self = mesh;
        Ok((change, effective_width))
    }

    pub(crate) fn bevel_edges_miter(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
    ) -> Result<TopologyChange> {
        self.bevel_edges_miter_with_curve(edges, width, segments, profile, miter, None)
    }

    pub(crate) fn bevel_edges_miter_with_curve(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<TopologyChange> {
        self.bevel_edges_miter_mode(edges, width, segments, profile, miter, profile_curve, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn bevel_edges_miter_mode(
        &mut self,
        edges: &[EdgeRef],
        width: f32,
        segments: u32,
        profile: f32,
        miter: MiterMode,
        profile_curve: Option<&[[f32; 2]]>,
        allow_open: bool,
    ) -> Result<TopologyChange> {
        validate_edge_bevel(width, segments, profile)?;
        validate_profile_curve(segments, profile_curve)?;
        let source_stats = self.validate()?;
        if (!allow_open && source_stats.boundary_edges != 0) || self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "selected bevel requires a nonempty closed manifold mesh".into(),
            ));
        }
        if edges.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one edge to bevel".into(),
            ));
        }
        let mut targets = BTreeSet::new();
        for edge in edges {
            let edge = EdgeRef::new(edge.from, edge.to)?;
            self.edge_half_edge(edge)?;
            if !targets.insert(edge) {
                return Err(EzeeError::InvalidArgument("duplicate bevel edges".into()));
            }
        }
        let half = self.half_edges()?;
        let mut cuts = Vec::new();
        for edge in targets.iter().copied() {
            let mut index = self.edge_half_edge(edge)?;
            if profile_curve.is_some() && half[index].from != edge.from {
                index = half[index].twin.ok_or_else(|| {
                    EzeeError::InvalidArgument("bevel edge needs two incident faces".into())
                })?;
            }
            let h = &half[index];
            let twin = &half[h.twin.ok_or_else(|| {
                EzeeError::InvalidArgument("bevel edge needs two incident faces".into())
            })?];
            let origin = Vec3::from(self.vertex(h.from)?.position);
            let direction = (Vec3::from(self.vertex(h.to)?.position) - origin).normalize();
            let n = self.normal(self.face(h.face)?)?;
            let other_n = self.normal(self.face(twin.face)?)?;
            let inward = n.cross(direction);
            let sum = n + other_n;
            if sum.length_squared() < 1e-8 || other_n.dot(inward) >= -1e-5 {
                return Err(EzeeError::InvalidArgument(
                    "selected-edge bevel requires a convex non-coplanar edge".into(),
                ));
            }
            let faces: BTreeSet<_> = self
                .faces
                .iter()
                .filter(|face| {
                    face.vertices.contains(&edge.from) || face.vertices.contains(&edge.to)
                })
                .map(|face| face.id)
                .collect();
            // A cut may remove the target endpoints only. Checking the source
            // fan catches local collapse without rejecting disconnected or
            // distant geometry elsewhere in the object.
            // Rational quadratic: incident-face setback points are endpoints,
            // the source edge is the control point. At profile .5 the weight
            // cos(dihedral/2) produces an exact circle before chord sampling.
            let a = inward * width;
            let b = other_n.cross(-direction) * width;
            let weight = ((1.0 + n.dot(other_n)) * 0.5).sqrt() * profile / (1.0 - profile);
            let point = |step: u32| {
                if let Some(curve) = profile_curve {
                    let coefficients = curve[step as usize];
                    return a * coefficients[0] + b * coefficients[1];
                }
                let t = step as f32 / segments as f32;
                let u = 1.0 - t;
                (a * (u * u) + b * (t * t)) / (u * u + 2.0 * weight * u * t + t * t)
            };
            for step in 0..segments {
                let p = point(step);
                let q = point(step + 1);
                let mut normal = direction.cross(q - p).normalize();
                if normal.dot(sum) < 0.0 {
                    normal = -normal;
                }
                let plane = normal.dot(origin + p);
                for face in self.faces.iter().filter(|face| faces.contains(&face.id)) {
                    for id in &face.vertices {
                        if *id != edge.from
                            && *id != edge.to
                            && normal.dot(Vec3::from(self.vertex(*id)?.position)) >= plane - 1e-6
                        {
                            return Err(EzeeError::BevelOverlap(
                                "bevel plane reaches adjacent geometry; reduce width".into(),
                            ));
                        }
                    }
                }
                cuts.push(EdgeCut {
                    edge,
                    normal,
                    plane,
                    faces: faces.clone(),
                });
            }
        }

        let mut candidate = self.clone();
        if !allow_open {
            candidate.clear_corner_normals();
        }
        let mut lineage: BTreeMap<_, _> =
            self.faces.iter().map(|face| (face.id, face.id)).collect();
        let mut caps = BTreeMap::<ComponentId, EdgeRef>::new();
        for cut in cuts {
            let mut affected: BTreeSet<_> = lineage
                .iter()
                .filter(|(old, _)| cut.faces.contains(old))
                .map(|(_, new)| *new)
                .collect();
            affected.extend(
                caps.iter()
                    .filter(|(_, edge)| shares_endpoint(**edge, cut.edge))
                    .map(|(id, _)| *id),
            );
            let (replacements, cap) = if allow_open {
                candidate.clip_open_bevel_plane(cut.normal, cut.plane, &affected, self, &lineage)?
            } else {
                candidate.clip_bevel_plane(cut.normal, cut.plane, &affected, self, &lineage)?
            };
            for (old, new) in replacements {
                for descendant in lineage.values_mut().filter(|id| **id == old) {
                    *descendant = new;
                }
                if let Some(owner) = caps.remove(&old) {
                    caps.insert(new, owner);
                }
            }
            caps.insert(cap, cut.edge);
        }
        // At a fully selected three-edge corner, close the miter with the
        // triangle through the three inset face corners. This agrees with
        // all-edge chamfer geometry on a cube instead of leaving a sharp
        // three-plane spike at the corner.
        let mut outgoing = BTreeMap::<ComponentId, Vec<usize>>::new();
        for (index, h) in half.iter().enumerate() {
            outgoing.entry(h.from).or_default().push(index);
        }
        let mut corner_caps = Vec::new();
        for (vertex, incident) in outgoing {
            if miter == MiterMode::Sharp {
                continue;
            }
            if incident.len() != 3
                || !incident.iter().all(|index| {
                    targets.contains(
                        &EdgeRef::new(half[*index].from, half[*index].to).expect("source edge"),
                    )
                })
            {
                continue;
            }
            let origin = Vec3::from(self.vertex(vertex)?.position);
            let mut points = Vec::new();
            let mut outward = Vec3::ZERO;
            let mut affected = BTreeSet::new();
            for index in incident {
                let h = &half[index];
                let n = self.normal(self.face(h.face)?)?;
                outward += n;
                let previous = Vec3::from(self.vertex(half[h.previous].from)?.position);
                let next = Vec3::from(self.vertex(h.to)?.position);
                let before = n.cross((origin - previous).normalize());
                let after = n.cross((next - origin).normalize());
                let denominator = 1.0 + before.dot(after);
                if denominator <= 1e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "bevel corner miter is unstable; reduce width".into(),
                    ));
                }
                points.push(origin + (before + after) * (width / denominator));
                affected.insert(lineage[&h.face]);
            }
            let mut normal = (points[1] - points[0]).cross(points[2] - points[0]);
            if normal.length_squared() < 1e-16 {
                return Err(EzeeError::InvalidArgument(
                    "bevel corner miter collapsed; reduce width".into(),
                ));
            }
            normal = normal.normalize();
            if normal.dot(outward) < 0.0 {
                normal = -normal;
            }
            affected.extend(
                caps.iter()
                    .filter(|(_, edge)| edge.from == vertex || edge.to == vertex)
                    .map(|(id, _)| *id),
            );
            let (replacements, cap) = if allow_open {
                candidate.clip_open_bevel_plane(
                    normal,
                    normal.dot(points[0]),
                    &affected,
                    self,
                    &lineage,
                )?
            } else {
                candidate.clip_bevel_plane(
                    normal,
                    normal.dot(points[0]),
                    &affected,
                    self,
                    &lineage,
                )?
            };
            for (old, new) in replacements {
                for descendant in lineage.values_mut().filter(|id| **id == old) {
                    *descendant = new;
                }
                if let Some(owner) = caps.remove(&old) {
                    caps.insert(new, owner);
                }
            }
            corner_caps.push(cap);
        }
        candidate.remove_unused_vertices();
        let split = candidate.triangulate_bevel_collinear_faces()?;
        candidate.rebuild_uv0_seams()?;
        candidate.validate().map_err(width_failure)?;
        let mut selected_faces: Vec<_> = caps
            .keys()
            .copied()
            .chain(corner_caps)
            .flat_map(|id| split.get(&id).cloned().unwrap_or_else(|| vec![id]))
            .collect();
        selected_faces.sort();
        let lineage = lineage
            .into_iter()
            .map(|(old, new)| (old, split.get(&new).cloned().unwrap_or_else(|| vec![new])))
            .collect();
        let change = self.bevel_change(&candidate, lineage, selected_faces)?;
        *self = candidate;
        Ok(change)
    }

    /// Truncate selected vertices at a true distance along every incident
    /// source edge. Adjacent selections share a checked remaining edge span.
    /// Non-planar higher-valence caps are explicitly triangulated.
    pub fn bevel_vertices(
        &mut self,
        vertex_ids: &[ComponentId],
        width: f32,
        segments: u32,
        profile: f32,
    ) -> Result<TopologyChange> {
        self.validate_selected_bevel(width, segments, profile)?;
        if vertex_ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one vertex to bevel".into(),
            ));
        }
        let targets: BTreeSet<_> = vertex_ids.iter().copied().collect();
        if targets.len() != vertex_ids.len() {
            return Err(EzeeError::InvalidArgument(
                "duplicate bevel vertices".into(),
            ));
        }
        let half = self.half_edges()?;
        let mut outgoing = BTreeMap::<ComponentId, Vec<usize>>::new();
        for (index, h) in half.iter().enumerate() {
            outgoing.entry(h.from).or_default().push(index);
        }
        for id in &targets {
            let origin = Vec3::from(self.vertex(*id)?.position);
            let incident = outgoing
                .get(id)
                .filter(|fan| fan.len() >= 3)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "vertex bevel requires a closed fan with at least three edges".into(),
                    )
                })?;
            // Every neighbor must lie on the interior side of each incident
            // face. Concave or saddle corners need a different miter solver.
            for index in incident {
                let n = self.normal(self.face(half[*index].face)?)?;
                for neighbor in incident {
                    let delta = Vec3::from(self.vertex(half[*neighbor].to)?.position) - origin;
                    if n.dot(delta) > 1e-6 * delta.length().max(1.0) {
                        return Err(EzeeError::InvalidArgument(
                            "vertex bevel requires a convex corner fan".into(),
                        ));
                    }
                }
                let neighbor = half[*index].to;
                let length = origin.distance(Vec3::from(self.vertex(neighbor)?.position));
                let occupied = width
                    * if targets.contains(&neighbor) {
                        2.0
                    } else {
                        1.0
                    };
                if length - occupied <= 1e-6 {
                    return Err(EzeeError::InvalidArgument(
                        "vertex bevel widths meet or cross on an incident edge; reduce width"
                            .into(),
                    ));
                }
            }
        }

        let mut candidate = self.clone();
        candidate.clear_corner_normals();
        let mut points = BTreeMap::<(ComponentId, ComponentId), ComponentId>::new();
        for vertex in &targets {
            let origin = Vec3::from(self.vertex(*vertex)?.position);
            let neighbors: BTreeSet<_> = outgoing[vertex]
                .iter()
                .map(|index| half[*index].to)
                .collect();
            for neighbor in neighbors {
                let direction = (Vec3::from(self.vertex(neighbor)?.position) - origin).normalize();
                let id = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id,
                    position: (origin + direction * width).to_array(),
                });
                points.insert((*vertex, neighbor), id);
            }
        }
        candidate.faces.clear();
        let mut lineage = BTreeMap::new();
        for face in &self.faces {
            if !face.vertices.iter().any(|id| targets.contains(id)) {
                candidate.faces.push(face.clone());
                continue;
            }
            let mut vertices = Vec::new();
            let count = face.vertices.len();
            for (index, vertex) in face.vertices.iter().enumerate() {
                if targets.contains(vertex) {
                    vertices.push(points[&(*vertex, face.vertices[(index + count - 1) % count])]);
                    vertices.push(points[&(*vertex, face.vertices[(index + 1) % count])]);
                } else {
                    vertices.push(*vertex);
                }
            }
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices,
                material_slot: face.material_slot,
            });
            candidate.inherit_face_uv(self, face, id)?;
            lineage.insert(face.id, id);
        }
        let mut selected_faces = Vec::new();
        for vertex in targets {
            let incident = &outgoing[&vertex];
            let first = incident[0];
            let mut current = first;
            let mut cap = Vec::new();
            loop {
                if cap.len() >= incident.len() {
                    return Err(EzeeError::InvalidArgument(
                        "vertex bevel fan does not form one loop".into(),
                    ));
                }
                cap.push(points[&(vertex, half[current].to)]);
                current = half[half[current].previous]
                    .twin
                    .ok_or_else(|| EzeeError::InvalidArgument("vertex bevel fan is open".into()))?;
                if current == first {
                    break;
                }
            }
            if cap.len() != incident.len() {
                return Err(EzeeError::InvalidArgument(
                    "vertex bevel fan is disconnected".into(),
                ));
            }
            let id = candidate.allocate()?;
            candidate.faces.push(Face {
                id,
                vertices: cap.clone(),
                material_slot: self.face(half[first].face)?.material_slot,
            });
            // A planar convex cap stays an ngon. Otherwise triangulate about
            // its center to preserve the editable kernel's planar invariant.
            let positions = candidate.positions(candidate.face(id)?)?;
            let normal = candidate.normal(candidate.face(id)?)?;
            let scale = positions
                .iter()
                .map(|p| p.distance(positions[0]))
                .fold(1.0_f32, f32::max);
            if positions
                .iter()
                .any(|p| (*p - positions[0]).dot(normal).abs() > 1e-5 * scale)
            {
                candidate.faces.pop();
                let center = candidate.allocate()?;
                candidate.vertices.push(Vertex {
                    id: center,
                    position: (positions.iter().sum::<Vec3>() / positions.len() as f32).to_array(),
                });
                for index in 0..cap.len() {
                    let id = candidate.allocate()?;
                    candidate.faces.push(Face {
                        id,
                        vertices: vec![center, cap[index], cap[(index + 1) % cap.len()]],
                        material_slot: self.face(half[first].face)?.material_slot,
                    });
                    if !self.uv0.is_empty() {
                        candidate.project_new_face_uv(id)?;
                    }
                    selected_faces.push(id);
                }
            } else {
                if !self.uv0.is_empty() {
                    candidate.project_new_face_uv(id)?;
                }
                selected_faces.push(id);
            }
        }
        candidate.remove_unused_vertices();
        candidate.rebuild_uv0_seams()?;
        candidate.prune_named_uv_sets()?;
        candidate.validate()?;
        let lineage = lineage
            .into_iter()
            .map(|(old, new)| (old, vec![new]))
            .collect();
        let change = self.bevel_change(&candidate, lineage, selected_faces)?;
        *self = candidate;
        Ok(change)
    }

    /// Round or chamfer selected corners on an open, planar surface. Boundary
    /// rays remain on the source surface and the original corner is replaced
    /// by a sampled profile path; no ribbon or cap is lifted out of the fan.
    #[allow(clippy::too_many_arguments)]
    pub fn bevel_boundary_vertices(
        &mut self,
        vertex_ids: &[ComponentId],
        width: f32,
        segments: u32,
        profile: f32,
        clamp_overlap: bool,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<(TopologyChange, f32)> {
        validate_edge_bevel(width, segments, profile)?;
        validate_profile_curve(segments, profile_curve)?;
        if self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "boundary vertex bevel requires a nonempty mesh".into(),
            ));
        }
        if vertex_ids.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "select at least one vertex to bevel".into(),
            ));
        }
        let mut targets = BTreeSet::new();
        for id in vertex_ids {
            self.vertex(*id)?;
            if !targets.insert(*id) {
                return Err(EzeeError::InvalidArgument(
                    "duplicate bevel vertices".into(),
                ));
            }
        }
        let source = self.clone();
        let ((mesh, change), effective_width) = clamp_bevel(width, clamp_overlap, |value| {
            let mut mesh = source.clone();
            let change = mesh.bevel_boundary_vertices_once(
                &targets,
                value,
                segments,
                profile,
                profile_curve,
            )?;
            Ok((mesh, change))
        })?;
        *self = mesh;
        Ok((change, effective_width))
    }

    fn bevel_boundary_vertices_once(
        &mut self,
        targets: &BTreeSet<ComponentId>,
        width: f32,
        segments: u32,
        profile: f32,
        profile_curve: Option<&[[f32; 2]]>,
    ) -> Result<TopologyChange> {
        self.validate()?;
        let source = self.clone();
        let half = source.half_edges()?;
        let mut cuts = Vec::new();
        for vertex in targets {
            let origin = Vec3::from(source.vertex(*vertex)?.position);
            let outgoing: Vec<_> = half.iter().filter(|h| h.from == *vertex).collect();
            let boundary_out: Vec<_> = outgoing.iter().filter(|h| h.twin.is_none()).collect();
            let boundary_in: Vec<_> = half
                .iter()
                .filter(|h| h.to == *vertex && h.twin.is_none())
                .collect();
            if boundary_out.len() != 1 || boundary_in.len() != 1 {
                return Err(EzeeError::InvalidArgument(
                    "boundary vertex bevel requires exactly two boundary neighbors".into(),
                ));
            }
            let faces: BTreeSet<_> = outgoing.iter().map(|h| h.face).collect();
            let n = source.normal(source.face(outgoing[0].face)?)?;
            for face in source.faces.iter().filter(|f| faces.contains(&f.id)) {
                let face_n = source.normal(face)?;
                if face_n.dot(n) < 1.0 - 1e-5 {
                    return Err(EzeeError::InvalidArgument(
                        "boundary vertex bevel requires one connected planar fan".into(),
                    ));
                }
                for id in &face.vertices {
                    let delta = Vec3::from(source.vertex(*id)?.position) - origin;
                    if delta.dot(n).abs() > 1e-5 * delta.length().max(1.0) {
                        return Err(EzeeError::InvalidArgument(
                            "boundary vertex bevel requires one connected planar fan".into(),
                        ));
                    }
                }
            }
            let next = boundary_out[0].to;
            let previous = boundary_in[0].from;
            let next_delta = Vec3::from(source.vertex(next)?.position) - origin;
            let previous_delta = Vec3::from(source.vertex(previous)?.position) - origin;
            let next_dir = next_delta.normalize();
            let previous_dir = previous_delta.normalize();
            // The signed boundary turn distinguishes a convex corner from a
            // re-entrant fan whose unsigned angle would also be below pi.
            if next_dir.cross(previous_dir).dot(n) <= 1e-5 {
                return Err(EzeeError::InvalidArgument(
                    "boundary vertex bevel requires a convex non-collinear corner".into(),
                ));
            }
            for (neighbor, delta) in [(next, next_delta), (previous, previous_delta)] {
                let occupied = width
                    * if targets.contains(&neighbor) {
                        2.0
                    } else {
                        1.0
                    };
                if delta.length() - occupied <= 1e-6 {
                    return Err(EzeeError::BevelOverlap(
                        "boundary bevels meet or cross on an edge; reduce width".into(),
                    ));
                }
            }
            // The lower-ID boundary neighbor always owns coefficient x.
            let (a, b) = if next < previous {
                (next_dir * width, previous_dir * width)
            } else {
                (previous_dir * width, next_dir * width)
            };
            let weight =
                ((1.0 - next_dir.dot(previous_dir)) * 0.5).sqrt() * profile / (1.0 - profile);
            let point = |step: u32| {
                if let Some(curve) = profile_curve {
                    let [x, y] = curve[step as usize];
                    return a * x + b * y;
                }
                let t = step as f32 / segments as f32;
                let u = 1.0 - t;
                (a * (u * u) + b * (t * t)) / (u * u + 2.0 * weight * u * t + t * t)
            };
            for step in 0..segments {
                let p = point(step);
                let q = point(step + 1);
                let mut normal = n.cross(q - p).normalize();
                if normal.dot(-p) < 0.0 {
                    normal = -normal;
                }
                let plane = normal.dot(origin + p);
                for face in source.faces.iter().filter(|f| faces.contains(&f.id)) {
                    for id in &face.vertices {
                        if *id != *vertex
                            && normal.dot(Vec3::from(source.vertex(*id)?.position)) >= plane - 1e-6
                        {
                            return Err(EzeeError::BevelOverlap(
                                "boundary bevel reaches adjacent fan geometry; reduce width".into(),
                            ));
                        }
                    }
                }
                cuts.push((normal, plane, faces.clone()));
            }
        }
        let mut candidate = source.clone();
        let mut lineage: BTreeMap<_, _> = source.faces.iter().map(|f| (f.id, f.id)).collect();
        for (normal, plane, faces) in cuts {
            let affected: BTreeSet<_> = lineage
                .iter()
                .filter(|(old, _)| faces.contains(old))
                .map(|(_, current)| *current)
                .collect();
            let (replacements, _) =
                candidate.clip_bevel_surface(normal, plane, &affected, &source, &lineage)?;
            for (old, new) in replacements {
                for descendant in lineage.values_mut().filter(|id| **id == old) {
                    *descendant = new;
                }
            }
        }
        candidate.remove_unused_vertices();
        let split = candidate.triangulate_bevel_collinear_faces()?;
        candidate.rebuild_uv0_seams()?;
        candidate.validate().map_err(width_failure)?;
        let selected_faces = lineage
            .iter()
            .filter(|(old, current)| *old != *current)
            .flat_map(|(_, id)| split.get(id).cloned().unwrap_or_else(|| vec![*id]))
            .collect();
        let lineage = lineage
            .into_iter()
            .map(|(old, current)| {
                (
                    old,
                    split
                        .get(&current)
                        .cloned()
                        .unwrap_or_else(|| vec![current]),
                )
            })
            .collect();
        let change = self.bevel_change(&candidate, lineage, selected_faces)?;
        *self = candidate;
        Ok(change)
    }

    /// Preserve boundary subdivisions at strip junctions by replacing only
    /// construction polygons with collinear corners by centroid triangles.
    /// No source polygon validation is relaxed by this internal repair.
    fn triangulate_bevel_collinear_faces(
        &mut self,
    ) -> Result<BTreeMap<ComponentId, Vec<ComponentId>>> {
        let mut targets = BTreeSet::new();
        for face in &self.faces {
            let points = self.positions(face)?;
            let normal = self.normal(face)?;
            if points.len() > 3
                && (0..points.len()).any(|i| {
                    (points[(i + 1) % points.len()] - points[i])
                        .cross(points[(i + 2) % points.len()] - points[(i + 1) % points.len()])
                        .dot(normal)
                        <= 1e-10
                })
            {
                targets.insert(face.id);
            }
        }
        self.triangulate_bevel_faces(&targets)
    }

    fn triangulate_bevel_faces(
        &mut self,
        targets: &BTreeSet<ComponentId>,
    ) -> Result<BTreeMap<ComponentId, Vec<ComponentId>>> {
        let source = self.clone();
        let mut faces = Vec::new();
        let mut split = BTreeMap::new();
        for face in &source.faces {
            if !targets.contains(&face.id) {
                faces.push(face.clone());
                continue;
            }
            let points = source.positions(face)?;
            let count = points.len();
            let center = self.allocate()?;
            self.vertices.push(Vertex {
                id: center,
                position: (points.iter().sum::<Vec3>() / count as f32).to_array(),
            });
            let mut children = Vec::new();
            for i in 0..count {
                let id = self.allocate()?;
                children.push(id);
                faces.push(Face {
                    id,
                    vertices: vec![face.vertices[i], face.vertices[(i + 1) % count], center],
                    material_slot: face.material_slot,
                });
            }
            split.insert(face.id, children);
            self.uv0.remove(&face.id);
        }
        self.faces = faces;
        for (old, children) in &split {
            for child in children {
                self.inherit_face_uv(&source, source.face(*old)?, *child)?;
            }
        }
        Ok(split)
    }

    /// A cut cap can contain several boundary subdivisions on the same
    /// source plane. Independent f32 intersections can give those nominally
    /// collinear points a tiny negative turn. Validate an explicitly
    /// triangulated view of only those new construction faces; do not move
    /// shared vertices or change the working polygons used by later cuts.
    /// The same subdivision is committed by the final repair above.
    fn validate_bevel_construction(&self, original: &Mesh) -> Result<()> {
        let error = match self.validate_bevel_intermediate() {
            Ok(_) => return Ok(()),
            Err(error) => error,
        };
        let mut targets = BTreeSet::new();
        for face in &self.faces {
            let points = self.positions(face)?;
            let normal = self.normal(face)?;
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                let c = points[(i + 2) % points.len()];
                if (b - a).cross(c - b).dot(normal) >= -1e-10 {
                    continue;
                }
                if points.len() <= 3
                    || original.faces.iter().any(|source| source.id == face.id)
                    || !bevel_roundoff_collinear(a, b, c, normal, original)?
                {
                    return Err(error);
                }
                targets.insert(face.id);
            }
        }
        if targets.is_empty() {
            return Err(error);
        }
        let mut validation = self.clone();
        validation.triangulate_bevel_faces(&targets)?;
        validation.validate_bevel_intermediate()?;
        Ok(())
    }

    fn validate_selected_bevel(&self, width: f32, segments: u32, profile: f32) -> Result<()> {
        if self.validate()?.boundary_edges != 0 || self.faces.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "selected bevel requires a nonempty closed manifold mesh".into(),
            ));
        }
        if !width.is_finite()
            || width <= 1e-6
            || segments != 1
            || !profile.is_finite()
            || (profile - 0.5).abs() > 1e-6
        {
            return Err(EzeeError::InvalidArgument(
                "selected bevel requires finite width > 0.000001, segments=1, and profile=0.5"
                    .into(),
            ));
        }
        Ok(())
    }

    fn bevel_change(
        &self,
        candidate: &Mesh,
        lineage: BTreeMap<ComponentId, Vec<ComponentId>>,
        selected_faces: Vec<ComponentId>,
    ) -> Result<TopologyChange> {
        let old_vertices: BTreeSet<_> = self.vertices.iter().map(|v| v.id).collect();
        let new_vertices: BTreeSet<_> = candidate.vertices.iter().map(|v| v.id).collect();
        let old_faces: BTreeSet<_> = self.faces.iter().map(|f| f.id).collect();
        let new_faces: BTreeSet<_> = candidate.faces.iter().map(|f| f.id).collect();
        let old_edges: BTreeSet<_> = self.edges()?.into_iter().map(|e| e.edge).collect();
        let new_edges: BTreeSet<_> = candidate.edges()?.into_iter().map(|e| e.edge).collect();
        Ok(TopologyChange {
            created_vertices: new_vertices.difference(&old_vertices).copied().collect(),
            removed_vertices: old_vertices.difference(&new_vertices).copied().collect(),
            created_faces: new_faces.difference(&old_faces).copied().collect(),
            removed_faces: old_faces.difference(&new_faces).copied().collect(),
            removed_edges: old_edges.difference(&new_edges).copied().collect(),
            selected_faces,
            face_remap: lineage
                .into_iter()
                .filter(|(old, new)| new.as_slice() != [*old])
                .collect(),
            ..TopologyChange::default()
        })
    }

    /// Clip affected faces only, keeping vertices on the plane and sharing
    /// intersections along every crossed edge. The closed source guarantees
    /// that the resulting boundary must be a single cap loop.
    fn clip_bevel_plane(
        &mut self,
        normal: Vec3,
        plane: f32,
        affected: &BTreeSet<ComponentId>,
        uv_source: &Mesh,
        lineage: &BTreeMap<ComponentId, ComponentId>,
    ) -> Result<(BTreeMap<ComponentId, ComponentId>, ComponentId)> {
        let source = self.clone();
        let epsilon = 1e-6;
        let mut intersections = BTreeMap::new();
        let mut replacements = BTreeMap::new();
        let mut faces = Vec::new();
        for face in &source.faces {
            if !affected.contains(&face.id)
                || face.vertices.iter().all(|id| {
                    normal.dot(Vec3::from(
                        source.vertex(*id).expect("validated vertex").position,
                    )) - plane
                        <= epsilon
                })
            {
                faces.push(face.clone());
                continue;
            }
            let mut corners = Vec::new();
            for index in 0..face.vertices.len() {
                let from = face.vertices[index];
                let to = face.vertices[(index + 1) % face.vertices.len()];
                let p = Vec3::from(source.vertex(from)?.position);
                let q = Vec3::from(source.vertex(to)?.position);
                let dp = normal.dot(p) - plane;
                let dq = normal.dot(q) - plane;
                if dp <= epsilon {
                    push_unique(&mut corners, from);
                }
                if (dp > epsilon) != (dq > epsilon) {
                    let id = if dp.abs() <= epsilon {
                        from
                    } else if dq.abs() <= epsilon {
                        to
                    } else {
                        let crossed = EdgeRef::new(from, to)?;
                        if let Some(id) = intersections.get(&crossed) {
                            *id
                        } else {
                            let id = self.allocate()?;
                            self.vertices.push(Vertex {
                                id,
                                position: p.lerp(q, dp / (dp - dq)).to_array(),
                            });
                            intersections.insert(crossed, id);
                            id
                        }
                    };
                    push_unique(&mut corners, id);
                }
            }
            if corners.len() > 1 && corners.first() == corners.last() {
                corners.pop();
            }
            if corners.len() < 3 {
                return Err(EzeeError::BevelOverlap(
                    "bevel collapsed a face; reduce width".into(),
                ));
            }
            let id = self.allocate()?;
            faces.push(Face {
                id,
                vertices: corners,
                material_slot: face.material_slot,
            });
            replacements.insert(face.id, id);
        }
        if replacements.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "bevel cut has no surviving neighborhood".into(),
            ));
        }
        self.faces = faces;
        for (old, new) in &replacements {
            // Always interpolate original islands from their immutable source
            // face. Repeated interpolation through thin intermediate strips
            // amplifies rounding errors and can incorrectly cross a seam.
            if let Some((original, _)) = lineage.iter().find(|(_, current)| **current == *old) {
                self.inherit_face_uv(uv_source, uv_source.face(*original)?, *new)?;
            } else if !uv_source.uv0.is_empty() {
                self.project_new_face_uv(*new)?;
            }
        }
        let mut links = BTreeMap::new();
        for h in self.half_edges()?.into_iter().filter(|h| h.twin.is_none()) {
            if links.insert(h.to, h.from).is_some() {
                return Err(EzeeError::InvalidArgument(
                    "bevel produced an ambiguous corner fan".into(),
                ));
            }
        }
        let first = *links
            .keys()
            .next()
            .ok_or_else(|| EzeeError::InvalidArgument("bevel did not produce a boundary".into()))?;
        let mut cap = vec![first];
        let mut at = links[&first];
        while at != first {
            if cap.contains(&at) || cap.len() >= links.len() {
                return Err(EzeeError::InvalidArgument(
                    "bevel boundary does not form one closed loop".into(),
                ));
            }
            cap.push(at);
            at = *links
                .get(&at)
                .ok_or_else(|| EzeeError::InvalidArgument("bevel boundary is open".into()))?;
        }
        if cap.len() != links.len() {
            return Err(EzeeError::InvalidArgument(
                "bevel generated multiple corner boundaries".into(),
            ));
        }
        let id = self.allocate()?;
        let material_slot = source
            .faces
            .iter()
            .find(|face| affected.contains(&face.id))
            .and_then(|face| face.material_slot);
        self.faces.push(Face {
            id,
            vertices: cap,
            material_slot,
        });
        if !source.uv0.is_empty() {
            self.project_new_face_uv(id)?;
        }
        self.remove_unused_vertices();
        self.validate_bevel_construction(uv_source)
            .map_err(width_failure)?;
        Ok((replacements, id))
    }

    /// Clip local faces without manufacturing a cap. Both boundary-corner
    /// trims and open-edge strips share intersections by source edge, so a
    /// complete fan stays connected and retains its UV islands.
    fn clip_bevel_surface(
        &mut self,
        normal: Vec3,
        plane: f32,
        affected: &BTreeSet<ComponentId>,
        uv_source: &Mesh,
        lineage: &BTreeMap<ComponentId, ComponentId>,
    ) -> Result<(
        BTreeMap<ComponentId, ComponentId>,
        BTreeMap<EdgeRef, ComponentId>,
    )> {
        let source = self.clone();
        let epsilon = 1e-6;
        let mut intersections = BTreeMap::new();
        let mut replacements = BTreeMap::new();
        let mut faces = Vec::new();
        for face in &source.faces {
            if !affected.contains(&face.id)
                || face.vertices.iter().all(|id| {
                    normal.dot(Vec3::from(
                        source.vertex(*id).expect("validated vertex").position,
                    )) - plane
                        <= epsilon
                })
            {
                faces.push(face.clone());
                continue;
            }
            let mut corners = Vec::new();
            for index in 0..face.vertices.len() {
                let from = face.vertices[index];
                let to = face.vertices[(index + 1) % face.vertices.len()];
                let p = Vec3::from(source.vertex(from)?.position);
                let q = Vec3::from(source.vertex(to)?.position);
                let dp = normal.dot(p) - plane;
                let dq = normal.dot(q) - plane;
                if dp <= epsilon {
                    push_unique(&mut corners, from);
                }
                if (dp > epsilon) != (dq > epsilon) {
                    let crossed = EdgeRef::new(from, to)?;
                    let id = if dp.abs() <= epsilon {
                        from
                    } else if dq.abs() <= epsilon {
                        to
                    } else if let Some(id) = intersections.get(&crossed) {
                        *id
                    } else {
                        let id = self.allocate()?;
                        self.vertices.push(Vertex {
                            id,
                            position: p.lerp(q, dp / (dp - dq)).to_array(),
                        });
                        id
                    };
                    intersections.insert(crossed, id);
                    push_unique(&mut corners, id);
                }
            }
            if corners.len() > 1 && corners.first() == corners.last() {
                corners.pop();
            }
            if corners.len() < 3 {
                return Err(EzeeError::BevelOverlap(
                    "bevel collapsed a face; reduce width".into(),
                ));
            }
            let id = self.allocate()?;
            faces.push(Face {
                id,
                vertices: corners,
                material_slot: face.material_slot,
            });
            replacements.insert(face.id, id);
        }
        if replacements.is_empty() {
            return Err(EzeeError::BevelOverlap(
                "bevel cut has no surviving neighborhood".into(),
            ));
        }
        self.faces = faces;
        for (old, new) in &replacements {
            self.corner_normals.remove(old);
            if let Some((original, _)) = lineage.iter().find(|(_, current)| **current == *old) {
                self.inherit_face_uv(uv_source, uv_source.face(*original)?, *new)?;
            } else if !uv_source.uv0.is_empty() {
                self.project_new_face_uv(*new)?;
            }
        }
        Ok((replacements, intersections))
    }

    /// Only edges produced on this cut plane belong to its cap. Open chain
    /// endpoints are paired through discarded pieces of the *previous*
    /// boundary, then joined by a new strip-end border. Existing holes and
    /// disconnected border loops never enter the cap contour.
    fn clip_open_bevel_plane(
        &mut self,
        normal: Vec3,
        plane: f32,
        affected: &BTreeSet<ComponentId>,
        uv_source: &Mesh,
        lineage: &BTreeMap<ComponentId, ComponentId>,
    ) -> Result<(BTreeMap<ComponentId, ComponentId>, ComponentId)> {
        let source = self.clone();
        let epsilon = 1e-6;
        let source_boundary: Vec<_> = source
            .half_edges()?
            .into_iter()
            .filter(|h| h.twin.is_none())
            .collect();
        let boundary_edges: BTreeSet<_> = source_boundary
            .iter()
            .map(|h| EdgeRef::new(h.from, h.to))
            .collect::<Result<_>>()?;
        let (replacements, intersections) =
            self.clip_bevel_surface(normal, plane, affected, uv_source, lineage)?;
        let changed: BTreeSet<_> = replacements.values().copied().collect();
        let mut links = BTreeMap::new();
        let mut incoming = BTreeSet::new();
        let mut cut_vertices = BTreeSet::new();
        for h in self.half_edges()?.into_iter().filter(|h| h.twin.is_none()) {
            if !changed.contains(&h.face) || boundary_edges.contains(&EdgeRef::new(h.from, h.to)?) {
                continue;
            }
            let p = Vec3::from(self.vertex(h.from)?.position);
            let q = Vec3::from(self.vertex(h.to)?.position);
            if (normal.dot(p) - plane).abs() > epsilon * 4.0
                || (normal.dot(q) - plane).abs() > epsilon * 4.0
            {
                continue;
            }
            if links.insert(h.to, h.from).is_some() || !incoming.insert(h.from) {
                return Err(EzeeError::BevelOverlap(
                    "open bevel produced an ambiguous cut contour".into(),
                ));
            }
            cut_vertices.extend([h.from, h.to]);
        }
        if cut_vertices.len() < 3 {
            return Err(EzeeError::BevelOverlap(
                "open bevel did not produce a complete cut contour".into(),
            ));
        }
        let mut discarded_border = BTreeMap::<ComponentId, BTreeSet<ComponentId>>::new();
        for h in source_boundary
            .iter()
            .filter(|h| affected.contains(&h.face))
        {
            let p = Vec3::from(source.vertex(h.from)?.position);
            let q = Vec3::from(source.vertex(h.to)?.position);
            let dp = normal.dot(p) - plane;
            let dq = normal.dot(q) - plane;
            let connection = if dp > epsilon && dq > epsilon {
                Some((h.from, h.to))
            } else if (dp > epsilon) != (dq > epsilon) {
                let id = if dp.abs() <= epsilon {
                    h.from
                } else if dq.abs() <= epsilon {
                    h.to
                } else {
                    *intersections
                        .get(&EdgeRef::new(h.from, h.to)?)
                        .ok_or_else(|| {
                            EzeeError::BevelOverlap(
                                "open bevel lost a boundary intersection".into(),
                            )
                        })?
                };
                Some((id, if dp > epsilon { h.from } else { h.to }))
            } else {
                None
            };
            if let Some((a, b)) = connection {
                discarded_border.entry(a).or_default().insert(b);
                discarded_border.entry(b).or_default().insert(a);
            }
        }
        let ends: Vec<_> = cut_vertices
            .iter()
            .filter(|id| !links.contains_key(id))
            .copied()
            .collect();
        let starts: BTreeSet<_> = cut_vertices.difference(&incoming).copied().collect();
        let mut paired = BTreeSet::new();
        for end in ends {
            let mut visited = BTreeSet::new();
            let mut pending = vec![end];
            while let Some(id) = pending.pop() {
                if !visited.insert(id) {
                    continue;
                }
                if let Some(neighbors) = discarded_border.get(&id) {
                    pending.extend(neighbors.iter().copied());
                }
            }
            let candidates: Vec<_> = visited.intersection(&starts).copied().collect();
            if candidates.len() != 1 || !paired.insert(candidates[0]) {
                return Err(EzeeError::BevelOverlap(
                    "open bevel boundary paths cannot pair the strip endpoints".into(),
                ));
            }
            links.insert(end, candidates[0]);
        }
        if paired.len() != starts.len() {
            return Err(EzeeError::BevelOverlap(
                "open bevel cut contour has unmatched endpoints".into(),
            ));
        }
        let first = *cut_vertices.first().expect("nonempty cut contour");
        let mut cap = vec![first];
        let mut at = *links.get(&first).ok_or_else(|| {
            EzeeError::BevelOverlap("open bevel cut contour is incomplete".into())
        })?;
        while at != first {
            if cap.contains(&at) || cap.len() >= cut_vertices.len() {
                return Err(EzeeError::BevelOverlap(
                    "open bevel cut contour is not one simple loop".into(),
                ));
            }
            cap.push(at);
            at = *links.get(&at).ok_or_else(|| {
                EzeeError::BevelOverlap("open bevel cut contour is incomplete".into())
            })?;
        }
        if cap.len() != cut_vertices.len() {
            return Err(EzeeError::BevelOverlap(
                "open bevel generated multiple cut contours".into(),
            ));
        }
        let id = self.allocate()?;
        let material_slot = source
            .faces
            .iter()
            .find(|face| affected.contains(&face.id))
            .and_then(|face| face.material_slot);
        self.faces.push(Face {
            id,
            vertices: cap,
            material_slot,
        });
        if !source.uv0.is_empty() {
            self.project_new_face_uv(id)?;
        }
        self.remove_unused_vertices();
        self.validate_bevel_intermediate().map_err(width_failure)?;
        Ok((replacements, id))
    }
}

fn shares_endpoint(a: EdgeRef, b: EdgeRef) -> bool {
    a.from == b.from || a.from == b.to || a.to == b.from || a.to == b.to
}

fn push_unique(ids: &mut Vec<ComponentId>, id: ComponentId) {
    if ids.last() != Some(&id) {
        ids.push(id);
    }
}
