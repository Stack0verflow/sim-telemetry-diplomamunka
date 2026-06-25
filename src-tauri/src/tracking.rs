use std::{env, fs, path::{Path, PathBuf}};

use rusqlite::{params, Connection};

use crate::seed;
use seed::games::GAMES;

use crate::structs;
use structs::{Game, SeedGame};

pub fn track_installed_games(conn: &Connection) -> Result<(), String> {
    let mut detected_games: Vec<Game> = Vec::new();

    // this can be expanded in the future to detect games from other sources
    detected_games.extend(detect_steam_games());

    filter_duplicate_detected_games(&mut detected_games);

    for detected_game in detected_games {
        update_detected_game(conn, &detected_game)?;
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
