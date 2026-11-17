use std::{fs, path, process::Command};

use crate::{
    query::games::get_game_by_id,
    structs::{AppState, Game},
};

pub fn start_game(state: &AppState, game_id: String) -> Result<(), String> {
    let game = {
        let db_connection = state.db_connection.lock().map_err(|e| e.to_string())?;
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

    let executable_path = get_game_executable_path(&game, &location_path).ok_or_else(|| {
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

    tracing::info!(
        game_id = %game.id,
        game_name = %game.name,
        "Game launched"
    );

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
        "LMU" => vec!["Le Mans Ultimate.exe", "Bin64\\Le Mans Ultimate.exe"],
        "F1 20" => vec!["F1_2020_dx12.exe", "F1_2020.exe"],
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::games::tests::create_state_with_game;

    /**
     * Creates a temporary directory for testing purposes and returns its path.
     *
     * # Returns
     * The path to the created temporary directory.
     */
    fn create_temp_directory() -> path::PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "sim-telemetry-game-launch-test-{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&directory).unwrap();

        directory
    }

    /**
     * Creates a `Game` struct with the specified parameters.
     *
     * # Arguments
     * * `abbreviation` - The abbreviation of the game.
     * * `location` - An optional path to the game's location.
     *
     * # Returns
     * A `Game` struct with the specified abbreviation and location.
     */
    fn make_game(abbreviation: &str, location: Option<&path::Path>) -> Game {
        Game {
            id: uuid::Uuid::new_v4().to_string(),
            name: format!("{abbreviation} test game"),
            abbreviation: abbreviation.to_string(),
            location: location.map(|path| path.to_string_lossy().into_owned()),
            is_auto_detected: false,
            version: None,
        }
    }

    #[test]
    fn executable_candidates_are_returned_for_each_supported_game() {
        assert_eq!(
            executable_candidates(&make_game("ACC", None)),
            [
                "acc.exe",
                "AC2.exe",
                "AC2\\Binaries\\Win64\\AC2-Win64-Shipping.exe",
            ]
        );
        assert_eq!(
            executable_candidates(&make_game("LMU", None)),
            ["Le Mans Ultimate.exe", "Bin64\\Le Mans Ultimate.exe"]
        );
        assert_eq!(
            executable_candidates(&make_game("F1 20", None)),
            ["F1_2020_dx12.exe", "F1_2020.exe"]
        );
        assert!(executable_candidates(&make_game("UNKNOWN", None)).is_empty());
    }

    #[test]
    fn executable_path_accepts_a_direct_file_location() {
        let directory = create_temp_directory();
        let executable = directory.join("custom-launcher");
        fs::write(&executable, "not a real executable").unwrap();

        assert_eq!(
            get_game_executable_path(&make_game("UNKNOWN", None), &executable),
            Some(executable.clone())
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn executable_path_prefers_a_known_candidate() {
        let directory = create_temp_directory();
        let candidate = directory.join("AC2.exe");
        let fallback = directory.join("another.exe");
        fs::write(&candidate, "candidate").unwrap();
        fs::write(&fallback, "fallback").unwrap();

        assert_eq!(
            get_game_executable_path(&make_game("ACC", None), &directory),
            Some(candidate)
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn executable_path_falls_back_to_the_first_exe_file() {
        let directory = create_temp_directory();
        let executable = directory.join("custom.exe");
        fs::write(&executable, "fallback").unwrap();

        assert_eq!(
            get_game_executable_path(&make_game("UNKNOWN", None), &directory),
            Some(executable)
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn executable_search_ignores_non_executables_and_directories() {
        let directory = create_temp_directory();
        fs::write(directory.join("readme.txt"), "not executable").unwrap();
        fs::create_dir(directory.join("folder.exe")).unwrap();

        assert_eq!(find_first_executable(&directory), None);
        assert_eq!(
            find_first_executable(&directory.join("missing-directory")),
            None
        );
        assert_eq!(
            get_game_executable_path(&make_game("UNKNOWN", None), &directory),
            None
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn start_game_reports_an_unknown_game() {
        let stored_game = make_game("ACC", None);
        let state = create_state_with_game(&stored_game);

        assert!(start_game(&state, "missing-game".to_string()).is_err());
    }

    #[test]
    fn start_game_reports_a_missing_location() {
        let stored_game = make_game("ACC", None);
        let state = create_state_with_game(&stored_game);

        assert_eq!(
            start_game(&state, stored_game.id.clone()),
            Err(format!(
                "{} does not have an installation location",
                stored_game.name
            ))
        );
    }

    #[test]
    fn start_game_reports_a_location_that_does_not_exist() {
        let missing_location = std::env::temp_dir().join(format!(
            "sim-telemetry-missing-game-{}",
            uuid::Uuid::new_v4()
        ));
        let stored_game = make_game("ACC", Some(&missing_location));
        let state = create_state_with_game(&stored_game);

        assert_eq!(
            start_game(&state, stored_game.id.clone()),
            Err(format!(
                "{} installation location does not exist: {}",
                stored_game.name,
                missing_location.display()
            ))
        );
    }

    #[test]
    fn start_game_reports_a_directory_without_an_executable() {
        let directory = create_temp_directory();
        let stored_game = make_game("ACC", Some(&directory));
        let state = create_state_with_game(&stored_game);

        assert_eq!(
            start_game(&state, stored_game.id.clone()),
            Err(format!(
                "Could not find a launchable executable for {} at location {}",
                stored_game.name,
                directory.display()
            ))
        );

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn start_game_reports_a_process_spawn_failure() {
        let directory = create_temp_directory();
        let invalid_executable = directory.join("invalid-executable");
        fs::write(&invalid_executable, "not an executable").unwrap();

        let stored_game = make_game("ACC", Some(&invalid_executable));
        let state = create_state_with_game(&stored_game);

        let error = start_game(&state, stored_game.id.clone()).unwrap_err();
        assert!(error.starts_with(&format!("Failed to start {}: ", stored_game.name)));

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn start_game_reports_a_poisoned_database_lock() {
        let stored_game = make_game("ACC", None);
        let state = create_state_with_game(&stored_game);

        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = state.db_connection.lock().unwrap();
            panic!("poison the database lock for this test");
        }));

        assert!(start_game(&state, stored_game.id.clone()).is_err());
    }
}
