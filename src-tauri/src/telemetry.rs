use acc_shared_memory_rs::enums::{AccRainIntensity, AccTrackGripStatus};
use acc_shared_memory_rs::ACCSharedMemory;

use chrono::{DateTime, Utc};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::io::{BufRead, BufReader, Write};
use std::process::Command;
use std::time::Duration;
use std::{fs, path};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::time::MissedTickBehavior;
use uuid::Uuid;

use crate::structs;
use structs::{ActiveTelemetryLap, AppState, CleanedTelemetryData, Game, Lap, Session, TrackLayout};

use crate::analysis;
use analysis::spawn_session_analysis;

use crate::training;
use training::spawn_workout_progress_check;

use crate::query;
use query::games::{get_game_by_id, get_game_by_state};
use query::sessions::save_session;
use query::track_layouts::get_track_layout_by_state;
use query::tracks::normalize_track_abbreviation;

use crate::utils;
use utils::{
    convert_acc_telemetry_data_to_cleaned_telemetry_data, convert_raw_acc_data_to_telemetry_data,
};

#[derive(serde::Deserialize)]
struct TelemetryTimestamp {
    timestamp: u64,
}

const ACC_SHARED_MEMORY_RETRY_INTERVAL: Duration = Duration::from_secs(1);
const ACC_SHARED_MEMORY_CONNECTION_TIMEOUT: Duration = Duration::from_secs(120);

#[cfg(windows)]
// the Windows timer resolution is set to 1 ms to improve the accuracy of the telemetry sampling rate
const WINDOWS_TIMER_RESOLUTION_MS: u32 = 1;

#[cfg(windows)]
struct WindowsTimerResolution;

#[cfg(windows)]
// Windows timer resolution implementation, as the tokio time limit is around 62-64 Hz
impl WindowsTimerResolution {
    fn request() -> Result<Self, u32> {
        // timeBeginPeriod accepts any u32 period and does not retain pointers
        // a successful request is paired with timeEndPeriod in this guard's Drop implementation
        let result = unsafe {
            windows_sys::Win32::Media::timeBeginPeriod(WINDOWS_TIMER_RESOLUTION_MS)
        };

        if result == windows_sys::Win32::Media::TIMERR_NOERROR {
            Ok(Self)
        } else {
            Err(result)
        }
    }
}

#[cfg(windows)]
impl Drop for WindowsTimerResolution {
    fn drop(&mut self) {
        // this guard is only created after a successful timeBeginPeriod call,
        // and uses the same period to release that request exactly once
        let result = unsafe {
            windows_sys::Win32::Media::timeEndPeriod(WINDOWS_TIMER_RESOLUTION_MS)
        };

        if result != windows_sys::Win32::Media::TIMERR_NOERROR {
            eprintln!(
                "Failed to restore the Windows timer resolution (error code {})",
                result
            );
        }
    }
}

// sampling rates for the telemetry listener
// low: 25ms, medium: 10ms, high: 5ms
// `#[serde(rename_all = "lowercase")]` means that the enum variants will be serialized and deserialized as lowercase strings
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SamplingRate {
    Low,
    Medium,
    High,
}

impl SamplingRate {
    fn interval(self) -> Duration {
        match self {
            Self::Low => Duration::from_millis(25),
            Self::Medium => Duration::from_millis(10),
            Self::High => Duration::from_millis(5),
        }
    }

    #[cfg(windows)]
    // low sampling rate is below the Windows limit so it's not affected
    fn requires_high_resolution_timer(self) -> bool {
        matches!(self, Self::Medium | Self::High)
    }
}

#[cfg(windows)]
fn request_high_resolution_timer(sampling_rate: SamplingRate) -> Option<WindowsTimerResolution> {
    if !sampling_rate.requires_high_resolution_timer() {
        return None;
    }

    match WindowsTimerResolution::request() {
        Ok(guard) => {
            println!(
                "Requested {} ms Windows timer resolution",
                WINDOWS_TIMER_RESOLUTION_MS
            );
            Some(guard)
        }
        Err(error) => {
            eprintln!(
                "Failed to request {} ms Windows timer resolution (error code {}); continuing with the system default",
                WINDOWS_TIMER_RESOLUTION_MS,
                error
            );
            None
        }
    }
}

#[tauri::command]
pub fn start_game(state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let game = {
        let db_connection = state.db_connection.lock().unwrap();
        get_game_by_id(&db_connection, &game_id)?
    };

    let location = game
        .location
        .as_ref()
        .ok_or_else(|| format!("{} does not have an installation location", game.name))?;
    let location_path = path::PathBuf::from(location);

    if !location_path.exists() {
        return Err(format!(
            "{} installation location does not exist: {}",
            game.name,
            location_path.display()
        ));
    }

    let executable_path = get_game_executable_path(&game, &location_path)
        .ok_or_else(|| format!("Could not find a launchable executable for {} at location {}", game.name, location_path.display()))?;

    // get the parent directory for the executable
    let working_directory = executable_path.parent().unwrap_or(location_path.as_path());

    // the process needs to start from the working directory, because some games
    // load configs, assets, dlls or other files from here
    Command::new(&executable_path)
        .current_dir(working_directory)
        .spawn()
        .map_err(|e| format!("Failed to start {}: {}", game.name, e))?;

    Ok(())
}

#[tauri::command]
pub async fn start_session(state: State<'_, AppState>, app_handle: AppHandle, sampling_rate: SamplingRate) -> Result<(), String> {
    {
        let mut current_session = state.session.lock().unwrap();

        // create new session
        *current_session = Some(Session {
            id: Uuid::new_v4().to_string(),
            user_id: None,
            game_id: "".to_string(),
            layout_id: "".to_string(),
            car_id: "".to_string(),
            status: "started".to_string(),
            length: 0,
            session_type: "".to_string(),
            is_online: false,
            started_at: Utc::now().to_rfc3339(),
            ended_at: "".to_string(),
            conditions: "".to_string(),
            average_temperature: 0.0,
            analysis_status: "not_started".to_string(),
            analysis_generated_at: None,
            reference_lap_id: None,
            analysis_metrics: vec![],
            analysis_feedback: vec![],
            laps: vec![],
        });

        println!("Session started");
        println!("Session details: {:#?}", current_session);
    }

    // will be updated in the future to handle multiple listeners,
    // for now it only calls the ACC shared memory listener
    start_shared_memory_listener(state, app_handle, sampling_rate).await
}

#[tauri::command]
pub async fn stop_session(state: State<'_, AppState>, app_handle: AppHandle) -> Result<(), String> {
    // will be updated in the future to handle multiple listeners,
    // for now it only calls the ACC shared memory listener
    stop_shared_memory_listener(&state).await?;

    // take the active telemetry file path and delete it if it exists
    // this is to prevent partial telemetry files from being left behind if the session is stopped
    let partial_telemetry_path = {
        let mut active_telemetry_file = state.active_telemetry_file.lock().unwrap();
        active_telemetry_file.take()
    };

    // delete the partial telemetry file if it exists
    if let Some(path) = partial_telemetry_path {
        delete_file_if_exists(&path)
            .map_err(|e| eprintln!("Failed to delete partial telemetry file: {}", e))
            .ok();
    }

    let mut session_to_analyze = None;
    {
        let mut current_session = state.session.lock().unwrap();
        let db_connection = state.db_connection.lock().unwrap();
        let game_abbreviation = state.session_game_name.lock().unwrap();
        let track_abbreviation = state.session_track_abbreviation.lock().unwrap();

        // if a session object exists, update the session
        if let Some(ses) = current_session.as_mut() {
            // if there are no laps recorded then just stop the session without saving the session
            // else save the session to the database
            if ses.laps.len() > 0 {
                ses.ended_at = Utc::now().to_rfc3339();

                // get the game and layout from the database by the session state
                let game: Game = get_game_by_state(&db_connection, &game_abbreviation)?;

                let mut layout_name: String = "GP".to_string();

                // ACC layout exceptions
                if game.abbreviation == "ACC" {
                    let normalized_track_abbreviation = normalize_track_abbreviation(&track_abbreviation);

                    layout_name = match normalized_track_abbreviation.as_str() {
                        "nurburgring" | "nuerburgring" | "nürburgring" => "24H".to_string(),
                        "paul_ricard" => "Without Mistral".to_string(),
                        "snetterton" => "300".to_string(),
                        _ => layout_name,
                    };
                }

                // get the layout from the database by the session state
                let layout: TrackLayout = get_track_layout_by_state(
                    &db_connection,
                    &track_abbreviation,
                    Some(layout_name),
                )?;

                let car_name = state.session_car_name.lock().unwrap().clone();

                ses.game_id = game.id;
                ses.layout_id = layout.id;
                ses.car_id = car_name;
                ses.status = "finished".to_string();

                let start = DateTime::parse_from_rfc3339(&ses.started_at)
                    .unwrap()
                    .with_timezone(&Utc);
                let end = DateTime::parse_from_rfc3339(&ses.ended_at)
                    .unwrap()
                    .with_timezone(&Utc);

                ses.length = (end - start).num_milliseconds();
                ses.session_type = state.session_type.lock().unwrap().clone();
                ses.is_online = *state.is_session_online.lock().unwrap();

                let mut average_conditions = ses.laps[0].clone().track_conditions;
                for lap in ses.laps.clone() {
                    if lap.track_conditions != average_conditions {
                        average_conditions = "changable".to_string();
                        break;
                    }
                }

                let mut sum_temperatures: f32 = 0.0;
                for lap in ses.laps.clone() {
                    sum_temperatures += lap.air_temperature;
                }
                let average_temperature = sum_temperatures / ses.laps.len() as f32;

                ses.conditions = average_conditions;
                ses.average_temperature = average_temperature;
                ses.analysis_status = "queued".to_string();

                println!("Session ended");
                println!("Session details: {:#?}", ses);

                // save the session to the database
                save_session(&db_connection, ses.clone())
                    .map_err(|error| {
                        eprintln!("Failed to save session: {error}");
                        error
                    })?;

                // if saving the session was successful then
                // set the session to analyze to the current session
                session_to_analyze = Some(ses.clone());
            }
        }
    }

    // if there is a session to analyze, spawn the session analysis task and the workout progress check
    if let Some(session) = session_to_analyze {
        spawn_session_analysis(
            app_handle.clone(),
            state.db_connection.clone(),
            session.clone(),
        );

        spawn_workout_progress_check(app_handle, state.db_connection.clone(), session);
    }

    Ok(())
}

fn get_game_executable_path(game: &Game, location: &path::Path) -> Option<path::PathBuf> {
    if location.is_file() {
        return Some(location.to_path_buf());
    }

    executable_candidates(game)
        .iter()
        .map(|candidate| location.join(candidate))
        .find(|candidate| candidate.is_file())
        .or_else(|| find_first_executable(location))
}

fn executable_candidates(game: &Game) -> Vec<&'static str> {
    match game.abbreviation.as_str() {
        "ACC" => vec![
            "acc.exe",
            "AC2.exe",
            "AC2\\Binaries\\Win64\\AC2-Win64-Shipping.exe",
        ],
        "LMU" => vec![
            "Le Mans Ultimate.exe",
            "Bin64\\Le Mans Ultimate.exe",
        ],
        "F1 20" => vec![
            "F1_2020_dx12.exe",
            "F1_2020.exe",
        ],
        _ => vec![],
    }
}

fn find_first_executable(directory: &path::Path) -> Option<path::PathBuf> {
    let entries = fs::read_dir(directory).ok()?;

    for entry in entries.flatten() {
        let entry_path = entry.path();

        if entry_path.is_file()
            && entry_path.extension().and_then(|extension| extension.to_str()) == Some("exe")
        {
            return Some(entry_path);
        }
    }

    None
}

// this is used to create a new telemetry file for each lap,
// so that the telemetry data can be stored in separate files for each lap
impl ActiveTelemetryLap {
    fn new(app_handle: &AppHandle, session_id: &str, lap_type: &str) -> Self {
        let lap_id = Uuid::new_v4().to_string();
        let path = get_lap_telemetry_path(app_handle, session_id, lap_type, &lap_id);

        Self {
            lap_id: lap_id,
            lap_type: lap_type.to_string(),
            path: path,
        }
    }
}

async fn start_shared_memory_listener(state: State<'_, AppState>, app_handle: AppHandle, sampling_rate: SamplingRate) -> Result<(), String> {
    let mut listener = state.listener.lock().unwrap();
    let session = state.session.clone();
    let active_telemetry_file = state.active_telemetry_file.clone();
    let session_type = state.session_type.clone();
    let is_session_online = state.is_session_online.clone();
    let session_game_name = state.session_game_name.clone();
    let session_track_abbreviation = state.session_track_abbreviation.clone();
    let session_car_name = state.session_car_name.clone();

    // if the listener is already running then return
    if listener.is_some() {
        println!("Tried to start ACC Shared Memory listener but it is already running");
        return Ok(());
    }

    // else start listening
    println!("Starting ACC Shared Memory listener with {} ms sampling rate...", sampling_rate.interval().as_millis());

    let handle = tauri::async_runtime::spawn(async move {
        // try to connect to the ACC Shared Memory with a timeout of 2 minutes, retrying every 1 second
        let connection_deadline =
            tokio::time::Instant::now() + ACC_SHARED_MEMORY_CONNECTION_TIMEOUT;

        let mut acc = loop {
            match ACCSharedMemory::new() {
                // if the connection is successful then break the loop and return the ACCSharedMemory instance
                Ok(acc) => break acc,
                Err(error) => {
                    // if the connection fails then check if the timeout has been reached
                    let now = tokio::time::Instant::now();

                    // if reached the timeout then emit an event to the frontend and return
                    if now >= connection_deadline {
                        let message = format!("Failed to connect to ACC Shared Memory: {}", error);
                        eprintln!("{}", message);
                        let _ = app_handle.emit("telemetry_connection_failed", message);
                        return;
                    }

                    // if not then wait for 1 second and retry
                    tokio::time::sleep(std::cmp::min(
                        ACC_SHARED_MEMORY_RETRY_INTERVAL,
                        connection_deadline - now,
                    ))
                    .await;
                }
            }
        };

        println!("Connected to ACC Shared Memory");

        let session_id = {
            let current_session = session.lock().unwrap();
            let Some(ses) = current_session.as_ref() else {
                eprintln!("Cannot start telemetry listener without an active session");
                return;
            };

            ses.id.clone()
        };

        let mut active_lap = ActiveTelemetryLap::new(&app_handle, &session_id, "out");
        {
            let mut active_file = active_telemetry_file.lock().unwrap();
            *active_file = Some(active_lap.path.clone());
        }

        let mut current_lap_number: i32 = 0;
        let mut is_current_lap_valid: bool = true;
        let mut last_sector_index: i32 = 0;
        let mut last_sector_times: Vec<i32> = vec![0,0,0];
        let mut is_first_telemetry_received = false;
        let mut previous_lap_time: Option<i32> = None;
        let mut is_first_timed_lap_started: bool = false;

        // keep the Windows timer-resolution request alive only while medium/high sampling is active
        // dropping or aborting this listener task automatically restores the previous resolution
        #[cfg(windows)]
        let _timer_resolution_guard = request_high_resolution_timer(sampling_rate);

        let mut sampling_interval = tokio::time::interval(sampling_rate.interval());
        // sets the behavior of the interval to skip ticks if the task is not ready to run, instead of delaying the next tick
        // this prevents the overhead of the listener trying to catch up with the interval if the task takes longer than the interval duration
        sampling_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            // wait for the next tick of the sampling interval based on the selected sampling rate
            sampling_interval.tick().await;

            match acc.read_shared_memory() {
                Ok(Some(raw)) => {
                    let telemetry = convert_raw_acc_data_to_telemetry_data(raw.clone());

                    if !is_first_telemetry_received {
                        // set the session type and online status from the first telemetry data received
                        {
                            let mut ses_type = session_type.lock().unwrap();
                            let mut is_ses_online = is_session_online.lock().unwrap();
                            let mut ses_game_name = session_game_name.lock().unwrap();
                            let mut ses_track_abbreviation = session_track_abbreviation.lock().unwrap();
                            let mut ses_car_name = session_car_name.lock().unwrap();

                            *ses_type = telemetry.session.session_type.clone().to_lowercase();
                            *is_ses_online = telemetry.static_info.is_online.clone();
                            *ses_game_name = telemetry.static_info.game_name.clone();
                            *ses_track_abbreviation = telemetry.static_info.track_name.clone();
                            *ses_car_name = telemetry.static_info.car_model.clone();
                        }

                        is_first_telemetry_received = true;
                    }

                    if let Ok(json) = serde_json::to_string(&telemetry) {
                        let _ = app_handle.emit("telemetry", json);
                    }

                    // if the first timed lap has not started yet, and the current lap time is less than the previous lap time,
                    // that means that the first timed lap has started now
                    if current_lap_number == 0
                        && !is_first_timed_lap_started
                        && previous_lap_time
                            .is_some_and(|prev| prev > telemetry.session.current_lap_time)
                        && telemetry.session.current_lap_time < 1000
                    {
                        is_first_timed_lap_started = true;

                        // if it's an outlap then compress the outlap telemetry file and create a new telemetry file for the timed lap
                        if active_lap.lap_type == "out" {
                            compress_file(&active_lap.path)
                                .map_err(|e| {
                                    eprintln!("Failed to compress outlap telemetry file: {}", e)
                                })
                                .ok();

                            active_lap = ActiveTelemetryLap::new(&app_handle, &session_id, "timed");

                            let mut active_file = active_telemetry_file.lock().unwrap();
                            *active_file = Some(active_lap.path.clone());
                        }
                    }

                    // update the previous lap time for the next iteration
                    previous_lap_time = Some(telemetry.session.current_lap_time);

                    // if the player enters to a new sector then set the previous sector's time
                    if last_sector_index != telemetry.session.current_sector {
                        last_sector_times[last_sector_index as usize] = telemetry.session.last_sector_time;
                        last_sector_index = telemetry.session.current_sector;
                    }

                    // if a new lap is started (so a lap is finished),
                    // send a lap completed event and rotate the active telemetry file
                    if current_lap_number < telemetry.session.completed_laps {
                        current_lap_number = telemetry.session.completed_laps;

                        let conditions = match raw.graphics.rain_intensity {
                            AccRainIntensity::NoRain => "dry",
                            AccRainIntensity::Drizzle => "damp",
                            _ => "wet",
                        };

                        let weather = match raw.graphics.rain_intensity {
                            AccRainIntensity::NoRain => "Dry".to_string(),
                            _ => raw.graphics.rain_intensity.to_string(),
                        };

                        let grip = match raw.graphics.track_grip_status {
                            AccTrackGripStatus::Green => "low",
                            AccTrackGripStatus::Fast => "medium",
                            AccTrackGripStatus::Optimum => "high",
                            _ => "low",
                        };

                        let wind_direction_in_degrees =
                            telemetry.session.wind_direction.to_degrees();
                        let wind_direction = match wind_direction_in_degrees {
                            0.0..=22.5 => "n",
                            22.5..=67.5 => "ne",
                            67.5..=112.5 => "e",
                            112.5..=157.5 => "se",
                            157.5..=202.5 => "s",
                            202.5..=247.5 => "sw",
                            247.5..=292.5 => "w",
                            292.5..=337.5 => "nw",
                            337.5..=360.0 => "n",
                            _ => "n",
                        };

                        {
                            let mut current_session = session.lock().unwrap();

                            // if a session object exists
                            if let Some(ses) = current_session.as_mut() {
                                // if the sector 3 time is 0 then we need to manually calculate that time
                                // this is a bug/malfunction of the ACC Shared Memory Lib
                                let sector2_time = last_sector_times[1] - last_sector_times[0];
                                let sector3_time = if last_sector_times[2] <= 0 {
                                    raw.graphics.last_time - last_sector_times[1]
                                } else {
                                    last_sector_times[2]
                                };

                                let lap = Lap {
                                    id: active_lap.lap_id.clone(),
                                    session_id: ses.id.clone(),
                                    lap_number: current_lap_number,
                                    lap_time: telemetry.session.last_lap_time,
                                    sector1_time: last_sector_times[0],
                                    sector2_time: sector2_time,
                                    sector3_time: sector3_time,
                                    is_valid: is_current_lap_valid,
                                    setup_id: None, // not supported
                                    track_conditions: conditions.to_string(),
                                    weather: weather,
                                    air_temperature: telemetry.physics.air_temp,
                                    track_temperature: telemetry.physics.road_temp,
                                    grip_level: grip.to_string(),
                                    rubber_level: 0.0, // not supported
                                    wind_speed: telemetry.session.wind_speed,
                                    wind_direction: wind_direction.to_string(),
                                };

                                // clone the lap object because of the emit after this
                                ses.laps.push(lap.clone());

                                // reset the lap validity
                                is_current_lap_valid = true;

                                // emit the finished lap to the frontend
                                let _ = app_handle.emit("lap_completed", &lap);
                            }
                        }

                        // compress the active telemetry file and create a new telemetry file for the next lap
                        compress_file(&active_lap.path)
                            .map_err(|e| {
                                eprintln!("Failed to compress timed lap telemetry file: {}", e)
                            })
                            .ok();

                        active_lap = ActiveTelemetryLap::new(&app_handle, &session_id, "timed");

                        let mut active_file = active_telemetry_file.lock().unwrap();
                        *active_file = Some(active_lap.path.clone());
                    }

                    // append the telemetry data to the active telemetry file
                    let mut cleaned_telemetry = convert_acc_telemetry_data_to_cleaned_telemetry_data(telemetry.clone());
                    cleaned_telemetry.session_id = session_id.clone();
                    cleaned_telemetry.lap_id = active_lap.lap_id.clone();
                    cleaned_telemetry.lap_type = active_lap.lap_type.clone();

                    append_telemetry_to_file(&active_lap.path, &cleaned_telemetry)
                        .map_err(|e| eprintln!("Failed to append telemetry to file: {}", e))
                        .ok();

                    // if the lap is invalid then update the invalid laps set
                    if !telemetry.session.is_valid_lap {
                        is_current_lap_valid = false;
                    }

                    // if a new lap is started but no lap is finished yet (outlap + first lap),
                    // reset the lap validity to true, so an invalid outlap does not affect
                    // the first lap's validity
                    if current_lap_number == 0 && telemetry.session.current_lap_time < 1000 {
                        is_current_lap_valid = true;
                    }
                }
                Ok(None) => {
                    // no telemetry is available yet
                    continue;
                }
                Err(e) => {
                    eprintln!("Shared Memory read error: {:?}", e);
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
            }
        }
    });

    *listener = Some(handle);
    Ok(())
}

async fn stop_shared_memory_listener(state: &State<'_, AppState>) -> Result<(), String> {
    let mut listener = state.listener.lock().unwrap();

    if let Some(handle) = listener.take() {
        println!("Stopping Shared Memory listener...");
        handle.abort();
    } else {
        println!("Tried to stop Shared Memory listener but it is not running");
    }

    Ok(())
}

#[tauri::command]
pub fn load_lap_telemetry(app_handle: AppHandle, lap_id: String) -> Result<Vec<CleanedTelemetryData>, String> {
    let path = find_timed_lap_telemetry_path(&app_handle, &lap_id)?
        .ok_or_else(|| format!("Telemetry file not found for lap {}", lap_id))?;

    let file = fs::File::open(&path).map_err(|e| e.to_string())?;
    let decoder = GzDecoder::new(file);
    let reader = BufReader::new(decoder);
    let mut telemetry_data = Vec::new();

    for (index, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;

        if line.trim().is_empty() {
            continue;
        }

        let telemetry = serde_json::from_str::<CleanedTelemetryData>(&line)
            .map_err(|e| format!("Malformed telemetry JSON on line {}: {}", index + 1, e))?;

        telemetry_data.push(telemetry);
    }

    Ok(telemetry_data)
}

// gets the time range (first and last timestamp) of the telemetry data for a given session
pub(crate) fn get_session_telemetry_time_range(app_handle: &AppHandle, session_id: &str) -> Result<Option<(u64, u64)>, String> {
    // determine the directory where telemetry files are stored
    let directory = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("telemetry");

    get_session_telemetry_time_range_in_directory(&directory, session_id)
}

// gets the time range (first and last timestamp) of the telemetry data within a specific directory
fn get_session_telemetry_time_range_in_directory(directory: &path::Path, session_id: &str) -> Result<Option<(u64, u64)>, String> {
    if !directory.exists() {
        return Ok(None);
    }

    let filename_prefix = format!("session_{session_id}_lap_");
    let mut first_timestamp: Option<u64> = None;
    let mut last_timestamp: Option<u64> = None;

    // iterate over all files in the directory and find the telemetry files for the given session
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        // get the path and the file name of the current directory entry
        let path = entry
            .map_err(|e| e.to_string())?
            .path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        // if it is not a telemetry file, or it does not match the expected session and lap pattern, skip it
        if !path.is_file()
            || !file_name.starts_with(&filename_prefix)
            || !file_name.ends_with(".jsonl.gz")
        {
            continue;
        }

        // open the telemetry file
        let file = fs::File::open(&path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(GzDecoder::new(file));

        // iterate over each line in the telemetry file
        for (index, line) in reader.lines().enumerate() {
            let line = line.map_err(|e| e.to_string())?;

            // skip empty lines
            if line.trim().is_empty() {
                continue;
            }

            let sample: TelemetryTimestamp = serde_json::from_str(&line).map_err(|e| {
                format!(
                    "Malformed telemetry JSON in '{}' on line {}: {e}",
                    path.display(),
                    index + 1
                )
            })?;

            // if the current sample is smaller/bigger than the existing first/last timestamp, update them accordingly
            first_timestamp = Some(first_timestamp.map_or(sample.timestamp, |value| value.min(sample.timestamp)));
            last_timestamp = Some(last_timestamp.map_or(sample.timestamp, |value| value.max(sample.timestamp)));
        }
    }

    // return the first and last timestamps as a tuple
    Ok(first_timestamp.zip(last_timestamp))
}

fn get_lap_telemetry_path(
    app_handle: &AppHandle,
    session_id: &str,
    lap_type: &str,
    lap_id: &str,
) -> path::PathBuf {
    let mut dir = app_handle
        .path()
        .app_data_dir()
        .expect("Failed to open app data directory");

    dir.push("telemetry");
    fs::create_dir_all(&dir).ok();
    dir.push(get_lap_telemetry_file_name(session_id, lap_type, lap_id));

    dir
}

pub(crate) fn find_timed_lap_telemetry_path(app_handle: &AppHandle, lap_id: &str) -> Result<Option<path::PathBuf>, String> {
    let mut dir = app_handle
        .path()
        .app_data_dir()
        .expect("Failed to open app data directory");

    dir.push("telemetry");

    if !dir.exists() {
        return Ok(None);
    }

    // the telemetry files are named like this: session_<session_id>_lap_timed_<lap_id>.jsonl.gz
    let expected_suffix = format!("_lap_timed_{}.jsonl.gz", lap_id);
    let entries = fs::read_dir(&dir).map_err(|e| e.to_string())?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();

        if !path.is_file() {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        // check if the file name matches the expected pattern for a timed lap telemetry file
        if file_name.starts_with("session_") && file_name.ends_with(&expected_suffix) {
            return Ok(Some(path));
        }
    }

    Ok(None)
}

fn get_lap_telemetry_file_name(session_id: &str, lap_type: &str, lap_id: &str) -> String {
    format!("session_{}_lap_{}_{}.jsonl", session_id, lap_type, lap_id)
}

fn append_telemetry_to_file(path: &path::PathBuf, telemetry: &CleanedTelemetryData) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;

    let json = serde_json::to_string(telemetry).map_err(|e| e.to_string())?;
    writeln!(file, "{}", json).map_err(|e| e.to_string())?;

    Ok(())
}

fn compress_file(path: &path::Path) -> Result<(), String> {
    let compressed_path = path.with_extension("jsonl.gz");
    let input = fs::File::open(path).map_err(|e| e.to_string())?;
    let output = fs::File::create(&compressed_path).map_err(|e| e.to_string())?;

    let mut encoder = GzEncoder::new(output, Compression::default());
    let mut reader = std::io::BufReader::new(input);
    std::io::copy(&mut reader, &mut encoder).map_err(|e| e.to_string())?;

    encoder.finish().map_err(|e| e.to_string())?;
    fs::remove_file(path).map_err(|e| e.to_string())?;

    println!("Telemetry file compressed");

    Ok(())
}

fn delete_file_if_exists(path: &path::Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }

    Ok(())
}
