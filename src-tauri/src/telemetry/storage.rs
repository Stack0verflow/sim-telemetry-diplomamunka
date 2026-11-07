use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use tauri::{AppHandle, Manager};

use crate::telemetry::model;
use model::{StoredTelemetrySample, TelemetryTimestamp};

#[tauri::command]
pub fn load_lap_telemetry(app_handle: AppHandle, lap_id: String) -> Result<Vec<StoredTelemetrySample>, String> {
    let path = find_timed_lap_telemetry_path(&app_handle, &lap_id)?
        .ok_or_else(|| format!("Telemetry file not found for lap {lap_id}"))?;

    load_telemetry_file(&path)
}

/**
 * Loads telemetry data from the specified gzipped JSONL file.
 *
 * # Arguments
 * * `path` - A reference to the path of the telemetry file.
 *
 * # Returns
 * A vector of `StoredTelemetrySample` on success, or an error message on failure.
 */
fn load_telemetry_file(path: &Path) -> Result<Vec<StoredTelemetrySample>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let reader = BufReader::new(GzDecoder::new(file));
    let mut telemetry_data = Vec::new();

    for (index, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }

        let telemetry = serde_json::from_str::<StoredTelemetrySample>(&line)
            .map_err(|e| format!("Malformed telemetry JSON on line {}: {e}", index + 1))?;
        telemetry_data.push(telemetry);
    }

    Ok(telemetry_data)
}

/**
 * Gets the time range (first and last timestamps) of the telemetry data for a given session.
 *
 * # Arguments
 * * `app_handle` - A reference to the application handle.
 * * `session_id` - The ID of the session.
 *
 * # Returns
 * An `Option` containing a tuple of the first and last timestamps if telemetry data exists, or `None` if no telemetry data is found.
 * Returns an error message on failure.
 */
pub(crate) fn get_session_telemetry_time_range(app_handle: &AppHandle, session_id: &str) -> Result<Option<(u64, u64)>, String> {
    let directory = get_telemetry_directory(app_handle)?;

    get_session_telemetry_time_range_in_directory(&directory, session_id)
}

/**
 * Gets the time range (first and last timestamps) of the telemetry data for a given session within the specified directory.
 *
 * # Arguments
 * * `directory` - A reference to the path of the directory containing telemetry files.
 * * `session_id` - The ID of the session.
 *
 * # Returns
 * An `Option` containing a tuple of the first and last timestamps if telemetry data exists, or `None` if no telemetry data is found.
 * Returns an error message on failure.
 */
fn get_session_telemetry_time_range_in_directory(directory: &Path, session_id: &str) -> Result<Option<(u64, u64)>, String> {
    if !directory.exists() {
        return Ok(None);
    }

    let filename_prefix = format!("session_{session_id}_lap_");
    let mut first_timestamp: Option<u64> = None;
    let mut last_timestamp: Option<u64> = None;

    // iterate over all files in the directory and find the telemetry files for the given session
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        // get the path and the file name of the current directory entry
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        // if it is not a telemetry file, or it does not match the expected session and lap pattern, skip it
        if !path.is_file()
            || !file_name.starts_with(&filename_prefix)
            || !file_name.ends_with(".jsonl.gz")
        {
            continue;
        }

        // open the telemetry file
        let file = fs::File::open(&path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(GzDecoder::new(file));

        // iterate over each line in the telemetry file
        for (index, line) in reader.lines().enumerate() {
            let line = line.map_err(|e| e.to_string())?;

            // skip empty lines
            if line.trim().is_empty() {
                continue;
            }

            let sample: TelemetryTimestamp = serde_json::from_str(&line).map_err(|e| {
                format!(
                    "Malformed telemetry JSON in '{}' on line {}: {e}",
                    path.display(),
                    index + 1
                )
            })?;

            // if the current sample is smaller/bigger than the existing first/last timestamp, update them accordingly
            first_timestamp = Some(
                first_timestamp.map_or(sample.timestamp, |value| value.min(sample.timestamp))
            );
            last_timestamp = Some(
                last_timestamp.map_or(sample.timestamp, |value| value.max(sample.timestamp))
            );
        }
    }

    // return the first and last timestamps as a tuple
    Ok(first_timestamp.zip(last_timestamp))
}

/**
 * Gets the path to the telemetry file for a specific lap within a session.
 *
 * # Arguments
 * * `app_handle` - A reference to the application handle.
 * * `session_id` - The ID of the session.
 * * `lap_type` - The type of the lap.
 * * `lap_id` - The ID of the lap.
 *
 * # Returns
 * The path to the lap telemetry file, or an error message if the path cannot be determined.
 */
pub(crate) fn get_lap_telemetry_path(
    app_handle: &AppHandle,
    session_id: &str,
    lap_type: &str,
    lap_id: &str,
) -> Result<PathBuf, String> {
    let directory = get_telemetry_directory(app_handle)?;
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;

    Ok(directory.join(get_lap_telemetry_file_name(session_id, lap_type, lap_id)))
}

/**
 * Finds the path to the telemetry file for a specific timed lap.
 *
 * # Arguments
 * * `app_handle` - A reference to the application handle.
 * * `lap_id` - The ID of the timed lap.
 *
 * # Returns
 * The path to the telemetry file if it exists, `None` if it does not, or an error message if the path cannot be determined.
 */
pub(crate) fn find_timed_lap_telemetry_path(app_handle: &AppHandle, lap_id: &str) -> Result<Option<PathBuf>, String> {
    let directory = get_telemetry_directory(app_handle)?;

    if !directory.exists() {
        return Ok(None);
    }

    // the telemetry files are named like this: session_<session_id>_lap_timed_<lap_id>.jsonl.gz
    let expected_suffix = format!("_lap_timed_{lap_id}.jsonl.gz");
    let entries = fs::read_dir(&directory).map_err(|e| e.to_string())?;

    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();

        if !path.is_file() {
            continue;
        }

        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        // check if the file name matches the expected pattern for a timed lap telemetry file
        if file_name.starts_with("session_") && file_name.ends_with(&expected_suffix) {
            return Ok(Some(path));
        }
    }

    Ok(None)
}

/**
 * Gets the path to the telemetry directory for the application.
 *
 * # Arguments
 * * `app_handle` - A reference to the application handle.
 *
 * # Returns
 * The path to the telemetry directory, or an error message if the path cannot be determined.
 */
fn get_telemetry_directory(app_handle: &AppHandle) -> Result<PathBuf, String> {
    app_handle
        .path()
        .app_data_dir()
        .map(|path| path.join("telemetry"))
        .map_err(|e| e.to_string())
}

/**
 * Gets the file name for a lap telemetry file.
 *
 * # Arguments
 * * `session_id` - The ID of the session.
 * * `lap_type` - The type of the lap.
 * * `lap_id` - The ID of the lap.
 *
 * # Returns
 * The file name (with extension) for the lap telemetry file.
 */
pub(crate) fn get_lap_telemetry_file_name(session_id: &str, lap_type: &str, lap_id: &str) -> String {
    format!("session_{session_id}_lap_{lap_type}_{lap_id}.jsonl")
}

/**
 * Appends a telemetry sample to the specified file. Creates the file if it does not exist yet.
 *
 * # Arguments
 * * `path` - The path to the telemetry file.
 * * `telemetry` - The telemetry sample to append.
 *
 * # Returns
 * `Ok(())` if the operation was successful, or an error message if it failed.
 */
pub(crate) fn append_telemetry_to_file(path: &Path, telemetry: &StoredTelemetrySample) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;

    let json = serde_json::to_string(telemetry).map_err(|e| e.to_string())?;
    writeln!(file, "{json}").map_err(|e| e.to_string())
}

/**
 * Compresses the specified telemetry file using gzip and removes the original file.
 *
 * # Arguments
 * * `path` - The path to the telemetry file to compress.
 *
 * # Returns
 * The path to the compressed file, or an error message if the operation failed.
 */
pub(crate) fn compress_file(path: &Path) -> Result<PathBuf, String> {
    let compressed_path = path.with_extension("jsonl.gz");
    let input = fs::File::open(path).map_err(|e| e.to_string())?;
    let output = fs::File::create(&compressed_path).map_err(|e| e.to_string())?;

    let mut encoder = GzEncoder::new(output, Compression::default());
    let mut reader = BufReader::new(input);
    std::io::copy(&mut reader, &mut encoder).map_err(|e| e.to_string())?;

    encoder.finish().map_err(|e| e.to_string())?;
    fs::remove_file(path).map_err(|e| e.to_string())?;

    tracing::info!(
        "Telemetry file {} compressed",
        compressed_path.display()
    );

    Ok(compressed_path)
}

/**
 * Deletes the specified file if it exists.
 *
 * # Arguments
 * * `path` - The path to the file to delete.
 *
 * # Returns
 * `Ok(())` if the file was successfully deleted or did not exist, or an error message if the operation failed.
 */
pub(crate) fn delete_file_if_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /**
     * Creates a temporary directory for testing purposes.
     *
     * # Returns
     * The path to the created temporary directory.
     */
    fn create_temp_directory() -> PathBuf {
        let directory = std::env::temp_dir()
            .join(format!("sim-telemetry-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();

        directory
    }

    #[test]
    /**
     * Tests that the function `get_session_telemetry_time_range_in_directory` correctly reads the time range from
     * existing gzip-compressed JSON lines files.
     */
    fn time_range_reads_existing_gzip_json_lines() {
        let directory = create_temp_directory();

        // create a temporary telemetry file
        let path = directory.join("session_test_lap_timed_lap.jsonl.gz");
        let output = fs::File::create(&path).unwrap();

        // write some sample telemetry data to the file
        let mut encoder = GzEncoder::new(output, Compression::default());
        writeln!(encoder, "{{\"timestamp\":30}}").unwrap();
        writeln!(encoder, "{{\"timestamp\":10}}").unwrap();
        writeln!(encoder, "{{\"timestamp\":20}}").unwrap();
        encoder.finish().unwrap();

        assert_eq!(
            get_session_telemetry_time_range_in_directory(&directory, "test").unwrap(),
            Some((10, 30))
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    /**
     * Tests that the function `load_telemetry_file` correctly loads telemetry data from a gzip-compressed JSON lines file.
     */
    fn acc_jsonl_shape_loads_from_compressed_file() {
        let directory = create_temp_directory();

        // create a temporary telemetry file
        let path = directory.join("session_session_lap_timed_lap.jsonl.gz");
        let output = fs::File::create(&path).unwrap();

        // write some sample telemetry data to the file
        let mut encoder = GzEncoder::new(output, Compression::default());
        encoder
            .write_all(include_bytes!("fixtures/acc_stored_sample.jsonl"))
            .unwrap();
        encoder.finish().unwrap();

        let samples = load_telemetry_file(&path).unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].session_id, "session");
        assert_eq!(samples[0].physics.gear, Some(3));
        assert_eq!(
            samples[0].session.game_status,
            super::super::model::GameStatus::Live
        );

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    /**
     * Tests that the function `load_telemetry_file` correctly reports the line number of a malformed JSON line
     * in a gzip-compressed JSON lines file.
     */
    fn malformed_jsonl_reports_the_line_number() {
        let directory = create_temp_directory();

        // create a temporary telemetry file
        let path = directory.join("malformed.jsonl.gz");
        let output = fs::File::create(&path).unwrap();

        // write some malformed telemetry data to the file
        let mut encoder = GzEncoder::new(output, Compression::default());
        writeln!(encoder).unwrap();
        writeln!(encoder, "not-json").unwrap();
        encoder.finish().unwrap();

        let error = load_telemetry_file(&path).unwrap_err();
        assert!(error.contains("line 2"));

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    /**
     * Tests that telemetry file helpers correctly handle round-trip writing and reading of samples.
     */
    fn telemetry_file_helpers_round_trip_samples() {
        let directory = create_temp_directory();
        let file_name = get_lap_telemetry_file_name("session", "timed", "lap");

        assert_eq!(file_name, "session_session_lap_timed_lap.jsonl");

        let path = directory.join(file_name);
        let sample: StoredTelemetrySample = serde_json::from_str(
            include_str!("fixtures/acc_stored_sample.jsonl").trim(),
        )
        .unwrap();

        append_telemetry_to_file(&path, &sample).unwrap();
        append_telemetry_to_file(&path, &sample).unwrap();

        let compressed_path = compress_file(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(compressed_path, path.with_extension("jsonl.gz"));

        let loaded = load_telemetry_file(&compressed_path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].timestamp, sample.timestamp);
        assert_eq!(loaded[1].lap_id, sample.lap_id);

        delete_file_if_exists(&compressed_path).unwrap();
        assert!(!compressed_path.exists());

        // ensure that deleting a non-existent file does not cause an error
        delete_file_if_exists(&compressed_path).unwrap();

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    /**
     * Tests that storage helpers correctly handle missing and irrelevant paths.
     */
    fn storage_helpers_handle_missing_and_irrelevant_paths() {
        let directory = create_temp_directory();
        let missing = directory.join("missing.jsonl.gz");

        assert!(load_telemetry_file(&missing).is_err());
        assert!(compress_file(&missing).is_err());
        assert_eq!(
            get_session_telemetry_time_range_in_directory(&missing, "session").unwrap(),
            None
        );

        fs::write(directory.join("unrelated.txt"), "ignored").unwrap();
        fs::create_dir(directory.join("session_session_lap_timed_directory.jsonl.gz")).unwrap();

        assert_eq!(
            get_session_telemetry_time_range_in_directory(&directory, "session").unwrap(),
            None
        );
        assert!(append_telemetry_to_file(
            &directory,
            &serde_json::from_str(
                include_str!("fixtures/acc_stored_sample.jsonl").trim()
            )
            .unwrap()
        )
        .is_err());
        assert!(delete_file_if_exists(&directory).is_err());

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    /**
     * Tests that the time range reporting correctly identifies malformed matching files.
     */
    fn time_range_reports_malformed_matching_file() {
        let directory = create_temp_directory();
        let path = directory.join("session_test_lap_timed_bad.jsonl.gz");
        let output = fs::File::create(&path).unwrap();

        let mut encoder = GzEncoder::new(output, Compression::default());
        writeln!(encoder).unwrap();
        writeln!(encoder, "not-json").unwrap();
        encoder.finish().unwrap();

        let error = get_session_telemetry_time_range_in_directory(&directory, "test")
            .unwrap_err();
        assert!(error.contains("line 2"));
        assert!(error.contains("session_test_lap_timed_bad.jsonl.gz"));

        // clean up the temporary directory after the test
        fs::remove_dir_all(directory).unwrap();
    }
}
