use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    Pawn,
    Rook,
    Knight,
    Bishop,
    Queen,
    King,
}

impl PieceKind {
    pub fn height(&self) -> f32 {
        match self {
            PieceKind::Pawn => 0.72,
            PieceKind::Rook => 0.88,
            PieceKind::Knight => 0.96,
            PieceKind::Bishop => 1.06,
            PieceKind::Queen => 1.22,
            PieceKind::King => 1.34,
        }
    }
}

/// Строит 3D-меш фигуры методом вращения профиля с высокой плотностью полигонов и UV-координатами
pub fn build_piece_mesh(kind: PieceKind) -> Mesh {
    let profile: Vec<(f32, f32)> = match kind {
        PieceKind::Pawn => vec![
            (0.00, 0.30),
            (0.05, 0.31),
            (0.11, 0.25),
            (0.18, 0.23),
            (0.28, 0.16),
            (0.42, 0.12),
            (0.48, 0.18),
            (0.51, 0.12),
            (0.56, 0.17),
            (0.64, 0.19),
            (0.70, 0.13),
            (0.72, 0.00),
        ],
        PieceKind::Rook => vec![
            (0.00, 0.34),
            (0.06, 0.35),
            (0.14, 0.28),
            (0.24, 0.25),
            (0.58, 0.19),
            (0.66, 0.26),
            (0.72, 0.27),
            (0.86, 0.27),
            (0.88, 0.20),
            (0.80, 0.20),
            (0.80, 0.00),
        ],
        PieceKind::Knight => vec![
            (0.00, 0.34),
            (0.06, 0.35),
            (0.15, 0.27),
            (0.28, 0.23),
            (0.48, 0.19),
            (0.68, 0.21),
            (0.84, 0.18),
            (0.94, 0.11),
            (0.96, 0.00),
        ],
        PieceKind::Bishop => vec![
            (0.00, 0.33),
            (0.06, 0.34),
            (0.14, 0.26),
            (0.24, 0.23),
            (0.55, 0.15),
            (0.62, 0.21),
            (0.66, 0.15),
            (0.82, 0.20),
            (0.96, 0.12),
            (1.01, 0.05),
            (1.06, 0.06),
            (1.06, 0.00),
        ],
        PieceKind::Queen => vec![
            (0.00, 0.36),
            (0.07, 0.37),
            (0.16, 0.28),
            (0.28, 0.25),
            (0.72, 0.16),
            (0.80, 0.24),
            (0.85, 0.17),
            (1.06, 0.23),
            (1.13, 0.16),
            (1.18, 0.07),
            (1.22, 0.08),
            (1.22, 0.00),
        ],
        PieceKind::King => vec![
            (0.00, 0.37),
            (0.07, 0.38),
            (0.16, 0.29),
            (0.30, 0.25),
            (0.80, 0.17),
            (0.88, 0.25),
            (0.94, 0.18),
            (1.12, 0.23),
            (1.18, 0.14),
            (1.24, 0.06),
            (1.30, 0.09),
            (1.34, 0.04),
            (1.34, 0.00),
        ],
    };

    let mut dense_profile: Vec<(f32, f32)> = Vec::new();
    for w in profile.windows(2) {
        let (y0, r0) = w[0];
        let (y1, r1) = w[1];
        let steps = 5;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            dense_profile.push((y0 + (y1 - y0) * t, r0 + (r1 - r0) * t));
        }
    }
    if let Some(&last) = profile.last() {
        dense_profile.push(last);
    }

    let radial_segments = 36usize;
    let rings = dense_profile.len();
    let vertex_count = rings * (radial_segments + 1);

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(vertex_count);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(vertex_count);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(vertex_count);
    let mut indices: Vec<u32> = Vec::new();

    for (ring_idx, &(y, r)) in dense_profile.iter().enumerate() {
        let prev_y = if ring_idx > 0 { dense_profile[ring_idx - 1].0 } else { y };
        let prev_r = if ring_idx > 0 { dense_profile[ring_idx - 1].1 } else { r };
        let next_y = if ring_idx + 1 < rings { dense_profile[ring_idx + 1].0 } else { y };
        let next_r = if ring_idx + 1 < rings { dense_profile[ring_idx + 1].1 } else { r };

        let dy = (next_y - prev_y).max(0.001);
        let dr = next_r - prev_r;

        for seg in 0..=radial_segments {
            let theta = (seg as f32 / radial_segments as f32) * TAU;
            let (sin_t, cos_t) = theta.sin_cos();

            let mut x = r * cos_t;
            let mut z = r * sin_t;

            if kind == PieceKind::Knight && y > 0.45 {
                let head_t = ((y - 0.45) / 0.51).clamp(0.0, 1.0);
                z += (head_t * 1.4).sin() * 0.14;
                if y > 0.72 && sin_t > 0.0 {
                    z += sin_t * 0.13 * ((y - 0.72) / 0.24).clamp(0.0, 1.0);
                }
                x *= 0.78;
            }

            let mut final_y = y;
            if kind == PieceKind::Rook && y > 0.82 {
                let battlement = ((theta * 3.0).cos() > 0.0) as i32 as f32;
                final_y -= (1.0 - battlement) * 0.045;
            }

            positions.push([x, final_y, z]);

            let slope = Vec3::new(cos_t * dy, -dr, sin_t * dy).normalize_or_zero();
            let norm = if slope.length_squared() > 0.001 {
                slope
            } else {
                Vec3::Y
            };
            normals.push([norm.x, norm.y, norm.z]);

            uvs.push([
                seg as f32 / radial_segments as f32,
                ring_idx as f32 / (rings - 1).max(1) as f32,
            ]);
        }
    }

    let stride = (radial_segments + 1) as u32;
    for r in 0..(rings as u32 - 1) {
        for s in 0..(radial_segments as u32) {
            let a = r * stride + s;
            let b = a + stride;
            let c = b + 1;
            let d = a + 1;

            indices.push(a);
            indices.push(b);
            indices.push(d);

            indices.push(b);
            indices.push(c);
            indices.push(d);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}
