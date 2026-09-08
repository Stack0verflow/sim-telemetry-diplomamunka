import importlib.util
import gzip
import json
import math
import os
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest.mock import patch

# load the session_analyzer module from the same directory as this test file
SPEC = importlib.util.spec_from_file_location("session_analyzer", Path(__file__).with_name("session_analyzer.py"))
if SPEC is None or SPEC.loader is None:
    raise ImportError("Could not load session_analyzer.py")

ANALYZER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ANALYZER)

# load the ml_analyzer module from the same directory as this test file
ML_SPEC = importlib.util.spec_from_file_location("ml_analyzer", Path(__file__).with_name("ml_analyzer.py"))
if ML_SPEC is None or ML_SPEC.loader is None:
    raise ImportError("Could not load ml_analyzer.py")

ML_ANALYZER = importlib.util.module_from_spec(ML_SPEC)
ML_SPEC.loader.exec_module(ML_ANALYZER)

# create a set of training sessions with telemetry data for testing
def _create_training_sessions(root: Path) -> list[dict]:
    sessions = []
    for session_number in range(5):
        laps = []
        for lap_number in range(1, 9):
            profile = lap_number - 1
            lap_time = 90000 + profile * 600
            path = root / f"session-{session_number}-lap-{lap_number}.jsonl.gz"
            with gzip.open(path, "wt", encoding="utf-8") as telemetry_file:
                for index in range(201):
                    position = index / 200
                    corner_start = math.floor(position * 5) / 5
                    brake_start = corner_start + 0.025 - profile * 0.001

                    sample = {
                        "timestamp": index * lap_time / 200,
                        "physics": {
                            "steering_angle": 0.15 + profile * 0.005 if corner_start + 0.04 < position < corner_start + 0.14 else 0,
                            "brake": 0.75 if brake_start < position < brake_start + 0.025 else 0,
                            "throttle": 0.25 if corner_start + 0.02 < position < corner_start + 0.10 + profile * 0.001 else 1,
                            "speed": 125 - profile * 2,
                            "gear": 4,
                            "fuel": 40 - lap_number,
                            "road_temp": 30,
                            "is_pit_limiter_on": False,
                        },
                        "session": {
                            "normalized_track_position": position,
                            "car_coordinates": {"x": position * 1000, "z": profile * 0.1},
                            "is_pitting": False,
                            "is_in_pit_lane": False,
                            "flag_type": "none",
                            "tyre_compound": "dry",
                            "track_grip": "optimum",
                            "rain_intensity": "none",
                        },
                    }

                    telemetry_file.write(json.dumps(sample) + "\n")

            laps.append({
                "id": f"session-{session_number}-lap-{lap_number}",
                "lap_number": lap_number,
                "lap_time": lap_time,
                "is_valid": True,
                "track_conditions": "dry",
                "weather": "dry",
                "track_temperature": 30,
                "grip_level": "optimum",
                "telemetry_path": str(path),
            })

        sessions.append({
            "session_id": f"session-{session_number}",
            "ended_at": f"2026-08-{session_number + 1:02}T12:00:00Z",
            "conditions": "dry",
            "laps": laps,
        })

    return sessions

# create a corner map file for testing
def _create_corner_map(root: Path) -> Path:
    corner_map = root / "corner_maps.json"
    corners = [
        {
            "number": number + 1,
            "name": f"Turn {number + 1}",
            "start": number / 5,
            "end": (number + 1) / 5,
        }
        for number in range(5)
    ]
    corner_map.write_text(json.dumps({"layout-a": corners}), encoding="utf-8")

    return corner_map

# create a training request dictionary for testing
def _create_training_request(root: Path, sessions: list[dict] | None = None) -> dict:
    return {
        "game_id": "game-a",
        "layout_id": "layout-a",
        "car_id": "car-a",
        "layout_length": 5000,
        "corner_map_path": str(_create_corner_map(root)),
        "model_directory": str(root / "models"),
        "sessions": sessions if sessions is not None else _create_training_sessions(root),
    }

# create a feature row dictionary for testing, with optional overrides
def _create_feature_row(**overrides: Any) -> dict[str, Any]:
    row: dict[str, Any] = {name: 0.0 for name in ML_ANALYZER.NUMERIC_FEATURES}
    row.update({
        "entry_speed": 100.0,
        "minimum_speed": 80.0,
        "exit_speed": 105.0,
        "brake_onset_m": 10.0,
        "full_throttle_m": 40.0,
        "fuel": 30.0,
        "track_temperature": 30.0,
        "surface_state": "dry",
        "tyre_compound": "dry",
        "grip_level": "optimum",
        "session_id": "current-session",
        "session_ended_at": "2026-08-10T12:00:00Z",
        "lap_id": "current-lap",
        "lap_number": 1,
        "corner_number": 1,
        "corner_name": "Turn 1",
        "corner_start": 0.1,
        "corner_end": 0.2,
        "segment_duration_ms": 1300.0,
        "_line_points": [(0.0, 0.0)] * 9,
    })
    row.update(overrides)

    return row

# create an interpolated lap dictionary for testing, with optional overrides
def _create_interpolated_lap(**overrides: Any) -> dict[str, Any]:
    lap = {
        "session_id": "session-a",
        "session_ended_at": "2026-08-01T12:00:00Z",
        "id": "lap-a",
        "lap_number": 1,
        "time": [0.0, 100.0, 200.0, 300.0, 400.0, 500.0],
        "brake": [0.0, 0.0, 0.8, 0.4, 0.0, 0.0],
        "throttle": [1.0, 0.1, 0.2, 0.5, 1.0, 1.0],
        "steering": [0.0, 0.0, 0.1, -0.1, 0.2, 0.0],
        "speed": [120.0, 110.0, 90.0, 95.0, 115.0, 120.0],
        "gear": [5.0, 4.0, 3.0, 3.0, 4.0, 5.0],
        "x": [0.0, 10.0, 20.0, 30.0, 40.0, 50.0],
        "z": [0.0, 1.0, 2.0, 2.0, 1.0, 0.0],
        "fuel": 42.0,
        "track_temperature": 31.0,
        "track_conditions": "dry",
        "weather": "clear",
        "rain_intensity": "none",
        "tyre_compound": "dry",
        "grip_level": "optimum",
    }
    lap.update(overrides)

    return lap

# create a list of rows which simulate a history of telemetry data for testing
def _create_history_rows(session_count: int, lap_count: int, segment_count: int) -> list[dict[str, Any]]:
    return [
        _create_feature_row(
            session_id=f"session-{index % session_count}",
            lap_id=f"lap-{index % lap_count}",
            corner_number=(index % 5) + 1,
        )
        for index in range(segment_count)
    ]

# define some fake classes to simulate the behavior of numpy, transformers, and ML models for testing purposes
class _FakeNumpy:
    @staticmethod
    def asarray(values, dtype=None):
        return values

class _IdentityTransformer:
    def transform(self, values):
        return values

class _FakeVector:
    def __init__(self, values: list[int]):
        self.values = values

    def __eq__(self, other: object) -> Any:
        return [value == other for value in self.values]

class _FixedAnomaly:
    def __init__(self, labels: list[int] | None = None):
        self.labels = labels

    def predict(self, values):
        return _FakeVector(self.labels if self.labels is not None else [1] * len(values))

class _FixedClusterer:
    def predict(self, _):
        return [0]

class _FixedNeighbors:
    def __init__(self, distance: float = 0.0, index: int = 0):
        self.distance = distance
        self.index = index

    def kneighbors(self, _):
        return [[self.distance]], [[self.index]]

class _BrakeOnsetRegressor:
    def __init__(self, current_prediction: float = 1300.0, comparison_prediction: float = 1000.0):
        self.current_prediction = current_prediction
        self.comparison_prediction = comparison_prediction

    def predict(self, records):
        brake_index = ML_ANALYZER.NUMERIC_FEATURES.index("brake_onset_m")
        return [
            self.current_prediction if record[brake_index] < 20.0 else self.comparison_prediction
            for record in records
        ]

class _MemoryJoblib:
    def __init__(self, loaded_value=None, load_error: Exception | None = None):
        self.loaded_value = loaded_value
        self.load_error = load_error

    def dump(self, value, path: Path, compress=0):
        self.loaded_value = value
        path.write_bytes(b"model")

    def load(self, _path: Path):
        if self.load_error is not None:
            raise self.load_error
        return self.loaded_value

# create a dictionary representing an inference artifact for testing, with optional model overrides
def _create_inference_artifact(**model_overrides) -> dict:
    comparison = _create_feature_row(
        session_id="historical-session",
        session_ended_at="2026-08-01T12:00:00Z",
        lap_id="historical-lap",
        lap_number=7,
        brake_onset_m=30.0,
        segment_duration_ms=1000.0,
    )
    representative_defaults = _create_feature_row()
    model = {
        "preprocessor": _IdentityTransformer(),
        "anomaly": _FixedAnomaly(),
        "entry_scaler": _IdentityTransformer(),
        "neighbors": _FixedNeighbors(),
        "regressor": _BrakeOnsetRegressor(),
        "training_rows": [comparison] * 100,
        "line_reference": [(0.0, 0.0)] * 9,
        "clusterer": _FixedClusterer(),
        "cluster_stats": {"0": {"frequency": 1.0, "session_count": 3}},
        "category_values": {
            name: [str(representative_defaults[name])]
            for name in ML_ANALYZER.CATEGORICAL_FEATURES
        },
        "numeric_center": {
            name: float(representative_defaults[name])
            for name in ML_ANALYZER.NUMERIC_FEATURES
        },
        "numeric_scale": {name: 1.0 for name in ML_ANALYZER.NUMERIC_FEATURES},
        "validation_mae": 50.0,
        "improvement": 0.3,
        "validation_residuals": [10.0, 20.0],
    }
    model.update(model_overrides)
    return {"models": {"1": model}}

# write the artifact files to disk for testing, with optional metadata overrides
def _write_artifact_files(request: dict[str, Any], metadata_overrides: dict[str, Any] | None = None) -> Path:
    root = ML_ANALYZER._artifact_root(request)
    version_dir = root / "versions" / "test-version"
    version_dir.mkdir(parents=True)
    (root / "current.json").write_text('{"version":"test-version"}', encoding="utf-8")
    metadata = {
        "artifact_format_version": ML_ANALYZER.ARTIFACT_FORMAT_VERSION,
        "game_id": request["game_id"],
        "layout_id": request["layout_id"],
        "car_id": request["car_id"],
        "trained_through": "2026-08-01T00:00:00Z",
    }
    metadata.update(metadata_overrides or {})
    (version_dir / "metadata.json").write_text(json.dumps(metadata), encoding="utf-8")
    (version_dir / "model.joblib").write_bytes(b"model")
    return version_dir

# gather findings from the artifact and rows using test doubles for ML dependencies
def _gather_with_test_doubles(artifact: dict[str, Any], rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    with patch.object(
        ML_ANALYZER,
        "_load_ml_dependencies",
        return_value={"np": _FakeNumpy()},
    ):
        return ML_ANALYZER._gather_findings(artifact, rows)

class AnalyzerTests(unittest.TestCase):
    def test_clamp(self):
        self.assertEqual(ANALYZER.clamp(-1), 0)
        self.assertEqual(ANALYZER.clamp(120), 100)

    def test_feedback_has_evidence_contract(self):
        item = ANALYZER.create_feedback("tip", "Test", 0.8, evidence="Measured")
        self.assertEqual(item["feedback_type"], "tip")
        self.assertEqual(item["evidence"], "Measured")
        self.assertEqual(item["supporting_lap_ids"], [])

    def test_moving_average_preserves_length(self):
        self.assertEqual(len(ANALYZER.moving_average([0, 1, 2, 3])), 4)

    def test_read_lap_keeps_core_analysis_without_world_coordinates(self):
        # opening the file inside a temporary directory, because
        # NamedTemporaryFile cannot be reopened while held on Windows
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "lap.jsonl.gz"
            with gzip.open(path, "wt", encoding="utf-8") as telemetry_file:
                for index in range(101):
                    telemetry_file.write(json.dumps({
                        "timestamp": index * 100,
                        "physics": {
                            "steering_angle": 0.1,
                            "brake": 0.2,
                            "throttle": 0.8,
                            "speed": 100,
                            "gear": None,
                        },
                        "session": {
                            "normalized_track_position": index / 100,
                            "car_coordinates": None,
                        },
                    }) + "\n")

            loaded = ANALYZER.read_lap(
                {"telemetry_path": str(path), "track_temperature": 25},
                [index / 100 for index in range(101)],
            )

            self.assertIsNotNone(loaded)
            self.assertFalse(loaded["has_world_coordinates"])
            self.assertEqual(loaded["x"], [0.0] * 101)
            self.assertEqual(len(loaded["speed"]), 101)
            self.assertIsNone(ANALYZER.line_metric([loaded, loaded]))

    def test_empty_corner_map_uses_fallback(self):
        # opening the file inside a temporary directory, because
        # NamedTemporaryFile cannot be reopened while held on Windows
        with tempfile.TemporaryDirectory() as directory:
            corner_map = Path(directory) / "corner_maps.json"
            corner_map.write_text("", encoding="utf-8")
            self.assertEqual(ANALYZER.load_corners(str(corner_map), "layout-1"), [])

    def test_model_artifacts_are_scoped_by_game_layout_and_car(self):
        request = {
            "model_directory": "models",
            "game_id": "game/a",
            "layout_id": "layout:a",
            "car_id": "car a",
        }

        self.assertEqual(
            ML_ANALYZER._artifact_root(request),
            Path("models") / "game_a" / "layout_a" / "car_a",
        )

    def test_surface_state_recognizes_wet_and_dry_conditions(self):
        wet_cases = [
            {"weather": "Light Rain"},
            {"rain_intensity": "drizzle"},
            {"track_conditions": "wet track"},
        ]
        for lap in wet_cases:
            with self.subTest(lap=lap):
                self.assertEqual(ML_ANALYZER._surface_state(lap), "wet")

        self.assertEqual(
            ML_ANALYZER._surface_state({"weather": "clear", "track_conditions": "dry"}),
            "dry",
        )

    # tests that the _extract_row function calculates corner features deterministically based on
    # the provided interpolated lap and corner information
    def test_extract_row_calculates_deterministic_corner_features(self):
        row = ML_ANALYZER._extract_row(
            _create_interpolated_lap(),
            {"number": 1, "name": "Test Turn", "start": 0.2, "end": 0.8},
            100,
        )

        self.assertEqual(row["segment_duration_ms"], 300.0)
        self.assertEqual((row["entry_speed"], row["minimum_speed"], row["exit_speed"]), (110.0, 90.0, 115.0))
        self.assertEqual(row["brake_onset_m"], 20.0)
        self.assertEqual(row["brake_duration_m"], 40.0)
        self.assertAlmostEqual(row["brake_release_rate"], 0.02)
        self.assertEqual((row["throttle_pickup_m"], row["full_throttle_m"]), (20.0, 60.0))
        self.assertEqual(row["turn_in_m"], 20.0)
        self.assertEqual(row["steering_corrections"], 2.0)
        self.assertAlmostEqual(row["steering_smoothness"], 0.6)
        self.assertEqual((row["entry_gear"], row["minimum_gear"], row["exit_gear"]), (4.0, 3.0, 4.0))
        self.assertEqual(row["shift_count"], 2.0)
        self.assertEqual((row["fuel"], row["track_temperature"]), (42.0, 31.0))
        self.assertEqual((row["surface_state"], row["tyre_compound"], row["grip_level"]), ("dry", "dry", "optimum"))
        self.assertEqual(len(row["_line_points"]), 9)
        self.assertFalse(any("apex" in name.lower() for name in row))

    # tests that the _build_rows function filters out laps that are invalid, have zero lap time,
    # or cannot be read by the provided read_lap function
    def test_build_rows_excludes_invalid_zero_time_and_unreadable_laps(self):
        sessions = [{
            "session_id": "session-a",
            "ended_at": "2026-08-01T12:00:00Z",
            "laps": [
                {"id": "valid", "lap_number": 1, "lap_time": 90000, "is_valid": True},
                {"id": "invalid", "lap_number": 2, "lap_time": 90000, "is_valid": False},
                {"id": "zero", "lap_number": 3, "lap_time": 0, "is_valid": True},
                {"id": "unreadable", "lap_number": 4, "lap_time": 91000, "is_valid": True},
            ],
        }]
        filtered_ids = []

        def read_lap(lap, _positions):
            filtered_ids.append(lap["id"])

            if lap["id"] == "unreadable":
                return None

            return _create_interpolated_lap(
                id=lap["id"],
                lap_number=lap["lap_number"],
                session_id=lap["session_id"],
                session_ended_at=lap["session_ended_at"],
            )

        rows = ML_ANALYZER._build_rows(
            {"layout_length": 100},
            sessions,
            [{"number": 1, "name": "Turn 1", "start": 0.2, "end": 0.8}],
            read_lap,
        )

        self.assertEqual(filtered_ids, ["valid", "unreadable"])
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["lap_id"], "valid")
        self.assertEqual(rows[0]["session_id"], "session-a")

    # tests that the _sorted_training_sessions function correctly sorts the training sessions in chronological order
    # based on their ended_at timestamps, regardless of the order they were provided in
    def test_training_sessions_are_sorted_chronologically(self):
        request = {
            "sessions": [
                {"session_id": "third", "ended_at": "2026-08-03T00:00:00Z"},
                {"session_id": "first", "ended_at": "2026-08-01T00:00:00Z"},
                {"session_id": "second", "ended_at": "2026-08-02T00:00:00Z"},
            ]
        }

        sorted_sessions = ML_ANALYZER._sorted_training_sessions(request)

        self.assertEqual(
            [session["session_id"] for session in sorted_sessions],
            ["first", "second", "third"],
        )

    # tests that the analyze function can process a complete session and returns a result with the expected structure
    def test_complete_session_contract(self):
        with tempfile.TemporaryDirectory() as directory:
            laps = []
            for lap_number, lap_time in ((1, 91000), (2, 90000)):
                path = Path(directory) / f"lap-{lap_number}.jsonl.gz"
                with gzip.open(path, "wt", encoding="utf-8") as telemetry_file:
                    for index in range(201):
                        position = index / 200
                        sample = {
                            "timestamp": index * lap_time / 200,
                            "physics": {
                                "steering_angle": 0.2 if 0.2 < position < 0.3 else 0,
                                "brake": 0.8 if 0.18 < position < 0.22 else 0,
                                "throttle": 0.2 if 0.18 < position < 0.3 else 1,
                                "speed": 100,
                            },
                            "session": {
                                "normalized_track_position": position,
                                "car_coordinates": {"x": position * 100, "z": 0},
                            },
                        }
                        telemetry_file.write(json.dumps(sample) + "\n")
                laps.append({
                    "id": f"lap-{lap_number}",
                    "lap_number": lap_number,
                    "lap_time": lap_time,
                    "is_valid": True,
                    "track_conditions": "dry",
                    "telemetry_path": str(path),
                })

            result = ANALYZER.analyze({
                "session_id": "session-1",
                "layout_id": "unknown-layout",
                "layout_length": 5000,
                "conditions": "dry",
                "corner_map_path": None,
                "laps": laps,
            })

            self.assertEqual(result["reference_lap_id"], "lap-2")
            self.assertTrue(any(item["metrics_type"] == "braking consistency" for item in result["metrics"]))
            self.assertTrue(all("confidence" in item for item in result["feedback"]))

    # tests that the behavior detection requires at least two laps from the analyzed session to trigger a behavior
    def test_behavior_detection_requires_two_laps_from_analyzed_session(self):
        comparison = _create_feature_row(brake_onset_m=30.0, segment_duration_ms=1000.0)
        current = _create_feature_row(brake_onset_m=10.0, segment_duration_ms=1200.0)
        one_lap = [current]
        two_laps = one_lap * 2

        self.assertIsNone(ML_ANALYZER._detect_behavior(one_lap, comparison))
        behavior = ML_ANALYZER._detect_behavior(two_laps, comparison)
        self.assertIsNotNone(behavior)
        self.assertEqual(behavior["concept"], "brake_earlier")

    # tests that the behavior detection correctly identifies a "brake_earlier" behavior when the current laps have an earlier brake onset than the comparison lap
    def test_behavior_detection_identifies_brake_earlier(self):
        comparison = _create_feature_row(brake_onset_m=30.0, segment_duration_ms=1000.0)
        current = _create_feature_row(brake_onset_m=10.0, segment_duration_ms=1200.0)

        laps = [current, current]
        behavior = ML_ANALYZER._detect_behavior(laps, comparison)
        self.assertEqual(behavior["concept"], "brake_earlier")

    # tests that the behavior detection correctly identifies behaviors if the laps have feature values
    # that are exactly on the threshold for triggering a behavior
    def test_ml_measurement_gates_accept_exact_threshold_values(self):
        base = _create_feature_row(segment_duration_ms=1200.0)
        cases = [
            ("brake_onset_m", 10.0, 20.0, "brake_earlier"),
            ("brake_onset_m", 20.0, 10.0, "brake_later"),
            ("full_throttle_m", 20.0, 10.0, "throttle_later"),
            ("minimum_speed", 97.0, 100.0, "minimum_speed"),
            ("steering_corrections", 2.0, 0.0, "steering_corrections"),
            ("line_spread_m", 0.6, 0.1, "racing_line"),
        ]

        for feature, current_value, comparison_value, concept in cases:
            with self.subTest(feature=feature):
                current = {**base, feature: current_value}
                comparison = {**base, feature: comparison_value, "segment_duration_ms": 1000.0}
                laps = [current, current]
                behavior = ML_ANALYZER._detect_behavior(laps, comparison)

                self.assertEqual(behavior["concept"], concept)
                self.assertNotIn("apex", behavior["message"].lower())
                self.assertNotIn("apex", behavior["tip"].lower())

    # tests that the behavior detection correctly rejects laps that have feature values
    # below the threshold for triggering a behavior
    def test_ml_measurement_gates_reject_values_below_threshold(self):
        base = _create_feature_row(segment_duration_ms=1200.0)
        cases = [
            ("brake_onset_m", 10.01, 20.0),
            ("full_throttle_m", 19.99, 10.0),
            ("minimum_speed", 97.01, 100.0),
            ("steering_corrections", 1.99, 0.0),
            ("line_spread_m", 0.599, 0.1),
        ]

        for feature, current_value, comparison_value in cases:
            with self.subTest(feature=feature):
                current = {**base, feature: current_value}
                comparison = {**base, feature: comparison_value, "segment_duration_ms": 1000.0}

                self.assertIsNone(ML_ANALYZER._detect_behavior([current, current], comparison))

    # tests that the _read_pointer function correctly handles cases where the pointer file is
    # missing, malformed or does not contain a valid JSON object
    def test_read_pointer_rejects_missing_malformed_and_non_object_json(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.assertIsNone(ML_ANALYZER._read_pointer(root))

            pointer = root / "current.json"
            pointer.write_text("not-json", encoding="utf-8")
            self.assertIsNone(ML_ANALYZER._read_pointer(root))

            pointer.write_text("[]", encoding="utf-8")
            self.assertIsNone(ML_ANALYZER._read_pointer(root))

    # tests that the load_artifact function can successfully load an artifact that matches the request parameters
    def test_load_artifact_accepts_matching_older_artifact(self):
        with tempfile.TemporaryDirectory() as directory:
            request = {
                "model_directory": directory,
                "game_id": "game-a",
                "layout_id": "layout-a",
                "car_id": "car-a",
                "ended_at": "2026-08-02T00:00:00Z",
            }
            _write_artifact_files(request)

            artifact = {"models": {}}
            with patch.object(
                ML_ANALYZER,
                "_load_ml_dependencies",
                return_value={"joblib": _MemoryJoblib(artifact)},
            ):
                loaded = ML_ANALYZER.load_artifact(request)

            self.assertIsNotNone(loaded)
            self.assertIs(loaded[0], artifact)

    # tests that the _promote_artifact function correctly updates the current pointer to the latest version and
    # retains only the two most recent versions
    def test_promote_artifact_updates_pointer_and_retains_two_versions(self):
        with tempfile.TemporaryDirectory() as directory:
            request = {
                "model_directory": directory,
                "game_id": "game-a",
                "layout_id": "layout-a",
                "car_id": "car-a",
            }

            joblib = _MemoryJoblib()
            versions = []
            for index in range(3):
                ML_ANALYZER._promote_artifact(
                    request,
                    {"models": {"generation": index}},
                    {"generation": index},
                    joblib,
                )
                root = ML_ANALYZER._artifact_root(request)
                current = json.loads((root / "current.json").read_text(encoding="utf-8"))["version"]
                versions.append(current)
                os.utime(root / "versions" / current, (100 + index, 100 + index))

            completed = {
                path.name
                for path in (ML_ANALYZER._artifact_root(request) / "versions").iterdir()
                if path.is_dir() and not path.name.startswith(".")
            }

            self.assertEqual(completed, set(versions[-2:]))
            self.assertEqual(
                json.loads((ML_ANALYZER._artifact_root(request) / "current.json").read_text(encoding="utf-8"))["version"],
                versions[-1],
            )

    # tests that if the artifact promotion fails due to a load error, the current pointer remains unchanged and
    # the staging directories are cleaned up
    def test_failed_artifact_promotion_preserves_current_pointer_and_cleans_staging(self):
        with tempfile.TemporaryDirectory() as directory:
            request = {
                "model_directory": directory,
                "game_id": "game-a",
                "layout_id": "layout-a",
                "car_id": "car-a",
            }
            ML_ANALYZER._promote_artifact(request, {"models": {}}, {"valid": True}, _MemoryJoblib())
            root = ML_ANALYZER._artifact_root(request)
            previous_pointer = (root / "current.json").read_text(encoding="utf-8")

            with self.assertRaises(EOFError):
                ML_ANALYZER._promote_artifact(
                    request,
                    {"models": {"broken": True}},
                    {"valid": False},
                    _MemoryJoblib(load_error=EOFError("reload failed")),
                )

            self.assertEqual((root / "current.json").read_text(encoding="utf-8"), previous_pointer)
            self.assertFalse(any(path.name.endswith(".staging") for path in (root / "versions").iterdir()))

    # tests that the train function correctly falls back when there is no corner map or insufficient history data
    def test_training_falls_back_without_corner_map_or_enough_history(self):
        request = {
            "game_id": "game-a",
            "layout_id": "layout-a",
            "car_id": "car-a",
            "layout_length": 5000,
            "model_directory": "models",
            "sessions": [],
        }
        with patch.object(ML_ANALYZER, "_load_ml_dependencies", return_value={"np": object()}):
            missing_map = ML_ANALYZER.train(request, lambda *_: None, lambda *_: [])

        self.assertEqual(missing_map, {"trained": False, "reason": "corner map is unavailable"})

        rows = _create_history_rows(5, 30, ML_ANALYZER.MINIMUM_SEGMENTS - 1)
        with (
            patch.object(ML_ANALYZER, "_load_ml_dependencies", return_value={"np": object()}),
            patch.object(ML_ANALYZER, "_build_rows", return_value=rows),
        ):
            insufficient = ML_ANALYZER.train(
                request,
                lambda *_: None,
                lambda *_: [{"number": 1, "start": 0.0, "end": 1.0}],
            )

        self.assertEqual(insufficient, {"trained": False, "reason": "insufficient history size"})

    # tests that the train function requires at least ten new laps since the last training and
    # correctly handles the case where the corner model fails validation
    # first case: 39 laps (previously trained on 30) -> not enough new laps since last training
    # second case: 40 laps -> tries to train -> fails because there's less than 1000 rows -> no corner model passed validation
    def test_retraining_requires_ten_new_laps_and_accepts_the_boundary(self):
        request = {
            "game_id": "game-a",
            "layout_id": "layout-a",
            "car_id": "car-a",
            "layout_length": 5000,
            "model_directory": "models",
            "sessions": [
                {"session_id": f"session-{index}", "ended_at": f"2026-08-0{index + 1}T00:00:00Z"}
                for index in range(5)
            ],
        }
        corners = [{"number": 1, "start": 0.0, "end": 1.0}]

        for lap_count, expected_reason in ((39, "not enough new laps since last training"), (40, "no corner model passed validation")):
            with self.subTest(lap_count=lap_count):
                rows = _create_history_rows(5, lap_count, 150)
                with (
                    patch.object(ML_ANALYZER, "_load_ml_dependencies", return_value={"np": object()}),
                    patch.object(ML_ANALYZER, "_build_rows", return_value=rows),
                    patch.object(ML_ANALYZER, "_read_pointer", return_value={"version": "existing"}),
                    patch.object(ML_ANALYZER, "load_artifact", return_value=({}, {"lap_count": 30})),
                    patch.object(ML_ANALYZER, "MINIMUM_TRAINING_ROWS", 1000),
                ):
                    result = ML_ANALYZER.train(request, lambda *_: None, lambda *_: corners)

                self.assertEqual(result["reason"], expected_reason)

    # tests that the _gather_findings function rejects rows that are unfamiliar or anomalous based on
    # the provided inference artifact
    def test_gather_findings_rejects_unfamiliar_and_anomalous_current_rows(self):
        base_rows = [
            _create_feature_row(lap_id="current-lap-1"),
            _create_feature_row(lap_id="current-lap-2", lap_number=2),
        ]

        unseen_rows = [dict(row, tyre_compound="wet") for row in base_rows]
        self.assertEqual(_gather_with_test_doubles(_create_inference_artifact(), unseen_rows), [])

        outlier_rows = [dict(row, entry_speed=105.0) for row in base_rows]
        self.assertEqual(_gather_with_test_doubles(_create_inference_artifact(), outlier_rows), [])

        anomalous_artifact = _create_inference_artifact(anomaly=_FixedAnomaly([1, 0]))
        self.assertEqual(_gather_with_test_doubles(anomalous_artifact, base_rows), [])

    # tests that the _gather_findings function enforces the cluster and comparison gates,
    # rejecting rows that do not meet the required thresholds
    def test_gather_findings_enforces_cluster_and_comparison_gates(self):
        rows = [
            _create_feature_row(lap_id="current-lap-1"),
            _create_feature_row(lap_id="current-lap-2", lap_number=2),
        ]

        cases = []
        weak_cluster = _create_inference_artifact(
            cluster_stats={"0": {"frequency": 1.0, "session_count": 2}}
        )
        cases.append(("cluster session support", weak_cluster))

        rare_cluster = _create_inference_artifact(
            cluster_stats={"0": {"frequency": 0.19, "session_count": 3}}
        )
        cases.append(("cluster frequency", rare_cluster))

        cases.append((
            "neighbor distance",
            _create_inference_artifact(neighbors=_FixedNeighbors(distance=2.51)),
        ))

        wet_comparison = _create_feature_row(
            session_id="historical-session",
            lap_id="historical-lap",
            brake_onset_m=30.0,
            segment_duration_ms=1000.0,
            surface_state="wet",
        )
        cases.append((
            "surface class",
            _create_inference_artifact(training_rows=[wet_comparison] * 100),
        ))

        tyre_comparison = dict(wet_comparison, surface_state="dry", tyre_compound="wet")
        cases.append((
            "tyre compound",
            _create_inference_artifact(training_rows=[tyre_comparison] * 100),
        ))

        speed_comparison = dict(wet_comparison, surface_state="dry", entry_speed=105.01)
        cases.append((
            "entry speed",
            _create_inference_artifact(training_rows=[speed_comparison] * 100),
        ))

        for name, artifact in cases:
            with self.subTest(gate=name):
                self.assertEqual(_gather_with_test_doubles(artifact, rows), [])

    # tests that the _gather_findings function correctly creates feedback items
    def test_gather_findings_creates_correct_feedback(self):
        rows = [
            _create_feature_row(lap_id="current-lap-1"),
            _create_feature_row(lap_id="current-lap-2", lap_number=2),
        ]

        findings = _gather_with_test_doubles(_create_inference_artifact(), rows)

        self.assertEqual(len(findings), 1)
        items = findings[0]["items"]
        self.assertEqual(
            {item["feedback_type"] for item in items},
            {"weakness", "time loss", "tip"},
        )

        for item in items:
            self.assertEqual(item["corner"], 1)
            self.assertEqual(item["confidence"], ML_ANALYZER.MAXIMUM_CONFIDENCE)
            self.assertEqual(item["estimated_time_loss"], 300)
            self.assertEqual(
                item["supporting_lap_ids"],
                ["current-lap-1", "current-lap-2", "historical-lap"],
            )
            self.assertIn("Validated MAE is 50 ms", item["evidence"])
            self.assertIn("estimated gain is 300 ms", item["evidence"])
            self.assertNotIn("apex", item["message"].lower())

    # tests that the _create_feedback_item function correctly applies severity boundaries and rounds confidence values
    def test_create_feedback_item_applies_severity_boundary_and_rounding(self):
        item = ML_ANALYZER._create_feedback_item(
            "tip",
            "Test tip",
            0.666,
            _create_feature_row(),
            int(ML_ANALYZER.HIGH_SEVERITY_THRESHOLD),
            "Evidence",
            ["lap-a"],
            100.0,
        )

        self.assertEqual(item["severity"], "high")
        self.assertEqual(item["confidence"], 0.67)

    # tests that the enhance_feedback function returns the base feedback unchanged if no artifact is available
    def test_enhance_feedback_returns_base_feedback_without_artifact(self):
        base_feedback = [{"feedback_type": "tip", "message": "Version 1 tip"}]
        with patch.object(ML_ANALYZER, "load_artifact", return_value=None):
            result = ML_ANALYZER.enhance_feedback({}, [], base_feedback, lambda *_: None)

        self.assertIs(result, base_feedback)

    # tests that the enhance_feedback function correctly ranks, caps, deduplicates and
    # removes private fields from the feedback items
    def test_enhance_feedback_ranks_caps_deduplicates_and_removes_private_fields(self):
        def feedback(feedback_type: str, message: str, corner: int, priority: float) -> dict:
            return {
                "feedback_type": feedback_type,
                "message": message,
                "corner": corner,
                "estimated_time_loss": priority,
                "confidence": 1.0,
                "_priority": priority,
            }

        findings = [
            {"priority": priority, "items": [feedback("tip", f"ML tip {priority}", index, priority)]}
            for index, priority in enumerate((10.0, 40.0, 30.0, 20.0), start=1)
        ]

        base_feedback = [
            feedback("strength", "A", 1, 50.0),
            feedback("strength", "A", 1, 500.0),
            feedback("strength", "B", 2, 40.0),
            feedback("strength", "C", 3, 30.0),
            feedback("strength", "D", 4, 20.0),
        ]

        with (
            patch.object(ML_ANALYZER, "load_artifact", return_value=({"models": {}}, {})),
            patch.object(ML_ANALYZER, "_build_rows", return_value=[]),
            patch.object(ML_ANALYZER, "_gather_findings", return_value=findings),
        ):
            result = ML_ANALYZER.enhance_feedback(
                {"session_id": "session-a", "ended_at": "2026-08-10T00:00:00Z"},
                [{"number": 1}],
                base_feedback,
                lambda *_: None,
            )

        strengths = [item["message"] for item in result if item["feedback_type"] == "strength"]
        tips = [item["message"] for item in result if item["feedback_type"] == "tip"]

        self.assertEqual(strengths, ["A", "B", "C"])
        self.assertEqual(tips, ["ML tip 40.0", "ML tip 30.0", "ML tip 20.0"])
        self.assertTrue(all(not any(name.startswith("_") for name in item) for item in result))

    # tests that the train function successfully creates a new artifact when provided with
    # sufficient training data and a corner map
    # this test case is skipped if scikit-learn is not installed
    @unittest.skipUnless(importlib.util.find_spec("sklearn"), "scikit-learn is not installed")
    def test_training_promotes_a_chronologically_valid_artifact(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sessions = _create_training_sessions(root)
            request = _create_training_request(root, list(reversed(sessions)))

            result = ML_ANALYZER.train(request, ANALYZER.read_lap, ANALYZER.load_corners)

            self.assertTrue(result["trained"], result.get("reason"))

            pointer = ML_ANALYZER._artifact_root(request) / "current.json"
            self.assertTrue(pointer.is_file())

            version = json.loads(pointer.read_text(encoding="utf-8"))["version"]
            metadata_path = pointer.parent / "versions" / version / "metadata.json"
            metadata = json.loads(metadata_path.read_text(encoding="utf-8"))

            self.assertEqual(metadata["trained_through"], sessions[-1]["ended_at"])
            self.assertEqual(metadata["session_count"], 5)
            self.assertEqual(metadata["lap_count"], 40)
            self.assertEqual(metadata["segment_count"], 200)
            self.assertEqual(metadata["feature_names"], ML_ANALYZER.ALL_FEATURES)
            self.assertTrue(metadata["sklearn_version"])
            self.assertFalse(any("apex" in name.lower() for name in metadata["feature_names"]))
            self.assertTrue(metadata["models"])
            self.assertTrue(
                all(model["validation_rows"] == 16 for model in metadata["models"].values())
            )

            loaded = ML_ANALYZER.load_artifact({
                **request,
                "ended_at": "2026-08-06T12:00:00Z",
            })

            if loaded is None:
                self.fail("The newly trained artifact could not be reloaded")

            artifact, _ = loaded
            expected_training_sessions = {session["session_id"] for session in sessions[:-2]}
            validation_sessions = {session["session_id"] for session in sessions[-2:]}

            for model in artifact["models"].values():
                model_training_sessions = {
                    row["session_id"] for row in model["training_rows"]
                }

                self.assertEqual(model_training_sessions, expected_training_sessions)
                self.assertTrue(model_training_sessions.isdisjoint(validation_sessions))

            self.assertIsNone(ML_ANALYZER.load_artifact({
                **request,
                "ended_at": metadata["trained_through"],
            }))

            retraining = ML_ANALYZER.train(request, ANALYZER.read_lap, ANALYZER.load_corners)
            self.assertEqual(
                retraining,
                {"trained": False, "reason": "not enough new laps since last training"},
            )

if __name__ == "__main__":
    unittest.main()
