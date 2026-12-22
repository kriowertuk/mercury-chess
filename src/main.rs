#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod net;
mod pieces;
mod shader_mat;
mod sound;

use bevy::input::mouse::{MouseMotion, MouseWheel};
use bevy::prelude::*;
use net::{LanNetworkState, NetCommand, NetEvent, NetMode};
use pieces::{build_piece_mesh, PieceKind};
use shader_mat::{register_embedded_shaders, LiquidExtension, LiquidPieceMaterial};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color as ChessColor, File, Move, Position, Rank, Role, Square};
use sound::{SoundEffect, SoundEngine};
use std::f32::consts::{PI, TAU};

#[derive(Component)]
struct BoardRoot {
    timer: f32,
    duration: f32,
    settled: bool,
    spawn_sound_played: bool,
}

#[derive(Component)]
struct LiquidPiece {
    mat_handle: Handle<LiquidPieceMaterial>,
    square: Square,
    role: Role,
    base_delay: f32,
    cycle_timer: f32,
    morph: f32,
    melting: bool,
    absorbed: bool,
    target_pos: Vec3,
}

#[derive(Component)]
struct MoveMarker;

#[derive(Component)]
enum HudButtonAction {
    SetLocal,
    HostLan,
    JoinFirstLan,
    ResetGame,
}

#[derive(Component)]
struct HudStatusLabel;

#[derive(Component)]
struct HudJoinButtonText;

#[derive(Resource)]
struct CameraOrbit {
    yaw: f32,
    target_yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Default for CameraOrbit {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            target_yaw: 0.0,
            pitch: 0.85,
            distance: 11.2,
        }
    }
}

#[derive(Resource)]
struct ChessGameState {
    pos: Chess,
    selected_sq: Option<Square>,
    legal_moves: Vec<Move>,
    status_text: String,
    dirty_markers: bool,
}

impl Default for ChessGameState {
    fn default() -> Self {
        Self {
            pos: Chess::default(),
            selected_sq: None,
            legal_moves: Vec::new(),
            status_text: "Ход белых (Ртуть)".to_string(),
            dirty_markers: false,
        }
    }
}

#[derive(Resource)]
struct PieceMeshes {
    pawn: Handle<Mesh>,
    rook: Handle<Mesh>,
    knight: Handle<Mesh>,
    bishop: Handle<Mesh>,
    queen: Handle<Mesh>,
    king: Handle<Mesh>,
}

fn square_to_world(sq: Square) -> Vec3 {
    let col = sq.file() as u8 as f32;
    let row = 7.0 - (sq.rank() as u8 as f32);
    Vec3::new(col - 3.5, 0.0, row - 3.5)
}

fn world_to_square(hit: Vec3) -> Option<Square> {
    let col = (hit.x + 4.0).floor() as i32;
    let row = (hit.z + 4.0).floor() as i32;
    if (0..8).contains(&col) && (0..8).contains(&row) {
        let file = File::new(col as u32);
        let rank = Rank::new((7 - row) as u32);
        Some(Square::from_coords(file, rank))
    } else {
        None
    }
}

fn role_to_kind(role: Role) -> PieceKind {
    match role {
        Role::Pawn => PieceKind::Pawn,
        Role::Rook => PieceKind::Rook,
        Role::Knight => PieceKind::Knight,
        Role::Bishop => PieceKind::Bishop,
        Role::Queen => PieceKind::Queen,
        Role::King => PieceKind::King,
    }
}

fn main() {
    App::new()
    .add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Mercury Chess — LAN 3D Шахматы (Жидкий металл и смола)".into(),
                             resolution: (1280.0_f32, 800.0_f32).into(),
                             ..default()
        }),
        ..default()
    }))
    .add_plugins(register_embedded_shaders)
    .add_plugins(MaterialPlugin::<LiquidPieceMaterial>::default())
    .insert_resource(ClearColor(Color::srgb(0.035, 0.042, 0.06)))
    .init_resource::<CameraOrbit>()
    .init_resource::<ChessGameState>()
    .init_resource::<LanNetworkState>()
    .init_resource::<SoundEngine>()
    .add_systems(Startup, (setup_scene, setup_hud))
    .add_systems(
        Update,
        (
            animate_board_intro,
         poll_lan_network_events,
         handle_hud_buttons,
         handle_board_clicks,
         rebuild_move_markers,
         animate_liquid_pieces,
         handle_reset_key,
         update_orbit_camera,
         update_hud_labels,
        ),
    )
    .run();
}

fn setup_hud(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let font_handle = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf")
    .ok()
    .and_then(|bytes| Font::try_from_bytes(bytes).ok())
    .map(|f| fonts.add(f))
    .unwrap_or_default();

    commands
    .spawn((
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(14.0),
            right: Val::Px(14.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.86)),
            BorderRadius::all(Val::Px(8.0)),
    ))
    .with_children(|bar| {
        bar.spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(8.0),
                  ..default()
        })
        .with_children(|left| {
            spawn_hud_btn(
                left,
                "1 ПК (Hotseat)",
                          HudButtonAction::SetLocal,
                          None::<HudJoinButtonText>,
                          font_handle.clone(),
            );
            spawn_hud_btn(
                left,
                "Создать LAN (Белые)",
                          HudButtonAction::HostLan,
                          None::<HudJoinButtonText>,
                          font_handle.clone(),
            );
            spawn_hud_btn(
                left,
                "Поиск LAN...",
                HudButtonAction::JoinFirstLan,
                Some(HudJoinButtonText),
                          font_handle.clone(),
            );
            spawn_hud_btn(
                left,
                "Заново (R)",
                          HudButtonAction::ResetGame,
                          None::<HudJoinButtonText>,
                          font_handle.clone(),
            );
        });

        bar.spawn((
            Text::new("Ход белых (Ртуть) | Локально"),
                   TextFont {
                       font: font_handle,
                       font_size: 16.0,
                       ..default()
                   },
                   TextColor(Color::srgb(0.82, 0.92, 1.0)),
                   HudStatusLabel,
        ));
    });
}

fn spawn_hud_btn<M: Component>(
    parent: &mut ChildBuilder,
    label: &str,
    action: HudButtonAction,
    marker: Option<M>,
    font: Handle<Font>,
) {
    parent
    .spawn((
        Button,
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(Color::srgb(0.16, 0.24, 0.38)),
            BorderRadius::all(Val::Px(5.0)),
            action,
    ))
    .with_children(|b| {
        let mut text_ent = b.spawn((
            Text::new(label),
                                    TextFont {
                                        font,
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
        ));
        if let Some(m) = marker {
            text_ent.insert(m);
        }
    });
}

fn handle_hud_buttons(
    mut interactions: Query<
    (&Interaction, &HudButtonAction, &mut BackgroundColor),
                      (Changed<Interaction>, With<Button>),
                      >,
                      mut net: ResMut<LanNetworkState>,
                      mut orbit: ResMut<CameraOrbit>,
                      mut commands: Commands,
                      mut board_q: Query<(Entity, &mut BoardRoot)>,
                      pieces_q: Query<Entity, With<LiquidPiece>>,
                      mut game: ResMut<ChessGameState>,
                      piece_meshes: Res<PieceMeshes>,
                      mut liquid_materials: ResMut<Assets<LiquidPieceMaterial>>,
) {
    for (interaction, action, mut bg) in &mut interactions {
        match *interaction {
            Interaction::Hovered => {
                *bg = BackgroundColor(Color::srgb(0.24, 0.42, 0.68));
            }
            Interaction::None => {
                *bg = BackgroundColor(Color::srgb(0.16, 0.24, 0.38));
            }
            Interaction::Pressed => {
                *bg = BackgroundColor(Color::srgb(0.32, 0.56, 0.88));
                match action {
                    HudButtonAction::SetLocal => {
                        net.stop_network();
                        net.mode = NetMode::LocalHotseat;
                        net.status_banner = "Локальная игра (1 ПК)".to_string();
                        orbit.target_yaw = 0.0;
                    }
                    HudButtonAction::HostLan => {
                        net.start_hosting();
                        orbit.target_yaw = 0.0;
                        reset_board_scene(
                            &mut commands,
                            &mut board_q,
                            &pieces_q,
                            &mut game,
                            &piece_meshes,
                            &mut liquid_materials,
                        );
                    }
                    HudButtonAction::JoinFirstLan => {
                        let first_ip = net
                        .discovered_hosts
                        .lock()
                        .ok()
                        .and_then(|list| list.first().map(|h| h.ip.clone()));
                        if let Some(ip) = first_ip {
                            net.connect_to_ip(&ip);
                            orbit.target_yaw = PI;
                            reset_board_scene(
                                &mut commands,
                                &mut board_q,
                                &pieces_q,
                                &mut game,
                                &piece_meshes,
                                &mut liquid_materials,
                            );
                        } else {
                            net.status_banner =
                            "Серверы в LAN пока не найдены (нажмите «Создать LAN» на 2-м ПК)".to_string();
                        }
                    }
                    HudButtonAction::ResetGame => {
                        if let Some(tx) = &net.cmd_tx {
                            let _ = tx.send(NetCommand::SendReset);
                        }
                        reset_board_scene(
                            &mut commands,
                            &mut board_q,
                            &pieces_q,
                            &mut game,
                            &piece_meshes,
                            &mut liquid_materials,
                        );
                    }
                }
            }
        }
    }
}

fn poll_lan_network_events(
    mut net: ResMut<LanNetworkState>,
    sound: Res<SoundEngine>,
    mut commands: Commands,
    mut board_q: Query<(Entity, &mut BoardRoot)>,
                           pieces_q: Query<Entity, With<LiquidPiece>>,
                           mut game: ResMut<ChessGameState>,
                           mut move_pieces_q: Query<(&mut LiquidPiece, &mut Mesh3d)>,
                           piece_meshes: Res<PieceMeshes>,
                           mut liquid_materials: ResMut<Assets<LiquidPieceMaterial>>,
) {
    let mut events = Vec::new();
    if let Some(rx_arc) = &net.evt_rx {
        if let Ok(rx) = rx_arc.lock() {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
    }

    for ev in events {
        match ev {
            NetEvent::ClientConnected(addr) => {
                net.connected = true;
                let side_str = if net.mode == NetMode::HostWhite {
                    "Вы: Белые (Ртуть)"
                } else {
                    "Вы: Чёрные (Смола)"
                };
                net.status_banner = format!("Подключено ({}) | {}", addr, side_str);
                sound.play(SoundEffect::Select);
            }
            NetEvent::RemoteMoveUci(uci_str) => {
                if let Ok(uci) = uci_str.parse::<UciMove>() {
                    if let Ok(mv) = uci.to_move(&game.pos) {
                        execute_chess_move(
                            &mut game,
                            &mv,
                            &mut move_pieces_q,
                            &piece_meshes,
                            &mut liquid_materials,
                            &sound,
                        );
                    }
                }
            }
            NetEvent::RemoteReset => {
                reset_board_scene(
                    &mut commands,
                    &mut board_q,
                    &pieces_q,
                    &mut game,
                    &piece_meshes,
                    &mut liquid_materials,
                );
            }
            NetEvent::Disconnected(msg) => {
                net.connected = false;
                net.status_banner = msg;
            }
        }
    }
}

fn update_hud_labels(
    game: Res<ChessGameState>,
    net: Res<LanNetworkState>,
    mut status_q: Query<&mut Text, (With<HudStatusLabel>, Without<HudJoinButtonText>)>,
                     mut join_btn_q: Query<&mut Text, (With<HudJoinButtonText>, Without<HudStatusLabel>)>,
) {
    if let Ok(mut text) = status_q.get_single_mut() {
        **text = format!("{}   |   {}", game.status_text, net.status_banner);
    }

    if let Ok(mut btn_text) = join_btn_q.get_single_mut() {
        if let Ok(hosts) = net.discovered_hosts.lock() {
            if let Some(first) = hosts.first() {
                **btn_text = format!("Войти к {} ({})", first.name, first.ip);
            } else {
                **btn_text = "Поиск LAN...".to_string();
            }
        }
    }
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
    mut liquid_materials: ResMut<Assets<LiquidPieceMaterial>>,
    game: Res<ChessGameState>,
) {
    commands.spawn((
        Camera3d::default(),
                    Transform::from_xyz(0.0, 8.2, 8.2).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        DirectionalLight {
            illuminance: 16_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(6.0, 12.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.spawn((
        PointLight {
            intensity: 2_200_000.0,
            color: Color::srgb(0.65, 0.85, 1.0),
                    range: 35.0,
                    ..default()
        },
        Transform::from_xyz(-5.0, 6.0, -4.0),
    ));

    commands.spawn((
        PointLight {
            intensity: 1_400_000.0,
            color: Color::srgb(0.85, 0.72, 1.0),
                    range: 35.0,
                    ..default()
        },
        Transform::from_xyz(5.0, 5.0, 5.0),
    ));

    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.50, 0.58, 0.72),
                             brightness: 450.0,
    });

    let board_entity = commands
    .spawn((
        BoardRoot {
            timer: 0.0,
            duration: 1.6,
            settled: false,
            spawn_sound_played: false,
        },
        Transform::from_xyz(0.0, 3.5, 0.0).with_scale(Vec3::splat(0.15)),
            Visibility::Visible,
    ))
    .id();

    let tile_mesh = meshes.add(Cuboid::new(0.98, 0.16, 0.98));
    let frame_mesh = meshes.add(Cuboid::new(8.5, 0.22, 8.5));

    let light_tile_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgb(0.76, 0.80, 0.86),
                                           metallic: 0.15,
                                           perceptual_roughness: 0.35,
                                           ..default()
    });
    let dark_tile_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.13, 0.18),
                                          metallic: 0.25,
                                          perceptual_roughness: 0.28,
                                          ..default()
    });
    let frame_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgb(0.06, 0.08, 0.11),
                                      metallic: 0.65,
                                      perceptual_roughness: 0.25,
                                      ..default()
    });

    commands.entity(board_entity).with_children(|parent| {
        parent.spawn((
            Mesh3d(frame_mesh),
                      MeshMaterial3d(frame_mat),
                      Transform::from_xyz(0.0, -0.12, 0.0),
        ));

        for row in 0..8 {
            for col in 0..8 {
                let is_light = (row + col) % 2 == 0;
                let mat = if is_light {
                    light_tile_mat.clone()
                } else {
                    dark_tile_mat.clone()
                };
                let x = col as f32 - 3.5;
                let z = row as f32 - 3.5;
                parent.spawn((
                    Mesh3d(tile_mesh.clone()),
                              MeshMaterial3d(mat),
                              Transform::from_xyz(x, -0.08, z),
                ));
            }
        }
    });

    let piece_meshes = PieceMeshes {
        pawn: meshes.add(build_piece_mesh(PieceKind::Pawn)),
        rook: meshes.add(build_piece_mesh(PieceKind::Rook)),
        knight: meshes.add(build_piece_mesh(PieceKind::Knight)),
        bishop: meshes.add(build_piece_mesh(PieceKind::Bishop)),
        queen: meshes.add(build_piece_mesh(PieceKind::Queen)),
        king: meshes.add(build_piece_mesh(PieceKind::King)),
    };

    spawn_all_pieces_from_position(
        &mut commands,
        board_entity,
        &piece_meshes,
        &mut liquid_materials,
        &game.pos,
    );

    commands.insert_resource(piece_meshes);
}

fn spawn_all_pieces_from_position(
    commands: &mut Commands,
    board_entity: Entity,
    piece_meshes: &PieceMeshes,
    liquid_materials: &mut Assets<LiquidPieceMaterial>,
    pos: &Chess,
) {
    let board = pos.board();
    for sq in Square::ALL {
        if let Some(piece) = board.piece_at(sq) {
            let is_white = piece.color == ChessColor::White;
            let kind = role_to_kind(piece.role);
            let mesh = match piece.role {
                Role::Pawn => piece_meshes.pawn.clone(),
                Role::Rook => piece_meshes.rook.clone(),
                Role::Knight => piece_meshes.knight.clone(),
                Role::Bishop => piece_meshes.bishop.clone(),
                Role::Queen => piece_meshes.queen.clone(),
                Role::King => piece_meshes.king.clone(),
            };

            let (base_std, mercury_flag) = if is_white {
                (
                    StandardMaterial {
                        base_color: Color::srgb(0.90, 0.95, 1.0),
                 metallic: 0.96,
                 perceptual_roughness: 0.09,
                 reflectance: 0.95,
                 ..default()
                    },
                 1.0,
                )
            } else {
                (
                    StandardMaterial {
                        base_color: Color::srgb(0.025, 0.025, 0.035),
                 metallic: 0.15,
                 perceptual_roughness: 0.12,
                 reflectance: 0.85,
                 ..default()
                    },
                 0.0,
                )
            };

            let mat_handle = liquid_materials.add(LiquidPieceMaterial {
                base: base_std,
                extension: LiquidExtension {
                    params: Vec4::new(0.0, 0.0, mercury_flag, kind.height()),
                },
            });

            let world_pos = square_to_world(sq);
            let dist = (world_pos.x * world_pos.x + world_pos.z * world_pos.z).sqrt() * 0.08;
            let base_delay = 1.55 + dist;
            let rot_y = if is_white { PI } else { 0.0 };

            commands.entity(board_entity).with_children(|parent| {
                parent.spawn((
                    Mesh3d(mesh),
                              MeshMaterial3d(mat_handle.clone()),
                              Transform::from_translation(world_pos)
                              .with_rotation(Quat::from_rotation_y(rot_y)),
                              LiquidPiece {
                                  mat_handle,
                                  square: sq,
                                  role: piece.role,
                                  base_delay,
                                  cycle_timer: 0.0,
                                  morph: 0.0,
                                  melting: false,
                                  absorbed: false,
                                  target_pos: world_pos,
                              },
                ));
            });
        }
    }
}

fn handle_board_clicks(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform)>,
                       board_q: Query<&BoardRoot>,
                       net: Res<LanNetworkState>,
                       sound: Res<SoundEngine>,
                       mut game: ResMut<ChessGameState>,
                       mut pieces_q: Query<(&mut LiquidPiece, &mut Mesh3d)>,
                       piece_meshes: Res<PieceMeshes>,
                       mut liquid_materials: ResMut<Assets<LiquidPieceMaterial>>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    if let Ok(b) = board_q.get_single() {
        if !b.settled {
            return;
        }
    }

    let Ok(window) = windows.get_single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };

    if cursor_pos.y < 48.0 {
        return;
    }

    let turn_white = game.pos.turn() == ChessColor::White;
    match net.mode {
        NetMode::HostWhite if !net.connected || !turn_white => return,
        NetMode::ClientBlack if !net.connected || turn_white => return,
        _ => {}
    }

    let Ok((camera, cam_transform)) = cam_q.get_single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_transform, cursor_pos) else {
        return;
    };

    if ray.direction.y.abs() < 0.001 {
        return;
    }
    let t = -ray.origin.y / ray.direction.y;
    if t < 0.0 {
        return;
    }
    let hit_point = ray.origin + ray.direction * t;
    let Some(clicked_sq) = world_to_square(hit_point) else {
        return;
    };

    if let Some(chosen_move) = game
        .legal_moves
        .iter()
        .find(|m| m.to() == clicked_sq)
        .cloned()
        {
            if let Some(tx) = &net.cmd_tx {
                let uci_str = chosen_move.to_uci(shakmaty::CastlingMode::Standard).to_string();
                let _ = tx.send(NetCommand::SendMoveUci(uci_str));
            }

            execute_chess_move(
                &mut game,
                &chosen_move,
                &mut pieces_q,
                &piece_meshes,
                &mut liquid_materials,
                &sound,
            );
            return;
        }

        if let Some(piece) = game.pos.board().piece_at(clicked_sq) {
            if (piece.color == ChessColor::White) == turn_white {
                if game.selected_sq != Some(clicked_sq) {
                    sound.play(SoundEffect::Select);
                }
                game.selected_sq = Some(clicked_sq);
                let all_legals = game.pos.legal_moves();
                game.legal_moves = all_legals
                .into_iter()
                .filter(|m| {
                    m.from() == Some(clicked_sq)
                    && match m {
                        Move::Normal { promotion, .. } => {
                            promotion.is_none() || *promotion == Some(Role::Queen)
                        }
                        _ => true,
                    }
                })
                .collect();
                game.dirty_markers = true;
                return;
            }
        }

        game.selected_sq = None;
        game.legal_moves.clear();
        game.dirty_markers = true;
}

fn execute_chess_move(
    game: &mut ChessGameState,
    mv: &Move,
    pieces_q: &mut Query<(&mut LiquidPiece, &mut Mesh3d)>,
                      piece_meshes: &PieceMeshes,
                      liquid_materials: &mut Assets<LiquidPieceMaterial>,
                      sound: &SoundEngine,
) {
    let from_sq = mv.from();
    let to_sq = mv.to();

    let capture_sq = match mv {
        Move::EnPassant { from, to } => Some(Square::from_coords(to.file(), from.rank())),
        _ if mv.is_capture() => Some(to_sq),
        _ => None,
    };

    if let Some(cap_sq) = capture_sq {
        sound.play(SoundEffect::CaptureMelt);
        for (mut p, _) in pieces_q.iter_mut() {
            if !p.melting && !p.absorbed && p.square == cap_sq {
                p.melting = true;
            }
        }
    } else {
        sound.play(SoundEffect::Move);
    }

    if let Some(f_sq) = from_sq {
        for (mut p, mut mesh) in pieces_q.iter_mut() {
            if !p.melting && !p.absorbed && p.square == f_sq {
                p.square = to_sq;
                p.target_pos = square_to_world(to_sq);

                if let Move::Normal {
                    promotion: Some(promo_role),
                    ..
                } = mv
                {
                    p.role = *promo_role;
                    *mesh = Mesh3d(piece_meshes.queen.clone());
                    if let Some(mat) = liquid_materials.get_mut(&p.mat_handle) {
                        mat.extension.params.w = PieceKind::Queen.height();
                    }
                }
                break;
            }
        }
    }

    if let Move::Castle { king, rook } = mv {
        let is_kingside = rook.file() > king.file();
        let rook_to = if is_kingside {
            Square::from_coords(File::F, king.rank())
        } else {
            Square::from_coords(File::D, king.rank())
        };
        for (mut p, _) in pieces_q.iter_mut() {
            if !p.melting && !p.absorbed && p.square == *rook {
                p.square = rook_to;
                p.target_pos = square_to_world(rook_to);
                break;
            }
        }
    }

    if let Ok(next_pos) = game.pos.clone().play(mv) {
        game.pos = next_pos;
    }

    game.selected_sq = None;
    game.legal_moves.clear();
    game.dirty_markers = true;

    if game.pos.is_checkmate() {
        sound.play(SoundEffect::Check);
        let winner = if game.pos.turn() == ChessColor::White {
            "Чёрные (Смола)"
        } else {
            "Белые (Ртуть)"
        };
        game.status_text = format!("МАТ! Победили {}", winner);
    } else if game.pos.is_stalemate() || game.pos.is_insufficient_material() {
        game.status_text = "НИЧЬЯ / ПАТ!".to_string();
    } else {
        let side = if game.pos.turn() == ChessColor::White {
            "Ход белых (Ртуть)"
        } else {
            "Ход чёрных (Смола)"
        };
        if game.pos.is_check() {
            sound.play(SoundEffect::Check);
            game.status_text = format!("{} — ШАХ!", side);
        } else {
            game.status_text = side.to_string();
        }
    }
}

fn rebuild_move_markers(
    mut commands: Commands,
    mut game: ResMut<ChessGameState>,
    markers_q: Query<Entity, With<MoveMarker>>,
    board_q: Query<Entity, With<BoardRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut std_materials: ResMut<Assets<StandardMaterial>>,
) {
    if !game.dirty_markers {
        return;
    }
    game.dirty_markers = false;

    for ent in &markers_q {
        commands.entity(ent).despawn();
    }

    let Ok(board_ent) = board_q.get_single() else {
        return;
    };

    let disk_mesh = meshes.add(Cylinder::new(0.24, 0.03));
    let ring_mesh = meshes.add(Cylinder::new(0.42, 0.025));

    let select_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgba(0.25, 0.75, 1.0, 0.75),
                                       emissive: LinearRgba::new(0.2, 0.9, 1.5, 1.0),
                                       alpha_mode: AlphaMode::Blend,
                                       ..default()
    });
    let move_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgba(0.2, 0.95, 0.65, 0.8),
                                     emissive: LinearRgba::new(0.15, 1.2, 0.7, 1.0),
                                     alpha_mode: AlphaMode::Blend,
                                     ..default()
    });
    let capture_mat = std_materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.25, 0.3, 0.85),
                                        emissive: LinearRgba::new(1.6, 0.2, 0.25, 1.0),
                                        alpha_mode: AlphaMode::Blend,
                                        ..default()
    });

    commands.entity(board_ent).with_children(|parent| {
        if let Some(sel_sq) = game.selected_sq {
            let p = square_to_world(sel_sq);
            parent.spawn((
                Mesh3d(ring_mesh.clone()),
                          MeshMaterial3d(select_mat),
                          Transform::from_xyz(p.x, 0.015, p.z),
                          MoveMarker,
            ));
        }

        for mv in &game.legal_moves {
            let sq = mv.to();
            let p = square_to_world(sq);
            let is_cap = mv.is_capture();
            parent.spawn((
                Mesh3d(if is_cap { ring_mesh.clone() } else { disk_mesh.clone() }),
                          MeshMaterial3d(if is_cap {
                              capture_mat.clone()
                          } else {
                              move_mat.clone()
                          }),
                          Transform::from_xyz(p.x, 0.02, p.z),
                          MoveMarker,
            ));
        }
    });
}

fn animate_board_intro(
    time: Res<Time>,
    sound: Res<SoundEngine>,
    mut query: Query<(&mut BoardRoot, &mut Transform)>,
) {
    for (mut board, mut transform) in &mut query {
        if board.settled {
            continue;
        }
        board.timer += time.delta_secs();
        let t = (board.timer / board.duration).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);

        transform.translation.y = 3.5 * (1.0 - ease);
        transform.scale = Vec3::splat(0.15 + 0.85 * ease);
        transform.rotation = Quat::from_rotation_y((1.0 - ease) * TAU);

        if t >= 0.92 && !board.spawn_sound_played {
            board.spawn_sound_played = true;
            sound.play(SoundEffect::Spawn);
        }

        if t >= 1.0 {
            transform.translation = Vec3::ZERO;
            transform.scale = Vec3::ONE;
            transform.rotation = Quat::IDENTITY;
            board.settled = true;
        }
    }
}

fn animate_liquid_pieces(
    time: Res<Time>,
    game: Res<ChessGameState>,
    mut query: Query<(&mut LiquidPiece, &mut Transform, &mut Visibility)>,
                         mut materials: ResMut<Assets<LiquidPieceMaterial>>,
) {
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs();

    for (mut piece, mut transform, mut vis) in &mut query {
        if piece.absorbed {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;

        piece.cycle_timer += dt;

        if piece.melting {
            piece.morph = (piece.morph - dt * 0.75).max(0.0);
            if piece.morph <= 0.001 {
                piece.absorbed = true;
                *vis = Visibility::Hidden;
            }
        } else if piece.cycle_timer >= piece.base_delay && piece.morph < 1.0 {
            piece.morph = (piece.morph + dt * 0.85).min(1.0);
        }

        let hover_y = if game.selected_sq == Some(piece.square) && !piece.melting {
            0.22 + (elapsed * 4.5).sin() * 0.03
        } else {
            0.0
        };
        let desired = Vec3::new(piece.target_pos.x, hover_y, piece.target_pos.z);
        transform.translation = transform.translation.lerp(desired, (dt * 12.0).min(1.0));

        if let Some(mat) = materials.get_mut(&piece.mat_handle) {
            mat.extension.params.x = elapsed;
            mat.extension.params.y = piece.morph;
        }
    }
}

fn reset_board_scene(
    commands: &mut Commands,
    board_q: &mut Query<(Entity, &mut BoardRoot)>,
                     pieces_q: &Query<Entity, With<LiquidPiece>>,
                     game: &mut ChessGameState,
                     piece_meshes: &PieceMeshes,
                     liquid_materials: &mut Assets<LiquidPieceMaterial>,
) {
    for ent in pieces_q {
        commands.entity(ent).despawn();
    }
    *game = ChessGameState::default();
    game.dirty_markers = true;

    if let Ok((board_ent, mut b)) = board_q.get_single_mut() {
        b.timer = 0.0;
        b.settled = false;
        b.spawn_sound_played = false;
        spawn_all_pieces_from_position(
            commands,
            board_ent,
            piece_meshes,
            liquid_materials,
            &game.pos,
        );
    }
}

fn handle_reset_key(
    keys: Res<ButtonInput<KeyCode>>,
    net: Res<LanNetworkState>,
    mut commands: Commands,
    mut board_q: Query<(Entity, &mut BoardRoot)>,
                    pieces_q: Query<Entity, With<LiquidPiece>>,
                    mut game: ResMut<ChessGameState>,
                    piece_meshes: Res<PieceMeshes>,
                    mut liquid_materials: ResMut<Assets<LiquidPieceMaterial>>,
) {
    if keys.just_pressed(KeyCode::KeyR) {
        if let Some(tx) = &net.cmd_tx {
            let _ = tx.send(NetCommand::SendReset);
        }
        reset_board_scene(
            &mut commands,
            &mut board_q,
            &pieces_q,
            &mut game,
            &piece_meshes,
            &mut liquid_materials,
        );
    }
}

fn update_orbit_camera(
    time: Res<Time>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut motion_evr: EventReader<MouseMotion>,
    mut wheel_evr: EventReader<MouseWheel>,
    mut orbit: ResMut<CameraOrbit>,
    mut cam_q: Query<&mut Transform, With<Camera3d>>,
) {
    if mouse_buttons.pressed(MouseButton::Right) {
        for ev in motion_evr.read() {
            orbit.target_yaw -= ev.delta.x * 0.006;
            orbit.yaw = orbit.target_yaw;
            orbit.pitch = (orbit.pitch + ev.delta.y * 0.006).clamp(0.25, 1.45);
        }
    } else {
        motion_evr.clear();
        orbit.yaw += (orbit.target_yaw - orbit.yaw) * (time.delta_secs() * 6.0).min(1.0);
    }

    for ev in wheel_evr.read() {
        orbit.distance = (orbit.distance - ev.y * 0.6).clamp(5.5, 18.0);
    }

    if let Ok(mut transform) = cam_q.get_single_mut() {
        let x = orbit.distance * orbit.pitch.cos() * orbit.yaw.sin();
        let y = orbit.distance * orbit.pitch.sin();
        let z = orbit.distance * orbit.pitch.cos() * orbit.yaw.cos();
        transform.translation = Vec3::new(x, y, z);
        transform.look_at(Vec3::new(0.0, 0.3, 0.0), Vec3::Y);
    }
}
