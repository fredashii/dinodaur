use std::fs;

use bevy::prelude::*;

use super::{
    GamePhase, GameState,
    game::Player,
    level::{LANE_WIDTH, LANES, LEVEL_START_Z, ROW_LENGTH},
};

const RECORD_ENV: &str = "DINODAUR_RECORD";
const RECORDING_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/levels/level1_recording.txt"
);
const SAVE_EVERY_ROWS: usize = 8;

#[derive(Resource)]
pub struct RecordMode;

#[derive(Resource, Default)]
struct Recording {
    lanes: Vec<Option<f32>>,
    reached: Option<usize>,
    unsaved: usize,
}

pub fn recording_plugin(app: &mut App) {
    if std::env::var_os(RECORD_ENV).is_none() {
        return;
    }
    info!("recording lanes to {RECORDING_PATH}");
    app.insert_resource(RecordMode)
        .add_systems(OnEnter(GameState::Game), start_recording)
        .add_systems(Update, record_lane.run_if(in_state(GamePhase::InGame)))
        .add_systems(OnExit(GameState::Game), save_recording);
}

fn start_recording(mut commands: Commands) {
    let lanes = fs::read_to_string(RECORDING_PATH)
        .map(|text| text.lines().map(|line| line.trim().parse().ok()).collect())
        .unwrap_or_default();
    commands.insert_resource(Recording {
        lanes,
        ..default()
    });
}

fn record_lane(players: Query<&Transform, With<Player>>, recording: Option<ResMut<Recording>>) {
    let (Ok(transform), Some(mut recording)) = (players.single(), recording) else {
        return;
    };
    let row = ((LEVEL_START_Z - transform.translation.z) / ROW_LENGTH).round();
    if row < 0.0 {
        return;
    }
    let row = row as usize;
    let first_new = recording.reached.map_or(0, |reached| reached + 1);
    if row < first_new {
        return;
    }

    let lane = transform.translation.x / LANE_WIDTH + (LANES - 1) as f32 / 2.0;
    if recording.lanes.len() <= row {
        recording.lanes.resize(row + 1, None);
    }
    for slot in &mut recording.lanes[first_new..=row] {
        *slot = Some(lane);
    }
    recording.reached = Some(row);
    recording.unsaved += row + 1 - first_new;
    if recording.unsaved >= SAVE_EVERY_ROWS {
        write_recording(&recording);
        recording.unsaved = 0;
    }
}

fn save_recording(recording: Option<Res<Recording>>) {
    if let Some(recording) = recording {
        write_recording(&recording);
    }
}

fn write_recording(recording: &Recording) {
    let text: String = recording
        .lanes
        .iter()
        .map(|lane| match lane {
            Some(lane) => format!("{lane:.2}\n"),
            None => ".\n".to_string(),
        })
        .collect();
    if let Err(error) = fs::write(RECORDING_PATH, text) {
        warn!("couldn't save the recording to {RECORDING_PATH}: {error}");
    }
}
