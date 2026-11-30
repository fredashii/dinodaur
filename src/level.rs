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
const ROAD_LENGTH: f32 = 10000.0;

pub fn level_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Game), spawn_road);
}

fn lane_x(lane: usize) -> f32 {
    (lane as f32 - (LANES - 1) as f32 / 2.0) * LANE_WIDTH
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

    let lane_mesh: Handle<Mesh> = meshes.add(Rectangle::new(LANE_WIDTH, ROAD_LENGTH));

    for lane in 0..LANES {
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(texture_handle.clone()),
            uv_transform: Affine2::from_scale_angle_translation(
                Vec2::new(1.0 / LANES as f32, ROAD_LENGTH / ROAD_WIDTH),
                0.0,
                Vec2::new(lane as f32 / LANES as f32, 0.0),
            ),
            ..default()
        });

        commands.spawn((
            RigidBody::Static,
            DespawnOnExit(GameState::Game),
            Collider::cuboid(LANE_WIDTH, 0.05, ROAD_LENGTH),
            Transform::from_xyz(lane_x(lane), -0.05, 0.0),
            children![(
                Mesh3d(lane_mesh.clone()),
                MeshMaterial3d(material),
                Transform::from_xyz(0.0, 0.05, 0.0)
                    .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            )],
        ));
    }
}
