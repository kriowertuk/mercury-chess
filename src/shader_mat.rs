use bevy::asset::embedded_asset;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderRef};

pub type LiquidPieceMaterial = ExtendedMaterial<StandardMaterial, LiquidExtension>;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct LiquidExtension {
    #[uniform(100)]
    pub params: Vec4,
}

impl MaterialExtension for LiquidExtension {
    fn vertex_shader() -> ShaderRef {
        "embedded://mercury_chess/../assets/shaders/liquid_piece.wgsl".into()
    }
}

pub fn register_embedded_shaders(app: &mut App) {
    embedded_asset!(app, "../assets/shaders/liquid_piece.wgsl");
}
