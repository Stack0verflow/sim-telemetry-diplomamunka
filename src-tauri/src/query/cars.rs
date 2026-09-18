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

pub fn get_all_cars(state: &AppState) -> Result<Vec<Car>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::test_support::state_with_connection as test_state;

    /**
     * Creates an in-memory SQLite connection with the `cars` table and some initial data.
     */
    fn cars_connection() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE cars (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    class TEXT NOT NULL
                );
                INSERT INTO cars (id, name, class) VALUES
                    ('car-1', 'GT3 Car', 'GT3'),
                    ('car-2', 'GT4 Car', 'GT4');",
            )
            .unwrap();
        connection
    }

    #[test]
    fn car_queries_return_stored_cars_and_classes() {
        let state = test_state(cars_connection());

        let mut cars = get_all_cars(&state).unwrap();
        cars.sort_by(|left, right| left.id.cmp(&right.id));

        assert_eq!(cars.len(), 2);
        assert_eq!(cars[0].id, "car-1");
        assert_eq!(cars[0].name, "GT3 Car");
        assert_eq!(cars[0].class, "GT3");
        assert_eq!(
            get_car_class_by_id(&state.db_connection.lock().unwrap(), "car-2").unwrap(),
            "GT4"
        );
    }

    #[test]
    fn car_queries_report_missing_rows_and_tables() {
        let connection = cars_connection();
        assert!(get_car_class_by_id(&connection, "missing-car").is_err());

        let missing_table = Connection::open_in_memory().unwrap();
        assert!(get_car_class_by_id(&missing_table, "car-1").is_err());
        assert!(get_all_cars(&test_state(missing_table)).is_err());
    }

    #[test]
    fn get_all_cars_reports_invalid_column_types() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE cars (id INTEGER, name TEXT, class TEXT);
                 INSERT INTO cars (id, name, class) VALUES (1, 'Car', 'GT3');",
            )
            .unwrap();

        assert!(get_all_cars(&test_state(connection)).is_err());
    }
}
