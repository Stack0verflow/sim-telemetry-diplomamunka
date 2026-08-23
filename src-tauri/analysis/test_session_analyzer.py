import importlib.util
import gzip
import json
import tempfile
import unittest
from pathlib import Path

# load the session_analyzer module from the same directory as this test file
SPEC = importlib.util.spec_from_file_location("session_analyzer", Path(__file__).with_name("session_analyzer.py"))
if SPEC is None or SPEC.loader is None:
    raise ImportError("Could not load session_analyzer.py")

ANALYZER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ANALYZER)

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

    def test_empty_corner_map_uses_fallback(self):
        # opening the file inside a temporary directory, because
        # NamedTemporaryFile cannot be reopened while held on Windows
        with tempfile.TemporaryDirectory() as directory:
            corner_map = Path(directory) / "corner_maps.json"
            corner_map.write_text("", encoding="utf-8")
            self.assertEqual(ANALYZER.load_corners(str(corner_map), "layout-1"), [])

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


if __name__ == "__main__":
    unittest.main()
