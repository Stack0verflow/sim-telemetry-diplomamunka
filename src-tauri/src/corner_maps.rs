use std::{fs, path::Path};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::analysis::resolve_analysis_file;

use crate::structs;
use structs::{CornerMapRecord};

#[tauri::command]
pub fn load_corner_map_record(app: AppHandle) -> Result<CornerMapRecord, String> {
    let path = resolve_analysis_file(&app, "corner_maps.json")
        .ok_or_else(|| "Bundled corner_maps.json was not found".to_string())?;

    read_record(&path)
}

#[tauri::command]
pub fn import_corner_map_record(app: AppHandle) -> Result<Option<CornerMapRecord>, String> {
    let selected_path = app
        .dialog()
        .file()
        .set_title("Import corner map record")
        .add_filter("JSON", &["json"])
        .blocking_pick_file();

    selected_path
        .map(|file| {
            let path = file.into_path()
                .map_err(|e| e.to_string())?;
            let record = read_record(&path)?;
            tracing::info!(
                path = %path.display(),
                layout_count = record.len(),
                "Corner map imported"
            );
            Ok(record)
        })
        .transpose()
}

#[tauri::command]
pub fn export_corner_map_record(app: AppHandle, record: CornerMapRecord) -> Result<Option<String>, String> {
    validate_corner_map_record(&record)?;

    let selected_path = app
        .dialog()
        .file()
        .set_title("Export corner map record")
        .set_file_name("corner_maps.json")
        .add_filter("JSON", &["json"])
        .blocking_save_file();

    selected_path
        .map(|file| {
            let path = file.into_path()
                .map_err(|e| e.to_string())?;
            let mut content = serde_json::to_string_pretty(&record)
                .map_err(|e| e.to_string())?;
            content.push('\n');

            fs::write(&path, content)
                .map_err(|e| format!("Failed to write '{}': {e}", path.display()))?;

            tracing::info!(
                path = %path.display(),
                layout_count = record.len(),
                "Corner map exported"
            );

            Ok(path.to_string_lossy().into_owned())
        })
        .transpose()
}

// validates a corner map record and returns an error message if any validation fails
fn validate_corner_map_record(record: &CornerMapRecord) -> Result<(), String> {
    for (layout_id, corners) in record {
        if layout_id.trim().is_empty() {
            return Err("Corner map layout IDs cannot be empty".to_string());
        }

        let mut numbers = std::collections::HashSet::new();
        let mut previous_end = 0.0;

        for (index, corner) in corners.iter().enumerate() {
            if corner.number == 0 {
                return Err(format!(
                    "Layout '{layout_id}' contains a corner with number 0"
                ));
            }

            if !numbers.insert(corner.number) {
                return Err(format!(
                    "Layout '{layout_id}' contains duplicate corner number {}",
                    corner.number
                ));
            }

            if corner.name.trim().is_empty() {
                return Err(format!(
                    "Layout '{layout_id}' corner {} must have a name",
                    corner.number
                ));
            }

            if !corner.start.is_finite() || !corner.end.is_finite() {
                return Err(format!(
                    "Layout '{layout_id}' corner {} has a non-finite boundary",
                    corner.number
                ));
            }

            if corner.start < 0.0 || corner.end > 1.0 || corner.start >= corner.end {
                return Err(format!(
                    "Layout '{layout_id}' corner {} has invalid boundaries: start={}, end={}",
                    corner.number, corner.start, corner.end
                ));
            }

            if index > 0 && corner.start < previous_end {
                return Err(format!(
                    "Layout '{layout_id}' corner {} overlaps the preceding corner",
                    corner.number
                ));
            }

            previous_end = corner.end;
        }
    }

    Ok(())
}

// reads a corner map record from a JSON file and validates it
fn read_record(path: &Path) -> Result<CornerMapRecord, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;

    let record = if content.trim().is_empty() {
        CornerMapRecord::new()
    } else {
        serde_json::from_str(&content)
            .map_err(|e| format!("Invalid corner map JSON in '{}': {e}", path.display()))?
    };

    validate_corner_map_record(&record)?;

    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structs::CornerDefinition;
    use std::path::PathBuf;

    /**
     * Creates a new `CornerDefinition` with the specified parameters.
     *
     * # Parameters
     * - `number`: The corner number.
     * - `name`: The name of the corner.
     * - `start`: The starting boundary of the corner.
     * - `end`: The ending boundary of the corner.
     *
     * # Returns
     * A new `CornerDefinition` instance with the specified number, name, start and end.
     */
    fn make_corner_definition(number: u32, name: &str, start: f64, end: f64) -> CornerDefinition {
        CornerDefinition {
            number,
            name: name.to_string(),
            start,
            end,
        }
    }

    /**
     * Creates a new `CornerMapRecord` with the specified parameters.
     *
     * # Parameters
     * - `layout_id`: The ID of the layout.
     * - `corners`: A vector of `CornerDefinition` instances for the layout.
     *
     * # Returns
     * A new `CornerMapRecord` instance containing the specified layout and corners.
     */
    fn make_corner_map_record(layout_id: &str, corners: Vec<CornerDefinition>) -> CornerMapRecord {
        [(layout_id.to_string(), corners)].into_iter().collect()
    }

    /**
     * Creates a temporary file path for a corner map JSON file in the system's temporary directory.
     *
     * # Parameters
     * - `file_name`: The name of the temporary file.
     *
     * # Returns
     * A `PathBuf` representing the full path to the temporary file.
     */
    fn temporary_path(file_name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "sim-telemetry-corner-map-{}-{file_name}",
            uuid::Uuid::new_v4()
        ))
    }

    #[test]
    fn validation_accepts_empty_and_ordered_corner_maps() {
        assert!(validate_corner_map_record(&CornerMapRecord::new()).is_ok());

        let valid = make_corner_map_record(
            "layout-1",
            vec![
                make_corner_definition(1, "First", 0.0, 0.25),
                make_corner_definition(2, "Second", 0.25, 1.0),
            ],
        );

        assert!(validate_corner_map_record(&valid).is_ok());
    }

    #[test]
    fn validation_rejects_empty_layout_ids_and_invalid_corner_identity() {
        let error = validate_corner_map_record(&make_corner_map_record(" ", vec![])).unwrap_err();
        assert!(error.contains("layout IDs cannot be empty"));

        let error = validate_corner_map_record(&make_corner_map_record(
            "layout-1",
            vec![make_corner_definition(0, "First", 0.0, 0.1)],
        ))
        .unwrap_err();
        assert!(error.contains("number 0"));

        let error = validate_corner_map_record(&make_corner_map_record(
            "layout-1",
            vec![
                make_corner_definition(1, "First", 0.0, 0.1),
                make_corner_definition(1, "Duplicate", 0.2, 0.3),
            ],
        ))
        .unwrap_err();
        assert!(error.contains("duplicate corner number 1"));

        let error = validate_corner_map_record(&make_corner_map_record(
            "layout-1",
            vec![make_corner_definition(1, " ", 0.0, 0.1)],
        ))
        .unwrap_err();
        assert!(error.contains("must have a name"));
    }

    #[test]
    fn validation_rejects_non_finite_out_of_range_and_overlapping_boundaries() {
        for invalid in [
            make_corner_definition(1, "First", f64::NAN, 0.1),
            make_corner_definition(1, "First", 0.0, f64::INFINITY),
        ] {
            let error = validate_corner_map_record(&make_corner_map_record("layout-1", vec![invalid]))
                .unwrap_err();
            assert!(error.contains("non-finite boundary"));
        }

        for invalid in [
            make_corner_definition(1, "First", -0.1, 0.1),
            make_corner_definition(1, "First", 0.9, 1.1),
            make_corner_definition(1, "First", 0.5, 0.5),
            make_corner_definition(1, "First", 0.6, 0.5),
        ] {
            let error = validate_corner_map_record(&make_corner_map_record("layout-1", vec![invalid]))
                .unwrap_err();
            assert!(error.contains("invalid boundaries"));
        }

        let overlapping = make_corner_map_record(
            "layout-1",
            vec![
                make_corner_definition(1, "First", 0.0, 0.6),
                make_corner_definition(2, "Second", 0.5, 0.8),
            ],
        );

        let error = validate_corner_map_record(&overlapping).unwrap_err();
        assert!(error.contains("overlaps the preceding corner"));
    }

    #[test]
    fn read_record_handles_missing_empty_valid_and_invalid_files() {
        let missing = temporary_path("missing.json");

        let error = read_record(&missing).unwrap_err();
        assert!(error.contains("Failed to read"));

        let empty = temporary_path("empty.json");
        fs::write(&empty, "  \n").unwrap();

        assert!(read_record(&empty).unwrap().is_empty());

        // clean up the temporary empty file
        fs::remove_file(empty).unwrap();

        let valid = temporary_path("valid.json");
        fs::write(
            &valid,
            r#"{"layout-1":[{"number":1,"name":"First","start":0.0,"end":0.5}]}"#,
        )
        .unwrap();

        let loaded = read_record(&valid).unwrap();
        assert_eq!(loaded["layout-1"][0].name, "First");

        // clean up the temporary valid file
        fs::remove_file(valid).unwrap();

        let malformed = temporary_path("malformed.json");
        fs::write(&malformed, "not-json").unwrap();

        let error = read_record(&malformed).unwrap_err();
        assert!(error.contains("Invalid corner map JSON"));

        // clean up the temporary malformed file
        fs::remove_file(malformed).unwrap();

        let invalid = temporary_path("invalid.json");
        fs::write(
            &invalid,
            r#"{"layout-1":[{"number":0,"name":"First","start":0.0,"end":0.5}]}"#,
        )
        .unwrap();

        let error = read_record(&invalid).unwrap_err();
        assert!(error.contains("number 0"));

        // clean up the temporary invalid file
        fs::remove_file(invalid).unwrap();
    }
}
