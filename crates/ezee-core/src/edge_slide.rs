//! Move existing source edge loops along adjacent quad rails without changing IDs.
use crate::{ComponentId, EdgeRef, EzeeError, Mesh, Object, Result, ShapeKeyVertex};
use glam::{DVec3, Vec3};
use std::collections::{BTreeMap, BTreeSet};

type SlideResult = (Vec<ComponentId>, Vec<ComponentId>, [f32; 3]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rails {
    negative: ComponentId,
    positive: ComponentId,
}

struct SlidePlan {
    rails: BTreeMap<ComponentId, Rails>,
    faces: Vec<ComponentId>,
    center: [f32; 3],
}

fn invalid(message: &str) -> EzeeError {
    EzeeError::InvalidArgument(message.into())
}

impl SlidePlan {
    fn new(mesh: &Mesh, edges: &[EdgeRef], factor: f32) -> Result<Self> {
        mesh.validate_renderable()?;
        if !factor.is_finite() || !(-0.99..=0.99).contains(&factor) {
            return Err(invalid(
                "edge slide factor must be finite and in [-0.99, 0.99]",
            ));
        }
        if edges.is_empty() {
            return Err(invalid(
                "edge slide requires an explicit edge loop or boundary-ended chain",
            ));
        }
        let half_edges = mesh.half_edges()?;
        let mut directed = BTreeMap::new();
        let mut neighbors: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        let face_sizes: BTreeMap<_, _> = mesh
            .faces
            .iter()
            .map(|face| (face.id, face.vertices.len()))
            .collect();
        let boundary_vertices: BTreeSet<_> = half_edges
            .iter()
            .filter(|half| half.twin.is_none())
            .flat_map(|half| [half.from, half.to])
            .collect();
        for (index, half) in half_edges.iter().enumerate() {
            directed.insert((half.from, half.to), index);
            neighbors.entry(half.from).or_default().insert(half.to);
            neighbors.entry(half.to).or_default().insert(half.from);
        }
        let mut selected = BTreeSet::new();
        let mut adjacency: BTreeMap<ComponentId, BTreeSet<ComponentId>> = BTreeMap::new();
        for edge in edges {
            let edge = EdgeRef::new(edge.from, edge.to)?;
            if !selected.insert(edge) {
                return Err(invalid("edge slide targets must be unique source edges"));
            }
            if !directed.contains_key(&(edge.from, edge.to))
                && !directed.contains_key(&(edge.to, edge.from))
            {
                return Err(EzeeError::EdgeNotFound {
                    from: edge.from.0,
                    to: edge.to.0,
                });
            }
            adjacency.entry(edge.from).or_default().insert(edge.to);
            adjacency.entry(edge.to).or_default().insert(edge.from);
        }
        for (vertex, selected_neighbors) in &adjacency {
            if selected_neighbors.len() > 2 {
                return Err(invalid(
                    "edge slide selection branches; choose separate complete loops",
                ));
            }
            if selected_neighbors.len() == 1 && !boundary_vertices.contains(vertex) {
                return Err(invalid("open edge slide chains must end at mesh boundaries; complete the interior loop"));
            }
            let unselected = neighbors[vertex].difference(selected_neighbors).count();
            if unselected != 2 {
                return Err(invalid("edge slide needs two unselected rails per vertex; complete the loop or end the chain at a mesh boundary"));
            }
        }

        let mut remaining: BTreeSet<_> = adjacency.keys().copied().collect();
        let mut component_of = BTreeMap::new();
        let mut component_count = 0usize;
        let mut rails = BTreeMap::new();
        let mut affected = BTreeSet::new();
        while let Some(first) = remaining.first().copied() {
            let mut component = BTreeSet::new();
            let mut pending = vec![first];
            while let Some(vertex) = pending.pop() {
                if component.insert(vertex) {
                    pending.extend(adjacency[&vertex].iter().copied());
                }
            }
            let endpoints: Vec<_> = component
                .iter()
                .copied()
                .filter(|vertex| adjacency[vertex].len() == 1)
                .collect();
            if !endpoints.is_empty() && endpoints.len() != 2 {
                return Err(invalid("edge slide requires a simple loop or open chain"));
            }
            let start = endpoints.first().copied().unwrap_or(first);
            let mut previous = None;
            let mut current = start;
            let mut visited_edges = BTreeSet::new();
            loop {
                let next = adjacency[&current].iter().copied().find(|next| {
                    Some(*next) != previous
                        && !visited_edges
                            .contains(&EdgeRef::new(current, *next).expect("distinct neighbors"))
                });
                let Some(next) = next else { break };
                let edge = EdgeRef::new(current, next)?;
                visited_edges.insert(edge);
                let left = directed.get(&(current, next)).copied();
                let right = directed.get(&(next, current)).copied();
                let (Some(left), Some(right)) = (left, right) else {
                    return Err(invalid(
                        "edge slide needs quad faces on both sides of every selected edge",
                    ));
                };
                let a = &half_edges[left];
                let b = &half_edges[right];
                if face_sizes[&a.face] != 4 || face_sizes[&b.face] != 4 {
                    return Err(invalid(
                        "edge slide requires adjacent quads on both sides of the selection",
                    ));
                }
                affected.extend([a.face, b.face]);
                let at_current = Rails {
                    positive: half_edges[a.previous].from,
                    negative: half_edges[b.next].to,
                };
                let at_next = Rails {
                    positive: half_edges[a.next].to,
                    negative: half_edges[b.previous].from,
                };
                for (vertex, value) in [(current, at_current), (next, at_next)] {
                    if value.positive == value.negative {
                        return Err(invalid("edge slide needs distinct rails on each side"));
                    }
                    if let Some(old) = rails.insert(vertex, value) {
                        if old != value {
                            return Err(invalid(
                                "edge slide has conflicting or twisted quad rails",
                            ));
                        }
                    }
                }
                previous = Some(current);
                current = next;
                if current == start {
                    break;
                }
            }
            let expected = if endpoints.is_empty() {
                component.len()
            } else {
                component.len() - 1
            };
            if visited_edges.len() != expected {
                return Err(invalid(
                    "edge slide could not traverse the complete selected loop",
                ));
            }
            for vertex in component {
                component_of.insert(vertex, component_count);
                remaining.remove(&vertex);
            }
            component_count += 1;
        }

        // Neighboring selected loops may share a rail.  Their local path
        // orientations are independent, so solve the component flips from
        // reciprocal cross-loop rail links before applying the edit.
        let mut constraints: BTreeMap<usize, BTreeMap<usize, bool>> = BTreeMap::new();
        for (vertex, value) in &rails {
            let component = component_of[vertex];
            for (target, side) in [(value.positive, 1i8), (value.negative, -1i8)] {
                let Some(&target_component) = component_of.get(&target) else {
                    continue;
                };
                if target_component == component {
                    return Err(invalid("edge slide rails intersect the same selected loop"));
                }
                let reciprocal = rails.get(&target).and_then(|target_rails| {
                    if target_rails.positive == *vertex {
                        Some(1i8)
                    } else if target_rails.negative == *vertex {
                        Some(-1i8)
                    } else {
                        None
                    }
                });
                let Some(target_side) = reciprocal else {
                    return Err(invalid(
                        "edge slide neighboring loops have non-reciprocal rails",
                    ));
                };
                // flipB = -sA * sB * flipA.  Store whether that means a
                // boolean flip between the two component orientations.
                let flips = -side * target_side == -1;
                let entry = constraints
                    .entry(component)
                    .or_default()
                    .entry(target_component)
                    .or_insert(flips);
                if *entry != flips {
                    return Err(invalid(
                        "edge slide neighboring loops have conflicting rail orientations",
                    ));
                }
            }
        }
        let mut flips = BTreeMap::new();
        for component in 0..component_count {
            if flips.contains_key(&component) {
                continue;
            }
            flips.insert(component, false);
            let mut pending = vec![component];
            while let Some(current) = pending.pop() {
                let current_flip = flips[&current];
                let neighbors = constraints.get(&current).cloned().unwrap_or_default();
                for (neighbor, relation) in neighbors {
                    let expected = current_flip ^ relation;
                    if let Some(previous) = flips.get(&neighbor) {
                        if *previous != expected {
                            return Err(invalid(
                                "edge slide neighboring loops have conflicting rail orientations",
                            ));
                        }
                    } else {
                        flips.insert(neighbor, expected);
                        pending.push(neighbor);
                    }
                }
            }
        }
        for (vertex, value) in &mut rails {
            if flips[&component_of[vertex]] {
                std::mem::swap(&mut value.negative, &mut value.positive);
            }
        }
        let center = mesh
            .vertices
            .iter()
            .filter(|vertex| rails.contains_key(&vertex.id))
            .fold(DVec3::ZERO, |sum, vertex| {
                sum + Vec3::from(vertex.position).as_dvec3()
            })
            / rails.len() as f64;
        // Include any other incident face, so the result reports all changed geometry.
        affected.extend(
            mesh.faces
                .iter()
                .filter(|face| face.vertices.iter().any(|id| rails.contains_key(id)))
                .map(|face| face.id),
        );
        Ok(Self {
            rails,
            faces: affected.into_iter().collect(),
            center: center.as_vec3().to_array(),
        })
    }

    fn positions(
        &self,
        source: &BTreeMap<ComponentId, [f32; 3]>,
        factor: f32,
    ) -> Result<BTreeMap<ComponentId, [f32; 3]>> {
        self.rails
            .iter()
            .map(|(vertex, rails)| {
                let rail = if factor < 0.0 {
                    rails.negative
                } else {
                    rails.positive
                };
                let position =
                    Vec3::from(source[vertex]).lerp(Vec3::from(source[&rail]), factor.abs());
                if !position.is_finite() {
                    return Err(invalid("edge slide produced a non-finite position"));
                }
                Ok((*vertex, position.to_array()))
            })
            .collect()
    }

    fn apply(&self, mesh: &mut Mesh, factor: f32) -> Result<()> {
        if factor == 0.0 {
            return Ok(());
        }
        let source = mesh.vertices.iter().map(|v| (v.id, v.position)).collect();
        let positions = self.positions(&source, factor)?;
        for vertex in &mut mesh.vertices {
            if let Some(position) = positions.get(&vertex.id) {
                vertex.position = *position;
            }
        }
        mesh.clear_corner_normals();
        mesh.validate_renderable()?;
        Ok(())
    }

    fn result(&self) -> SlideResult {
        (
            self.rails.keys().copied().collect(),
            self.faces.clone(),
            self.center,
        )
    }
}

impl Mesh {
    /// Slide explicit existing loops by a fraction of the adjacent rail length.
    /// Direction follows a deterministic path orientation, independent of input order.
    /// IDs, UV coordinates and material assignments remain attached to their corners.
    pub fn slide_edges(&mut self, edges: &[EdgeRef], factor: f32) -> Result<SlideResult> {
        let plan = SlidePlan::new(self, edges, factor)?;
        let mut candidate = self.clone();
        plan.apply(&mut candidate, factor)?;
        *self = candidate;
        Ok(plan.result())
    }
}

impl Object {
    /// Propagate the same rail interpolation to every full-strength shape cage.
    /// Sparse target lists expand only where an authored vertex or rail contributes.
    pub fn slide_edges(&mut self, edges: &[EdgeRef], factor: f32) -> Result<SlideResult> {
        let plan = SlidePlan::new(&self.mesh, edges, factor)?;
        let mut mesh = self.mesh.clone();
        plan.apply(&mut mesh, factor)?;
        let mut keys = self.shape_keys.clone();
        if factor != 0.0 {
            for key in &mut keys {
                let authored: BTreeSet<_> = key.vertices.iter().map(|v| v.vertex_id).collect();
                let mut cage = self.shape_key_cage_mesh(key.id)?;
                plan.apply(&mut cage, factor)?;
                let mut targets: BTreeMap<_, _> = key
                    .vertices
                    .iter()
                    .map(|v| (v.vertex_id, v.position))
                    .collect();
                for (vertex, rails) in &plan.rails {
                    let rail = if factor < 0.0 {
                        rails.negative
                    } else {
                        rails.positive
                    };
                    if authored.contains(vertex) || authored.contains(&rail) {
                        targets.insert(*vertex, cage.vertex(*vertex)?.position);
                    }
                }
                key.vertices = targets
                    .into_iter()
                    .map(|(vertex_id, position)| ShapeKeyVertex {
                        vertex_id,
                        position,
                    })
                    .collect();
            }
        }
        self.mesh = mesh;
        self.shape_keys = keys;
        Ok(plan.result())
    }
}
