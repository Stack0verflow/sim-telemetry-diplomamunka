use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use uuid::Uuid;
use chrono::Utc;

use rusqlite::{params, Connection};
use serde_json::Value;
use tauri::State;

use crate::seed;
use seed::games::GAMES;

use crate::structs;
use structs::{AppState, Game, SeedGame, Setup, SetupValueWithoutId};

use crate::query;
use query::setups::{is_setup_in_database, save_setup};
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
    values_hash: String
}

#[tauri::command]
pub async fn initialize_game_tracking(state: State<'_, AppState>, auto_detect_games: bool) -> Result<(), String> {
    // clone the database connection from the application state,
    //so it can be used in the blocking task without holding a lock on the main thread
    let db_connection = Arc::clone(&state.db_connection);

    // spawn a blocking task to track installed games and local setups
    // this is necessary to avoid blocking the main thread while performing potentially slow I/O operations
    tauri::async_runtime::spawn_blocking(move || {
        let conn = db_connection.lock()
            .map_err(|e| e.to_string())?;

        let detected_games = track_installed_games(&conn, auto_detect_games)?;

        track_local_setups(&conn, detected_games)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn track_installed_games(conn: &Connection, auto_detect_games: bool) -> Result<Vec<Game>, String> {
    // if auto-detect is disabled, return an empty vector
    if !auto_detect_games {
        println!("Auto-detect is disabled, skipping game detection");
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

pub fn track_local_setups(conn: &Connection, detected_games: Vec<Game>) -> Result<(), String> {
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

    //println!("full list of local setups: {:#?}", local_setups);

    // if a setup is not in the database (by the values hash), then insert it
    for mut loc_setup in local_setups {
        // convert this ACC track id to the base track id, because we need the
        // track here, and does not care about the layout
        if loc_setup.track_abbreviation == "nurburgring_24h" {
            loc_setup.track_abbreviation = "nurburgring".to_string();
        }
        let track_id = get_track_by_abbreviation(conn, &loc_setup.track_abbreviation)?.id;

        if !is_setup_already_in_database(
            conn,
            &loc_setup.game_id,
            &track_id,
            loc_setup.car_id.as_deref(),
            &loc_setup.values_hash,
        ) {
            // create a new Setup object and save it
            let source_path = loc_setup.file.to_string_lossy().to_string();

            let setup = Setup {
                id: Uuid::new_v4().to_string(),
                name: loc_setup.name,
                user_id: None,
                game_id: loc_setup.game_id,
                track_id: track_id,
                car_id: loc_setup.car_id,
                conditions: "dry".to_string(), // not supported
                created_at: Utc::now().to_rfc3339(),
                last_updated_at: Utc::now().to_rfc3339(),
                is_synced: false,
                source_path: source_path,
                values_hash: loc_setup.values_hash,
                values: loc_setup.values
            };

            println!("new setup: {}, {}, {}", setup.id, setup.name, setup.values_hash);

            save_setup(conn, setup)?;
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

    file_name.starts_with("appmanifest") && path.extension().and_then(|extension| extension.to_str()) == Some("acf")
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
        _ => vec![]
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

        collect_lmu_setup_files_for_track(
            &track_path,
            game,
            &track_abbreviation,
            local_setups,
        );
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

fn get_setup_value_hash_for_setup_file(setup_file: &PathBuf, game: &Game) -> (Vec<SetupValueWithoutId>, String) {
    let setup_values = parse_setup_file(setup_file, game);

    (setup_values.clone(), calculate_setup_value_hash(setup_values))
}

fn parse_setup_file(setup_file: &PathBuf, game: &Game) -> Vec<SetupValueWithoutId> {
    let setup_values = match game.abbreviation.as_str() {
        "ACC" => parse_acc_setup(setup_file),
        "LMU" => parse_lmu_setup(setup_file),
        _ => vec![]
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
        let Some(sections) = setup_json.get(setup_section).and_then(|value| value.as_object()) else {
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
        },
        // if it's a key-array pair, which represents grouped setup values
        // e.g. "Tyre Pressure": [ 49, 49, 51, 51 ]
        Value::Array(items) => {
            collect_acc_setup_array_values(category, key, items, setup_values);
        },
        // if it's a key-object pair, which can have additional containers
        // e.g. nested values like "pitStrategy" or "fuelToAdd" are recursively processed
        Value::Object(object) => {
            for (child_key, child_value) in object {
                let normalized_key = key_to_setup_key(child_key);
                let full_key = join_setup_key(key, &normalized_key);

                collect_acc_setup_values(category, &full_key, child_value, setup_values);
            }
        },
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
            },
            // if it's a nested object or array, e.g. "pitStrategy"
            Value::Object(_) | Value::Array(_) => {
                let index_key = join_setup_key(key, &(index + 1).to_string());
                collect_acc_setup_values(category, &index_key, item, setup_values);
            },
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
        || (previous.is_ascii_uppercase() && next.is_some_and(|character| character.is_ascii_lowercase()))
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
        return (
            value.split(';').next().unwrap_or(value),
            String::new(),
        );
    };

    (
        value.split(';').next().unwrap_or(value),
        additional_value.trim().to_string(),
    )
}

fn calculate_setup_value_hash(mut values: Vec<SetupValueWithoutId>) -> String {
    // sort the setup values so the hash does not depend on parser or file ordering
    // first sort them by category and then by key
    values.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then(a.key.cmp(&b.key))
    });

    // the FNV-1a 64-bit offset basis
    let mut hash = 0xcbf29ce484222325_u64;

    for value in values {
        // feed every identifying field into the hash
        write_hash_part(&mut hash, &value.category);
        write_hash_part(&mut hash, &value.key);
        write_hash_part(&mut hash, value.unit.as_deref().unwrap_or(""));
        write_hash_part(&mut hash, &canonical_float_bits(value.value).to_string());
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

fn is_setup_already_in_database(
    conn: &Connection,
    game_id: &str,
    track_id: &str,
    car_id: Option<&str>,
    values_hash: &str,
) -> bool {
    is_setup_in_database(conn, game_id, track_id, car_id, values_hash).unwrap_or(false)
}
