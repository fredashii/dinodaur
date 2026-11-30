use avian3d::prelude::*;
use bevy::{
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine2,
    prelude::*,
};

use super::GameState;

const LANES: usize = 7;
const LANE_WIDTH: f32 = 1.5;
const ROAD_WIDTH: f32 = LANE_WIDTH * LANES as f32;
const ROAD_THICKNESS: f32 = 0.05;
const ROW_LENGTH: f32 = 20.0;
const HEIGHT_STEP: f32 = 1.0;
const LEVEL_START_Z: f32 = 20.0;

const LEVEL_1: &str = include_str!("../assets/levels/level1.txt");

#[derive(Clone, Copy)]
struct Cell {
    height: f32,
    column: f32,
}

type Row = [Option<Cell>; LANES];

pub fn level_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Game), spawn_road);
}

fn column_x(column: f32) -> f32 {
    (column - (LANES - 1) as f32 / 2.0) * LANE_WIDTH
}

fn parse_level(text: &str) -> Vec<Row> {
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
                "level line {line_number} has {} cells, expected {LANES}",
                cells.len()
            );
        }

        let mut row = [None; LANES];
        for (lane, text) in cells.iter().enumerate() {
            row[lane] = parse_cell(text, lane).unwrap_or_else(|| {
                panic!("level line {line_number}, lane {lane}: can't read \"{text}\"")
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

fn spawn_road(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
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

    let rows = parse_level(LEVEL_1);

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
                &mut commands,
                &mut meshes,
                &mut materials,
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
