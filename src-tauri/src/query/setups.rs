use rusqlite::{params, Connection};

use crate::structs::{
    AppState, Setup, SetupSyncMetadataUpdate, SetupValue, SetupValueWithoutId,
};

pub fn get_all_setups(state: &AppState) -> Result<Vec<Setup>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare(
            "SELECT id, name, user_id, game_id, track_id, car_id, conditions,
                    source_path, values_hash, created_at, last_updated_at, is_synced,
                    sync_excluded, sync_owner_id, server_is_public
             FROM setups",
        )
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
                sync_excluded: row.get(12)?,
                sync_owner_id: row.get(13)?,
                server_is_public: row.get(14)?,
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
                is_synced,
                sync_excluded,
                sync_owner_id,
                server_is_public
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8,
                ?9, ?10, ?11, ?12, ?13, ?14, ?15
            )"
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
            i32::from(setup.sync_excluded),
            setup.sync_owner_id,
            setup.server_is_public,
        ))
        .map_err(|e| e.to_string())?;

    save_setup_values(conn, setup.id, setup.values)?;

    Ok(())
}

/**
 * Updates the synchronization metadata for a list of setups in the database
 *
 * # Arguments
 * * `state` - The application state containing the database connection.
 * * `updates` - A vector of `SetupSyncMetadataUpdate` containing the updates to apply.
 *
 * # Returns
 * * `Ok(())` if all updates were successfully applied, or the error occurred during the update process.
 */
pub fn update_setup_sync_metadata(
    state: &AppState,
    updates: Vec<SetupSyncMetadataUpdate>,
) -> Result<(), String> {
    let mut conn = state.db_connection.lock()
        .map_err(|e| e.to_string())?;
    let transaction = conn.transaction()
        .map_err(|e| e.to_string())?;

    for update in updates {
        let updated_rows = transaction
            .execute(
                "UPDATE setups
                 SET is_synced = ?1,
                     sync_excluded = ?2,
                     sync_owner_id = ?3,
                     server_is_public = ?4
                 WHERE id = ?5",
                params![
                    update.is_synced,
                    update.sync_excluded,
                    update.sync_owner_id,
                    update.server_is_public,
                    update.id,
                ],
            )
            .map_err(|e| e.to_string())?;

        if updated_rows != 1 {
            return Err(format!("Setup not found: {}", update.id));
        }
    }

    transaction.commit()
        .map_err(|e| e.to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::{database_with_connection, make_setup, state_with_connection};

    #[test]
    fn setup_round_trip_reads_values_and_matches_nullable_car_id() {
        let connection = database_with_connection();
        save_setup(&connection, make_setup("setup-1", Some("car-1"))).unwrap();
        save_setup(&connection, make_setup("setup-2", None)).unwrap();

        assert!(is_setup_in_database(&connection, "game-1", "track-1", Some("car-1"), "hash-1").unwrap());
        assert!(is_setup_in_database(&connection, "game-1", "track-1", None, "hash-1").unwrap());
        assert!(!is_setup_in_database(&connection, "game-1", "other-track", None, "hash-1").unwrap());
        assert!(!is_setup_in_database(&connection, "game-1", "track-1", Some("car-2"), "hash-1").unwrap());

        let all = get_all_setups(&state_with_connection(connection)).unwrap();
        assert_eq!(all.len(), 2);

        let first = all.iter().find(|setup| setup.id == "setup-1").unwrap();
        assert_eq!(first.name, "Dry setup");
        assert_eq!(first.game_id, "game-1");
        assert_eq!(first.car_id.as_deref(), Some("car-1"));
        assert_eq!(first.values.len(), 1);
        assert_eq!(first.values[0].category, "tyres");
        assert_eq!(first.values[0].key, "pressure");
        assert_eq!(first.values[0].value, 25.5);
        assert_eq!(first.values[0].unit.as_deref(), Some("psi"));
    }

    #[test]
    fn setup_sync_metadata_updates_are_atomic() {
        let connection = database_with_connection();

        save_setup(&connection, make_setup("setup-1", Some("car-1"))).unwrap();
        save_setup(&connection, make_setup("setup-2", Some("car-2"))).unwrap();

        let state = state_with_connection(connection);

        update_setup_sync_metadata(
            &state,
            vec![
                SetupSyncMetadataUpdate {
                    id: "setup-1".into(),
                    is_synced: true,
                    sync_excluded: false,
                    sync_owner_id: Some("owner-1".into()),
                    server_is_public: Some(true),
                },
                SetupSyncMetadataUpdate {
                    id: "setup-2".into(),
                    is_synced: true,
                    sync_excluded: true,
                    sync_owner_id: Some("owner-2".into()),
                    server_is_public: Some(false),
                },
            ],
        )
        .unwrap();

        let setups = get_all_setups(&state).unwrap();

        let first = setups.iter().find(|setup| setup.id == "setup-1").unwrap();
        assert!(first.is_synced);
        assert!(!first.sync_excluded);
        assert_eq!(first.sync_owner_id.as_deref(), Some("owner-1"));
        assert_eq!(first.server_is_public, Some(true));

        let second = setups.iter().find(|setup| setup.id == "setup-2").unwrap();
        assert!(second.is_synced);
        assert!(second.sync_excluded);
        assert_eq!(second.sync_owner_id.as_deref(), Some("owner-2"));
        assert_eq!(second.server_is_public, Some(false));

        let error = update_setup_sync_metadata(
            &state,
            vec![
                SetupSyncMetadataUpdate {
                    id: "setup-1".into(),
                    is_synced: false,
                    sync_excluded: true,
                    sync_owner_id: None,
                    server_is_public: None,
                },
                SetupSyncMetadataUpdate {
                    id: "missing".into(),
                    is_synced: false,
                    sync_excluded: false,
                    sync_owner_id: None,
                    server_is_public: None,
                },
            ],
        )
        .unwrap_err();

        assert!(error.contains("Setup not found: missing"));

        let setups = get_all_setups(&state).unwrap();

        // setup-1 should remain unchanged after the failed update attempt
        let first = setups.iter().find(|setup| setup.id == "setup-1").unwrap();
        assert!(first.is_synced);
        assert!(!first.sync_excluded);
        assert_eq!(first.sync_owner_id.as_deref(), Some("owner-1"));
        assert_eq!(first.server_is_public, Some(true));
    }

    #[test]
    fn setup_value_conversion_handles_empty_and_populated_values() {
        assert!(convert_values_to_values_without_ids(vec![]).is_empty());

        let converted = convert_values_to_values_without_ids(vec![SetupValue {
            setup_id: "setup-1".into(), category: "suspension".into(), key: "camber".into(),
            value: -2.0, additional_value: Some("front".into()), unit: Some("degrees".into()),
        }]);

        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].additional_value.as_deref(), Some("front"));
        assert_eq!(converted[0].value, -2.0);
    }

    #[test]
    fn setup_queries_report_missing_tables_and_duplicate_values() {
        let connection = database_with_connection();
        assert!(get_all_setups(&state_with_connection(Connection::open_in_memory().unwrap())).is_err());
        assert!(is_setup_in_database(&Connection::open_in_memory().unwrap(), "game-1", "track-1", None, "hash-1").is_err());

        save_setup(&connection, make_setup("setup-1", None)).unwrap();
        assert!(save_setup(&connection, make_setup("setup-1", None)).is_err());

        let duplicate_value = make_setup("another", None).values.remove(0);
        assert!(save_setup_values(&connection, "setup-1".into(), vec![duplicate_value]).is_err());

        connection.execute_batch("DROP TABLE setup_values;").unwrap();
        assert!(save_setup_values(&connection, "setup-1".into(), vec![]).is_err());
        assert!(save_setup(&connection, make_setup("setup-2", None)).is_err());
        assert!(get_all_values_for_setup(&connection, &make_setup("setup-1", None)).is_err());

        let all = get_all_setups(&state_with_connection(connection)).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|setup| setup.values.is_empty()));
    }

    #[test]
    fn setup_queries_report_invalid_column_types() {
        let connection = database_with_connection();
        connection.execute_batch("DROP TABLE setups; CREATE TABLE setups (
            id INTEGER, name TEXT, user_id TEXT, game_id TEXT, track_id TEXT, car_id TEXT,
            conditions TEXT, source_path TEXT, values_hash TEXT, created_at TEXT,
            last_updated_at TEXT, is_synced INTEGER, sync_excluded INTEGER,
            sync_owner_id TEXT, server_is_public INTEGER
        ); INSERT INTO setups VALUES (1, 'Name', NULL, 'game-1', 'track-1', NULL, 'dry',
            'setup.json', 'hash-1', 'now', 'now', 0, 0, NULL, NULL);").unwrap();

        assert!(get_all_setups(&state_with_connection(connection)).is_err());

        let connection = database_with_connection();
        connection.execute_batch("DROP TABLE setup_values; CREATE TABLE setup_values (
            setup_id TEXT, category INTEGER, key TEXT, value REAL, additional_value TEXT, unit TEXT
        ); INSERT INTO setup_values VALUES ('setup-1', 1, 'pressure', 25.5, NULL, 'psi');").unwrap();

        assert!(get_all_values_for_setup(&connection, &make_setup("setup-1", None)).is_err());
    }
}
