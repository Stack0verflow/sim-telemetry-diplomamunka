"""
Local, evidence-gated ML enhancement for the session analyzer

The public functions in this module deliberately accept the deterministic
analyzer's telemetry reader as a callback. This keeps version 1 independently
usable and lets every ML failure fall back to the already-computed V1 result.
"""

from __future__ import annotations

import json
import math
import os
import shutil
import statistics
import uuid
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable

ARTIFACT_FORMAT_VERSION = 1                     # current version of the local ML artifact format, incremented on any breaking change
MINIMUM_SESSIONS = 5                            # minimum number of sessions required to train a new model
MINIMUM_LAPS = 30                               # minimum number of laps required to train a new model
MINIMUM_SEGMENTS = 150                          # minimum number of corner segments required to train a new model
MINIMUM_TRAINING_ROWS = 20                      # minimum number of training rows required to accept a corner model
MINIMUM_VALIDATION_ROWS = 10                    # minimum number of validation rows required to accept a corner model
NEW_LAPS_FOR_RETRAIN = 10                       # minimum number of new laps required to retrain an existing model
MAXIMUM_CONFIDENCE = 0.90                       # maximum confidence score for any single feedback item
MINIMUM_CONFIDENCE = 0.65                       # minimum confidence score for any single feedback item
RANDOM_STATE = 42                               # random seed for all ML models to ensure reproducibility
SILHOUETTE_SCORE_THRESHOLD = 0.25               # minimum silhouette score for a clusterer to be considered valid
BRAKE_DETECTION_THRESHOLD = 10.0                # minimum brake onset difference in meters to consider a braking behavior
THROTTLE_DETECTION_THRESHOLD = 10.0             # minimum full throttle difference in meters to consider a throttle behavior
SPEED_DETECTION_THRESHOLD = 3.0                 # minimum entry speed difference in km/h to consider a speed behavior
STEERING_DETECTION_THRESHOLD = 2.0              # minimum steering corrections difference to consider a steering behavior
RACING_LINE_DETECTION_THRESHOLD = 0.5           # minimum racing line spread difference in meters to consider a racing line behavior
SPEED_DIFFERENCE_THRESHOLD = 3.0                # threshold for normalizing speed differences in feedback scoring
OTHER_DIFFERENCE_THRESHOLD = 10.0               # threshold for normalizing other differences in feedback scoring
HIGH_SEVERITY_THRESHOLD = 400.0                 # threshold for classifying feedback as high severity based on estimated time loss (ms)
REPRESENTATIVE_OUTLIER_THRESHOLD = 4.0          # threshold for classifying a representative row as an outlier based on scaled feature differences
NEAREST_NEIGHBOR_DISTANCE_THRESHOLD = 2.5       # maximum distance for a nearest neighbor to be considered similar enough
NEAREST_NEIGHBOR_ENTRY_SPEED_THRESHOLD = 5.0    # maximum entry speed difference for a nearest neighbor to be considered similar enough

# numeric features extracted from each corner segment, used for training and prediction
NUMERIC_FEATURES = [
    "entry_speed",
    "minimum_speed",
    "exit_speed",
    "brake_onset_m",
    "peak_brake",
    "brake_duration_m",
    "brake_release_rate",
    "throttle_pickup_m",
    "full_throttle_m",
    "throttle_reversals",
    "turn_in_m",
    "peak_steering",
    "steering_corrections",
    "steering_smoothness",
    "entry_gear",
    "minimum_gear",
    "exit_gear",
    "shift_count",
    "line_spread_m",
    "entry_line_deviation_m",
    "exit_line_deviation_m",
    "fuel",
    "track_temperature",
]

CATEGORICAL_FEATURES = ["surface_state", "tyre_compound", "grip_level"] # categorical features extracted from each corner segment, used for training and prediction
ALL_FEATURES = NUMERIC_FEATURES + CATEGORICAL_FEATURES                  # all features combined, used for training and prediction
ENTRY_FEATURES = ["entry_speed", "fuel", "track_temperature"]           # features used to find the nearest neighbors for a new corner segment, used for feedback enhancement

# load the required ML dependencies, raising a RuntimeError if any are unavailable
def _load_ml_dependencies() -> dict[str, Any]:
    try:
        import joblib
        import numpy as np
        import sklearn
        from sklearn.cluster import KMeans
        from sklearn.compose import ColumnTransformer
        from sklearn.ensemble import GradientBoostingRegressor, IsolationForest
        from sklearn.impute import SimpleImputer
        from sklearn.metrics import mean_absolute_error, silhouette_score
        from sklearn.neighbors import NearestNeighbors
        from sklearn.pipeline import Pipeline
        from sklearn.preprocessing import OneHotEncoder, RobustScaler
    except ImportError as error:
        raise RuntimeError(f"Local ML dependencies are unavailable: {error}") from error

    # return a dictionary of the loaded dependencies
    return locals()

# clamp a value between a low and high bound, returning the clamped value
def _clamp(value: float, low: float = 0.0, high: float = 1.0) -> float:
    return max(low, min(high, value))

# return the median of a list of float values, returning a default value if the list is empty
def _median(values: list[float], default: float = 0.0) -> float:
    return statistics.median(values) if values else default

# return the most common string value from a list of strings, returning a default value if the list is empty
def _mode(values: list[str], default: str = "unknown") -> str:
    return Counter(values).most_common(1)[0][0] if values else default

# return the start and end indexes of a corner segment within a lap
def _corner_bounds(corner: dict[str, Any], count: int) -> tuple[int, int]:
    start = max(0, int(float(corner["start"]) * (count - 1)))
    end = min(count - 1, int(float(corner["end"]) * (count - 1)))
    return start, max(start, end)

# return the first index in a range where the list value exceeds a threshold, or None if not found
def _first_index(values: list[float], start: int, end: int, threshold: float) -> int | None:
    return next((index for index in range(start, end + 1) if values[index] >= threshold), None)

## return the number of direction changes in a list of float values, considering a minimum delta
def _direction_changes(values: list[float], minimum_delta: float) -> int:
    deltas = [values[index] - values[index - 1] for index in range(1, len(values))]
    return sum(
        1
        for index in range(1, len(deltas))
        if deltas[index] * deltas[index - 1] < 0
        and abs(deltas[index] - deltas[index - 1]) >= minimum_delta
    )

# return the surface state of a lap based on weather, rain intensity, and track conditions
# returns "wet" if any of the conditions indicate wetness, else returns "dry"
def _surface_state(lap: dict[str, Any]) -> str:
    weather = str(lap.get("weather", "")).lower()
    rain = str(lap.get("rain_intensity", "")).lower()
    conditions = str(lap.get("track_conditions", "")).lower()
    wet_tokens = ("wet", "rain", "drizzle", "storm")
    return "wet" if any(token in weather + rain + conditions for token in wet_tokens) else "dry"


# return a list of (x, z) points along a line segment within a lap
def _line_points(lap: dict[str, Any], start: int, end: int, count: int = 9) -> list[tuple[float, float]]:
    if end <= start:
        indexes = [start]
    else:
        indexes = [round(start + (end - start) * index / (count - 1)) for index in range(count)]

    return [(float(lap["x"][index]), float(lap["z"][index])) for index in indexes]

# return a dictionary containing the extracted features and statistics for a corner segment within a lap
def _extract_row(lap: dict[str, Any], corner: dict[str, Any], layout_length: int) -> dict[str, Any]:
    # the number of telemetry samples in the lap
    count = len(lap["time"])
    # the indexes of the corner segment
    start, end = _corner_bounds(corner, count)
    # the list of indexes in the segment
    indexes = list(range(start, end + 1))
    # the length of the segment in meters
    segment_length = max(1.0, (end - start) / max(1, count - 1) * layout_length)
    # the starting position of the segment in meters
    start_position_m = start / max(1, count - 1) * layout_length

    brake_onset = _first_index(lap["brake"], start, end, 0.08)
    throttle_pickup = _first_index(lap["throttle"], start, end, 0.20)
    full_throttle = _first_index(lap["throttle"], start, end, 0.90)
    turn_in = _first_index([abs(value) for value in lap["steering"]], start, end, 0.05)
    brake_indexes = [index for index in indexes if lap["brake"][index] >= 0.08]

    # helper function to convert an index to a relative position in meters
    def relative_metres(index: int | None, missing: float) -> float:
        if index is None:
            return missing
        return index / max(1, count - 1) * layout_length - start_position_m

    # extract the telemetry values for the corner segment for each category
    brake_values = [lap["brake"][index] for index in indexes]
    throttle_values = [lap["throttle"][index] for index in indexes]
    steering_values = [lap["steering"][index] for index in indexes]
    speed_values = [lap["speed"][index] for index in indexes]
    gear_values = [lap["gear"][index] for index in indexes]
    line_points = _line_points(lap, start, end)

    brake_release_rate = 0.0

    # if there are at least two brake indexes, calculate the brake release rate based on the peak and last brake values
    if len(brake_indexes) >= 2:
        # find the indexes of the peak and last brake values within the brake indexes
        peak_index = max(brake_indexes, key=lambda index: lap["brake"][index])
        last_index = brake_indexes[-1]

        # the distance in meters between the peak and last brake values, scaled to the layout length
        distance = max(1.0, (last_index - peak_index) / max(1, count - 1) * layout_length)

        # calculate the brake release rate as the difference in brake values divided by the distance
        brake_release_rate = max(0.0, lap["brake"][peak_index] - lap["brake"][last_index]) / distance

    # return a dictionary containing the extracted features and statistics for the corner segment
    return {
        "session_id": str(lap["session_id"]),
        "session_ended_at": str(lap["session_ended_at"]),
        "lap_id": str(lap["id"]),
        "lap_number": int(lap["lap_number"]),
        "corner_number": int(corner["number"]),
        "corner_name": str(corner.get("name") or f"Turn {corner['number']}"),
        "corner_start": float(corner["start"]),
        "corner_end": float(corner["end"]),
        "segment_duration_ms": max(0.0, float(lap["time"][end]) - float(lap["time"][start])),
        "entry_speed": float(speed_values[0]),
        "minimum_speed": float(min(speed_values)),
        "exit_speed": float(speed_values[-1]),
        "brake_onset_m": relative_metres(brake_onset, segment_length),
        "peak_brake": float(max(brake_values)),
        "brake_duration_m": len(brake_indexes) / max(1, count - 1) * layout_length,
        "brake_release_rate": float(brake_release_rate),
        "throttle_pickup_m": relative_metres(throttle_pickup, segment_length),
        "full_throttle_m": relative_metres(full_throttle, segment_length),
        "throttle_reversals": float(_direction_changes(throttle_values, 0.025)),
        "turn_in_m": relative_metres(turn_in, segment_length),
        "peak_steering": float(max(abs(value) for value in steering_values)),
        "steering_corrections": float(_direction_changes(steering_values, 0.012)),
        "steering_smoothness": float(sum(abs(steering_values[index] - steering_values[index - 1]) for index in range(1, len(steering_values)))),
        "entry_gear": float(round(gear_values[0])),
        "minimum_gear": float(round(min(gear_values))),
        "exit_gear": float(round(gear_values[-1])),
        "shift_count": float(sum(1 for index in range(1, len(gear_values)) if round(gear_values[index]) != round(gear_values[index - 1]))),
        "fuel": float(lap.get("fuel", 0.0)),
        "track_temperature": float(lap.get("track_temperature", 0.0)),
        "surface_state": _surface_state(lap),
        "tyre_compound": str(lap.get("tyre_compound") or "unknown"),
        "grip_level": str(lap.get("grip_level") or "unknown"),
        "_line_points": line_points,
    }

# build a list of feature rows for all valid laps in the sessions, using the provided telemetry reader and corner map
# read_lap is a callable that takes a lap dictionary and a list of positions, and returns a lap dictionary with interpolated values or None if the lap is invalid
def _build_rows(
    request: dict[str, Any],
    sessions: list[dict[str, Any]],
    corners: list[dict[str, Any]],
    read_lap: Callable[[dict[str, Any], list[float]], dict[str, Any] | None],
) -> list[dict[str, Any]]:
    length = int(request["layout_length"])
    # determine the number of grid points for interpolation, clamped between 400 and 2000, based on the layout length
    grid_count = max(400, min(2000, length // 3))
    # generate a list of normalized positions for interpolation, evenly spaced between 0 and 1
    positions = [index / (grid_count - 1) for index in range(grid_count)]

    rows: list[dict[str, Any]] = []
    # iterate over each session and each valid lap, enriching the lap data with session information and reading the telemetry data
    for session in sessions:
        for lap_input in session.get("laps", []):
            if not lap_input.get("is_valid") or int(lap_input.get("lap_time", 0)) <= 0:
                continue

            enriched = {
                **lap_input,
                "session_id": session["session_id"],
                "session_ended_at": session["ended_at"],
            }

            # read the telemetry data for the lap
            loaded = read_lap(enriched, positions)

            # if the telemetry data could not be loaded or does not have world coordinates, skip this lap
            if loaded is None or not loaded.get("has_world_coordinates", True):
                continue

            # extract feature rows for each corner in the corner map
            for corner in corners:
                rows.append(_extract_row(loaded, corner, length))

    return rows

# compute a reference line for a corner by taking the median of the line points across all rows, returning a list of (x, z) tuples
def _line_reference(rows: list[dict[str, Any]]) -> list[tuple[float, float]]:
    # determine the number of points in the line by checking the first row's line points
    point_count = len(rows[0]["_line_points"])

    # compute the median x and z coordinates for each point index across all rows
    return [
        (
            _median([row["_line_points"][index][0] for row in rows]),
            _median([row["_line_points"][index][1] for row in rows]),
        )
        for index in range(point_count)
    ]

# calculate the line distances for each row relative to the reference line,
# and add the line spread and entry/exit deviations to the row dictionary
def _apply_line_features(rows: list[dict[str, Any]], reference: list[tuple[float, float]]) -> None:
    for row in rows:
        distances = [
            math.hypot(point[0] - reference[index][0], point[1] - reference[index][1])
            for index, point in enumerate(row["_line_points"])
        ]

        row["line_spread_m"] = _median(distances)
        row["entry_line_deviation_m"] = distances[0]
        row["exit_line_deviation_m"] = distances[-1]

# return a list of feature records for the given rows
def _feature_records(rows: list[dict[str, Any]]) -> list[list[Any]]:
    return [[row[name] for name in ALL_FEATURES] for row in rows]

# return a numpy array of entry features for the given rows
def _entry_feature_matrix(rows: list[dict[str, Any]], np: Any) -> Any:
    return np.asarray([[float(row[name]) for name in ENTRY_FEATURES] for row in rows], dtype=float)

# return a sorted list of training sessions based on their end time
def _sorted_training_sessions(request: dict[str, Any]) -> list[dict[str, Any]]:
    return sorted(request.get("sessions", []), key=lambda session: session["ended_at"])

# return the root path for storing artifacts based on the request parameters
def _artifact_root(request: dict[str, Any]) -> Path:
    # helper function to sanitize a string value to use as a directory name,
    # replacing non-alphanumeric characters with underscores
    def safe_component(value: object) -> str:
        component = "".join(
            character if character.isalnum() or character in ("-", "_") else "_"
            for character in str(value)
        ).strip("_")
        return component or "unknown"

    # return the constructed path for the artifact root,
    # where the model directory, game ID, layout ID, and car ID are sanitized and combined,
    # in a format like /path/to/models/game_id/layout_id/car_id
    return (
        Path(request["model_directory"])
        / safe_component(request.get("game_id"))
        / safe_component(request.get("layout_id"))
        / safe_component(request.get("car_id"))
    )

# read the pointer file from the given root and return its content as a dictionary
def _read_pointer(root: Path) -> dict[str, Any] | None:
    # point to the current.json file in the root directory
    pointer = root / "current.json"

    # if the file does not exist, return None
    if not pointer.is_file():
        return None

    # read the JSON content of the file and return it as a dictionary if valid, else return None
    try:
        value = json.loads(pointer.read_text(encoding="utf-8"))
        return value if isinstance(value, dict) else None
    except (OSError, json.JSONDecodeError):
        return None

# load and return the artifact and its metadata based on the request parameters
def load_artifact(request: dict[str, Any]) -> tuple[dict[str, Any], dict[str, Any]] | None:
    # get the artifact root path based on the request parameters, then get the pointer file
    root = _artifact_root(request)
    pointer = _read_pointer(root)

    # if the pointer is invalid or does not contain a version string, return None
    if not pointer or not isinstance(pointer.get("version"), str):
        return None

    # get the ML dependencies and the version directory for the specified version
    dependencies = _load_ml_dependencies()
    version_dir = root / "versions" / pointer["version"]

    # attempt to read the metadata and load the model artifact from the version directory
    try:
        metadata = json.loads((version_dir / "metadata.json").read_text(encoding="utf-8"))
        artifact = dependencies["joblib"].load(version_dir / "model.joblib")
    except (OSError, ValueError, TypeError, json.JSONDecodeError, EOFError):
        return None

    if metadata.get("artifact_format_version") != ARTIFACT_FORMAT_VERSION:
        return None

    # check that the game_id, layout_id, and car_id in the metadata match those in the request
    for key in ("game_id", "layout_id", "car_id"):
        if metadata.get(key) != request.get(key):
            return None

    # ensure that the artifact is only used if it was trained on data that is older than the request's ended_at timestamp
    if str(metadata.get("trained_through", "")) >= str(request.get("ended_at", "")):
        return None

    return artifact, metadata

# write a JSON file atomically by first writing to a temporary file and then replacing the target file,
# which ensures that the file is either fully written or not written at all, preventing partial writes
# the separators are set to minimize whitespace and the keys are sorted for consistency
def _write_json_atomic(path: Path, value: dict[str, Any]) -> None:
    temporary = path.with_name(f"{path.name}.{uuid.uuid4().hex}.tmp")
    temporary.write_text(json.dumps(value, separators=(",", ":"), sort_keys=True), encoding="utf-8")
    os.replace(temporary, path)

# promote a new artifact and cleanup old versions on success
def _promote_artifact(request: dict[str, Any], artifact: dict[str, Any], metadata: dict[str, Any], joblib: Any) -> None:
    # get the artifact root path based on the request parameters, then create the versions directory if it doesn't exist
    root = _artifact_root(request)
    versions = root / "versions"
    versions.mkdir(parents=True, exist_ok=True)

    # create a unique version string based on the current UTC timestamp and a random 8 character long UUID,
    # e.g. "20260824T123456Z-1a2b3c4d"
    version = f"{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')}-{uuid.uuid4().hex[:8]}"

    # create a staging directory for the new artifact and a final directory for the promoted artifact
    staging = versions / f".{version}.staging"
    final = versions / version

    # create the staging directory
    staging.mkdir(parents=True)

    # promote the artifact by moving it from the staging directory to the final directory
    try:
        # dump the artifact to a joblib file in the staging directory
        joblib.dump(artifact, staging / "model.joblib", compress=3)

        # write the metadata to a JSON file in the staging directory
        (staging / "metadata.json").write_text(
            json.dumps(metadata, indent=2, sort_keys=True), encoding="utf-8"
        )

        # load the model from the joblib file
        joblib.load(staging / "model.joblib")

        # replace the final directory with the staging directory, effectively promoting the artifact
        os.replace(staging, final)

        # write the current.json pointer file atomically to point to the new version
        _write_json_atomic(root / "current.json", {"version": version})
    except Exception:
        # delete the staging directory if an error occurs during promotion
        shutil.rmtree(staging, ignore_errors=True)
        raise

    # get the list of completed versions, sorted by modification time in descending order
    completed = sorted(
        [path for path in versions.iterdir() if path.is_dir() and not path.name.startswith(".")],
        key=lambda path: path.stat().st_mtime,
        reverse=True,
    )

    # remove any obsolete versions beyond the two most recent ones
    # as only the two most recent versions are needed for rollback or comparison,
    # older versions can be deleted to save space
    for obsolete in completed[2:]:
        shutil.rmtree(obsolete, ignore_errors=True)

# train a new model based on the provided request, telemetry reader, and corner loader functions
# returns a dictionary indicating whether the training was successful and any relevant metadata or reasons for failure
def train(request: dict[str, Any], read_lap: Callable[..., Any], load_corners: Callable[..., Any]) -> dict[str, Any]:
    # get the ML dependencies and the sorted training sessions
    dependencies = _load_ml_dependencies()
    np = dependencies["np"]
    sessions = _sorted_training_sessions(request)

    # load the corners with the given corner map and layout ID
    corners = load_corners(request.get("corner_map_path"), request["layout_id"])

    if not corners:
        return {"trained": False, "reason": "corner map is unavailable"}

    # build the feature rows for all valid laps in the sessions
    rows = _build_rows(request, sessions, corners, read_lap)
    lap_ids = {row["lap_id"] for row in rows}
    session_ids = {row["session_id"] for row in rows}

    # if the number of sessions, laps or segments is below the minimum required thresholds
    if len(session_ids) < MINIMUM_SESSIONS or len(lap_ids) < MINIMUM_LAPS or len(rows) < MINIMUM_SEGMENTS:
        return {"trained": False, "reason": "insufficient history size"}

    # check if there is an existing artifact and if the number of new laps since the last training is sufficient for retraining
    pointer = _read_pointer(_artifact_root(request))
    if pointer:
        loaded = load_artifact({**request, "ended_at": "9999-12-31T23:59:59Z"})
        if loaded and len(lap_ids) < int(loaded[1].get("lap_count", 0)) + NEW_LAPS_FOR_RETRAIN:
            return {"trained": False, "reason": "not enough new laps since last training"}

    # get the last two sessions for validation
    session_order = [session["session_id"] for session in sessions]
    validation_sessions = set(session_order[-2:])

    models: dict[str, Any] = {}
    model_metadata: dict[str, Any] = {}

    # iterate through each corner in the corner map to train a model for that corner
    for corner in corners:
        key = str(corner["number"])
        corner_rows = [row for row in rows if str(row["corner_number"]) == key]
        training_rows = [row for row in corner_rows if row["session_id"] not in validation_sessions]
        validation_rows = [row for row in corner_rows if row["session_id"] in validation_sessions]

        # if the number of training or validation rows is below the minimum required thresholds, skip this corner
        if len(training_rows) < MINIMUM_TRAINING_ROWS or len(validation_rows) < MINIMUM_VALIDATION_ROWS:
            continue

        # apply the line reference and line features to the training and validation rows
        reference = _line_reference(training_rows)
        _apply_line_features(training_rows, reference)
        _apply_line_features(validation_rows, reference)

        # numeric pipelines are SimpleImputer (median) and RobustScaler,
        # which are used to preprocess the numeric features before training the model
        numeric_pipeline = dependencies["Pipeline"]([
            ("imputer", dependencies["SimpleImputer"](strategy="median")),
            ("scaler", dependencies["RobustScaler"]()),
        ])

        # categorical pipelines are SimpleImputer (most_frequent) + OneHotEncoder,
        # which are used to preprocess the categorical features before training the model
        categorical_pipeline = dependencies["Pipeline"]([
            ("imputer", dependencies["SimpleImputer"](strategy="most_frequent")),
            ("encoder", dependencies["OneHotEncoder"](handle_unknown="ignore", sparse_output=False)),
        ])

        # the preprocessor is a ColumnTransformer that applies the numeric and categorical pipelines
        # to the respective features, transforming the given features into a suitable format for the model
        preprocessor = dependencies["ColumnTransformer"]([
            ("numeric", numeric_pipeline, list(range(len(NUMERIC_FEATURES)))),
            (
                "categorical",
                categorical_pipeline,
                list(range(len(NUMERIC_FEATURES), len(ALL_FEATURES))),
            ),
        ])

        # transform the training and validation rows into feature records using the preprocessor
        training_records = _feature_records(training_rows)
        validation_records = _feature_records(validation_rows)

        # fit the preprocessor on the training records and transform both training and validation records
        training_x = preprocessor.fit_transform(training_records)
        validation_x = preprocessor.transform(validation_records)

        # train an IsolationForest model for anomaly detection on the training data
        anomaly = dependencies["IsolationForest"](
            n_estimators=200,
            contamination=0.05,
            random_state=RANDOM_STATE,
        )

        # identify the inliers in the training data
        inliers = anomaly.fit_predict(training_x) == 1

        # filter the training rows to only include the inliers
        kept_rows = [row for row, keep in zip(training_rows, inliers) if bool(keep)]
        kept_x = training_x[inliers]

        # if the number of kept rows after anomaly detection is below the minimum required threshold, skip this corner
        if len(kept_rows) < MINIMUM_TRAINING_ROWS:
            continue

        training_y = np.asarray([row["segment_duration_ms"] for row in kept_rows], dtype=float)
        validation_y = np.asarray([row["segment_duration_ms"] for row in validation_rows], dtype=float)

        # train a GradientBoostingRegressor model on the kept training data to predict segment duration
        regressor = dependencies["GradientBoostingRegressor"](
            loss="huber",
            n_estimators=150,
            learning_rate=0.05,
            max_depth=2,
            random_state=RANDOM_STATE,
        )

        regressor.fit(kept_x, training_y)
        predictions = regressor.predict(validation_x)

        # calculate the mean absolute error (MAE) for the validation predictions and compare it to a baseline MAE
        validation_mae = float(dependencies["mean_absolute_error"](validation_y, predictions))
        baseline_value = float(np.median(training_y))
        baseline_predictions = np.full_like(validation_y, baseline_value)
        baseline_mae = float(dependencies["mean_absolute_error"](validation_y, baseline_predictions))
        median_duration = float(np.median(validation_y))

        # calculate the improvement of the model over the baseline
        improvement = (baseline_mae - validation_mae) / baseline_mae if baseline_mae > 0 else 0.0

        # if it is below a threshold or the validation MAE is too high, skip this corner
        if improvement < 0.1 or validation_mae > median_duration * 0.1:
            continue

        # fit a RobustScaler model on the entry features of the kept training rows and transform them
        entry_scaler = dependencies["RobustScaler"]()
        entry_x = entry_scaler.fit_transform(_entry_feature_matrix(kept_rows, np))

        # fit a NearestNeighbors model on the entry features of the kept training rows to find similar segments
        neighbors = dependencies["NearestNeighbors"](n_neighbors=min(10, len(kept_rows)))
        neighbors.fit(entry_x)

        clusterer = None
        cluster_stats: dict[str, Any] = {}
        best_score = -1.0

        # iterate over a range of cluster counts
        for cluster_count in range(2, min(4, len(kept_rows) - 1) + 1):
            # fit a KMeans model with the specified number of clusters on the kept training rows
            candidate = dependencies["KMeans"](
                n_clusters=cluster_count,
                n_init=10,
                random_state=RANDOM_STATE,
            )
            labels = candidate.fit_predict(kept_x)

            # if there are fewer than 2 unique labels, skip this clustering result
            unique_labels = set(int(value) for value in labels)
            if len(unique_labels) < 2:
                continue

            # calculate the silhouette score for the clustering result,
            # which measures how well-separated the clusters are
            score = float(dependencies["silhouette_score"](kept_x, labels))

            # if the score is better than the best score so far,
            # update the best score and store the clusterer and cluster statistics
            if score > best_score:
                best_score = score
                clusterer = candidate
                cluster_stats = {}

                # calculate the frequency and session count for each cluster label
                for label in unique_labels:
                    members = [row for row, value in zip(kept_rows, labels) if int(value) == label]
                    cluster_stats[str(label)] = {
                        "frequency": len(members) / len(kept_rows),
                        "session_count": len({row["session_id"] for row in members}),
                    }

        # if the best silhouette score is below a threshold, discard the clusterer and cluster statistics
        if best_score < SILHOUETTE_SCORE_THRESHOLD:
            clusterer = None
            cluster_stats = {}

        # create a dictionary of unique sorted values for each categorical feature from the kept training rows
        category_values = {
            name: sorted({str(row[name]) for row in kept_rows}) for name in CATEGORICAL_FEATURES
        }

        # extract the center and scale values from the numeric scaler in the preprocessor for each numeric feature
        # numeric center is the median value of each numeric feature in the training data,
        # and numeric scale is the interquartile range (middle 50%) of each numeric feature in the training data
        numeric_scaler = preprocessor.named_transformers_["numeric"].named_steps["scaler"]
        numeric_center = {
            name: float(value) for name, value in zip(NUMERIC_FEATURES, numeric_scaler.center_)
        }
        numeric_scale = {
            name: max(float(value), 1e-9) for name, value in zip(NUMERIC_FEATURES, numeric_scaler.scale_)
        }

        # calculate the residuals for the validation predictions,
        # which are the absolute differences between the actual and predicted values
        residuals = [float(abs(actual - predicted)) for actual, predicted in zip(validation_y, predictions)]

        # get the serializable rows by removing any private attributes (starting with "_")
        serializable_rows = [
            {name: value for name, value in row.items() if not name.startswith("_")}
            for row in kept_rows
        ]

        # store the trained models for this corner
        models[key] = {
            "preprocessor": preprocessor,
            "anomaly": anomaly,
            "regressor": regressor,
            "entry_scaler": entry_scaler,
            "neighbors": neighbors,
            "training_rows": serializable_rows,
            "line_reference": reference,
            "clusterer": clusterer,
            "cluster_stats": cluster_stats,
            "category_values": category_values,
            "numeric_center": numeric_center,
            "numeric_scale": numeric_scale,
            "validation_mae": validation_mae,
            "baseline_mae": baseline_mae,
            "improvement": improvement,
            "validation_residuals": residuals,
        }

        # store the model metadata for this corner
        # residual_p50_ms and residual_p90_ms are the 50th and 90th percentiles of the residuals
        model_metadata[key] = {
            "training_rows": len(kept_rows),
            "validation_rows": len(validation_rows),
            "validation_mae": round(validation_mae, 3),
            "baseline_mae": round(baseline_mae, 3),
            "baseline_improvement": round(improvement, 4),
            "silhouette_score": round(best_score, 4) if clusterer is not None else None,
            "residual_p50_ms": round(float(np.percentile(residuals, 50)), 3),
            "residual_p90_ms": round(float(np.percentile(residuals, 90)), 3),
        }

    # if no models were successfully trained for any corners
    if not models:
        return {"trained": False, "reason": "no corner model passed validation"}

    # determine the latest session end time across all sessions to set the trained_through timestamp
    trained_through = max(session["ended_at"] for session in sessions)

    # create metadata for the trained artifact
    metadata = {
        "artifact_format_version": ARTIFACT_FORMAT_VERSION,
        "game_id": request["game_id"],
        "layout_id": request["layout_id"],
        "car_id": request["car_id"],
        "created_at": datetime.now(timezone.utc).isoformat(),
        "trained_through": trained_through,
        "session_count": len(session_ids),
        "lap_count": len(lap_ids),
        "segment_count": len(rows),
        "feature_names": ALL_FEATURES,
        "sklearn_version": dependencies["sklearn"].__version__,
        "models": model_metadata,
    }

    # promote the trained artifact and its metadata, saving it to the appropriate location
    artifact = {"models": models}
    _promote_artifact(request, artifact, metadata, dependencies["joblib"])

    return {"trained": True, "metadata": metadata}

# compute a representative row for a corner segment by taking the median of numeric features
# and the mode of categorical features across all rows
def _representative(rows: list[dict[str, Any]]) -> dict[str, Any]:
    result = dict(rows[0])
    for name in NUMERIC_FEATURES + ["segment_duration_ms"]:
        result[name] = _median([float(row[name]) for row in rows])

    for name in CATEGORICAL_FEATURES:
        result[name] = _mode([str(row[name]) for row in rows])

    return result

# detect a behavior in the given rows compared to a comparison row, and
# return a dictionary with details if a behavior is detected
def _detect_behavior(rows: list[dict[str, Any]], comparison: dict[str, Any]) -> dict[str, Any] | None:
    candidates: list[dict[str, Any]] = []

    # helper function to add a behavior candidate to the list if it meets the criteria
    def add_candidate(
        concept: str,
        current_value: float,
        comparison_value: float,
        difference: float,
        threshold: float,
        message: str,
        tip: str,
        unit: str,
    ) -> None:
        # if the difference is below the threshold, do not consider this behavior for feedback
        if difference < threshold:
            return

        # count how many rows demonstrate the behavior compared to the comparison row
        count = 0
        for row in rows:
            if concept == "brake_earlier" and comparison["brake_onset_m"] - row["brake_onset_m"] >= threshold:
                count += 1
            elif concept == "brake_later" and row["brake_onset_m"] - comparison["brake_onset_m"] >= threshold:
                count += 1
            elif concept == "throttle_later" and row["full_throttle_m"] - comparison["full_throttle_m"] >= threshold:
                count += 1
            elif concept == "minimum_speed" and comparison["minimum_speed"] - row["minimum_speed"] >= threshold:
                count += 1
            elif concept == "steering_corrections" and row["steering_corrections"] - comparison["steering_corrections"] >= threshold:
                count += 1
            elif concept == "racing_line" and row["line_spread_m"] - comparison["line_spread_m"] >= threshold:
                count += 1

        # if at least two rows demonstrate the behavior, add it to the candidates list for feedback
        if count >= 2:
            candidates.append({
                "concept": concept,
                "current_value": current_value,
                "comparison_value": comparison_value,
                "difference": difference,
                "count": count,
                "message": message,
                "tip": tip,
                "unit": unit,
            })

    # get the representative row for the current corner segment
    current = _representative(rows)

    # try to add behavior candidates for braking, throttle, speed, steering, and racing line
    add_candidate(
        "brake_earlier",
        current["brake_onset_m"],
        comparison["brake_onset_m"],
        comparison["brake_onset_m"] - current["brake_onset_m"],
        BRAKE_DETECTION_THRESHOLD,
        "Braking begins earlier than the faster personal example",
        "Try braking {difference} m later while preserving a controlled release",
        "m",
    )
    add_candidate(
        "brake_later",
        current["brake_onset_m"],
        comparison["brake_onset_m"],
        current["brake_onset_m"] - comparison["brake_onset_m"],
        BRAKE_DETECTION_THRESHOLD,
        "Braking begins later than the faster personal example",
        "Try beginning braking {difference} m earlier and release progressively",
        "m",
    )
    add_candidate(
        "throttle_later",
        current["full_throttle_m"],
        comparison["full_throttle_m"],
        current["full_throttle_m"] - comparison["full_throttle_m"],
        THROTTLE_DETECTION_THRESHOLD,
        "Full throttle is reached later than the faster personal example",
        "Aim to reach full throttle {difference} m earlier on corner exit",
        "m",
    )
    add_candidate(
        "minimum_speed",
        current["minimum_speed"],
        comparison["minimum_speed"],
        comparison["minimum_speed"] - current["minimum_speed"],
        SPEED_DETECTION_THRESHOLD,
        "Minimum speed is lower than the faster personal example",
        "Focus on carrying about {difference} km/h more speed",
        "km/h",
    )
    add_candidate(
        "steering_corrections",
        current["steering_corrections"],
        comparison["steering_corrections"],
        current["steering_corrections"] - comparison["steering_corrections"],
        STEERING_DETECTION_THRESHOLD,
        "More steering corrections are used than in the faster personal example",
        "Aim for {difference} fewer corrections with one deliberate input",
        "corrections",
    )
    add_candidate(
        "racing_line",
        current["line_spread_m"],
        comparison["line_spread_m"],
        current["line_spread_m"] - comparison["line_spread_m"],
        RACING_LINE_DETECTION_THRESHOLD,
        "The segment racing line deviates more than the faster personal example",
        "Reduce racing line deviation by about {difference} m",
        "m",
    )

    # return the candidate with the highest normalized difference (difference divided by threshold)
    return max(
        candidates,
        key=lambda item:
        item["difference"] / (SPEED_DIFFERENCE_THRESHOLD if item["unit"] == "km/h" else OTHER_DIFFERENCE_THRESHOLD),
        default=None
    )

# create a feedback item dictionary with the given parameters
def _create_feedback_item(
    kind: str,
    message: str,
    confidence: float,
    row: dict[str, Any],
    gain: int,
    evidence: str,
    lap_ids: list[str],
    priority: float,
) -> dict[str, Any]:
    return {
        "feedback_type": kind,
        "message": message,
        "corner": row["corner_number"],
        "severity": "high" if gain >= HIGH_SEVERITY_THRESHOLD else "medium",
        "confidence": round(confidence, 2),
        "estimated_time_loss": gain,
        "evidence": evidence,
        "supporting_lap_ids": lap_ids,
        "track_position_start": row["corner_start"],
        "track_position_end": row["corner_end"],
        "_priority": priority,
    }

# gather the feedback findings for each corner
def _gather_findings(artifact: dict[str, Any], raw_rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    dependencies = _load_ml_dependencies()
    np = dependencies["np"]

    findings: list[dict[str, Any]] = []
    for key, model in artifact.get("models", {}).items():
        rows = [row for row in raw_rows if str(row["corner_number"]) == key]

        # if there are fewer than 2 rows for this corner, skip to the next model
        if len(rows) < 2:
            continue

        # apply the line reference to compute line features for the rows
        _apply_line_features(rows, model["line_reference"])

        # if any categorical feature in the rows has a value not present in the model's category values, skip to the next model
        if any(
            str(row[name]) not in model["category_values"].get(name, [])
            for row in rows
            for name in CATEGORICAL_FEATURES
        ):
            continue

        # filter the rows to only include inliers
        records = _feature_records(rows)
        transformed = model["preprocessor"].transform(records)
        inlier_mask = model["anomaly"].predict(transformed) == 1
        rows = [row for row, keep in zip(rows, inlier_mask) if bool(keep)]

        # if there are fewer than 2 inlier rows for this corner, skip to the next model
        if len(rows) < 2:
            continue

        # get the representative row for the current corner segment
        representative = _representative(rows)

        # if any numeric feature in the representative row is more than 4 scaled units away from the model's center, skip to the next model
        # this means the representative is an outlier compared to the training data, and we should not provide feedback based on it
        if any(
            abs(
                (float(representative[name]) - float(model["numeric_center"][name]))
                / float(model["numeric_scale"][name])
            ) > REPRESENTATIVE_OUTLIER_THRESHOLD
            for name in NUMERIC_FEATURES
        ):
            continue

        # transform the representative row into a feature vector using the model's preprocessor
        representative_x = model["preprocessor"].transform(_feature_records([representative]))

        clusterer = model.get("clusterer")
        if clusterer is None:
            continue

        # predict the cluster label for the representative row
        label = str(int(clusterer.predict(representative_x)[0]))
        cluster = model.get("cluster_stats", {}).get(label, {})

        # if the cluster has fewer than 3 sessions or a frequency below 20%, skip to the next model
        # frequency means how often this cluster appears in the training data
        if int(cluster.get("session_count", 0)) < 3 or float(cluster.get("frequency", 0.0)) < 0.20:
            continue

        # transform the representative row into entry features and find its nearest neighbors in the training data
        entry = model["entry_scaler"].transform(_entry_feature_matrix([representative], np))
        distances, indexes = model["neighbors"].kneighbors(entry)

        # filter the nearest neighbors to only include those that are similar enough to the representative row
        comparisons: list[tuple[float, dict[str, Any]]] = []
        for distance, index in zip(distances[0], indexes[0]):
            candidate = model["training_rows"][int(index)]

            # if the distance is greater than 2.5, skip this candidate
            if float(distance) > NEAREST_NEIGHBOR_DISTANCE_THRESHOLD:
                continue

            # if the surface state or tyre compound of the candidate does not match the representative, skip this candidate
            if candidate["surface_state"] != representative["surface_state"]:
                continue
            if candidate["tyre_compound"] != representative["tyre_compound"]:
                continue

            # if the entry speed of the candidate is more than 5 km/h different from the representative, skip this candidate
            if abs(float(candidate["entry_speed"]) - float(representative["entry_speed"])) > NEAREST_NEIGHBOR_ENTRY_SPEED_THRESHOLD:
                continue

            comparisons.append((float(distance), candidate))

        # if there are no valid comparisons, skip to the next model
        if not comparisons:
            continue

        validation_mae = float(model["validation_mae"])
        minimum_gain = max(100.0, 2.0 * validation_mae)

        # filter the comparisons to only include those that are faster than the representative by at least the minimum gain
        faster = [
            (distance, candidate)
            for distance, candidate in comparisons
            if representative["segment_duration_ms"] - float(candidate["segment_duration_ms"]) >= minimum_gain
        ]

        # if there are no faster comparisons, skip to the next model
        if not faster:
            continue

        # get the comparison with the minimum distance and its corresponding candidate
        distance, comparison = min(faster, key=lambda item: (item[0], item[1]["segment_duration_ms"]))

        # calculate the predicted gain in segment duration by comparing the representative and comparison rows using the model's regressor
        comparison_x = model["preprocessor"].transform(_feature_records([comparison]))
        predicted_gain = float(model["regressor"].predict(representative_x)[0] - model["regressor"].predict(comparison_x)[0])

        # calculate the actual gain in segment duration
        actual_gain = float(representative["segment_duration_ms"] - comparison["segment_duration_ms"])

        # if the predicted gain is less than the minimum gain, skip to the next model
        if predicted_gain < minimum_gain:
            continue

        # detect the behavior in the current rows compared to the comparison row
        behavior = _detect_behavior(rows, comparison)

        # if no behavior is detected, skip to the next model
        if behavior is None:
            continue

        # calculate the residual confidence based on the model's validation residuals
        residuals = model.get("validation_residuals", [])
        residual_confidence = (
            sum(1 for residual in residuals if float(residual) <= predicted_gain) / len(residuals)
            if residuals
            else 0.0
        )

        improvement = float(model["improvement"])

        # model quality is a weighted average of the improvement and residual confidence, clamped to [0.0, 1.0]
        model_quality = _clamp((0.4 + improvement * 2.0 + residual_confidence) / 2.0)

        # similarity is based on the distance to the nearest neighbor, clamped to [0.0, 1.0]
        similarity = _clamp(1.0 - distance / 2.5)

        # repeatability is based on the number of rows demonstrating the behavior and the frequency of the cluster,
        # clamped to [0.0, 1.0]
        repeatability = _clamp(
            0.5 * behavior["count"] / len(rows) + 0.5 * float(cluster["frequency"])
        )

        # support is the number of training rows for this corner, clamped to [0.0, 1.0]
        support = _clamp(len(model["training_rows"]) / 100.0)

        # confidence is a weighted sum of model quality, similarity, repeatability, and support,
        # clamped to [MINIMUM_CONFIDENCE, MAXIMUM_CONFIDENCE]
        confidence = min(
            MAXIMUM_CONFIDENCE,
            0.40 * model_quality + 0.25 * similarity + 0.20 * repeatability + 0.15 * support,
        )

        # if the confidence is below the minimum threshold, skip to the next model
        if confidence < MINIMUM_CONFIDENCE:
            continue

        gain = round(min(actual_gain, predicted_gain))
        difference = round(float(behavior["difference"])) if behavior["unit"] != "m" or behavior["difference"] >= 1 else round(float(behavior["difference"]), 1)
        label_text = f"Turn {representative['corner_number']} ({representative['corner_name']})"

        # comparison date is extracted from the comparison row's session_ended_at timestamp
        # it is formatted as YYYY-MM-DD, so we take the first 10 characters of its string representation
        comparison_date = str(comparison["session_ended_at"])[:10]

        # construct the evidence string that summarizes the detected behavior
        evidence = (
            f"{behavior['message']}: current median {behavior['current_value']:.1f} {behavior['unit']} "
            f"versus {behavior['comparison_value']:.1f} {behavior['unit']} on lap "
            f"{comparison['lap_number']} from {comparison_date}, a {difference} {behavior['unit']} difference "
            f"seen across {behavior['count']} laps. "
            f"Validated MAE is {validation_mae:.0f} ms, estimated gain is {gain} ms."
        )

        lap_ids = [row["lap_id"] for row in rows] + [str(comparison["lap_id"])]
        priority = gain * confidence

        # add feedback findigs for this corner
        findings.append({
            "priority": priority,
            "items": [
                _create_feedback_item(
                    "weakness",
                    f"{behavior['message']} in {label_text}.",
                    confidence,
                    representative,
                    gain,
                    evidence,
                    lap_ids,
                    priority,
                ),
                _create_feedback_item(
                    "time loss",
                    f"The recurring pattern in {label_text} is estimated to cost {gain / 1000:.2f} s.",
                    confidence,
                    representative,
                    gain,
                    evidence,
                    lap_ids,
                    priority,
                ),
                _create_feedback_item(
                    "tip",
                    behavior["tip"].format(difference=difference) + f" in {label_text}.",
                    confidence,
                    representative,
                    gain,
                    evidence,
                    lap_ids,
                    priority,
                ),
            ],
        })

    return findings

# enhance the base feedback with additional insights based on the trained models and the current session data
def enhance_feedback(
    request: dict[str, Any],
    corners: list[dict[str, Any]],
    base_feedback: list[dict[str, Any]],
    read_lap: Callable[..., Any],
) -> list[dict[str, Any]]:
    # load the artifact and its metadata
    loaded = load_artifact(request)

    # if there's no artifact or no corners, return the base feedback without enhancement
    if loaded is None or not corners:
        return base_feedback

    artifact, _ = loaded

    current_session = {
        "session_id": request["session_id"],
        "ended_at": request["ended_at"],
        "laps": request.get("laps", []),
    }

    raw_rows = _build_rows(request, [current_session], corners, read_lap)
    findings = _gather_findings(artifact, raw_rows)

    # select the top 3 findings based on priority
    selected = sorted(findings, key=lambda finding: finding["priority"], reverse=True)[:3]
    ml_items = [item for finding in selected for item in finding["items"]]

    # merge the feedback items with the base feedback
    merged_items: list[dict[str, Any]] = []
    for kind in ("strength", "weakness", "time loss", "tip"):
        candidates = [item for item in base_feedback + ml_items if item["feedback_type"] == kind]

        # sort the feedback items by priority, or if they don't have a priority, sort them by
        # the estimated time loss multiplied by confidence, in descending order
        candidates.sort(
            key=lambda item: float(item.get("_priority", (item.get("estimated_time_loss") or 0) * item.get("confidence", 0.0))),
            reverse=True,
        )

        seen_items: set[tuple[Any, Any]] = set()
        for item in candidates:
            identity = (item.get("corner"), item.get("message"))

            # if this feedback item has already been seen (based on corner and message), skip it to avoid duplicates
            if identity in seen_items:
                continue

            seen_items.add(identity)

            # clean the feedback item by removing any private attributes
            cleaned_item = {name: value for name, value in item.items() if not name.startswith("_")}
            merged_items.append(cleaned_item)

            # if we have already collected 3 feedback items of this kind, stop adding more
            if sum(1 for value in merged_items if value["feedback_type"] == kind) == 3:
                break

    return merged_items
