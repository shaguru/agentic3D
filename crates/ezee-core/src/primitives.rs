use crate::{ComponentId, EzeeError, Face, Mesh, Result, Vertex};
use std::collections::BTreeMap;

impl Mesh {
    fn primitive_from_parts(
        name: impl Into<String>,
        vertices: Vec<Vertex>,
        faces: Vec<Face>,
        uv0: BTreeMap<ComponentId, Vec<[f32; 2]>>,
    ) -> Result<Self> {
        // All constructors allocate vertices first, followed by faces. Counts
        // are bounded before allocation, so this addition cannot overflow.
        let next_component_id = (vertices.len() + faces.len() + 1) as u64;
        let mesh = Self {
            name: name.into(),
            vertices,
            faces,
            uv0,
            uv0_seams: Default::default(),
            uv_sets: BTreeMap::new(),
            corner_normals: BTreeMap::new(),
            next_component_id,
        };
        mesh.validate()?;
        Ok(mesh)
    }

    /// Build a centered XY plane with +Z winding and a deterministic UV0 set.
    /// Segments are useful for agents that want a modeling-ready grid rather
    /// than a single quad; IDs are allocated row-major, then faces in order.
    pub fn plane(
        name: impl Into<String>,
        width: f32,
        length: f32,
        segments_x: u32,
        segments_y: u32,
    ) -> Result<Self> {
        if !width.is_finite() || width <= 1.0e-6 || !length.is_finite() || length <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "plane width and length must be finite and positive".into(),
            ));
        }
        if !(1..=64).contains(&segments_x) || !(1..=64).contains(&segments_y) {
            return Err(EzeeError::InvalidArgument(
                "plane segments must be in [1,64]".into(),
            ));
        }
        let nx = segments_x as usize;
        let ny = segments_y as usize;
        let mut vertices = Vec::with_capacity((nx + 1) * (ny + 1));
        for y in 0..=ny {
            let v = y as f32 / ny as f32;
            let py = (v - 0.5) * length;
            for x in 0..=nx {
                let u = x as f32 / nx as f32;
                vertices.push(Vertex {
                    id: ComponentId((y * (nx + 1) + x + 1) as u64),
                    position: [(u - 0.5) * width, py, 0.0],
                });
            }
        }
        let mut faces = Vec::with_capacity(nx * ny);
        let mut uv0 = BTreeMap::new();
        let vertex_row = nx + 1;
        for y in 0..ny {
            for x in 0..nx {
                let a = (y * vertex_row + x + 1) as u64;
                let b = a + 1;
                let d = ((y + 1) * vertex_row + x + 1) as u64;
                let c = d + 1;
                let id = ComponentId((vertices.len() + faces.len() + 1) as u64);
                faces.push(Face {
                    id,
                    vertices: vec![
                        ComponentId(a),
                        ComponentId(b),
                        ComponentId(c),
                        ComponentId(d),
                    ],
                    material_slot: None,
                });
                uv0.insert(
                    id,
                    vec![
                        [x as f32 / nx as f32, y as f32 / ny as f32],
                        [(x + 1) as f32 / nx as f32, y as f32 / ny as f32],
                        [(x + 1) as f32 / nx as f32, (y + 1) as f32 / ny as f32],
                        [x as f32 / nx as f32, (y + 1) as f32 / ny as f32],
                    ],
                );
            }
        }
        Self::primitive_from_parts(name, vertices, faces, uv0)
    }

    /// Build a centered, Z-up cylinder. Side quads and optional planar caps
    /// use outward winding and deterministic UV0 coordinates.
    pub fn cylinder(
        name: impl Into<String>,
        radius: f32,
        depth: f32,
        segments: u32,
        height_segments: u32,
        capped: bool,
    ) -> Result<Self> {
        if !radius.is_finite() || radius <= 1.0e-6 || !depth.is_finite() || depth <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "cylinder radius and depth must be finite and positive".into(),
            ));
        }
        if !(3..=128).contains(&segments) || !(1..=64).contains(&height_segments) {
            return Err(EzeeError::InvalidArgument(
                "cylinder segments must be in [3,128] and height_segments in [1,64]".into(),
            ));
        }
        let ns = segments as usize;
        let nh = height_segments as usize;
        let mut vertices = Vec::with_capacity((nh + 1) * ns);
        for y in 0..=nh {
            let z = -depth * 0.5 + depth * y as f32 / nh as f32;
            for i in 0..ns {
                let theta = std::f32::consts::TAU * i as f32 / ns as f32;
                vertices.push(Vertex {
                    id: ComponentId((y * ns + i + 1) as u64),
                    position: [radius * theta.cos(), radius * theta.sin(), z],
                });
            }
        }
        let mut faces = Vec::new();
        let mut uv0 = BTreeMap::new();
        let side_face_count = ns * nh;
        for y in 0..nh {
            let z0 = y as f32 / nh as f32;
            let z1 = (y + 1) as f32 / nh as f32;
            for i in 0..ns {
                let j = (i + 1) % ns;
                let a = ComponentId((y * ns + i + 1) as u64);
                let b = ComponentId((y * ns + j + 1) as u64);
                let c = ComponentId(((y + 1) * ns + j + 1) as u64);
                let d = ComponentId(((y + 1) * ns + i + 1) as u64);
                let id = ComponentId(((nh + 1) * ns + faces.len() + 1) as u64);
                faces.push(Face {
                    id,
                    vertices: vec![a, b, c, d],
                    material_slot: None,
                });
                let u0 = i as f32 / ns as f32;
                let u1 = (i + 1) as f32 / ns as f32;
                uv0.insert(id, vec![[u0, z0], [u1, z0], [u1, z1], [u0, z1]]);
            }
        }
        if capped {
            let bottom_face = ComponentId(((nh + 1) * ns + faces.len() + 1) as u64);
            let bottom_vertices = (0..ns)
                .rev()
                .map(|i| ComponentId(i as u64 + 1))
                .collect::<Vec<_>>();
            faces.push(Face {
                id: bottom_face,
                vertices: bottom_vertices,
                material_slot: None,
            });
            uv0.insert(
                bottom_face,
                (0..ns)
                    .rev()
                    .map(|i| {
                        let theta = std::f32::consts::TAU * i as f32 / ns as f32;
                        [0.5 + 0.5 * theta.cos(), 0.5 + 0.5 * theta.sin()]
                    })
                    .collect(),
            );
            let top_face = ComponentId(((nh + 1) * ns + faces.len() + 1) as u64);
            let top_vertices = (0..ns)
                .map(|i| ComponentId((nh * ns + i + 1) as u64))
                .collect::<Vec<_>>();
            faces.push(Face {
                id: top_face,
                vertices: top_vertices,
                material_slot: None,
            });
            uv0.insert(
                top_face,
                (0..ns)
                    .map(|i| {
                        let theta = std::f32::consts::TAU * i as f32 / ns as f32;
                        [0.5 + 0.5 * theta.cos(), 0.5 + 0.5 * theta.sin()]
                    })
                    .collect(),
            );
        }
        debug_assert_eq!(faces.len(), side_face_count + if capped { 2 } else { 0 });
        Self::primitive_from_parts(name, vertices, faces, uv0)
    }

    /// Build a UV sphere with shared latitude rings and single pole vertices.
    /// Pole triangles intentionally keep a single corner at the pole so the
    /// editable topology remains manifold and every face has positive area.
    pub fn uv_sphere(
        name: impl Into<String>,
        radius: f32,
        segments: u32,
        rings: u32,
    ) -> Result<Self> {
        if !radius.is_finite() || radius <= 1.0e-6 {
            return Err(EzeeError::InvalidArgument(
                "sphere radius must be finite and positive".into(),
            ));
        }
        if !(3..=128).contains(&segments) || !(2..=64).contains(&rings) {
            return Err(EzeeError::InvalidArgument(
                "sphere segments must be in [3,128] and rings in [2,64]".into(),
            ));
        }
        let ns = segments as usize;
        let nr = rings as usize;
        let mut vertices = Vec::with_capacity(2 + (nr - 1) * ns);
        vertices.push(Vertex {
            id: ComponentId(1),
            position: [0.0, 0.0, radius],
        });
        for lat in 1..nr {
            let phi = std::f32::consts::PI * lat as f32 / nr as f32;
            let z = radius * phi.cos();
            let r = radius * phi.sin();
            for i in 0..ns {
                let theta = std::f32::consts::TAU * i as f32 / ns as f32;
                vertices.push(Vertex {
                    id: ComponentId((1 + (lat - 1) * ns + i + 1) as u64),
                    position: [r * theta.cos(), r * theta.sin(), z],
                });
            }
        }
        let south_id = ComponentId((vertices.len() + 1) as u64);
        vertices.push(Vertex {
            id: south_id,
            position: [0.0, 0.0, -radius],
        });
        let ring_id = |lat: usize, i: usize| -> ComponentId {
            ComponentId((1 + (lat - 1) * ns + i % ns + 1) as u64)
        };
        let mut faces = Vec::with_capacity(2 * ns + (nr - 2) * ns);
        let mut uv0 = BTreeMap::new();
        let vertex_count = vertices.len();
        let mut add_face = |corners: Vec<ComponentId>, uvs: Vec<[f32; 2]>| {
            let id = ComponentId((vertex_count + faces.len() + 1) as u64);
            faces.push(Face {
                id,
                vertices: corners,
                material_slot: None,
            });
            uv0.insert(id, uvs);
        };
        for i in 0..ns {
            let j = (i + 1) % ns;
            let u0 = i as f32 / ns as f32;
            let u1 = (i + 1) as f32 / ns as f32;
            add_face(
                vec![ComponentId(1), ring_id(1, i), ring_id(1, j)],
                vec![
                    [(u0 + u1) * 0.5, 1.0],
                    [u0, 1.0 - 1.0 / nr as f32],
                    [u1, 1.0 - 1.0 / nr as f32],
                ],
            );
        }
        for lat in 1..nr - 1 {
            let v0 = 1.0 - lat as f32 / nr as f32;
            let v1 = 1.0 - (lat + 1) as f32 / nr as f32;
            for i in 0..ns {
                let j = (i + 1) % ns;
                let u0 = i as f32 / ns as f32;
                let u1 = (i + 1) as f32 / ns as f32;
                add_face(
                    vec![
                        ring_id(lat, i),
                        ring_id(lat + 1, i),
                        ring_id(lat + 1, j),
                        ring_id(lat, j),
                    ],
                    vec![[u0, v0], [u0, v1], [u1, v1], [u1, v0]],
                );
            }
        }
        for i in 0..ns {
            let j = (i + 1) % ns;
            let u0 = i as f32 / ns as f32;
            let u1 = (i + 1) as f32 / ns as f32;
            add_face(
                vec![south_id, ring_id(nr - 1, j), ring_id(nr - 1, i)],
                vec![
                    [(u0 + u1) * 0.5, 0.0],
                    [u1, 1.0 / nr as f32],
                    [u0, 1.0 / nr as f32],
                ],
            );
        }
        Self::primitive_from_parts(name, vertices, faces, uv0)
    }
}
