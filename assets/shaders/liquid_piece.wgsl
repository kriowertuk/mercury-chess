#import bevy_pbr::{
    mesh_functions::{get_world_from_local, mesh_position_local_to_world, mesh_position_local_to_clip, mesh_normal_local_to_world},
    forward_io::{Vertex, VertexOutput},
}

struct LiquidExtUniforms {
    // x = время, y = morph (0.0 = лужа, 1.0 = целая фигура), z = is_mercury (1.0 / 0.0), w = высота фигуры
    params: vec4<f32>,
};

@group(2) @binding(100)
var<uniform> ext: LiquidExtUniforms;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;

    let time = ext.params.x;
    let morph = clamp(ext.params.y, 0.0, 1.0);
    let is_mercury = ext.params.z;
    let max_h = max(ext.params.w, 0.5);

    var pos = vertex.position;
    let norm = vertex.normal;
    let h_norm = clamp(pos.y / max_h, 0.0, 1.0);

    // 1. Живая рябь на поверхности жидкости
    let wave_speed = mix(2.2, 5.5, is_mercury);
    let wave_amp = mix(0.012, 0.018, is_mercury) * (0.35 + 0.65 * (1.0 - morph));
    let ripple = sin(pos.y * 14.0 - time * wave_speed + pos.x * 9.0) * cos(pos.z * 11.0 + time * wave_speed * 0.8);
    pos.x += norm.x * ripple * wave_amp;
    pos.z += norm.z * ripple * wave_amp;

    // 2. Морфинг: при morph < 1.0 фигура растекается в лужу по клетке и втягивается в центр
    let puddle_stage = smoothstep(0.0, 0.25, morph);
    let rise_stage = smoothstep(0.20, 1.0, morph);

    let flatten = 1.0 - rise_stage;
    let spread_factor = 1.0 + flatten * (0.65 + 0.55 * h_norm);
    let absorb_scale = mix(0.005, 1.0, puddle_stage);

    pos.x = pos.x * spread_factor * absorb_scale;
    pos.z = pos.z * spread_factor * absorb_scale;

    let puddle_y = 0.012 * puddle_stage + sin(length(pos.xz) * 28.0 - time * 8.0) * 0.006 * flatten * puddle_stage;
    pos.y = mix(puddle_y, pos.y, rise_stage);

    // Перетяжка при отрыве/подъёме из лужи
    let neck_pull = sin(rise_stage * 3.1415926) * (1.0 - abs(h_norm - 0.35));
    pos.x *= 1.0 - neck_pull * 0.22;
    pos.z *= 1.0 - neck_pull * 0.22;

    let world_from_local = get_world_from_local(vertex.instance_index);
    out.world_position = mesh_position_local_to_world(world_from_local, vec4<f32>(pos, 1.0));
    out.position = mesh_position_local_to_clip(world_from_local, vec4<f32>(pos, 1.0));
    out.world_normal = mesh_normal_local_to_world(norm, vertex.instance_index);
    out.uv = vertex.uv;

    return out;
}
