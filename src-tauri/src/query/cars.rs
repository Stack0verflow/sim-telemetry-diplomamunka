use tauri::State;
use rusqlite::Connection;

use crate::structs::{AppState, Car};

pub(crate) fn get_car_class_by_id(conn: &Connection, car_id: &str) -> Result<String, String> {
    conn.query_row(
        "SELECT class FROM cars WHERE id = ?1",
        [car_id],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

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
