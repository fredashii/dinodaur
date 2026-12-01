use avian3d::prelude::*;
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine2,
    prelude::*,
};

use super::{
    GameState,
    game::{EnemyMarker, FoodMarker, RampMarker},
};

const LANES: usize = 7;
const LANE_WIDTH: f32 = 1.5;
const ROAD_WIDTH: f32 = LANE_WIDTH * LANES as f32;
const ROAD_THICKNESS: f32 = 0.05;
const ROW_LENGTH: f32 = 20.0;
const HEIGHT_STEP: f32 = 1.0;
const LEVEL_START_Z: f32 = 20.0;

const LEVEL_1: &str = include_str!("../assets/levels/level1.txt");
const LEVEL_1_OBJECTS: &str = include_str!("../assets/levels/level1_objects.txt");

#[derive(Clone, Copy)]
struct Cell {
    height: f32,
    column: f32,
}

#[derive(Clone, Copy)]
enum Object {
    Blocker,
    Enemy,
    Food,
    SpeedUp,
}

type Row = [Option<Cell>; LANES];

pub fn level_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Game), spawn_level);
}

fn column_x(column: f32) -> f32 {
    (column - (LANES - 1) as f32 / 2.0) * LANE_WIDTH
}

fn parse_grid<T: Copy + Default>(
    text: &str,
    name: &str,
    parse_cell: impl Fn(&str, usize) -> Option<T>,
) -> Vec<[T; LANES]> {
    let mut rows = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        let cells: Vec<&str> = line.split_whitespace().collect();
        if cells.len() != LANES {
            panic!(
                "{name} line {line_number} has {} cells, expected {LANES}",
                cells.len()
            );
        }

        let mut row = [T::default(); LANES];
        for (lane, text) in cells.iter().enumerate() {
            row[lane] = parse_cell(text, lane).unwrap_or_else(|| {
                panic!("{name} line {line_number}, lane {lane}: can't read \"{text}\"")
            });
        }
        rows.push(row);
    }
    rows
}

fn parse_cell(text: &str, lane: usize) -> Option<Option<Cell>> {
    if text == "-" {
        return Some(None);
    }

    let (height, column) = match text.split_once('@') {
        Some((height, column)) => (height, column.parse::<usize>().ok()?),
        None => (text, lane),
    };
    if column >= LANES {
        return None;
    }

    Some(Some(Cell {
        height: height.parse::<f32>().ok()? * HEIGHT_STEP,
        column: column as f32,
    }))
}

fn parse_object(text: &str) -> Option<Option<Object>> {
    match text {
        "." => Some(None),
        "B" => Some(Some(Object::Blocker)),
        "E" => Some(Some(Object::Enemy)),
        "F" => Some(Some(Object::Food)),
        "S" => Some(Some(Object::SpeedUp)),
        _ => None,
    }
}

fn cell_position(row: usize, cell: Cell) -> Vec3 {
    Vec3::new(
        column_x(cell.column),
        cell.height,
        LEVEL_START_Z - row as f32 * ROW_LENGTH,
    )
}

fn step_between(from: Option<Cell>, to: Option<Cell>) -> Option<(f32, f32)> {
    let (from, to) = (from?, to?);
    Some((to.column - from.column, to.height - from.height))
}

fn spawn_level(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let rows = parse_grid(LEVEL_1, "level", parse_cell);
    let objects = parse_grid(LEVEL_1_OBJECTS, "objects", |text, _| parse_object(text));
    if objects.len() != rows.len() {
        panic!(
            "objects layer has {} rows, expected {} to match the level",
            objects.len(),
            rows.len()
        );
    }

    spawn_road(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        &rows,
    );

    for (row, (cells, objects)) in rows.iter().zip(&objects).enumerate() {
        for lane in 0..LANES {
            let Some(object) = objects[lane] else {
                continue;
            };
            let Some(cell) = cells[lane] else {
                panic!("objects row {}, lane {lane}: there's no road under it", row + 1);
            };
            spawn_object(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                object,
                cell_position(row, cell),
            );
        }
    }
}

fn spawn_road(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    rows: &[Row],
) {
    let texture_handle = asset_server
        .load_builder()
        .with_settings(|settings: &mut _| {
            *settings = ImageLoaderSettings {
                sampler: ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::MirrorRepeat,
                    address_mode_v: ImageAddressMode::MirrorRepeat,
                    ..default()
                }),
                ..default()
            };
        })
        .load("textures/road.png");

    for lane in 0..LANES {
        let mut start = 0;
        while start + 1 < rows.len() {
            let Some(step) = step_between(rows[start][lane], rows[start + 1][lane]) else {
                start += 1;
                continue;
            };

            let mut end = start + 1;
            while end + 1 < rows.len()
                && step_between(rows[end][lane], rows[end + 1][lane]) == Some(step)
            {
                end += 1;
            }

            let (Some(near), Some(far)) = (rows[start][lane], rows[end][lane]) else {
                unreachable!();
            };
            spawn_piece(
                commands,
                meshes,
                materials,
                &texture_handle,
                lane,
                cell_position(start, near),
                cell_position(end, far),
            );

            start = end;
        }
    }
}

fn spawn_piece(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    texture: &Handle<Image>,
    lane: usize,
    near: Vec3,
    far: Vec3,
) {
    let length = near.distance(far);
    let facing = Transform::from_translation((near + far) / 2.0).looking_to(far - near, Vec3::Y);
    let below_surface = facing.rotation * Vec3::NEG_Y * (ROAD_THICKNESS / 2.0);

    let material = materials.add(StandardMaterial {
        base_color_texture: Some(texture.clone()),
        uv_transform: Affine2::from_scale_angle_translation(
            Vec2::new(1.0 / LANES as f32, (near.z - far.z) / ROAD_WIDTH),
            0.0,
            Vec2::new(lane as f32 / LANES as f32, far.z / ROAD_WIDTH),
        ),
        ..default()
    });

    commands.spawn((
        RigidBody::Static,
        DespawnOnExit(GameState::Game),
        Collider::cuboid(LANE_WIDTH, ROAD_THICKNESS, length),
        facing.with_translation(facing.translation + below_surface),
        children![(
            Mesh3d(meshes.add(Rectangle::new(LANE_WIDTH, length))),
            MeshMaterial3d(material),
            Transform::from_xyz(0.0, ROAD_THICKNESS / 2.0, 0.0)
                .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        )],
    ));
}

fn spawn_object(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    object: Object,
    ground: Vec3,
) {
    match object {
        Object::Blocker => {
            commands.spawn((
                RigidBody::Static,
                AngularVelocity(Vec3::new(2.5, 3.5, 1.5)),
                Collider::cuboid(1.0, 1.0, 1.0),
                Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
                MeshMaterial3d(materials.add(Color::srgb_u8(124, 144, 255))),
                Transform::from_translation(ground + Vec3::Y * 0.5),
                DespawnOnExit(GameState::Game),
            ));
        }
        Object::Enemy => {
            commands.spawn((
                RigidBody::Static,
                AngularVelocity(Vec3::new(2.5, 3.5, 1.5)),
                Collider::cuboid(1.0, 1.0, 1.0),
                Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))),
                MeshMaterial3d(materials.add(Color::srgb_u8(255, 144, 255))),
                Transform::from_translation(ground + Vec3::Y * 0.5),
                DespawnOnExit(GameState::Game),
                EnemyMarker,
            ));
        }
        Object::Food => {
            // The image is 900x637, so keep that aspect ratio to avoid stretching it.
            let potato_width = 1.5;
            let potato_height = 3.;
            commands.spawn((
                RigidBody::Static,
                Sensor,
                Collider::cuboid(potato_width, potato_height, 0.2),
                Mesh3d(meshes.add(Rectangle::new(potato_width, potato_height))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color_texture: Some(asset_server.load("textures/potato.png")),
                    alpha_mode: AlphaMode::Mask(0.5),
                    ..default()
                })),
                Transform::from_translation(ground + Vec3::Y * (potato_height / 2.0)),
                DespawnOnExit(GameState::Game),
                FoodMarker,
            ));
        }
        Object::SpeedUp => {
            commands.spawn((
                RigidBody::Static,
                Mesh3d(meshes.add(Extrusion::new(
                    Triangle2d::new(
                        Vec2::new(0.0, 0.0),
                        Vec2::new(6.0, 0.0),
                        Vec2::new(3.0, 2.0),
                    ),
                    LANE_WIDTH,
                ))),
                MeshMaterial3d(materials.add(Color::srgb_u8(124, 144, 255))),
                ColliderConstructor::ConvexHullFromMesh,
                CollidingEntities::default(),
                Transform::from_translation(ground)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                DespawnOnExit(GameState::Game),
                RampMarker,
            ));
        }
    }
}
