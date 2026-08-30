use std::collections::HashMap;
use rusqlite::Connection;
use tauri::State;

use crate::query;
use query::{games::get_game_by_id, training::get_training_plan_option_metrics};

use crate::structs;
use structs::{AppState, TrainingPlanOption};

type CarClasses = HashMap<String, Vec<String>>;

// loads the car classes from the embedded JSON file located at "src-tauri/src/car-classes.json"
fn load_car_classes() -> Result<CarClasses, String> {
    serde_json::from_str(include_str!("car-classes.json"))
        .map_err(|error| format!("Invalid car class configuration: {error}"))
}

// validates that the given car class is supported for the given game
pub(crate) fn validate_car_class(conn: &Connection, game_id: &String, car_class: &str) -> Result<(), String> {
    let game_abbreviation = get_game_by_id(conn, game_id)?.abbreviation;

    let car_classes = load_car_classes()?;
    let supported_classes = car_classes
        .get(&game_abbreviation)
        .ok_or_else(|| format!("No car classes are configured for game '{game_abbreviation}'"))?;

    // check if the given car class is in the list of supported classes for the game
    if !supported_classes.iter().any(|value| value == car_class) {
        return Err(format!(
            "Car class '{car_class}' is not supported for game '{game_abbreviation}'"
        ));
    }

    Ok(())
}

#[tauri::command]
pub fn get_training_plan_options(state: State<'_, AppState>, game_id: String, car_class: String) -> Result<Vec<TrainingPlanOption>, String> {
    let conn = state.db_connection.lock()
        .map_err(|_| "Database lock was poisoned".to_string())?;

    let option_metrics = get_training_plan_option_metrics(&conn, &game_id, &car_class)?;

    Ok(option_metrics
        .into_iter()
        .map(|metric| create_training_plan_option(&metric.name))
        .collect())
}

// creates a training plan option for the given metric name
fn create_training_plan_option(metric_name: &str) -> TrainingPlanOption {
    let id = metric_name.replace(' ', "_");
    let title = display_metric_name(metric_name);
    let description = match metric_name {
        "steering smoothness" => "Improve your steering smoothness by practising deliberate inputs and reducing mid-corner corrections.".to_string(),
        "throttle smoothness" => "Improve your throttle smoothness by applying power progressively and avoiding unnecessary lifts.".to_string(),
        "pace consistency" => "Improve your pace consistency by practising repeatable braking, cornering and acceleration lap after lap.".to_string(),
        "braking consistency" => "Improve your braking consistency by using stable reference points and repeating each braking phase.".to_string(),
        "racing line consistency" => "Improve your racing line consistency by repeating the same turn-in, apex and exit points.".to_string(),
        _ => format!("Improve your {metric_name} through focused, repeatable practice."),
    };

    TrainingPlanOption {
        id,
        title,
        description,
    }
}

// returns the given metric name with the first letter capitalized
fn display_metric_name(metric_name: &str) -> String {
    let mut characters = metric_name.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}
