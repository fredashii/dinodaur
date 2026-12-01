use bevy::{audio::Volume as AudioVolume, prelude::*};

use super::{GameState, Volume};

const MENU_MUSIC: &str = "music/title_theme.ogg";
const GAME_MUSIC: &str = "music/decisive_battle.ogg";
const MAX_VOLUME_SETTING: f32 = 9.0;

#[derive(Component)]
struct Music;

pub fn music_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameState::Menu), play_menu_music)
        .add_systems(OnEnter(GameState::Game), play_game_music)
        .add_systems(Update, apply_volume_setting);
}

fn music_volume(volume: &Volume) -> AudioVolume {
    AudioVolume::Linear(volume.0 as f32 / MAX_VOLUME_SETTING)
}

fn play_menu_music(mut commands: Commands, asset_server: Res<AssetServer>, volume: Res<Volume>) {
    spawn_music(&mut commands, &asset_server, &volume, MENU_MUSIC, GameState::Menu);
}

fn play_game_music(mut commands: Commands, asset_server: Res<AssetServer>, volume: Res<Volume>) {
    spawn_music(&mut commands, &asset_server, &volume, GAME_MUSIC, GameState::Game);
}

fn spawn_music(
    commands: &mut Commands,
    asset_server: &AssetServer,
    volume: &Volume,
    path: &'static str,
    state: GameState,
) {
    commands.spawn((
        Music,
        AudioPlayer::new(asset_server.load(path)),
        PlaybackSettings::LOOP.with_volume(music_volume(volume)),
        DespawnOnExit(state),
    ));
}

fn apply_volume_setting(volume: Res<Volume>, mut sinks: Query<&mut AudioSink, With<Music>>) {
    if !volume.is_changed() {
        return;
    }
    for mut sink in &mut sinks {
        sink.set_volume(music_volume(&volume));
    }
}
