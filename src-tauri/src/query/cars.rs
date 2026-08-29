use tauri::State;

use crate::structs::{AppState, Car};

#[tauri::command]
pub fn get_all_cars(state: State<'_, AppState>) -> Result<Vec<Car>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, class FROM cars")
        .map_err(|e| e.to_string())?;

    let cars = statement
        .query_map([], |row| {
            Ok(Car {
                id: row.get(0)?,
                name: row.get(1)?,
                class: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(cars)
}
