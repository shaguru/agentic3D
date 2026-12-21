//! Deterministic selection on source topology, independent of viewport state.
use crate::{ComponentId, ComponentTargets, EdgeRef, EzeeError, Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComponentSelectionMode {
    Vertex,
    Edge,
    Face,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionOperation {
    All,
    None,
    Invert,
    Grow,
    Shrink,
    Linked,
    Boundary,
    Loop,
    Ring,
}

/// How an object-mode selection gesture combines its explicit object IDs with
/// the current object selection. IDs are persisted in ascending order while
/// the active object remains a separate deterministic focus.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ObjectSelectionOperation {
    #[default]
    Replace,
    Add,
    Subtract,
}

type Graph<T> = BTreeMap<T, BTreeSet<T>>;

fn connect<T: Copy + Ord>(graph: &mut Graph<T>, a: T, b: T) {
    graph.entry(a).or_default().insert(b);
    graph.entry(b).or_default().insert(a);
}

fn flood<T: Copy + Ord>(seeds: &BTreeSet<T>, graph: &Graph<T>) -> BTreeSet<T> {
    let mut result = seeds.clone();
    let mut pending: VecDeque<_> = seeds.iter().copied().collect();
    while let Some(current) = pending.pop_front() {
        for next in graph.get(&current).into_iter().flatten() {
            if result.insert(*next) {
                pending.push_back(*next);
            }
        }
    }
    result
}

fn modify<T: Copy + Ord>(
    universe: BTreeSet<T>,
    seeds: BTreeSet<T>,
    graph: Graph<T>,
    operation: SelectionOperation,
) -> BTreeSet<T> {
    match operation {
        SelectionOperation::All => universe,
        SelectionOperation::None => BTreeSet::new(),
        SelectionOperation::Invert => universe.difference(&seeds).copied().collect(),
        SelectionOperation::Grow => seeds
            .iter()
            .copied()
            .chain(
                seeds
                    .iter()
                    .flat_map(|s| graph.get(s).into_iter().flatten().copied()),
            )
            .collect(),
        SelectionOperation::Shrink => seeds
            .iter()
            .filter(|s| {
                graph
                    .get(s)
                    .into_iter()
                    .flatten()
                    .all(|n| seeds.contains(n))
            })
            .copied()
            .collect(),
        SelectionOperation::Linked
        | SelectionOperation::Boundary
        | SelectionOperation::Loop
        | SelectionOperation::Ring => flood(&seeds, &graph),
    }
}

fn unique<T: Copy + Ord>(values: &[T]) -> Result<BTreeSet<T>> {
    let set: BTreeSet<_> = values.iter().copied().collect();
    if set.len() != values.len() {
        return Err(EzeeError::InvalidArgument(
            "selection seeds must be unique".into(),
        ));
    }
    Ok(set)
}

impl Mesh {
    /// Results are sorted stable source IDs. Geometry and allocation state are
    /// unchanged. Empty seeds are meaningful for All/None/Invert and Boundary.
    pub fn modified_selection(
        &self,
        mode: ComponentSelectionMode,
        operation: SelectionOperation,
        seeds: &ComponentTargets,
    ) -> Result<ComponentTargets> {
        use ComponentSelectionMode as Mode;
        use SelectionOperation as Op;
        if (mode != Mode::Vertex && !seeds.vertices.is_empty())
            || (mode != Mode::Edge && !seeds.edges.is_empty())
            || (mode != Mode::Face && !seeds.faces.is_empty())
        {
            return Err(EzeeError::InvalidArgument(
                "selection seeds must match the requested component mode".into(),
            ));
        }
        if mode != Mode::Edge && matches!(operation, Op::Boundary | Op::Loop | Op::Ring) {
            return Err(EzeeError::InvalidArgument(
                "boundary, loop and ring selection require edge mode".into(),
            ));
        }
        let edges = self.edges()?;
        let mut result = ComponentTargets::default();
        match mode {
            Mode::Vertex => {
                let universe: BTreeSet<_> = self.vertices.iter().map(|v| v.id).collect();
                let selected = unique(&seeds.vertices)?;
                for id in &selected {
                    self.vertex(*id)?;
                }
                let mut graph = Graph::new();
                for e in &edges {
                    connect(&mut graph, e.edge.from, e.edge.to);
                }
                result.vertices = modify(universe, selected, graph, operation)
                    .into_iter()
                    .collect();
            }
            Mode::Face => {
                let universe = self.faces.iter().map(|f| f.id).collect();
                let selected = unique(&seeds.faces)?;
                for id in &selected {
                    self.face(*id)?;
                }
                let mut graph = Graph::new();
                for e in &edges {
                    if let [a, b] = e.faces.as_slice() {
                        connect(&mut graph, *a, *b);
                    }
                }
                result.faces = modify(universe, selected, graph, operation)
                    .into_iter()
                    .collect();
            }
            Mode::Edge => {
                let universe: BTreeSet<_> = edges.iter().map(|e| e.edge).collect();
                let canonical = seeds
                    .edges
                    .iter()
                    .map(|e| EdgeRef::new(e.from, e.to))
                    .collect::<Result<Vec<_>>>()?;
                let mut selected = unique(&canonical)?;
                for edge in &selected {
                    if !universe.contains(edge) {
                        return Err(EzeeError::EdgeNotFound {
                            from: edge.from.0,
                            to: edge.to.0,
                        });
                    }
                }
                let mut graph = Graph::new();
                let mut at_vertex: BTreeMap<ComponentId, Vec<EdgeRef>> = BTreeMap::new();
                let incident: BTreeMap<_, _> = edges.iter().map(|e| (e.edge, &e.faces)).collect();
                let boundary: BTreeSet<_> = edges
                    .iter()
                    .filter(|e| e.faces.len() == 1)
                    .map(|e| e.edge)
                    .collect();
                if operation == Op::Boundary {
                    if selected.is_empty() {
                        selected = boundary.clone();
                    }
                    if !selected.is_subset(&boundary) {
                        return Err(EzeeError::InvalidArgument(
                            "boundary seeds must be open boundary edges".into(),
                        ));
                    }
                }
                if operation == Op::Ring {
                    // Opposite edges across quads; n-gons terminate the ring.
                    for face in self.faces.iter().filter(|f| f.vertices.len() == 4) {
                        let es = (0..4)
                            .map(|i| EdgeRef::new(face.vertices[i], face.vertices[(i + 1) % 4]))
                            .collect::<Result<Vec<_>>>()?;
                        connect(&mut graph, es[0], es[2]);
                        connect(&mut graph, es[1], es[3]);
                    }
                } else {
                    for e in &edges {
                        if operation != Op::Boundary || boundary.contains(&e.edge) {
                            at_vertex.entry(e.edge.from).or_default().push(e.edge);
                            at_vertex.entry(e.edge.to).or_default().push(e.edge);
                        }
                    }
                    for neighbors in at_vertex.values() {
                        for (i, a) in neighbors.iter().enumerate() {
                            for b in &neighbors[i + 1..] {
                                let continuous = if operation == Op::Loop {
                                    if boundary.contains(a) && boundary.contains(b) {
                                        neighbors.iter().filter(|e| boundary.contains(e)).count()
                                            == 2
                                    } else {
                                        // Stop at boundaries and extraordinary poles; never guess.
                                        neighbors.len() == 4
                                            && neighbors.iter().all(|e| !boundary.contains(e))
                                            && incident[a].iter().all(|f| !incident[b].contains(f))
                                    }
                                } else {
                                    true
                                };
                                if continuous {
                                    connect(&mut graph, *a, *b);
                                }
                            }
                        }
                    }
                }
                result.edges = modify(universe, selected, graph, operation)
                    .into_iter()
                    .collect();
            }
        }
        Ok(result)
    }
}
