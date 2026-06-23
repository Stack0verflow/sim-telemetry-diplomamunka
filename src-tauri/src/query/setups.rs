use rusqlite::Connection;
use tauri::State;

use crate::structs::{AppState, Setup, SetupValue, SetupValueWithoutId};

#[tauri::command]
pub fn get_all_setups(state: State<'_, AppState>) -> Result<Vec<Setup>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, user_id, game_id, track_id, car_id, conditions, created_at, last_updated_at, is_synced FROM setups")
        .map_err(|e| e.to_string())?;

    let mut setups = statement
        .query_map([], |row| {
            Ok(Setup {
                id: row.get(0)?,
                name: row.get(1)?,
                user_id: row.get(2)?,
                game_id: row.get(3)?,
                track_id: row.get(4)?,
                car_id: row.get(5)?,
                conditions: row.get(6)?,
                created_at: row.get(7)?,
                last_updated_at: row.get(8)?,
                is_synced: row.get(9)?,
                values: vec![]
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    for setup in &mut setups {
        if let Ok(values) = get_all_values_for_setup(&conn, &setup) {
            setup.values = values;
        }
    }

    Ok(setups)
}

fn get_all_values_for_setup(conn: &Connection, setup: &Setup) -> Result<Vec<SetupValueWithoutId>, String> {
    let mut statement = conn
        .prepare("SELECT setup_id, category, key, value, unit FROM setup_values WHERE setup_id = ?1")
        .map_err(|e| e.to_string())?;

    let values = statement
        .query_map([setup.id.as_str()], |row| {
            Ok(SetupValue {
                setup_id: row.get(0)?,
                category: row.get(1)?,
                key: row.get(2)?,
                value: row.get(3)?,
                unit: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(convert_values_to_values_without_ids(values))
}

fn convert_values_to_values_without_ids(values: Vec<SetupValue>) -> Vec<SetupValueWithoutId> {
    let mut values_without_ids = vec![];
    for cur_values in values {
        values_without_ids.push(SetupValueWithoutId {
            category: cur_values.category,
            key: cur_values.key,
            value: cur_values.value,
            unit: cur_values.unit,
        });
    }

    values_without_ids
}
