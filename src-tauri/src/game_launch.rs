use std::{fs, path, process::Command};
use tauri::State;

use crate::{
    query::games::get_game_by_id,
    structs::{AppState, Game},
};

#[tauri::command]
pub fn start_game(state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let game = {
        let db_connection = state.db_connection.lock()
            .map_err(|e| e.to_string())?;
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
        .ok_or_else(|| {
        format!(
            "Could not find a launchable executable for {} at location {}",
            game.name,
            location_path.display()
        )
    })?;
    let working_directory = executable_path.parent().unwrap_or(location_path.as_path());
    Command::new(&executable_path)
        .current_dir(working_directory)
        .spawn()
        .map_err(|e| format!("Failed to start {}: {e}", game.name))?;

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
    fs::read_dir(directory).ok()?.flatten().find_map(|entry| {
        let path = entry.path();

        // if the path is a file and has an "exe" extension, return it
        (path.is_file() && path.extension().and_then(|extension| extension.to_str()) == Some("exe"))
            .then_some(path)
    })
}
