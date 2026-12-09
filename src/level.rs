use std::{
    collections::{HashMap, hash_map::RandomState},
    hash::BuildHasher,
};

use avian3d::prelude::*;
use bevy::{
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    math::Affine2,
    mesh::VertexAttributeValues,
    prelude::*,
    render::render_resource::Face,
};

use super::{
    GameState,
    game::{EnemyMarker, FoodMarker, RampMarker},
    recording::RecordMode,
};

pub(crate) const LANES: usize = 7;
pub(crate) const LANE_WIDTH: f32 = 1.5;
const ROAD_WIDTH: f32 = LANE_WIDTH * LANES as f32;
const ROAD_THICKNESS: f32 = 0.05;
const HEIGHT_STEP: f32 = 1.0;
const BARRIER_MODEL: &str = "models/jersey_barrier.glb";
const BARRIER_MODEL_LENGTH: f32 = 1.806;
const BARRIER_HEIGHT: f32 = 1.0;
const BARRIER_THICKNESS: f32 = 0.628;

const STREET_PROPS_MODEL: &str = "models/street_props.glb";
const HYDRANT_MESH: usize = 4;
const HYDRANT_SCALE: f32 = 2.5;
const HYDRANT_HEIGHT: f32 = 0.732 * HYDRANT_SCALE;
const HYDRANT_RADIUS: f32 = 0.21 * HYDRANT_SCALE;

const FOOD_SCALE: f32 = 1.75;
const FOOD_SIZE: f32 = 1.2 * FOOD_SCALE;
const FOOD_HOVER: f32 = 1.0;
const FOOD_BOB_HEIGHT: f32 = 0.25;
const FOOD_BOB_SPEED: f32 = 2.0;
const FOOD_SPIN_SPEED: f32 = 1.5;
const FOOD_OUTLINE_WIDTH: f32 = 0.012;
const FOOD_GLOW_WIDTH: f32 = 0.035;
const FOOD_OUTLINE_COLOR: Color = Color::srgb(1.0, 0.85, 0.2);
const FOOD_OUTLINE_EMISSIVE: f32 = 4.0;
const FOOD_GLOW_ALPHA: f32 = 0.5;
const FOOD_PALETTE_TEXTURE: &str = "textures/food/palette.png";
const FOOD_CUTOUT_TEXTURE: &str = "textures/food/textures_food.png";
const FOODS: &[(&str, FoodTexture)] = &[
    ("bread", FoodTexture::Palette),
    ("burger", FoodTexture::Palette),
    ("chicken", FoodTexture::Palette),
    ("chips", FoodTexture::Palette),
    ("cupcake", FoodTexture::Palette),
    ("french_fries", FoodTexture::Cutout),
    ("pizza", FoodTexture::Palette),
    ("nugget", FoodTexture::Cutout),
    ("pretzel", FoodTexture::Palette),
];

pub(crate) struct LevelDef {
    terrain: &'static str,
    objects: &'static str,
    pub(crate) music: &'static str,
    pub(crate) row_length: f32,
    pub(crate) start_z: f32,
    pub(crate) recording: &'static str,
}

const LEVELS: [LevelDef; 2] = [
    LevelDef {
        terrain: include_str!("../assets/levels/level1.txt"),
        objects: include_str!("../assets/levels/level1_objects.txt"),
        music: "music/decisive_battle.ogg",
        row_length: 20.005,
        start_z: 28.9,
        recording: concat!(env!("CARGO_MANIFEST_DIR"), "/assets/levels/level1_recording.txt"),
    },
    LevelDef {
        terrain: include_str!("../assets/levels/level2.txt"),
        objects: include_str!("../assets/levels/level2_objects.txt"),
        music: "music/tropical_lagoon.ogg",
        row_length: 24.0,
        start_z: 40.7,
        recording: concat!(env!("CARGO_MANIFEST_DIR"), "/assets/levels/level2_recording.txt"),
    },
];

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum CurrentLevel {
    #[default]
    One,
    Two,
}

impl CurrentLevel {
    pub const ALL: [CurrentLevel; 2] = [CurrentLevel::One, CurrentLevel::Two];

    pub fn def(self) -> &'static LevelDef {
        &LEVELS[self as usize]
    }

    pub fn name(self) -> String {
        format!("Level {}", self as usize + 1)
    }
}

#[derive(Clone, Copy)]
struct Cell {
    height: f32,
    column: f32,
}

#[derive(Clone, Copy)]
enum FoodTexture {
    Palette,
    Cutout,
}

struct FoodMesh {
    mesh: Handle<Mesh>,
    texture: FoodTexture,
    outline: Handle<Mesh>,
    glow: Handle<Mesh>,
}

struct FoodAssets {
    meshes: Vec<FoodMesh>,
    palette: Handle<StandardMaterial>,
    cutout: Handle<StandardMaterial>,
    outline: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
}

struct PendingShell {
    source: Handle<Mesh>,
    shell: Handle<Mesh>,
    width: f32,
}

#[derive(Resource, Default)]
struct PendingShells(Vec<PendingShell>);

struct HydrantAssets {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

#[derive(Component)]
struct FoodModel {
    base_y: f32,
    phase: f32,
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
    app.init_resource::<PendingShells>()
        .init_resource::<CurrentLevel>()
        .add_systems(OnEnter(GameState::Game), spawn_level)
        .add_systems(
            Update,
            (build_shells, animate_food).run_if(in_state(GameState::Game)),
        );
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

fn cell_position(level: &LevelDef, row: usize, cell: Cell) -> Vec3 {
    Vec3::new(
        column_x(cell.column),
        cell.height,
        level.start_z - row as f32 * level.row_length,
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
    mut pending_shells: ResMut<PendingShells>,
    record_mode: Option<Res<RecordMode>>,
    current: Res<CurrentLevel>,
) {
    let level = current.def();
    let mut rows = parse_grid(level.terrain, "level", parse_cell);
    let objects = parse_grid(level.objects, "objects", |text, _| parse_object(text));
    if objects.len() != rows.len() {
        panic!(
            "objects layer has {} rows, expected {} to match the level",
            objects.len(),
            rows.len()
        );
    }

    if record_mode.is_some() {
        fill_holes(&mut rows);
    }

    spawn_road(
        &mut commands,
        &asset_server,
        &mut meshes,
        &mut materials,
        level,
        &rows,
    );

    if record_mode.is_some() {
        return;
    }

    let food = load_food(&asset_server, &meshes, &mut materials, &mut pending_shells);
    let hydrant = load_hydrant(&asset_server, &mut materials);
    for (row, (cells, objects)) in rows.iter().zip(&objects).enumerate() {
        for lane in 0..LANES {
            let Some(object) = objects[lane] else {
                continue;
            };
            let Some(cell) = cells[lane] else {
                panic!(
                    "objects row {}, lane {lane}: there's no road under it",
                    row + 1
                );
            };
            spawn_object(
                &mut commands,
                &mut meshes,
                &mut materials,
                &food,
                &hydrant,
                object,
                cell_position(level, row, cell),
            );
        }
    }
}

fn fill_holes(rows: &mut [Row]) {
    let mut height = 0.0;
    for row in rows {
        height = row
            .iter()
            .flatten()
            .map(|cell| cell.height)
            .reduce(f32::max)
            .unwrap_or(height);
        for (lane, cell) in row.iter_mut().enumerate() {
            cell.get_or_insert(Cell {
                height,
                column: lane as f32,
            });
        }
    }
}

fn spawn_road(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    level: &LevelDef,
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
    let barrier_mesh: Handle<Mesh> = asset_server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset(BARRIER_MODEL),
    );
    let barrier_material = materials.add(StandardMaterial {
        base_color_texture: Some(
            asset_server.load(GltfAssetLabel::Texture(0).from_asset(BARRIER_MODEL)),
        ),
        normal_map_texture: Some(
            asset_server.load(GltfAssetLabel::Texture(1).from_asset(BARRIER_MODEL)),
        ),
        flip_normal_map_y: true,
        occlusion_texture: Some(
            asset_server.load(GltfAssetLabel::Texture(2).from_asset(BARRIER_MODEL)),
        ),
        metallic: 0.0,
        perceptual_roughness: 0.9,
        ..default()
    });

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
                cell_position(level, start, near),
                cell_position(level, end, far),
            );

            for (side, edge_column) in [(-1.0, 0.0), (1.0, (LANES - 1) as f32)] {
                if near.column == edge_column && far.column == edge_column {
                    spawn_barrier(
                        commands,
                        &barrier_mesh,
                        &barrier_material,
                        side,
                        cell_position(level, start, near),
                        cell_position(level, end, far),
                    );
                }
            }

            start = end;
        }
    }
}

fn spawn_barrier(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<StandardMaterial>,
    side: f32,
    near: Vec3,
    far: Vec3,
) {
    let length = near.distance(far);
    let facing = Transform::from_translation((near + far) / 2.0).looking_to(far - near, Vec3::Y);
    let offset = facing.rotation * Vec3::new(side * LANE_WIDTH / 2.0, BARRIER_HEIGHT / 2.0, 0.0);

    let count = (length / BARRIER_MODEL_LENGTH).round().max(1.0);
    let piece_length = length / count;

    commands
        .spawn((
            RigidBody::Static,
            DespawnOnExit(GameState::Game),
            Collider::cuboid(BARRIER_THICKNESS, BARRIER_HEIGHT, length),
            facing.with_translation(facing.translation + offset),
            Visibility::default(),
        ))
        .with_children(|parent| {
            for index in 0..count as usize {
                let z = -length / 2.0 + piece_length * (index as f32 + 0.5);
                parent.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(0.0, -BARRIER_HEIGHT / 2.0, z)
                        .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
                        .with_scale(Vec3::new(piece_length / BARRIER_MODEL_LENGTH, 1.0, 1.0)),
                ));
            }
        });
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

fn load_food(
    asset_server: &AssetServer,
    meshes: &Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    pending_shells: &mut PendingShells,
) -> FoodAssets {
    let load_texture = |path: &'static str| {
        asset_server
            .load_builder()
            .with_settings(|settings: &mut ImageLoaderSettings| {
                settings.sampler = ImageSampler::nearest();
            })
            .load(path)
    };

    FoodAssets {
        meshes: FOODS
            .iter()
            .map(|&(name, texture)| {
                let mesh = asset_server.load(
                    GltfAssetLabel::Primitive {
                        mesh: 0,
                        primitive: 0,
                    }
                    .from_asset(format!("models/food/{name}.glb")),
                );
                let mut shell = |width| {
                    let shell = meshes.reserve_handle();
                    pending_shells.0.push(PendingShell {
                        source: mesh.clone(),
                        shell: shell.clone(),
                        width,
                    });
                    shell
                };
                let outline = shell(FOOD_OUTLINE_WIDTH);
                let glow = shell(FOOD_GLOW_WIDTH);
                FoodMesh {
                    mesh,
                    texture,
                    outline,
                    glow,
                }
            })
            .collect(),
        palette: materials.add(StandardMaterial {
            base_color_texture: Some(load_texture(FOOD_PALETTE_TEXTURE)),
            perceptual_roughness: 0.7,
            ..default()
        }),
        cutout: materials.add(StandardMaterial {
            base_color_texture: Some(load_texture(FOOD_CUTOUT_TEXTURE)),
            perceptual_roughness: 0.7,
            alpha_mode: AlphaMode::Mask(0.5),
            double_sided: true,
            cull_mode: None,
            ..default()
        }),
        outline: materials.add(StandardMaterial {
            base_color: FOOD_OUTLINE_COLOR,
            emissive: FOOD_OUTLINE_COLOR.to_linear() * FOOD_OUTLINE_EMISSIVE,
            unlit: true,
            cull_mode: Some(Face::Front),
            ..default()
        }),
        glow: materials.add(StandardMaterial {
            base_color: FOOD_OUTLINE_COLOR.with_alpha(FOOD_GLOW_ALPHA),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: Some(Face::Front),
            ..default()
        }),
    }
}

fn build_shells(mut pending: ResMut<PendingShells>, mut meshes: ResMut<Assets<Mesh>>) {
    if pending.0.is_empty() {
        return;
    }
    pending.0.retain(|entry| {
        let Some(source) = meshes.get(&entry.source) else {
            return true;
        };
        let Some(shell) = shell_mesh(source, entry.width) else {
            warn!("couldn't build an outline for {:?}", entry.source.path());
            return false;
        };
        meshes.insert(&entry.shell, shell).is_err()
    });
}

fn shell_mesh(source: &Mesh, width: f32) -> Option<Mesh> {
    let Ok(VertexAttributeValues::Float32x3(positions)) =
        source.try_attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return None;
    };
    let Ok(VertexAttributeValues::Float32x3(normals)) =
        source.try_attribute(Mesh::ATTRIBUTE_NORMAL)
    else {
        return None;
    };

    let key = |p: &[f32; 3]| p.map(|v| (v * 10_000.0).round() as i32);
    let mut smoothed: HashMap<[i32; 3], Vec3> = HashMap::new();
    for (position, normal) in positions.iter().zip(normals) {
        *smoothed.entry(key(position)).or_default() += Vec3::from_array(*normal);
    }

    let pushed: Vec<[f32; 3]> = positions
        .iter()
        .zip(normals)
        .map(|(position, normal)| {
            let direction = smoothed[&key(position)]
                .try_normalize()
                .unwrap_or(Vec3::from_array(*normal));
            (Vec3::from_array(*position) + direction * width).to_array()
        })
        .collect();

    let mut shell = source.clone();
    shell.insert_attribute(Mesh::ATTRIBUTE_POSITION, pushed);
    Some(shell)
}

fn load_hydrant(
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
) -> HydrantAssets {
    HydrantAssets {
        mesh: asset_server.load(
            GltfAssetLabel::Primitive {
                mesh: HYDRANT_MESH,
                primitive: 0,
            }
            .from_asset(STREET_PROPS_MODEL),
        ),
        material: materials.add(StandardMaterial {
            base_color_texture: Some(
                asset_server.load(GltfAssetLabel::Texture(0).from_asset(STREET_PROPS_MODEL)),
            ),
            normal_map_texture: Some(
                asset_server.load(GltfAssetLabel::Texture(3).from_asset(STREET_PROPS_MODEL)),
            ),
            metallic: 0.0,
            perceptual_roughness: 0.6,
            ..default()
        }),
    }
}

fn animate_food(time: Res<Time>, mut models: Query<(&mut Transform, &FoodModel)>) {
    let t = time.elapsed_secs();
    for (mut transform, model) in &mut models {
        let bob = 0.5 + 0.5 * (t * FOOD_BOB_SPEED + model.phase).sin();
        transform.translation.y = model.base_y + FOOD_BOB_HEIGHT * bob;
        transform.rotation = Quat::from_rotation_y(t * FOOD_SPIN_SPEED + model.phase);
    }
}

fn spawn_object(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    food: &FoodAssets,
    hydrant: &HydrantAssets,
    object: Object,
    ground: Vec3,
) {
    match object {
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
        Object::Blocker => {
            commands.spawn((
                RigidBody::Static,
                Collider::cylinder(HYDRANT_RADIUS, HYDRANT_HEIGHT),
                Transform::from_translation(ground + Vec3::Y * (HYDRANT_HEIGHT / 2.0)),
                Visibility::default(),
                DespawnOnExit(GameState::Game),
                children![(
                    Mesh3d(hydrant.mesh.clone()),
                    MeshMaterial3d(hydrant.material.clone()),
                    Transform::from_xyz(0.0, -HYDRANT_HEIGHT / 2.0, 0.0)
                        .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2))
                        .with_scale(Vec3::splat(HYDRANT_SCALE)),
                )],
            ));
        }
        Object::Food => {
            let index = RandomState::new().hash_one(()) as usize % food.meshes.len();
            let food_mesh = &food.meshes[index];
            let material = match food_mesh.texture {
                FoodTexture::Palette => food.palette.clone(),
                FoodTexture::Cutout => food.cutout.clone(),
            };
            let height = FOOD_HOVER + FOOD_SIZE + FOOD_BOB_HEIGHT;
            let base_y = FOOD_HOVER - height / 2.0;
            commands.spawn((
                RigidBody::Static,
                Sensor,
                Collider::cuboid(FOOD_SIZE, height, FOOD_SIZE),
                Transform::from_translation(ground + Vec3::Y * (height / 2.0)),
                Visibility::default(),
                DespawnOnExit(GameState::Game),
                FoodMarker,
                children![(
                    Mesh3d(food_mesh.mesh.clone()),
                    MeshMaterial3d(material),
                    Transform::from_xyz(0.0, base_y, 0.0).with_scale(Vec3::splat(FOOD_SCALE)),
                    FoodModel {
                        base_y,
                        phase: ground.z * 0.37 + ground.x,
                    },
                    children![
                        (
                            Mesh3d(food_mesh.outline.clone()),
                            MeshMaterial3d(food.outline.clone()),
                        ),
                        (
                            Mesh3d(food_mesh.glow.clone()),
                            MeshMaterial3d(food.glow.clone()),
                        ),
                    ],
                )],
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
