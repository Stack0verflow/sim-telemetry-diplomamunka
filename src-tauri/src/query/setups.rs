use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::BTreeSet;

use crate::structs::{AppState, Setup, SetupSyncMetadataUpdate, SetupValue, SetupValueWithoutId};

/**
 * Converts a database row into a `Setup` struct.
 *
 * # Arguments
 * * `row` - A reference to the database row to convert.
 *
 * # Returns
 * A `Result` containing the `Setup` struct if successful, or an error if the conversion fails.
 */
fn setup_from_row(row: &Row<'_>) -> rusqlite::Result<Setup> {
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
        values: vec![],
    })
}

/**
 * Retrieves all setups from the database.
 *
 * # Arguments
 * * `state` - A reference to the application state containing the database connection.
 *
 * # Returns
 * A `Result` containing a vector of `Setup` structs if successful, or an error message if the query fails.
 */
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
        .query_map([], setup_from_row)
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

pub fn get_setup_by_source_path(
    conn: &Connection,
    source_path: &str,
) -> Result<Option<Setup>, String> {
    conn.query_row(
        "SELECT id, name, user_id, game_id, track_id, car_id, conditions,
                    source_path, values_hash, created_at, last_updated_at, is_synced,
                    sync_excluded, sync_owner_id, server_is_public
             FROM setups
             WHERE source_path = ?1",
        [source_path],
        setup_from_row,
    )
    .optional()
    .map_err(|e| e.to_string())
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
            )",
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
 * Updates an existing setup in the database based on its source path.
 *
 * # Arguments
 * * `conn` - A reference to the database connection.
 * * `setup` - The `Setup` struct containing the updated setup information.
 *
 * # Returns
 * * `Ok(())` if the update was successful, or an error message if the update failed.
 */
pub fn update_setup_from_source(conn: &mut Connection, setup: Setup) -> Result<(), String> {
    let transaction = conn.transaction().map_err(|e| e.to_string())?;

    let updated_rows = transaction
        .execute(
            "UPDATE setups
            SET name = ?1,
                game_id = ?2,
                track_id = ?3,
                car_id = ?4,
                source_path = ?5,
                values_hash = ?6,
                last_updated_at = ?7,
                is_synced = 0
            WHERE id = ?8",
            params![
                setup.name,
                setup.game_id,
                setup.track_id,
                setup.car_id,
                setup.source_path,
                setup.values_hash,
                setup.last_updated_at,
                setup.id,
            ],
        )
        .map_err(|e| e.to_string())?;

    if updated_rows != 1 {
        return Err(format!("Setup not found: {}", setup.id));
    }

    // delete existing setup values
    transaction
        .execute(
            "DELETE FROM setup_values WHERE setup_id = ?1",
            [setup.id.as_str()],
        )
        .map_err(|e| e.to_string())?;

    // save the new setup values
    save_setup_values(&transaction, setup.id, setup.values)?;

    transaction.commit().map_err(|e| e.to_string())
}

/**
 * Updates the synchronization metadata for a list of setups in the database
 *
 * # Arguments
 * * `state` - The application state containing the database connection.
 * * `updates` - A vector of `SetupSyncMetadataUpdate` containing the updates to apply.
 *
 * # Returns
 * A sorted list of sessions marked for setup-link refresh, or an error if the
 * transaction could not be applied.
 */
pub fn update_setup_sync_metadata(
    state: &AppState,
    updates: Vec<SetupSyncMetadataUpdate>,
) -> Result<Vec<String>, String> {
    let mut conn = state.db_connection.lock().map_err(|e| e.to_string())?;
    let transaction = conn.transaction().map_err(|e| e.to_string())?;

    let mut affected_session_ids = BTreeSet::new();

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

        // update those sessions that are dependent on this setup
        if update.refresh_dependent_session_links {
            let mut statement = transaction
                .prepare(
                    "SELECT DISTINCT session_id
                     FROM laps
                     WHERE setup_id = ?1
                     ORDER BY session_id",
                )
                .map_err(|e| e.to_string())?;
            let session_ids = statement
                .query_map([update.id.as_str()], |row| row.get::<_, String>(0))
                .map_err(|e| e.to_string())?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;

            transaction
                .execute(
                    "UPDATE sessions
                     SET is_synced = 0,
                         needs_setup_link_refresh = 1
                     WHERE id IN (
                         SELECT session_id
                         FROM laps
                         WHERE setup_id = ?1
                     )",
                    [update.id.as_str()],
                )
                .map_err(|e| e.to_string())?;

            affected_session_ids.extend(session_ids);
        }
    }

    transaction.commit().map_err(|e| e.to_string())?;

    Ok(affected_session_ids.into_iter().collect())
}

pub fn save_setup_values(
    conn: &Connection,
    setup_id: String,
    setup_values: Vec<SetupValueWithoutId>,
) -> Result<(), String> {
    let mut statement = conn
        .prepare(
            "INSERT INTO setup_values (
                setup_id,
                category,
                key,
                value,
                additional_value,
                unit
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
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
                setup_value.unit,
            ))
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn get_all_values_for_setup(
    conn: &Connection,
    setup: &Setup,
) -> Result<Vec<SetupValueWithoutId>, String> {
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
    use crate::query::{
        sessions::{get_session_by_id, save_session},
        test_support::{
            database_with_connection, make_lap, make_session, make_setup, state_with_connection,
        },
    };

    #[test]
    fn setup_round_trip_reads_values_and_finds_source_paths() {
        let connection = database_with_connection();
        let first_setup = make_setup("setup-1", Some("car-1"));
        let first_source_path = first_setup.source_path.clone();

        save_setup(&connection, first_setup).unwrap();
        save_setup(&connection, make_setup("setup-2", None)).unwrap();

        assert_eq!(
            get_setup_by_source_path(&connection, &first_source_path)
                .unwrap()
                .unwrap()
                .id,
            "setup-1",
        );
        assert!(get_setup_by_source_path(&connection, "missing.json")
            .unwrap()
            .is_none());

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
    fn setup_source_paths_are_unique_and_equal_contents_are_allowed() {
        let connection = database_with_connection();
        let first_setup = make_setup("setup-1", Some("car-1"));
        let mut duplicate_path = make_setup("setup-2", Some("car-1"));
        duplicate_path.source_path = first_setup.source_path.clone();

        save_setup(&connection, first_setup).unwrap();
        assert!(save_setup(&connection, duplicate_path).is_err());

        save_setup(&connection, make_setup("setup-3", Some("car-1"))).unwrap();

        let setup_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM setups", [], |row| row.get(0))
            .unwrap();
        assert_eq!(setup_count, 2);
    }

    #[test]
    fn setup_source_updates_replace_values_and_preserve_local_metadata() {
        let mut connection = database_with_connection();
        let mut original_setup = make_setup("setup-1", Some("car-1"));
        original_setup.user_id = Some("local-user".into());
        original_setup.is_synced = true;
        original_setup.sync_excluded = true;
        original_setup.sync_owner_id = Some("owner-1".into());
        original_setup.server_is_public = Some(true);
        save_setup(&connection, original_setup.clone()).unwrap();

        let mut updated_setup = original_setup.clone();
        updated_setup.name = "Updated setup".into();
        updated_setup.game_id = "game-2".into();
        updated_setup.track_id = "track-2".into();
        updated_setup.car_id = Some("car-2".into());
        updated_setup.values_hash = "hash-2".into();
        updated_setup.last_updated_at = "2026-02-01".into();
        updated_setup.values = vec![
            SetupValueWithoutId {
                category: "aero".into(),
                key: "wing".into(),
                value: 4.0,
                additional_value: None,
                unit: None,
            },
            SetupValueWithoutId {
                category: "strategy".into(),
                key: "fuel".into(),
                value: 50.0,
                additional_value: Some("race".into()),
                unit: Some("litres".into()),
            },
        ];

        // update the setup from the source, replacing values and preserving local metadata
        update_setup_from_source(&mut connection, updated_setup).unwrap();

        let stored_setup = get_setup_by_source_path(&connection, &original_setup.source_path)
            .unwrap()
            .unwrap();
        let values = get_all_values_for_setup(&connection, &stored_setup).unwrap();

        // verify that the stored setup has the updated values while preserving the original metadata
        assert_eq!(stored_setup.id, original_setup.id);
        assert_eq!(stored_setup.created_at, original_setup.created_at);
        assert_eq!(stored_setup.user_id, original_setup.user_id);
        assert_eq!(stored_setup.conditions, original_setup.conditions);
        assert!(!stored_setup.is_synced);
        assert_eq!(stored_setup.sync_excluded, original_setup.sync_excluded);
        assert_eq!(stored_setup.sync_owner_id, original_setup.sync_owner_id);
        assert_eq!(
            stored_setup.server_is_public,
            original_setup.server_is_public
        );
        assert_eq!(stored_setup.name, "Updated setup");
        assert_eq!(stored_setup.game_id, "game-2");
        assert_eq!(stored_setup.track_id, "track-2");
        assert_eq!(stored_setup.car_id.as_deref(), Some("car-2"));
        assert_eq!(stored_setup.values_hash, "hash-2");
        assert_eq!(stored_setup.last_updated_at, "2026-02-01");
        assert_eq!(values.len(), 2);
        assert!(values.iter().all(|value| value.category != "tyres"));
    }

    #[test]
    fn setup_source_updates_roll_back_metadata_and_values_on_failure() {
        let mut connection = database_with_connection();
        let original_setup = make_setup("setup-1", Some("car-1"));
        save_setup(&connection, original_setup.clone()).unwrap();

        let duplicate_value = SetupValueWithoutId {
            category: "aero".into(),
            key: "wing".into(),
            value: 4.0,
            additional_value: None,
            unit: None,
        };
        let mut invalid_update = original_setup.clone();
        invalid_update.name = "Invalid update".into();
        invalid_update.values_hash = "invalid-hash".into();
        invalid_update.last_updated_at = "2026-02-01".into();
        invalid_update.values = vec![duplicate_value.clone(), duplicate_value];

        assert!(update_setup_from_source(&mut connection, invalid_update).is_err());

        let stored = get_setup_by_source_path(&connection, &original_setup.source_path)
            .unwrap()
            .unwrap();
        let values = get_all_values_for_setup(&connection, &stored).unwrap();

        // verify that the values have not been duplicated and remain consistent with the original setup
        assert_eq!(stored.name, original_setup.name);
        assert_eq!(stored.values_hash, original_setup.values_hash);
        assert_eq!(stored.last_updated_at, original_setup.last_updated_at);
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].category, "tyres");
    }

    #[test]
    fn setup_sync_metadata_updates_are_atomic() {
        let mut connection = database_with_connection();

        save_setup(&connection, make_setup("setup-1", Some("car-1"))).unwrap();
        save_setup(&connection, make_setup("setup-2", Some("car-2"))).unwrap();

        let mut linked_session = make_session("session-1", "2026-01-02");
        linked_session.is_synced = true;
        let mut linked_lap = make_lap("lap-1", "session-1");
        linked_lap.setup_id = Some("setup-1".into());
        linked_session.laps = vec![linked_lap];
        save_session(&mut connection, linked_session).unwrap();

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
                    refresh_dependent_session_links: false,
                },
                SetupSyncMetadataUpdate {
                    id: "setup-2".into(),
                    is_synced: true,
                    sync_excluded: true,
                    sync_owner_id: Some("owner-2".into()),
                    server_is_public: Some(false),
                    refresh_dependent_session_links: false,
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
                    refresh_dependent_session_links: true,
                },
                SetupSyncMetadataUpdate {
                    id: "missing".into(),
                    is_synced: false,
                    sync_excluded: false,
                    sync_owner_id: None,
                    server_is_public: None,
                    refresh_dependent_session_links: false,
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

        let conn = state.db_connection.lock().unwrap();
        let linked_session = get_session_by_id(&conn, "session-1").unwrap();
        assert!(linked_session.is_synced);
        assert!(!linked_session.needs_setup_link_refresh);
    }

    #[test]
    fn setup_confirmation_marks_dependent_sessions_for_link_refresh() {
        let mut connection = database_with_connection();

        save_setup(&connection, make_setup("setup-1", Some("car-1"))).unwrap();
        save_setup(&connection, make_setup("setup-2", Some("car-2"))).unwrap();

        let mut first_session = make_session("session-b", "2026-01-02");
        first_session.is_synced = true;
        first_session.sync_excluded = true;
        first_session.sync_owner_id = Some("owner-1".into());
        first_session.server_is_public = Some(true);
        first_session.last_synced_metadata_hash = Some("hash-b".into());

        let mut first_lap = make_lap("lap-b-1", "session-b");
        first_lap.setup_id = Some("setup-1".into());
        let mut second_lap = make_lap("lap-b-2", "session-b");
        second_lap.lap_number = 2;
        second_lap.setup_id = Some("setup-2".into());

        first_session.laps = vec![first_lap, second_lap];
        save_session(&mut connection, first_session).unwrap();

        let mut second_session = make_session("session-a", "2026-01-03");
        second_session.is_synced = true;
        let mut second_session_lap = make_lap("lap-a-1", "session-a");
        second_session_lap.setup_id = Some("setup-1".into());

        second_session.laps = vec![second_session_lap];
        save_session(&mut connection, second_session).unwrap();

        let mut unrelated_session = make_session("session-c", "2026-01-04");
        unrelated_session.is_synced = true;

        unrelated_session.laps = vec![make_lap("lap-c-1", "session-c")];
        save_session(&mut connection, unrelated_session).unwrap();

        let state = state_with_connection(connection);
        let affected = update_setup_sync_metadata(
            &state,
            vec![
                SetupSyncMetadataUpdate {
                    id: "setup-2".into(),
                    is_synced: true,
                    sync_excluded: false,
                    sync_owner_id: Some("owner-1".into()),
                    server_is_public: Some(false),
                    refresh_dependent_session_links: true,
                },
                SetupSyncMetadataUpdate {
                    id: "setup-1".into(),
                    is_synced: true,
                    sync_excluded: false,
                    sync_owner_id: Some("owner-1".into()),
                    server_is_public: Some(false),
                    refresh_dependent_session_links: true,
                },
            ],
        )
        .unwrap();

        assert_eq!(affected, vec!["session-a", "session-b"]);

        let conn = state.db_connection.lock().unwrap();
        let first_session = get_session_by_id(&conn, "session-b").unwrap();
        assert!(!first_session.is_synced);
        assert!(first_session.needs_setup_link_refresh);
        assert!(first_session.sync_excluded);
        assert_eq!(first_session.sync_owner_id.as_deref(), Some("owner-1"));
        assert_eq!(first_session.server_is_public, Some(true));
        assert_eq!(
            first_session.last_synced_metadata_hash.as_deref(),
            Some("hash-b")
        );

        let second_session = get_session_by_id(&conn, "session-a").unwrap();
        assert!(!second_session.is_synced);
        assert!(second_session.needs_setup_link_refresh);

        let unrelated_session = get_session_by_id(&conn, "session-c").unwrap();
        assert!(unrelated_session.is_synced);
        assert!(!unrelated_session.needs_setup_link_refresh);
    }

    #[test]
    fn setup_confirmation_rolls_back_when_dependent_sessions_cannot_be_queried() {
        let connection = database_with_connection();

        save_setup(&connection, make_setup("setup-1", Some("car-1"))).unwrap();
        connection.execute_batch("DROP TABLE laps;").unwrap();

        let state = state_with_connection(connection);

        let error = update_setup_sync_metadata(
            &state,
            vec![SetupSyncMetadataUpdate {
                id: "setup-1".into(),
                is_synced: true,
                sync_excluded: false,
                sync_owner_id: Some("owner-1".into()),
                server_is_public: Some(true),
                refresh_dependent_session_links: true,
            }],
        )
        .unwrap_err();

        assert!(error.contains("no such table: laps"));

        let setup = get_all_setups(&state).unwrap().remove(0);
        assert!(!setup.is_synced);
        assert!(setup.sync_owner_id.is_none());
        assert!(setup.server_is_public.is_none());
    }

    #[test]
    fn setup_value_conversion_handles_empty_and_populated_values() {
        assert!(convert_values_to_values_without_ids(vec![]).is_empty());

        let converted = convert_values_to_values_without_ids(vec![SetupValue {
            setup_id: "setup-1".into(),
            category: "suspension".into(),
            key: "camber".into(),
            value: -2.0,
            additional_value: Some("front".into()),
            unit: Some("degrees".into()),
        }]);

        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].additional_value.as_deref(), Some("front"));
        assert_eq!(converted[0].value, -2.0);
    }

    #[test]
    fn setup_queries_report_missing_tables_and_duplicate_values() {
        let connection = database_with_connection();
        assert!(get_all_setups(&state_with_connection(
            Connection::open_in_memory().unwrap()
        ))
        .is_err());
        assert!(
            get_setup_by_source_path(&Connection::open_in_memory().unwrap(), "setup.json",)
                .is_err()
        );

        save_setup(&connection, make_setup("setup-1", None)).unwrap();
        assert!(save_setup(&connection, make_setup("setup-1", None)).is_err());

        let duplicate_value = make_setup("another", None).values.remove(0);
        assert!(save_setup_values(&connection, "setup-1".into(), vec![duplicate_value]).is_err());

        connection
            .execute_batch("DROP TABLE setup_values;")
            .unwrap();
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
        connection
            .execute_batch(
                "DROP TABLE setups; CREATE TABLE setups (
            id INTEGER, name TEXT, user_id TEXT, game_id TEXT, track_id TEXT, car_id TEXT,
            conditions TEXT, source_path TEXT, values_hash TEXT, created_at TEXT,
            last_updated_at TEXT, is_synced INTEGER, sync_excluded INTEGER,
            sync_owner_id TEXT, server_is_public INTEGER
        ); INSERT INTO setups VALUES (1, 'Name', NULL, 'game-1', 'track-1', NULL, 'dry',
            'setup.json', 'hash-1', 'now', 'now', 0, 0, NULL, NULL);",
            )
            .unwrap();

        assert!(get_all_setups(&state_with_connection(connection)).is_err());

        let connection = database_with_connection();
        connection
            .execute_batch(
                "DROP TABLE setup_values; CREATE TABLE setup_values (
            setup_id TEXT, category INTEGER, key TEXT, value REAL, additional_value TEXT, unit TEXT
        ); INSERT INTO setup_values VALUES ('setup-1', 1, 'pressure', 25.5, NULL, 'psi');",
            )
            .unwrap();

        assert!(get_all_values_for_setup(&connection, &make_setup("setup-1", None)).is_err());
    }
}
