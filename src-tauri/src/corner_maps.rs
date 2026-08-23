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
            read_record(&path)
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
