use rusqlite::{params, Connection};
use tauri::State;

use crate::structs::{AppState, Setup, SetupValue, SetupValueWithoutId};

#[tauri::command]
pub fn get_all_setups(state: State<'_, AppState>) -> Result<Vec<Setup>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, user_id, game_id, track_id, car_id, conditions, source_path, values_hash, created_at, last_updated_at, is_synced FROM setups")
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
                source_path: row.get(7)?,
                values_hash: row.get(8)?,
                created_at: row.get(9)?,
                last_updated_at: row.get(10)?,
                is_synced: row.get(11)?,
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

pub fn is_setup_in_database(
    conn: &Connection,
    game_id: &str,
    track_id: &str,
    car_id: Option<&str>,
    values_hash: &str,
) -> Result<bool, String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM setups WHERE game_id = ?1
            AND track_id = ?2
            AND (
                (car_id IS NULL AND ?3 IS NULL)
                OR car_id = ?3
            )
            AND values_hash = ?4",
            params![game_id, track_id, car_id, values_hash],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    Ok(count > 0)
}

pub fn save_setup(conn: &Connection, setup: Setup) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "INSERT INTO setups (
                id,
                name,
                user_id,
                game_id,
                track_id,
                car_id,
                conditions,
                source_path,
                values_hash,
                created_at,
                last_updated_at,
                is_synced
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        )
        .map_err(|e| e.to_string())?;

    statement
        .execute((
            setup.id.clone(),
            setup.name,
            setup.user_id,
            setup.game_id,
            setup.track_id,
            setup.car_id,
            setup.conditions,
            setup.source_path,
            setup.values_hash,
            setup.created_at,
            setup.last_updated_at,
            i32::from(setup.is_synced),
        ))
        .map_err(|e| e.to_string())?;

    save_setup_values(conn, setup.id, setup.values)?;

    Ok(())
}

pub fn save_setup_values(conn: &Connection, setup_id: String, setup_values: Vec<SetupValueWithoutId>) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "INSERT INTO setup_values (
                setup_id,
                category,
                key,
                value,
                additional_value,
                unit
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"
        )
        .map_err(|e| e.to_string())?;

    for setup_value in setup_values {
        statement
        .execute((
            setup_id.clone(),
            setup_value.category,
            setup_value.key,
            setup_value.value,
            setup_value.additional_value,
            setup_value.unit
        ))
        .map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn get_all_values_for_setup(conn: &Connection, setup: &Setup) -> Result<Vec<SetupValueWithoutId>, String> {
    let mut statement = conn
        .prepare("SELECT setup_id, category, key, value, additional_value, unit FROM setup_values WHERE setup_id = ?1")
        .map_err(|e| e.to_string())?;

    let values = statement
        .query_map([setup.id.as_str()], |row| {
            Ok(SetupValue {
                setup_id: row.get(0)?,
                category: row.get(1)?,
                key: row.get(2)?,
                value: row.get(3)?,
                additional_value: row.get(4)?,
                unit: row.get(5)?,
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
            additional_value: cur_values.additional_value,
            unit: cur_values.unit,
        });
    }

    values_without_ids
}
