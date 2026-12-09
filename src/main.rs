use avian3d::{PhysicsPlugins, debug_render::PhysicsDebugPlugin, dynamics::integrator::Gravity};
use bevy::prelude::*;
use bevy_inspector_egui::{bevy_egui::EguiPlugin, quick::WorldInspectorPlugin};

// Animated sky for the game screen (src/galaxy.rs).
mod galaxy;
mod game;
mod level;
mod menu;
mod music;
mod recording;
mod splash;

const TEXT_COLOR: Color = Color::srgb_u8(47, 56, 42);

// Enum that will be used as a global state for the game
#[derive(Clone, Copy, Default, Eq, PartialEq, Debug, Hash, States)]
enum GameState {
    #[default]
    Splash,
    Menu,
    Game,
}

#[derive(SubStates, Clone, Copy, Default, Eq, PartialEq, Debug, Hash)]
#[source(GameState = GameState::Game)]
enum GamePhase {
    #[default]
    PreGame,
    InGame,
    PauseGame,
    Dying,
}

// One of the two settings that can be set through the menu. It will be a resource in the app
#[derive(Resource, Debug, PartialEq, Eq, Clone, Copy)]
enum DisplayQuality {
    Low,
    Medium,
    High,
}

#[derive(Component)]
struct Setting<T>(T);

// One of the two settings that can be set through the menu. It will be a resource in the app
#[derive(Resource, Debug, PartialEq, Eq, Clone, Copy)]
struct Volume(u32);

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((PhysicsPlugins::default()))
        .add_plugins(EguiPlugin::default())
        .add_plugins(WorldInspectorPlugin::new())
        .insert_resource(Gravity(Vec3::NEG_Y * 50.0))
        // Insert as resource the initial value for the settings resources
        .insert_resource(DisplayQuality::Medium)
        .insert_resource(Volume(7))
        // Declare the game state, whose starting value is determined by the `Default` trait
        .init_state::<GameState>()
        .add_sub_state::<GamePhase>()
        // Adds the plugins for each state
        .add_plugins((
            splash::splash_plugin,
            menu::menu_plugin,
            game::game_plugin,
            level::level_plugin,
            music::music_plugin,
            recording::recording_plugin,
            // Slowly rotates the skybox.
            galaxy::galaxy_plugin,
        ))
        .run();
}
