use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use chrono::Utc;
use uuid::Uuid;

use rusqlite::{params, Connection};
use serde_json::Value;
use tauri::State;

use crate::seed;
use seed::games::GAMES;

use crate::structs;
use structs::{AppState, Game, SeedGame, Setup, SetupValueWithoutId};

use crate::query;
use query::setups::{get_setup_by_source_path, save_setup, update_setup_from_source};
use query::tracks::get_track_by_abbreviation;

#[cfg(windows)]
// constant used to create a process without a window on Windows
// this is needed as we access the registry for tracking, and we don't want a console window to pop up
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug)]
struct LocalSetup {
    name: String,
    track_abbreviation: String,
    game_id: String,
    car_id: Option<String>,
    file: PathBuf,
    values: Vec<SetupValueWithoutId>,
    values_hash: String,
}

#[tauri::command]
pub async fn initialize_game_tracking(
    state: State<'_, AppState>,
    auto_detect_games: bool,
) -> Result<(), String> {
    // clone the database connection from the application state,
    //so it can be used in the blocking task without holding a lock on the main thread
    let db_connection = Arc::clone(&state.db_connection);

    // spawn a blocking task to track installed games and local setups
    // this is necessary to avoid blocking the main thread while performing potentially slow I/O operations
    tauri::async_runtime::spawn_blocking(move || {
        let mut conn = db_connection.lock().map_err(|e| e.to_string())?;

        let detected_games = track_installed_games(&conn, auto_detect_games)?;
        let detected_game_count = detected_games.len();

        track_local_setups(&mut conn, detected_games)?;

        tracing::info!(detected_game_count, "Game and setup scan completed");

        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn track_installed_games(
    conn: &Connection,
    auto_detect_games: bool,
) -> Result<Vec<Game>, String> {
    // if auto-detect is disabled, return an empty vector
    if !auto_detect_games {
        tracing::info!("Auto-detect is disabled, skipping game detection");
        return Ok(Vec::new());
    }

    let mut detected_games: Vec<Game> = Vec::new();

    // this can be expanded in the future to detect games from other sources
    detected_games.extend(detect_steam_games());

    filter_duplicate_detected_games(&mut detected_games);

    for detected_game in &detected_games {
        update_detected_game(conn, detected_game)?;
    }

    Ok(detected_games)
}

pub fn track_local_setups(conn: &mut Connection, detected_games: Vec<Game>) -> Result<(), String> {
    let mut local_setups: Vec<LocalSetup> = Vec::new();

    for game in detected_games {
        // get every setup file for every installed game
        let local_setups_by_game: Vec<LocalSetup> = track_local_setup_files_for_game(&game);

        // calculate the values and setup hashes for every setup
        for mut setup in local_setups_by_game {
            let (values, hash) = get_setup_value_hash_for_setup_file(&setup.file, &game);
            setup.values = values;
            setup.values_hash = hash;
            local_setups.push(setup);
        }
    }

    for mut loc_setup in local_setups {
        // convert this ACC track id to the base track id, because we need the
        // track here, and does not care about the layout
        if loc_setup.track_abbreviation == "nurburgring_24h" {
            loc_setup.track_abbreviation = "nurburgring".to_string();
        }
        let track_id = get_track_by_abbreviation(conn, &loc_setup.track_abbreviation)?.id;
        let source_path = canonical_setup_source_path(&loc_setup.file)?;

        match get_setup_by_source_path(conn, &source_path)? {
            Some(existing_setup) if existing_setup.values_hash == loc_setup.values_hash => {}
            Some(existing_setup) => {
                let setup = Setup {
                    id: existing_setup.id,
                    name: loc_setup.name,
                    user_id: existing_setup.user_id,
                    game_id: loc_setup.game_id,
                    track_id,
                    car_id: loc_setup.car_id,
                    conditions: existing_setup.conditions,
                    created_at: existing_setup.created_at,
                    last_updated_at: Utc::now().to_rfc3339(),
                    is_synced: false,
                    sync_excluded: existing_setup.sync_excluded,
                    sync_owner_id: existing_setup.sync_owner_id,
                    server_is_public: existing_setup.server_is_public,
                    source_path,
                    values_hash: loc_setup.values_hash,
                    values: loc_setup.values,
                };

                tracing::info!(
                    "updated setup: {}, {}, {}",
                    setup.id,
                    setup.name,
                    setup.values_hash
                );

                update_setup_from_source(conn, setup)?;
            }
            None => {
                let timestamp = Utc::now().to_rfc3339();
                let setup = Setup {
                    id: Uuid::new_v4().to_string(),
                    name: loc_setup.name,
                    user_id: None,
                    game_id: loc_setup.game_id,
                    track_id,
                    car_id: loc_setup.car_id,
                    conditions: "dry".to_string(), // not supported
                    created_at: timestamp.clone(),
                    last_updated_at: timestamp,
                    is_synced: false,
                    sync_excluded: false,
                    sync_owner_id: None,
                    server_is_public: None,
                    source_path,
                    values_hash: loc_setup.values_hash,
                    values: loc_setup.values,
                };

                tracing::info!(
                    "new setup: {}, {}, {}",
                    setup.id,
                    setup.name,
                    setup.values_hash
                );

                save_setup(conn, setup)?;
            }
        }
    }

    Ok(())
}

fn detect_steam_games() -> Vec<Game> {
    let mut games = Vec::new();

    for steam_root in get_steam_roots() {
        let library_roots = get_steam_library_roots(&steam_root);

        for library_root in library_roots {
            let steamapps_path = library_root.join("steamapps");

            let Ok(entries) = fs::read_dir(&steamapps_path) else {
                continue;
            };

            // go through every entry (item) in the directory
            for entry in entries.flatten() {
                let entry_path = entry.path();

                // if it's not an app manifest, continue
                if !is_steam_appmanifest(&entry_path) {
                    continue;
                }

                let Ok(manifest) = fs::read_to_string(entry_path) else {
                    continue;
                };

                // get the key-value pairs from the manifest file
                let fields = parse_steam_key_values(&manifest);
                let Some(manifest_name) = get_steam_field_by_key(&fields, "name") else {
                    continue;
                };

                // if the game is not one of the seed (supported) games, continue
                let Some(game) = seed_game_by_name(&manifest_name) else {
                    continue;
                };

                let install_dir = get_steam_field_by_key(&fields, "installdir")
                    .unwrap_or_else(|| game.name.to_string());
                let location = steamapps_path.join("common").join(install_dir);

                let version = get_steam_field_by_key(&fields, "buildid").unwrap();

                if location.exists() {
                    games.push(Game {
                        id: game.id.to_string(),
                        name: game.name.to_string(),
                        abbreviation: game.abbreviation.to_string(),
                        location: Some(location.to_string_lossy().to_string()),
                        is_auto_detected: true,
                        version: Some(version),
                    });
                }
            }
        }
    }

    games
}

fn get_steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    // get the Steam root folders from the Windows registry
    roots.extend(get_steam_roots_from_registry());

    // get the Steam root folders from the environment variables
    if let Some(program_files_x86) = env_path("ProgramFiles(x86)") {
        roots.push(program_files_x86.join("Steam"));
    }

    if let Some(program_files) = env_path("ProgramFiles") {
        roots.push(program_files.join("Steam"));
    }

    // fallbacks for the root folders
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    roots.push(PathBuf::from(r"C:\Program Files\Steam"));

    // filter out the duplicate roots
    filter_duplicate_paths(&mut roots);

    // return the existing (valid) root paths
    roots.retain(|path| path.try_exists().is_ok());
    roots
}

#[cfg(windows)]
fn get_steam_roots_from_registry() -> Vec<PathBuf> {
    let registry_values = [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ];

    // query the registry for the Steam root folders and return them as PathBufs
    registry_values
        .iter()
        .filter_map(|(key, value)| get_registry_string_value(key, value))
        .map(PathBuf::from)
        .collect()
}

#[cfg(not(windows))]
fn get_steam_roots_from_registry() -> Vec<PathBuf> {
    vec![]
}

#[cfg(windows)]
fn get_registry_string_value(key: &str, value: &str) -> Option<String> {
    // use the `reg` command to query the Windows registry for the given key and value
    // /v specifies that we want to query a specific value, and not the whole key
    let output = std::process::Command::new("reg")
        .args(["query", key, "/v", value])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    // parse the output to find the value of the registry entry
    let stdout = String::from_utf8_lossy(&output.stdout);

    for line in stdout.lines() {
        // the line must contain the value name and the type "REG_SZ" to be valid
        if !line.contains(value) || !line.contains("REG_SZ") {
            continue;
        }

        // the line format is: <key> <type> <value>, so we split by "REG_SZ" to get the value
        // e.g. "    SteamPath    REG_SZ    C:\Program Files (x86)\Steam"
        let Some((_, registry_value)) = line.split_once("REG_SZ") else {
            continue;
        };

        let registry_value = registry_value.trim();

        if !registry_value.is_empty() {
            return Some(registry_value.to_string());
        }
    }

    None
}

fn get_steam_library_roots(steam_root: &Path) -> Vec<PathBuf> {
    let mut library_roots = vec![steam_root.to_path_buf()];

    // the libraryfolders.vdf contains all configured game library folders
    let library_file = steam_root.join("steamapps").join("libraryfolders.vdf");

    if let Ok(content) = fs::read_to_string(library_file) {
        for (key, value) in parse_steam_key_values(&content) {
            if key == "path" {
                library_roots.push(PathBuf::from(value.replace("\\\\", "\\")));
            }
        }
    }

    filter_duplicate_paths(&mut library_roots);
    library_roots
}

fn env_path(key: &str) -> Option<PathBuf> {
    env::var_os(key).map(PathBuf::from)
}

fn filter_duplicate_paths(paths: &mut Vec<PathBuf>) {
    let mut unique_paths: Vec<PathBuf> = Vec::new();

    for path in paths.drain(..) {
        if unique_paths.iter().any(|unique_path| unique_path == &path) {
            continue;
        }

        unique_paths.push(path);
    }

    *paths = unique_paths;
}

fn filter_duplicate_detected_games(games: &mut Vec<Game>) {
    let mut unique_games: Vec<Game> = Vec::new();

    for game in games.drain(..) {
        if unique_games.iter().any(|unique_game| {
            unique_game.abbreviation == game.abbreviation && unique_game.location == game.location
        }) {
            continue;
        }

        unique_games.push(game);
    }

    *games = unique_games;
}

fn parse_steam_key_values(content: &str) -> Vec<(String, String)> {
    let mut values = Vec::new();

    for line in content.lines() {
        let quoted: Vec<&str> = line.split('"').collect();

        // if the line has two quoted strings, then
        // [1] is the key, [3] is the value
        // e.g. "path" "E:\\SteamLibrary"
        if quoted.len() >= 4 {
            values.push((quoted[1].to_string(), quoted[3].to_string()));
        }
    }

    values
}

fn get_steam_field_by_key(fields: &[(String, String)], key: &str) -> Option<String> {
    fields
        .iter()
        .find(|(field_key, _)| field_key == key)
        .map(|(_, value)| value.clone())
}

fn is_steam_appmanifest(path: &Path) -> bool {
    let Some(file_name) = path.file_name().and_then(|file_name| file_name.to_str()) else {
        return false;
    };

    file_name.starts_with("appmanifest")
        && path.extension().and_then(|extension| extension.to_str()) == Some("acf")
}

fn seed_game_by_name(name: &str) -> Option<&'static SeedGame> {
    GAMES
        .iter()
        .find(|game| normalize_name(game.name) == normalize_name(name))
}

fn normalize_name(name: &str) -> String {
    name.to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect()
}

fn update_detected_game(conn: &Connection, game: &Game) -> Result<(), String> {
    // update the game if the location or version was null or not equal to the current value
    conn.execute(
        "
            UPDATE games
            SET
                location = ?1,
                is_auto_detected = 1,
                version = COALESCE(?2, version)
            WHERE
                id = ?3
                AND (
                    location IS NULL
                    OR location <> ?1
                    OR is_auto_detected <> 1
                    OR version IS NULL
                    OR version <> ?2
                )
        ",
        params![game.location, game.version, game.id],
    )
    .map_err(|e| e.to_string())?;

    Ok(())
}

fn track_local_setup_files_for_game(game: &Game) -> Vec<LocalSetup> {
    let setup_files = match game.abbreviation.as_str() {
        "ACC" => track_acc_setups(game),
        "LMU" => track_lmu_setups(game),
        _ => vec![],
    };

    setup_files
}

fn track_acc_setups(game: &Game) -> Vec<LocalSetup> {
    let mut local_setups = Vec::new();

    for setup_root in get_acc_setups_roots() {
        collect_acc_setup_files(&setup_root, game, &mut local_setups);
    }

    local_setups
}

fn get_acc_setups_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    // the current user's profile directory
    // the ACC setup structure:
    // Documents/Assetto Corsa Competizione/Setups/[CAR_ID]/[TRACK_ABBREVIATION]
    if let Some(user_profile) = env_path("USERPROFILE") {
        roots.push(
            user_profile
                .join("Documents")
                .join("Assetto Corsa Competizione")
                .join("Setups"),
        );

        // OneDrive directory inside the USERPROFILE directory
        roots.push(
            user_profile
                .join("OneDrive")
                .join("Documents")
                .join("Assetto Corsa Competizione")
                .join("Setups"),
        );
    }

    // OneDrive directory
    if let Some(one_drive) = env_path("OneDrive") {
        roots.push(
            one_drive
                .join("Documents")
                .join("Assetto Corsa Competizione")
                .join("Setups"),
        );
    }

    filter_duplicate_paths(&mut roots);
    roots.retain(|path| path.is_dir());
    roots
}

fn collect_acc_setup_files(setup_root: &Path, game: &Game, local_setups: &mut Vec<LocalSetup>) {
    // the ACC setup structure inside the Setups folder:
    // [CAR_ID]/[TRACK_ABBREVIATION]/[SETUP_NAME].json
    let Ok(car_entries) = fs::read_dir(setup_root) else {
        return;
    };

    for car_entry in car_entries.flatten() {
        let car_path = car_entry.path();

        if !car_path.is_dir() {
            continue;
        }

        // saving the car id
        let Some(car_id) = car_path
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .map(|file_name| file_name.to_string())
        else {
            continue;
        };

        let Ok(track_entries) = fs::read_dir(&car_path) else {
            continue;
        };

        for track_entry in track_entries.flatten() {
            let track_path = track_entry.path();

            if !track_path.is_dir() {
                continue;
            }

            // saving the track abbreviation
            let Some(track_abbreviation) = track_path
                .file_name()
                .and_then(|file_name| file_name.to_str())
                .map(|file_name| file_name.to_string())
            else {
                continue;
            };

            // collecting all ACC setup files for the given track
            // this amends the original local_setups vector
            collect_acc_setup_files_for_track(
                &track_path,
                game,
                &car_id,
                &track_abbreviation,
                local_setups,
            );
        }
    }
}

fn collect_acc_setup_files_for_track(
    track_path: &Path,
    game: &Game,
    car_id: &str,
    track_abbreviation: &str,
    local_setups: &mut Vec<LocalSetup>,
) {
    let Ok(setup_entries) = fs::read_dir(track_path) else {
        return;
    };

    for setup_entry in setup_entries.flatten() {
        let setup_path = setup_entry.path();

        let is_json_file = setup_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));

        // ACC setups files are valid JSON files
        if !setup_path.is_file() || !is_json_file {
            continue;
        }

        // saving the setup name
        let Some(name) = setup_path
            .file_stem()
            .and_then(|file_name| file_name.to_str())
            .map(|file_name| file_name.to_string())
        else {
            continue;
        };

        local_setups.push(LocalSetup {
            name,
            track_abbreviation: track_abbreviation.to_string(),
            game_id: game.id.clone(),
            car_id: Some(car_id.to_string()),
            file: setup_path,
            values: vec![],
            values_hash: "".to_string(),
        });
    }
}

fn track_lmu_setups(game: &Game) -> Vec<LocalSetup> {
    let mut local_setups = Vec::new();

    let Some(location) = &game.location else {
        return local_setups;
    };

    // the LMU setup structure:
    // [Steam root folder]/steamapps/common/Le Mans Ultimate/UserData/player/Settings/[TRACK_ABBREVIATION]
    // so we use the game root folder to start from (game.location)
    let setup_root = PathBuf::from(location)
        .join("UserData")
        .join("player")
        .join("Settings");

    collect_lmu_setup_files(&setup_root, game, &mut local_setups);

    local_setups
}

fn collect_lmu_setup_files(setup_root: &Path, game: &Game, local_setups: &mut Vec<LocalSetup>) {
    // the LMU setup structure inside the Settings folder:
    // [TRACK_ABBREVIATION]/[SETUP_NAME].svm
    let Ok(track_entries) = fs::read_dir(setup_root) else {
        return;
    };

    for track_entry in track_entries.flatten() {
        let track_path = track_entry.path();

        if !track_path.is_dir() {
            continue;
        }

        // saving the track abbreviation
        let Some(track_abbreviation) = track_path
            .file_name()
            .and_then(|file_name| file_name.to_str())
            .map(|file_name| file_name.to_string())
        else {
            continue;
        };

        collect_lmu_setup_files_for_track(&track_path, game, &track_abbreviation, local_setups);
    }
}

fn collect_lmu_setup_files_for_track(
    track_path: &Path,
    game: &Game,
    track_abbreviation: &str,
    local_setups: &mut Vec<LocalSetup>,
) {
    let Ok(setup_entries) = fs::read_dir(track_path) else {
        return;
    };

    for setup_entry in setup_entries.flatten() {
        let setup_path = setup_entry.path();

        let is_svm_file = setup_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svm"));

        // LMU setup files are valid SVM files
        if !setup_path.is_file() || !is_svm_file {
            continue;
        }

        // saving the setup name
        let Some(name) = setup_path
            .file_stem()
            .and_then(|file_name| file_name.to_str())
            .map(|file_name| file_name.to_string())
        else {
            continue;
        };

        local_setups.push(LocalSetup {
            name,
            track_abbreviation: track_abbreviation.to_string(),
            game_id: game.id.clone(),
            car_id: None,
            file: setup_path,
            values: vec![],
            values_hash: "".to_string(),
        });
    }
}

fn get_setup_value_hash_for_setup_file(
    setup_file: &PathBuf,
    game: &Game,
) -> (Vec<SetupValueWithoutId>, String) {
    let setup_values = parse_setup_file(setup_file, game);

    (
        setup_values.clone(),
        calculate_setup_value_hash(setup_values),
    )
}

/**
 * Returns the canonicalized absolute path of the setup file.
 *
 * # Arguments
 * * `setup_file` - The path to the setup file.
 *
 * # Returns
 * The canonicalized absolute path of the setup file, or an error message if the process fails.
 */
fn canonical_setup_source_path(setup_file: &Path) -> Result<String, String> {
    fs::canonicalize(setup_file)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|e| {
            format!(
                "Failed to canonicalize setup path {}: {e}",
                setup_file.display(),
            )
        })
}

fn parse_setup_file(setup_file: &PathBuf, game: &Game) -> Vec<SetupValueWithoutId> {
    let setup_values = match game.abbreviation.as_str() {
        "ACC" => parse_acc_setup(setup_file),
        "LMU" => parse_lmu_setup(setup_file),
        _ => vec![],
    };

    setup_values
}

fn parse_acc_setup(setup_file: &PathBuf) -> Vec<SetupValueWithoutId> {
    let Ok(content) = fs::read_to_string(setup_file) else {
        return vec![];
    };

    let Ok(setup_json) = serde_json::from_str::<Value>(&content) else {
        return vec![];
    };

    let mut setup_values = Vec::new();

    // ACC stores real setup values under these two roots. Top-level metadata
    // like carName and trackBopType is intentionally ignored.
    for setup_section in ["basicSetup", "advancedSetup"] {
        let Some(sections) = setup_json
            .get(setup_section)
            .and_then(|value| value.as_object())
        else {
            continue;
        };

        for (section_category, section_value) in sections {
            // map the ACC categories to normalized categories
            let Some(category) = acc_setup_category(section_category) else {
                continue;
            };

            collect_acc_setup_values(category, "", section_value, &mut setup_values);
        }
    }

    setup_values
}

fn acc_setup_category(section_category: &str) -> Option<&'static str> {
    match section_category {
        "tyres" => Some("Tyres"),
        "alignment" => Some("Suspension"),
        "electronics" => Some("Electronics"),
        "strategy" => Some("Strategy"),
        "mechanicalBalance" => Some("Mechanical"),
        "dampers" => Some("Dampers"),
        "aeroBalance" => Some("Aero"),
        "drivetrain" => Some("Drive"),
        _ => None,
    }
}

fn collect_acc_setup_values(
    category: &str,
    key: &str,
    value: &Value,
    setup_values: &mut Vec<SetupValueWithoutId>,
) {
    match value {
        // if it's an actual key-value pair
        // e.g. "Fuel": 63
        Value::Number(number) => {
            let Some(value) = number.as_f64() else {
                return;
            };

            if key.is_empty() {
                return;
            }

            setup_values.push(SetupValueWithoutId {
                category: category.to_string(),
                key: key.to_string(),
                value: value as f32,
                unit: None, // not supported
                additional_value: None,
            });
        }
        // if it's a key-array pair, which represents grouped setup values
        // e.g. "Tyre Pressure": [ 49, 49, 51, 51 ]
        Value::Array(items) => {
            collect_acc_setup_array_values(category, key, items, setup_values);
        }
        // if it's a key-object pair, which can have additional containers
        // e.g. nested values like "pitStrategy" or "fuelToAdd" are recursively processed
        Value::Object(object) => {
            for (child_key, child_value) in object {
                let normalized_key = key_to_setup_key(child_key);
                let full_key = join_setup_key(key, &normalized_key);

                collect_acc_setup_values(category, &full_key, child_value, setup_values);
            }
        }
        _ => {}
    }
}

fn collect_acc_setup_array_values(
    category: &str,
    key: &str,
    items: &[Value],
    setup_values: &mut Vec<SetupValueWithoutId>,
) {
    for (index, item) in items.iter().enumerate() {
        match item {
            // if it's an actual key-value pair
            Value::Number(number) => {
                let Some(value) = number.as_f64() else {
                    continue;
                };

                // e.g. tyrePressure[0] becomes "Tyre Pressure LF"
                let position_label = acc_array_position_label(items.len(), index);
                let key = join_setup_key(key, &position_label);

                setup_values.push(SetupValueWithoutId {
                    category: category.to_string(),
                    key,
                    value: value as f32,
                    unit: None, // not supported
                    additional_value: None,
                });
            }
            // if it's a nested object or array, e.g. "pitStrategy"
            Value::Object(_) | Value::Array(_) => {
                let index_key = join_setup_key(key, &(index + 1).to_string());
                collect_acc_setup_values(category, &index_key, item, setup_values);
            }
            _ => {}
        }
    }
}

fn acc_array_position_label(array_length: usize, index: usize) -> String {
    // four-value arrays are usually LF/RF/LR/RR wheel values,
    // two-value arrays are usually front/rear axle values
    match (array_length, index) {
        (4, 0) => "LF".to_string(),
        (4, 1) => "RF".to_string(),
        (4, 2) => "LR".to_string(),
        (4, 3) => "RR".to_string(),
        (2, 0) => "Front".to_string(),
        (2, 1) => "Rear".to_string(),
        _ => (index + 1).to_string(),
    }
}

fn join_setup_key(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{} {}", prefix, key)
    }
}

fn key_to_setup_key(key: &str) -> String {
    // converts camelcase keys into uppercase and adds spaces
    // e.g. "toeOutLinear" -> "Toe Out Linear", "casterLF" -> "Caster LF"
    let characters: Vec<char> = key.chars().collect();
    let mut words = Vec::new();
    let mut current_word = String::new();

    for (index, character) in characters.iter().enumerate() {
        if index > 0 && should_start_new_setup_key_word(&characters, index) {
            words.push(current_word);
            current_word = String::new();
        }

        current_word.push(*character);
    }

    if !current_word.is_empty() {
        words.push(current_word);
    }

    // each word keeps its internal casing, so abbreviations like LF/RF stay
    // uppercase after the first-letter capitalization
    words
        .into_iter()
        .map(|word| capitalize_setup_key_word(&word))
        .collect::<Vec<String>>()
        .join(" ")
}

fn should_start_new_setup_key_word(characters: &[char], index: usize) -> bool {
    // indicates if a new word should be started
    let previous = characters[index - 1];
    let current = characters[index];
    let next = characters.get(index + 1).copied();

    // word breaks only happen before uppercase letters
    if !current.is_ascii_uppercase() {
        return false;
    }

    // split normal camelCase boundaries: toeOut -> toe | Out,
    // split digit-to-word boundaries: tC1Map -> t C1 | Map,
    // split before the last uppercase in an acronym run when a lowercase
    // follows: LFPressure -> LF | Pressure, but casterLF stays caster | LF
    previous.is_ascii_lowercase()
        || previous.is_ascii_digit()
        || (previous.is_ascii_uppercase()
            && next.is_some_and(|character| character.is_ascii_lowercase()))
}

fn capitalize_setup_key_word(word: &str) -> String {
    // makes the first character uppercase in the given word
    let mut characters = word.chars();

    let Some(first_character) = characters.next() else {
        return String::new();
    };

    format!(
        "{}{}",
        first_character.to_ascii_uppercase(),
        characters.collect::<String>()
    )
}

fn parse_lmu_setup(setup_file: &PathBuf) -> Vec<SetupValueWithoutId> {
    let Ok(content) = fs::read_to_string(setup_file) else {
        return vec![];
    };

    let mut setup_values = Vec::new();
    let mut should_parse = false;
    let mut current_category: Option<&str> = None;

    for line in content.lines() {
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        if let Some(section_name) = lmu_setup_section_name(line) {
            // LMU files can contain some metadata before [GENERAL]
            // the actual setup sections start there, so everything before that is ignored
            if section_name.eq_ignore_ascii_case("GENERAL") {
                should_parse = true;
            }

            current_category = if should_parse {
                lmu_setup_category(&section_name)
            } else {
                None
            };

            continue;
        }

        if !should_parse {
            continue;
        }

        let Some(category) = current_category else {
            continue;
        };

        let Some((key, value)) = line.split_once('=') else {
            continue;
        };

        let key = key_to_setup_key(key.trim());
        let (values, additional_value) = parse_lmu_setup_number_values(value);

        for (index, value) in values.iter().enumerate() {
            let key = if values.len() == 1 {
                key.clone()
            } else {
                join_setup_key(&key, &(index + 1).to_string())
            };

            setup_values.push(SetupValueWithoutId {
                category: category.to_string(),
                key,
                value: *value,
                additional_value: Some(additional_value.clone()),
                unit: None, // not supported
            });
        }
    }

    setup_values
}

fn lmu_setup_section_name(line: &str) -> Option<String> {
    // strips the [] brackets from the current row and return the inner content
    let section_name = line.strip_prefix('[')?.strip_suffix(']')?;

    Some(section_name.trim().to_string())
}

fn lmu_setup_category(section_category: &str) -> Option<&'static str> {
    match section_category.to_ascii_lowercase().as_str() {
        "suspension" => Some("Suspension"),
        "controls" => Some("Electronics"),
        "engine" => Some("Electronics"),
        "general" => Some("Strategy"),
        "leftfender" => Some("Aero"),
        "rightfender" => Some("Aero"),
        "frontwing" => Some("Aero"),
        "rightwing" => Some("Aero"),
        "bodyaero" => Some("Aero"),
        "driveline" => Some("Drive"),
        "frontleft" => Some("Front Left"),
        "frontright" => Some("Front Right"),
        "rearleft" => Some("Rear Left"),
        "rearright" => Some("Rear Right"),
        "basic" => Some("Other"),
        _ => None,
    }
}

fn parse_lmu_setup_number_values(value: &str) -> (Vec<f32>, String) {
    let (value, additional_value) = split_lmu_setup_value_parts(value);
    let value = value.trim();

    if value.is_empty() || value.starts_with('"') {
        return (vec![], additional_value);
    }

    // if the value is a tuple or list, then split them to single values
    // e.g. "SomeSetting=(1,2,3)" will become:
    // Some Setting 1 = 1.0
    // Some Setting 2 = 2.0
    // Some Setting 3 = 3.0
    if value.starts_with('(') && value.ends_with(')') {
        let values = value
            .trim_start_matches('(')
            .trim_end_matches(')')
            .split(',')
            .filter_map(|part| part.trim().parse::<f32>().ok())
            .collect();

        return (values, additional_value);
    }

    let values = value
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<f32>().ok())
        .map(|value| vec![value])
        .unwrap_or_default();

    (values, additional_value)
}

fn split_lmu_setup_value_parts(value: &str) -> (&str, String) {
    // handles normal lines and comments as well
    // e.g. "BrakePressureSetting=77//117 kgf (98%)" => (77, "117 kgf (98%)")
    // or "BrakePressureSetting=77; some comment" => (77, "")
    let Some((value, additional_value)) = value.split_once("//") else {
        return (value.split(';').next().unwrap_or(value), String::new());
    };

    (
        value.split(';').next().unwrap_or(value),
        additional_value.trim().to_string(),
    )
}

fn calculate_setup_value_hash(mut values: Vec<SetupValueWithoutId>) -> String {
    // sort the setup values so the hash does not depend on parser or file ordering
    // first sort them by category and then by key
    values.sort_by(|a, b| a.category.cmp(&b.category).then(a.key.cmp(&b.key)));

    // the FNV-1a 64-bit offset basis
    let mut hash = 0xcbf29ce484222325_u64;

    for value in values {
        // feed every identifying field into the hash
        write_hash_part(&mut hash, &value.category);
        write_hash_part(&mut hash, &value.key);
        write_hash_part(&mut hash, &canonical_float_bits(value.value).to_string());
        // feed the additional value and the unit into the hash if they exist
        write_optional_hash_part(&mut hash, value.additional_value.as_deref());
        write_optional_hash_part(&mut hash, value.unit.as_deref());
    }

    format!("{:016x}", hash)
}

fn canonical_float_bits(value: f32) -> u32 {
    // treat -0.0 and 0.0 as the same setup value before hashing
    // in Rust, just as in math, 0.0 equals -0.0
    if value == 0.0 {
        0.0_f32.to_bits()
    } else {
        value.to_bits()
    }
}

fn write_hash_part(hash: &mut u64, value: &str) {
    const FNV_PRIME: u64 = 0x100000001b3;

    // FNV-1a hashing over every byte
    for byte in value.as_bytes() {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }

    *hash ^= 0xff;
    *hash = hash.wrapping_mul(FNV_PRIME);
}

/**
 * Writes an optional part of the hash for a setup value.
 *
 * # Arguments
 * * `hash` - The current hash value to update.
 * * `value` - An optional string value to include in the hash. If `None`, a default value is used.
 */
fn write_optional_hash_part(hash: &mut u64, value: Option<&str>) {
    // write a "0" if the value is None, otherwise write a "1" followed by the value
    match value {
        None => write_hash_part(hash, "0"),
        Some(value) => {
            write_hash_part(hash, "1");
            write_hash_part(hash, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::database_with_connection;

    /**
     * Creates a new `Game` instance with the specified parameters.
     *
     * # Parameters
     * - `id`: The ID of the game.
     * - `abbreviation`: The abbreviation of the game.
     * - `location`: The optional location of the game.
     *
     * # Returns
     * A new `Game` instance with the specified ID, abbreviation and optional location.
     */
    fn make_game(id: &str, abbreviation: &str, location: Option<&Path>) -> Game {
        Game {
            id: id.to_string(),
            name: abbreviation.to_string(),
            abbreviation: abbreviation.to_string(),
            location: location.map(|path| path.to_string_lossy().into_owned()),
            is_auto_detected: false,
            version: None,
        }
    }

    /**
     * Creates a temporary directory.
     *
     * # Returns
     * A `PathBuf` representing the path to the newly created temporary directory.
     */
    fn temporary_directory() -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("sim-telemetry-tracking-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();

        directory
    }

    /**
     * Creates a new `SetupValueWithoutId` instance with the specified parameters.
     *
     * # Parameters
     * - `category`: The category of the setup value.
     * - `key`: The key of the setup value.
     * - `value`: The value of the setup value.
     * - `unit`: The optional unit of the setup value.
     *
     * # Returns
     * A new `SetupValueWithoutId` instance with the specified category, key, value and optional unit.
     */
    fn make_setup_value(
        category: &str,
        key: &str,
        value: f32,
        unit: Option<&str>,
    ) -> SetupValueWithoutId {
        SetupValueWithoutId {
            category: category.to_string(),
            key: key.to_string(),
            value,
            additional_value: None,
            unit: unit.map(str::to_string),
        }
    }

    #[test]
    fn steam_key_values_manifests_and_supported_names_are_parsed() {
        let fields = parse_steam_key_values(
            "\"name\"\t\"Assetto Corsa Competizione\"\ninvalid\n\"buildid\" \"123\"",
        );
        assert_eq!(fields.len(), 2);
        assert_eq!(
            get_steam_field_by_key(&fields, "name").as_deref(),
            Some("Assetto Corsa Competizione")
        );
        assert_eq!(get_steam_field_by_key(&fields, "missing"), None);

        assert!(is_steam_appmanifest(Path::new("appmanifest_805550.acf")));
        assert!(!is_steam_appmanifest(Path::new("manifest_805550.acf")));
        assert!(!is_steam_appmanifest(Path::new("appmanifest_805550.txt")));

        assert_eq!(normalize_name("Le Mans: Ultimate!"), "lemansultimate");
        assert_eq!(
            seed_game_by_name("ASSETTO-CORSA COMPETIZIONE")
                .unwrap()
                .abbreviation,
            "ACC"
        );
        assert!(seed_game_by_name("Unsupported Game").is_none());
    }

    #[test]
    fn path_and_detected_game_filters_preserve_first_unique_values() {
        let mut paths = vec![
            PathBuf::from("first"),
            PathBuf::from("first"),
            PathBuf::from("second"),
        ];
        filter_duplicate_paths(&mut paths);

        assert_eq!(paths, vec![PathBuf::from("first"), PathBuf::from("second")]);

        let mut games = vec![
            make_game("first", "ACC", Some(Path::new("location"))),
            make_game("duplicate", "ACC", Some(Path::new("location"))),
            make_game("other-location", "ACC", Some(Path::new("other"))),
            make_game("other-game", "LMU", Some(Path::new("location"))),
        ];
        filter_duplicate_detected_games(&mut games);

        assert_eq!(games.len(), 3);
        assert_eq!(games[0].id, "first");
        assert_eq!(games[1].id, "other-location");
        assert_eq!(games[2].id, "other-game");
    }

    #[test]
    fn steam_library_roots_include_configured_paths_once() {
        let directory = temporary_directory();
        let steam_root = directory.join("Steam");
        let extra_root = directory.join("ExtraLibrary");

        fs::create_dir_all(steam_root.join("steamapps")).unwrap();
        fs::create_dir_all(&extra_root).unwrap();

        let escaped_steam = steam_root.to_string_lossy().replace('\u{5c}', "\\\\");
        let escaped_extra = extra_root.to_string_lossy().replace('\u{5c}', "\\\\");

        fs::write(
            steam_root.join("steamapps").join("libraryfolders.vdf"),
            format!("\"path\" \"{escaped_steam}\"\n\"path\" \"{escaped_extra}\""),
        )
        .unwrap();

        let roots = get_steam_library_roots(&steam_root);
        assert_eq!(roots, vec![steam_root, extra_root]);

        let missing_root = directory.join("MissingSteam");
        assert_eq!(get_steam_library_roots(&missing_root), vec![missing_root]);

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn installed_game_tracking_handles_disabled_and_live_discovery_paths() {
        let conn = database_with_connection();

        assert!(track_installed_games(&conn, false).unwrap().is_empty());

        let detected = track_installed_games(&conn, true).unwrap();
        assert!(detected.iter().all(|game| {
            game.is_auto_detected
                && game
                    .location
                    .as_deref()
                    .is_some_and(|path| Path::new(path).exists())
        }));

        let acc_roots = get_acc_setups_roots();
        assert!(acc_roots.iter().all(|path| path.is_dir()));

        let acc_setups = track_acc_setups(&make_game("acc", "ACC", None));
        assert!(acc_setups.iter().all(|setup| {
            setup.game_id == "acc"
                && setup.car_id.is_some()
                && setup.file.extension().is_some_and(|extension| {
                    extension.to_string_lossy().eq_ignore_ascii_case("json")
                })
        }));

        assert!(env_path(&format!("MISSING_ENVIRONMENT_VARIABLE_{}", Uuid::new_v4())).is_none());
    }

    #[test]
    fn detected_games_are_updated_and_database_errors_are_reported() {
        let conn = database_with_connection();

        let detected = Game {
            id: "game-1".to_string(),
            name: "Assetto Corsa Competizione".to_string(),
            abbreviation: "ACC".to_string(),
            location: Some("C:\\Games\\ACC".to_string()),
            is_auto_detected: true,
            version: Some("42".to_string()),
        };

        update_detected_game(&conn, &detected).unwrap();
        update_detected_game(&conn, &detected).unwrap();

        let stored: (String, bool, String) = conn
            .query_row(
                "SELECT location, is_auto_detected, version FROM games WHERE id = 'game-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            stored,
            ("C:\\Games\\ACC".to_string(), true, "42".to_string())
        );

        let missing_table = Connection::open_in_memory().unwrap();
        assert!(update_detected_game(&missing_table, &detected).is_err());
    }

    #[test]
    fn acc_and_lmu_setup_collectors_accept_only_expected_files() {
        let directory = temporary_directory();

        let acc_root = directory.join("acc");
        let acc_track = acc_root.join("car-1").join("spa");

        fs::create_dir_all(&acc_track).unwrap();
        fs::write(acc_root.join("ignored.txt"), "ignored").unwrap();
        fs::write(acc_root.join("car-1").join("ignored.txt"), "ignored").unwrap();
        fs::write(acc_track.join("Dry.JSON"), "{}").unwrap();
        fs::write(acc_track.join("ignored.txt"), "ignored").unwrap();
        fs::create_dir(acc_track.join("directory.json")).unwrap();

        let acc_game = make_game("acc-game", "ACC", None);
        let mut acc_setups = Vec::new();
        collect_acc_setup_files(&acc_root, &acc_game, &mut acc_setups);
        collect_acc_setup_files(&directory.join("missing"), &acc_game, &mut acc_setups);

        assert_eq!(acc_setups.len(), 1);
        assert_eq!(acc_setups[0].name, "Dry");
        assert_eq!(acc_setups[0].track_abbreviation, "spa");
        assert_eq!(acc_setups[0].car_id.as_deref(), Some("car-1"));

        let lmu_root = directory.join("lmu");
        let lmu_track = lmu_root.join("monza");

        fs::create_dir_all(&lmu_track).unwrap();
        fs::write(lmu_root.join("ignored.txt"), "ignored").unwrap();
        fs::write(lmu_track.join("Race.SVM"), "[GENERAL]\nFuel=20").unwrap();
        fs::write(lmu_track.join("ignored.json"), "{}").unwrap();
        fs::create_dir(lmu_track.join("directory.svm")).unwrap();

        let lmu_game = make_game("lmu-game", "LMU", None);
        let mut lmu_setups = Vec::new();
        collect_lmu_setup_files(&lmu_root, &lmu_game, &mut lmu_setups);
        collect_lmu_setup_files(&directory.join("missing"), &lmu_game, &mut lmu_setups);

        assert_eq!(lmu_setups.len(), 1);
        assert_eq!(lmu_setups[0].name, "Race");
        assert_eq!(lmu_setups[0].track_abbreviation, "monza");
        assert!(lmu_setups[0].car_id.is_none());

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn local_lmu_setup_tracking_saves_each_canonical_source_path_once() {
        let directory = temporary_directory();
        let settings = directory
            .join("UserData")
            .join("player")
            .join("Settings")
            .join("spa");

        fs::create_dir_all(&settings).unwrap();
        let setup_contents =
            "metadata=ignored\n[GENERAL]\nFuelSetting=20//litres\n[SUSPENSION]\nSpringRate=(1,2)";
        let race_path = settings.join("Race.svm");
        let qualifying_path = settings.join("Qualifying.svm");
        fs::write(&race_path, setup_contents).unwrap();
        fs::write(&qualifying_path, setup_contents).unwrap();

        let mut conn = database_with_connection();
        conn.execute(
            "CREATE TABLE tracks (id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO tracks VALUES ('track-1', 'Spa', 'spa', 1)", [])
            .unwrap();

        let lmu_game = make_game("game-1", "LMU", Some(&directory));
        assert_eq!(track_local_setup_files_for_game(&lmu_game).len(), 2);

        track_local_setups(&mut conn, vec![lmu_game.clone()]).unwrap();

        let race_source_path = canonical_setup_source_path(&race_path).unwrap();
        let original = get_setup_by_source_path(&conn, &race_source_path)
            .unwrap()
            .unwrap();
        conn.execute(
            "UPDATE setups
             SET created_at = '2025-01-01',
                 last_updated_at = '2025-01-02',
                 is_synced = 1,
                 sync_excluded = 1,
                 sync_owner_id = 'owner-1',
                 server_is_public = 1
             WHERE id = ?1",
            [original.id.as_str()],
        )
        .unwrap();

        track_local_setups(&mut conn, vec![lmu_game]).unwrap();

        let unchanged = get_setup_by_source_path(&conn, &race_source_path)
            .unwrap()
            .unwrap();
        let setup_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM setups", [], |row| row.get(0))
            .unwrap();
        let value_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM setup_values", [], |row| row.get(0))
            .unwrap();

        assert_eq!(setup_count, 2);
        assert_eq!(value_count, 6);
        assert_eq!(unchanged.id, original.id);
        assert_eq!(unchanged.created_at, "2025-01-01");
        assert_eq!(unchanged.last_updated_at, "2025-01-02");
        assert!(unchanged.is_synced);
        assert!(unchanged.sync_excluded);
        assert_eq!(unchanged.sync_owner_id.as_deref(), Some("owner-1"));
        assert_eq!(unchanged.server_is_public, Some(true));

        assert!(track_lmu_setups(&make_game("missing", "LMU", None)).is_empty());
        assert!(track_local_setup_files_for_game(&make_game("other", "OTHER", None)).is_empty());
        assert!(track_local_setups(&mut conn, vec![]).is_ok());

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn local_setup_tracking_updates_changed_files_without_replacing_identity() {
        let directory = temporary_directory();
        let settings = directory
            .join("UserData")
            .join("player")
            .join("Settings")
            .join("spa");
        let setup_path = settings.join("Race.svm");

        fs::create_dir_all(&settings).unwrap();
        fs::write(
            &setup_path,
            "[GENERAL]\nFuelSetting=20//litres\n[SUSPENSION]\nSpringRate=(1,2)",
        )
        .unwrap();

        let mut conn = database_with_connection();
        conn.execute(
            "CREATE TABLE tracks (id TEXT PRIMARY KEY, name TEXT, abbreviation TEXT, is_clockwise INTEGER)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO tracks VALUES ('track-1', 'Spa', 'spa', 1)", [])
            .unwrap();

        let lmu_game = make_game("game-1", "LMU", Some(&directory));
        track_local_setups(&mut conn, vec![lmu_game.clone()]).unwrap();

        let source_path = canonical_setup_source_path(&setup_path).unwrap();
        let original = get_setup_by_source_path(&conn, &source_path)
            .unwrap()
            .unwrap();

        conn.execute(
            "UPDATE setups
             SET user_id = 'local-user',
                 created_at = '2025-01-01',
                 last_updated_at = '2025-01-02',
                 is_synced = 1,
                 sync_excluded = 1,
                 sync_owner_id = 'owner-1',
                 server_is_public = 1
             WHERE id = ?1",
            [original.id.as_str()],
        )
        .unwrap();

        fs::write(&setup_path, "[GENERAL]\nFuelSetting=30//litres").unwrap();
        track_local_setups(&mut conn, vec![lmu_game]).unwrap();

        let updated = get_setup_by_source_path(&conn, &source_path)
            .unwrap()
            .unwrap();
        let setup_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM setups", [], |row| row.get(0))
            .unwrap();
        let value_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM setup_values WHERE setup_id = ?1",
                [updated.id.as_str()],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(setup_count, 1);
        assert_eq!(updated.id, original.id);
        assert_eq!(updated.created_at, "2025-01-01");
        assert_eq!(updated.user_id.as_deref(), Some("local-user"));
        assert!(!updated.is_synced);
        assert!(updated.sync_excluded);
        assert_eq!(updated.sync_owner_id.as_deref(), Some("owner-1"));
        assert_eq!(updated.server_is_public, Some(true));
        assert_ne!(updated.values_hash, original.values_hash);
        assert_ne!(updated.last_updated_at, "2025-01-02");
        assert_eq!(value_count, 1);

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn acc_setup_parser_flattens_supported_sections_and_ignores_metadata() {
        let directory = temporary_directory();
        let path = directory.join("setup.json");

        fs::write(
            &path,
            r#"{
                "carName":"ignored",
                "basicSetup":{
                    "tyres":{"tyrePressure":[49,50,51,52],"toeOutLinear":1.5,"enabled":true},
                    "electronics":{"tC1Map":2},
                    "unsupported":{"value":99}
                },
                "advancedSetup":{
                    "aeroBalance":{"rideHeight":[1,2]},
                    "strategy":{"pitStrategy":[{"fuelToAdd":30}]}
                }
            }"#,
        )
        .unwrap();

        let values = parse_acc_setup(&path);
        assert_eq!(values.len(), 9);
        assert!(values.iter().any(|value| {
            value.category == "Tyres" && value.key == "Tyre Pressure LF" && value.value == 49.0
        }));
        assert!(values.iter().any(|value| {
            value.category == "Strategy"
                && value.key == "Pit Strategy 1 Fuel To Add"
                && value.value == 30.0
        }));

        let acc_game = make_game("acc", "ACC", None);
        assert_eq!(parse_setup_file(&path, &acc_game).len(), values.len());

        let (hashed_values, hash) = get_setup_value_hash_for_setup_file(&path, &acc_game);
        assert_eq!(hashed_values.len(), values.len());
        assert_eq!(hash.len(), 16);

        let malformed = directory.join("malformed.json");
        fs::write(&malformed, "not-json").unwrap();

        assert!(parse_acc_setup(&malformed).is_empty());
        assert!(parse_acc_setup(&directory.join("missing.json")).is_empty());
        assert!(parse_setup_file(&path, &make_game("other", "OTHER", None)).is_empty());

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn acc_category_array_and_key_helpers_cover_all_shapes() {
        for (source, expected) in [
            ("tyres", Some("Tyres")),
            ("alignment", Some("Suspension")),
            ("electronics", Some("Electronics")),
            ("strategy", Some("Strategy")),
            ("mechanicalBalance", Some("Mechanical")),
            ("dampers", Some("Dampers")),
            ("aeroBalance", Some("Aero")),
            ("drivetrain", Some("Drive")),
            ("unknown", None),
        ] {
            assert_eq!(acc_setup_category(source), expected);
        }

        assert_eq!(acc_array_position_label(4, 0), "LF");
        assert_eq!(acc_array_position_label(4, 1), "RF");
        assert_eq!(acc_array_position_label(4, 2), "LR");
        assert_eq!(acc_array_position_label(4, 3), "RR");
        assert_eq!(acc_array_position_label(2, 0), "Front");
        assert_eq!(acc_array_position_label(2, 1), "Rear");
        assert_eq!(acc_array_position_label(3, 2), "3");

        assert_eq!(join_setup_key("", "Key"), "Key");
        assert_eq!(join_setup_key("Parent", "Key"), "Parent Key");
        assert_eq!(key_to_setup_key("toeOutLinear"), "Toe Out Linear");
        assert_eq!(key_to_setup_key("casterLF"), "Caster LF");
        assert_eq!(key_to_setup_key("LFPressure"), "LF Pressure");
        assert_eq!(key_to_setup_key("tC1Map"), "T C1 Map");
        assert_eq!(key_to_setup_key(""), "");
        assert_eq!(capitalize_setup_key_word("word"), "Word");
        assert_eq!(capitalize_setup_key_word(""), "");

        let mut values = Vec::new();
        collect_acc_setup_values("Tyres", "", &serde_json::json!(5), &mut values);
        collect_acc_setup_values("Tyres", "Enabled", &Value::Bool(true), &mut values);
        collect_acc_setup_values(
            "Tyres",
            "Nested",
            &serde_json::json!([{"value": 3}, null]),
            &mut values,
        );

        assert_eq!(values.len(), 1);
        assert_eq!(values[0].key, "Nested 1 Value");
    }

    #[test]
    fn lmu_setup_parser_handles_sections_comments_lists_and_ignored_values() {
        let directory = temporary_directory();
        let path = directory.join("setup.svm");

        fs::write(
            &path,
            "Before=99\n[GENERAL]\nFuelSetting=20//litres\nText=\"ignored\"\nEmpty=\nMalformed\n[UNKNOWN]\nIgnored=4\n[SUSPENSION]\nSpringRate=(1, 2, bad, 3); comment\n[FRONTLEFT]\nPackers=4 5//extra",
        )
        .unwrap();

        let values = parse_lmu_setup(&path);
        assert_eq!(values.len(), 5);
        assert!(values.iter().any(|value| {
            value.category == "Strategy"
                && value.key == "Fuel Setting"
                && value.value == 20.0
                && value.additional_value.as_deref() == Some("litres")
        }));
        assert!(values.iter().any(|value| {
            value.category == "Suspension" && value.key == "Spring Rate 3" && value.value == 3.0
        }));
        assert!(values.iter().any(|value| {
            value.category == "Front Left" && value.key == "Packers" && value.value == 4.0
        }));

        assert_eq!(
            parse_setup_file(&path, &make_game("lmu", "LMU", None)).len(),
            5
        );
        assert!(parse_lmu_setup(&directory.join("missing.svm")).is_empty());

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn lmu_section_category_and_number_helpers_cover_all_formats() {
        assert_eq!(
            lmu_setup_section_name("[ GENERAL ]").as_deref(),
            Some("GENERAL")
        );
        assert!(lmu_setup_section_name("GENERAL").is_none());
        assert!(lmu_setup_section_name("[GENERAL").is_none());

        for (source, expected) in [
            ("suspension", Some("Suspension")),
            ("controls", Some("Electronics")),
            ("engine", Some("Electronics")),
            ("general", Some("Strategy")),
            ("leftfender", Some("Aero")),
            ("rightfender", Some("Aero")),
            ("frontwing", Some("Aero")),
            ("rightwing", Some("Aero")),
            ("bodyaero", Some("Aero")),
            ("driveline", Some("Drive")),
            ("frontleft", Some("Front Left")),
            ("frontright", Some("Front Right")),
            ("rearleft", Some("Rear Left")),
            ("rearright", Some("Rear Right")),
            ("basic", Some("Other")),
            ("unknown", None),
        ] {
            assert_eq!(lmu_setup_category(source), expected);
        }

        assert_eq!(parse_lmu_setup_number_values("42").0, vec![42.0]);
        assert_eq!(
            parse_lmu_setup_number_values("(1, 2, invalid, 3)").0,
            vec![1.0, 2.0, 3.0]
        );
        assert!(parse_lmu_setup_number_values("").0.is_empty());
        assert!(parse_lmu_setup_number_values("\"text\"").0.is_empty());
        assert!(parse_lmu_setup_number_values("invalid").0.is_empty());
        assert_eq!(
            split_lmu_setup_value_parts("77//117 kgf (98%)"),
            ("77", "117 kgf (98%)".to_string())
        );
        assert_eq!(
            split_lmu_setup_value_parts("77; comment"),
            ("77", String::new())
        );
    }

    #[test]
    fn setup_hash_is_stable_order_independent_and_normalizes_fields() {
        let first = make_setup_value("Tyres", "Pressure", 25.5, Some("psi"));
        let second = make_setup_value("Aero", "Wing", 3.0, None);

        let hash = calculate_setup_value_hash(vec![first.clone(), second.clone()]);
        assert_eq!(
            hash,
            calculate_setup_value_hash(vec![second.clone(), first.clone()])
        );
        assert_ne!(hash, calculate_setup_value_hash(vec![first]));
        assert_ne!(hash, calculate_setup_value_hash(vec![second]));

        let base = make_setup_value("Tyres", "Pressure", 25.5, Some("psi"));
        let mut different_category = base.clone();
        different_category.category = "Suspension".to_string();
        let mut different_key = base.clone();
        different_key.key = "Camber".to_string();
        let mut different_value = base.clone();
        different_value.value = 26.0;
        let mut different_additional_value = base.clone();
        different_additional_value.additional_value = Some("front".to_string());
        let mut different_unit = base.clone();
        different_unit.unit = Some("bar".to_string());

        let base_hash = calculate_setup_value_hash(vec![base.clone()]);
        for changed in [
            different_category,
            different_key,
            different_value,
            different_additional_value,
            different_unit,
        ] {
            assert_ne!(base_hash, calculate_setup_value_hash(vec![changed]));
        }

        let mut empty_additional_value = base.clone();
        empty_additional_value.additional_value = Some(String::new());
        assert_ne!(
            base_hash,
            calculate_setup_value_hash(vec![empty_additional_value])
        );

        let mut null_unit = base.clone();
        null_unit.unit = None;
        let mut empty_unit = null_unit.clone();
        empty_unit.unit = Some(String::new());
        assert_ne!(
            calculate_setup_value_hash(vec![null_unit]),
            calculate_setup_value_hash(vec![empty_unit])
        );

        let positive_zero = make_setup_value("Aero", "Wing", 0.0, None);
        let negative_zero = make_setup_value("Aero", "Wing", -0.0, None);
        assert_eq!(
            calculate_setup_value_hash(vec![positive_zero]),
            calculate_setup_value_hash(vec![negative_zero])
        );

        assert_eq!(canonical_float_bits(-0.0), canonical_float_bits(0.0));
        assert_eq!(canonical_float_bits(1.5), 1.5_f32.to_bits());
        assert_eq!(hash.len(), 16);
        assert!(hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)));

        let mut direct_hash = 0xcbf29ce484222325_u64;
        write_hash_part(&mut direct_hash, "value");

        assert_ne!(direct_hash, 0xcbf29ce484222325_u64);
    }
}
