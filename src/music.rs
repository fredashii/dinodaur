use bevy::{audio::Volume as AudioVolume, prelude::*};

use super::{
    GamePhase, GameState, Volume,
    level::CurrentLevel,
};

const MENU_MUSIC: &str = "music/title_theme.ogg";
const MAX_VOLUME_SETTING: f32 = 9.0;

#[derive(Component)]
struct Music;

#[derive(Component)]
pub struct GameMusic;

#[derive(Resource)]
struct GameMusicHandles(Vec<Handle<AudioSource>>);

pub fn music_plugin(app: &mut App) {
    app.add_systems(Startup, load_game_music)
        .add_systems(OnEnter(GameState::Menu), play_menu_music)
        .add_systems(
            OnTransition {
                exited: GamePhase::PreGame,
                entered: GamePhase::InGame,
            },
            play_game_music,
        )
        .add_systems(OnEnter(GamePhase::PauseGame), pause_game_music)
        .add_systems(OnExit(GamePhase::PauseGame), resume_game_music)
        .add_systems(Update, apply_volume_setting);
}

fn load_game_music(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(GameMusicHandles(
        CurrentLevel::ALL
            .iter()
            .map(|level| asset_server.load(level.def().music))
            .collect(),
    ));
}

fn music_volume(volume: &Volume) -> AudioVolume {
    AudioVolume::Linear(volume.0 as f32 / MAX_VOLUME_SETTING)
}

fn play_menu_music(mut commands: Commands, asset_server: Res<AssetServer>, volume: Res<Volume>) {
    commands.spawn(music_bundle(asset_server.load(MENU_MUSIC), &volume, GameState::Menu));
}

fn play_game_music(
    mut commands: Commands,
    music: Res<GameMusicHandles>,
    volume: Res<Volume>,
    current: Res<CurrentLevel>,
) {
    commands.spawn((
        music_bundle(music.0[*current as usize].clone(), &volume, GameState::Game),
        GameMusic,
    ));
}

fn pause_game_music(sinks: Query<&AudioSink, With<GameMusic>>) {
    for sink in &sinks {
        sink.pause();
    }
}

fn resume_game_music(sinks: Query<&AudioSink, With<GameMusic>>) {
    for sink in &sinks {
        sink.play();
    }
}

fn music_bundle(source: Handle<AudioSource>, volume: &Volume, state: GameState) -> impl Bundle {
    (
        Music,
        AudioPlayer::new(source),
        PlaybackSettings::LOOP.with_volume(music_volume(volume)),
        DespawnOnExit(state),
    )
}

fn apply_volume_setting(volume: Res<Volume>, mut sinks: Query<&mut AudioSink, With<Music>>) {
    if !volume.is_changed() {
        return;
    }
    for mut sink in &mut sinks {
        sink.set_volume(music_volume(&volume));
    }
}
