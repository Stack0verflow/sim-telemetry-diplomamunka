#!/usr/bin/env python3
"""
Deterministic telemetry analysis with an optional local ML enhancement | version 2

Version 1 remains standard-library-only and is always computed first.  Version 2
imports its optional local dependencies only when a model is trained or loaded,
any ML inference failure returns the complete deterministic result.
"""

from __future__ import annotations

import argparse
import gzip
import json
import math
import statistics
import sys
from collections import Counter
from collections.abc import Sequence
from pathlib import Path

# define constants for scoring penalties
STEERING_CORRECTION_PENALTY = 4.0
THROTTLE_REVERSAL_PENALTY = 5.0
PACE_VARIATION_PENALTY = 8.0
BRAKING_CONSISTENCY_PENALTY = 1.8
RACING_LINE_CONSISTENCY_PENALTY = 12.0

# clamps a value to a range
def clamp(value: float, low: float = 0.0, high: float = 100.0) -> float:
    return max(low, min(high, value))

# returns the mean of a list of values, or 0.0 if the list is empty
def mean(values: Sequence[float]) -> float:
    return statistics.fmean(values) if values else 0.0

# returns the population standard deviation of a list of values, or 0.0 if the list has fewer than 2 values
# this is used for consistency metrics, where a single lap has no variation
def stdev(values: Sequence[float]) -> float:
    return statistics.pstdev(values) if len(values) > 1 else 0.0

# returns a moving average of the input values, preserving the length of the list
# calculates the average of the values within a given radius of each index
def moving_average(values: list[float], radius: int = 2) -> list[float]:
    return [mean(values[max(0, i - radius): i + radius + 1]) for i in range(len(values))]

# interpolates the values of a given key from a list of samples at specified normalized track positions
def interpolate(samples: list[dict], key: str, positions: list[float]) -> list[float]:
    # create a sorted list of (position, value) pairs from the samples, using the specified key
    # positions are normalized track positions, and values are the given telemetry values at those positions
    source = [(s["session"]["normalized_track_position"], value_at(s, key)) for s in samples]
    source.sort(key=lambda pair: pair[0])

    # deduplicate the source list to ensure that each position is unique, keeping the last value for any duplicates
    deduplicated: list[tuple[float, float]] = []
    for position, value in source:
        if deduplicated and position <= deduplicated[-1][0]:
            if position == deduplicated[-1][0]:
                deduplicated[-1] = (position, value)
            continue
        deduplicated.append((position, value))

    # if there are fewer than 2 unique positions, we cannot interpolate
    if len(deduplicated) < 2:
        return []

    # interpolate the values at the requested positions
    result: list[float] = []
    index = 0
    for target in positions:
        # find the two nearest positions in the deduplicated list that bracket the target position
        while index + 1 < len(deduplicated) and deduplicated[index + 1][0] < target:
            index += 1

        left = deduplicated[index]
        right = deduplicated[min(index + 1, len(deduplicated) - 1)]

        # if the target position is outside the range of the deduplicated positions,
        # or if the left and right positions are the same, use the left value
        # left[0] is the position, left[1] is the value
        if target <= left[0] or right[0] == left[0]:
            result.append(left[1])
        # if the target position is greater than or equal to the right position and we are at the last index,
        # use the right value
        elif target >= right[0] and index + 1 == len(deduplicated) - 1:
            result.append(right[1])
        # else, interpolate linearly between the left and right values based on the target position
        else:
            ratio = (target - left[0]) / (right[0] - left[0])
            result.append(left[1] + ratio * (right[1] - left[1]))

    return result

# returns the value of a given key from a sample, or 0.0 if the key is not present
def value_at(sample: dict, key: str) -> float:
    # special case for elapsed time, which is derived from the timestamp
    if key == "elapsed_ms":
        timestamp = sample.get("timestamp")
        if isinstance(timestamp, (int, float)) and not isinstance(timestamp, bool):
            return float(timestamp)
        return 0.0

    # for nested keys, split the key by dots and traverse the sample dictionary
    value = sample
    for part in key.split("."):
        if not isinstance(value, dict):
            return 0.0
        value = value.get(part, 0.0)

    # if the final value is a number, return it as a float
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return float(value)

    # otherwise, return 0.0
    return 0.0

# reads a lap's telemetry data from a file, interpolates the values at the specified positions,
# and returns a dictionary containing the lap's data, the interpolated values and additional statistics
def read_lap(lap: dict, positions: list[float]) -> dict | None:
    path = Path(lap["telemetry_path"])

    # if the telemetry file does not exist, return None
    if not path.is_file():
        return None

    # open the telemetry file, and read the samples
    opener = gzip.open if path.suffix == ".gz" else open
    samples: list[dict] = []
    pit_samples = 0
    flagged_samples = 0
    with opener(path, "rt", encoding="utf-8") as telemetry_file:
        for line in telemetry_file:
            try:
                sample = json.loads(line)
                position = float(sample["session"]["normalized_track_position"])
                speed = float(sample["physics"]["speed"])
                if 0.0 <= position <= 1.0 and 0.0 <= speed <= 450.0:
                    samples.append(sample)
                    session = sample.get("session", {})
                    physics = sample.get("physics", {})

                    if session.get("is_pitting") or session.get("is_in_pit_lane") or physics.get("is_pit_limiter_on"):
                        pit_samples += 1

                    flag = str(session.get("flag_type", "none")).strip().lower()
                    if flag not in ("", "0", "none", "green", "no flag"):
                        flagged_samples += 1
            except (ValueError, TypeError, KeyError, json.JSONDecodeError):
                continue

    # if there are fewer than 100 samples, or if the samples do not cover at least 80% of the track, return None
    if len(samples) < 100:
        return None

    # if there are pit samples or more than 5% of the samples are flagged, return None
    if pit_samples > 0 or flagged_samples / len(samples) > 0.05:
        return None

    covered = max(s["session"]["normalized_track_position"] for s in samples) - min(
        s["session"]["normalized_track_position"] for s in samples
    )
    if covered < 0.80:
        return None

    # normalize the timestamps to start at 0
    first_timestamp = min(float(s["timestamp"]) for s in samples)
    for sample in samples:
        sample["timestamp"] = float(sample["timestamp"]) - first_timestamp

    # interpolate the values of the specified fields at the requested positions
    fields = {
        "steering": "physics.steering_angle",
        "brake": "physics.brake",
        "throttle": "physics.throttle",
        "speed": "physics.speed",
        "gear": "physics.gear",
        "time": "elapsed_ms",
    }
    data = {name: interpolate(samples, key, positions) for name, key in fields.items()}

    # world coordinates are an optional telemetry capability
    # only expose a racing line when enough coordinate samples cover the lap, and
    # zero-filled arrays keep the rest of the deterministic analyzer shape stable
    coordinate_samples = [
        sample for sample in samples
        if isinstance(sample.get("session", {}).get("car_coordinates"), dict)
        and isinstance(sample["session"]["car_coordinates"].get("x"), (int, float))
        and isinstance(sample["session"]["car_coordinates"].get("z"), (int, float))
    ]

    # calculate the coverage of the coordinate samples along the track
    coordinate_coverage = (
        max(sample["session"]["normalized_track_position"] for sample in coordinate_samples)
        - min(sample["session"]["normalized_track_position"] for sample in coordinate_samples)
        if coordinate_samples else 0.0
    )

    # if there are enough coordinate samples and the coverage is sufficient, consider the lap to have world coordinates
    has_world_coordinates = len(coordinate_samples) >= 100 and coordinate_coverage >= 0.80

    if has_world_coordinates:
        data["x"] = interpolate(coordinate_samples, "session.car_coordinates.x", positions)
        data["z"] = interpolate(coordinate_samples, "session.car_coordinates.z", positions)
    else:
        data["x"] = [0.0] * len(positions)
        data["z"] = [0.0] * len(positions)

    # if any of the interpolated values are empty, return None
    if any(not values for values in data.values()):
        return None

    # else apply a moving average to the steering, brake, and throttle values to smooth them out
    data["steering"] = moving_average(data["steering"])
    data["brake"] = moving_average(data["brake"])
    data["throttle"] = moving_average(data["throttle"])

    # nested helper function to find the most common value for a given key across all samples, with a fallback value if no valid values are found
    # it is nested because this way it can directly access the samples variable
    def most_common_value(key: str, fallback: str) -> str:
        values = []
        for sample in samples:
            value: object = sample
            # iterate the nested dictionary using the parts of the key, splitted by dots
            for part in key.split("."):
                value = value.get(part) if isinstance(value, dict) else None

            if value not in (None, ""):
                values.append(str(value))

        return Counter(values).most_common(1)[0][0] if values else fallback

    fuel_values = [value_at(sample, "physics.fuel") for sample in samples]
    road_temperatures = [value_at(sample, "physics.road_temp") for sample in samples]

    # return a dictionary containing the lap's original data, the interpolated values and additional statistics
    return {
        **lap,
        **data,
        "fuel": statistics.median(fuel_values) if fuel_values else 0.0,
        "track_temperature": float(lap.get("track_temperature", statistics.median(road_temperatures) if road_temperatures else 0.0)),
        "tyre_compound": most_common_value("session.tyre_compound", "unknown"),
        "grip_level": str(lap.get("grip_level") or most_common_value("session.track_grip", "unknown")),
        "rain_intensity": most_common_value("session.rain_intensity", "none"),
        "has_world_coordinates": has_world_coordinates,
    }

# loads corner data from a JSON file
# returns a list of corners for the specified layout_id,
# or an empty list if the file does not exist or the layout_id is not found
def load_corners(path: str | None, layout_id: str) -> list[dict]:
    if not path or not Path(path).is_file():
        return []

    with open(path, encoding="utf-8") as corner_file:
        content = corner_file.read().strip()

    # an empty map file means that no corner maps are installed yet
    if not content:
        return []

    try:
        corner_maps = json.loads(content)
    except json.JSONDecodeError as error:
        raise ValueError(f"Invalid corner map file '{path}': {error}") from error

    if not isinstance(corner_maps, dict):
        raise ValueError(f"Invalid corner map file '{path}': expected a JSON object")

    corners = corner_maps.get(layout_id, [])
    if not isinstance(corners, list):
        raise ValueError(
            f"Invalid corner map file '{path}': layout '{layout_id}' must contain a list"
        )

    return corners

# returns the range of the scaled sample indexes
def index_range(corner: dict, count: int) -> range:
    start = max(0, int(float(corner["start"]) * (count - 1)))
    end = min(count, int(float(corner["end"]) * (count - 1)) + 1)
    return range(start, max(start + 1, end))

# returns the first index in the given range, or None if no value exceeds the threshold
def first_over_list(values: list[float], indexes: range, threshold: float) -> int | None:
    return next((i for i in indexes if values[i] >= threshold), None)

# returns the first index in the given range after the start index, or None if no value exceeds the threshold
def first_after(values: list[float], indexes: range, start: int, threshold: float) -> int | None:
    return next((i for i in indexes if i >= start and values[i] >= threshold), None)

# creates and returns a metric dictionary with the given parameters
def create_metric(name: str, score: float, raw: float, unit: str, confidence: float, count: int) -> dict:
    return {
        "metrics_type": name,
        "value": round(clamp(score)),
        "raw_value": round(raw, 3),
        "unit": unit,
        "confidence": round(clamp(confidence, 0.0, 1.0), 2),
        "sample_count": count,
    }

# creates and returns a feedback dictionary with the given parameters
def create_feedback(kind: str, message: str, confidence: float, *, corner: dict | None = None,
             severity: str = "medium", loss: int | None = None, evidence: str | None = None,
             lap_ids: list[str] | None = None) -> dict:
    return {
        "feedback_type": kind,
        "message": message,
        "corner": corner.get("number") if corner else None,
        "severity": severity,
        "confidence": round(clamp(confidence, 0.0, 1.0), 2),
        "estimated_time_loss": loss,
        "evidence": evidence,
        "supporting_lap_ids": lap_ids or [],
        "track_position_start": corner.get("start") if corner else None,
        "track_position_end": corner.get("end") if corner else None,
    }

# calculates technique metrics for a list of laps, including steering smoothness, throttle smoothness, and pace consistency
def technique_metrics(laps: list[dict], layout_length: int) -> list[dict]:
    correction_rates = []
    throttle_reversals = []
    for lap in laps:
        # count the number of steering corrections, defined as a change in direction of the steering input:
        # 0.12 is a threshold for the minimum change in steering to be considered a correction,
        # and 0.08 is a threshold for the minimum absolute steering value to be considered a correction
        steering_delta = [lap["steering"][i] - lap["steering"][i - 1] for i in range(1, len(lap["steering"]))]
        corrections = sum(
            1 for i in range(1, len(steering_delta))
            if steering_delta[i] * steering_delta[i - 1] < 0
            and abs(steering_delta[i] - steering_delta[i - 1]) > 0.012
            and abs(lap["steering"][i]) > 0.08
        )

        # normalize the correction rate to the layout length in kilometers, with a minimum of 1 km to avoid division by zero
        correction_rates.append(corrections / max(layout_length / 1000.0, 1.0))

        # count the number of throttle reversals, defined as a decrease in throttle input followed by an increase:
        # 0.025 is a threshold for the minimum change in throttle to be considered a reversal,
        # the i-1 lap must be greater than the i-2 lap to ensure a reversal,
        # and the brake input must be below 0.05 to avoid counting braking events
        reversals = sum(
            1 for i in range(2, len(lap["throttle"]))
            if lap["throttle"][i] + 0.025 < lap["throttle"][i - 1]
            and lap["throttle"][i - 1] > lap["throttle"][i - 2]
            and lap["brake"][i] < 0.05
        )

        # normalize the throttle reversal rate to the layout length in kilometers, with a minimum of 1 km to avoid division by zero
        throttle_reversals.append(reversals / max(layout_length / 1000.0, 1.0))

    # create metrics for steering smoothness and throttle smoothness, with scores based on the mean correction and reversal rates
    metrics = [
        create_metric("steering smoothness", 100 - mean(correction_rates) * STEERING_CORRECTION_PENALTY,
               mean(correction_rates), "corrections/km", 0.70, len(laps)),
        create_metric("throttle smoothness", 100 - mean(throttle_reversals) * THROTTLE_REVERSAL_PENALTY,
               mean(throttle_reversals), "lifts/km", 0.70, len(laps)),
    ]

    # calculate the pace consistency metric based on the standard deviation of lap times, if there are at least 2 valid laps
    lap_times = [float(lap["lap_time"]) for lap in laps if lap["lap_time"] > 0]
    if len(lap_times) >= 2:
        median = statistics.median(lap_times)
        variation = stdev(lap_times) / median * 100 if median else 0.0
        metrics.append(create_metric("pace consistency", 100 - variation * PACE_VARIATION_PENALTY, variation,
                              "% variation", min(0.95, 0.55 + len(laps) * 0.07), len(laps)))

    return metrics

# calculates the braking consistency metrics for braking points across multiple laps
def braking_consistency_metrics(laps: list[dict], corners: list[dict], layout_length: int) -> list[dict]:
    brake_spreads: list[float] = []
    # calculate the standard deviation of braking onset points for each corner across all laps
    for corner in corners:
        onsets = []
        for lap in laps:
            # find the first index in the corner range where the brake value exceeds 0.08, indicating the braking onset
            onset = first_over_list(lap["brake"], index_range(corner, len(lap["brake"])), 0.08)
            if onset is not None:
                onsets.append(onset / (len(lap["brake"]) - 1) * layout_length)

        # if there are at least 2 braking onset points, calculate the standard deviation and add it to the list of brake spreads
        if len(onsets) >= 2:
            brake_spreads.append(stdev(onsets))

    if not brake_spreads:
        return []

    # create and return a metric for braking consistency based on the mean of the brake spreads
    spread = mean(brake_spreads)
    return [create_metric("braking consistency", 100 - spread * BRAKING_CONSISTENCY_PENALTY, spread, "m brake-point deviation",
                   min(0.95, 0.55 + len(laps) * 0.07), len(laps))]

# returns the detected braking zones in a reference lap
def detected_braking_zones(reference: dict) -> list[dict]:
    values = reference["brake"]
    zones = []
    start = None
    for index, value in enumerate(values + [0.0]):
        # if the brake value exceeds 0.08 and we are not currently in a braking zone, mark the start of a new zone
        if value >= 0.08 and start is None:
            start = index
        # if the brake value falls below 0.08 and we are currently in a braking zone, mark the end of the zone
        elif value < 0.08 and start is not None:
            if index - start >= 4:
                zones.append({"start": max(0.0, start / len(values) - 0.02),
                              "end": min(1.0, index / len(values) + 0.04)})
            start = None

    return zones

# calculates the racing line consistency metric based on the spread of x and z coordinates across multiple laps
def line_metric(laps: list[dict]) -> dict | None:
    # only coordinate-capable laps participate in line metric calculation
    # older analyzer fixtures have no capability marker and remain compatible by default
    laps = [lap for lap in laps if lap.get("has_world_coordinates", True)]
    if len(laps) < 2:
        return None

    spreads = []
    for index in range(len(laps[0]["x"])):
        # xs is a list of x-coordinates at the current index across all laps,
        # zs is a list of z-coordinates at the current index across all laps
        xs = [lap["x"][index] for lap in laps]
        zs = [lap["z"][index] for lap in laps]

        # calculate the Euclidean distance of the standard deviations of x and z coordinates at this index
        spreads.append(math.hypot(stdev(xs), stdev(zs)))

    # create and return a metric for racing line consistency based on the median spread
    spread = statistics.median(spreads)
    return create_metric("racing line consistency", 100 - spread * RACING_LINE_CONSISTENCY_PENALTY, spread, "m median spread",
                  min(0.9, 0.5 + len(laps) * 0.06), len(laps))


def corner_feedback(laps: list[dict], reference: dict, corners: list[dict], layout_length: int) -> list[dict]:
    # findings is a list of tuples:
    # (estimated time loss in milliseconds, feedback items)
    findings: list[tuple[int, list[dict]]] = []
    comparison_laps = [lap for lap in laps if lap["id"] != reference["id"]]
    for corner in corners:
        # calculate the indexes of the samples that correspond to the corner's start and end positions
        indexes = index_range(corner, len(reference["time"]))
        start, end = indexes.start, indexes.stop - 1

        # calculate the reference duration and the durations of the comparison laps for this corner
        reference_duration = max(0.0, reference["time"][end] - reference["time"][start])
        durations = [max(0.0, lap["time"][end] - lap["time"][start]) for lap in comparison_laps]

        # loss is the average time lost compared to the reference lap
        loss = round(mean(durations) - reference_duration) if durations else 0

        # if the loss is less than 100 milliseconds, skip this corner as it is not significant enough to provide feedback
        if loss < 100:
            continue

        # find the first index inside the region where the reference lap’s brake input reaches at least 0.08,
        # and for the other laps as well
        ref_brake = first_over_list(reference["brake"], indexes, 0.08)
        other_brakes = [first_over_list(lap["brake"], indexes, 0.08) for lap in comparison_laps]
        # laps where no braking point was detected are removed
        other_brakes = [value for value in other_brakes if value is not None]

        # find the reference lap’s minimum speed within the region,
        # and the average minimum speed of the comparison laps
        ref_min_speed = min(reference["speed"][i] for i in indexes)
        other_min_speed = mean([min(lap["speed"][i] for i in indexes) for lap in comparison_laps])

        # find the first index inside the region where the reference lap’s throttle input reaches at least 0.9,
        # and for the other laps as well
        ref_throttle = first_after(reference["throttle"], indexes, start, 0.90)
        other_throttles = [first_after(lap["throttle"], indexes, start, 0.90) for lap in comparison_laps]
        # laps where no throttle point was detected are removed
        other_throttles = [value for value in other_throttles if value is not None]

        confidence = min(0.94, 0.58 + len(comparison_laps) * 0.07)
        label = f"Turn {corner['number']} ({corner["name"]})" if corner.get("number") is not None else corner["name"]
        evidence = f"Average segment loss is {loss} ms versus lap {reference['lap_number']}."

        # create feedback items for time loss
        items = [create_feedback("time loss", f"Approximately {loss / 1000:.2f} s is being lost through {label}.",
                          confidence, corner=corner, severity="high" if loss >= 400 else "medium",
                          loss=loss, evidence=evidence, lap_ids=[reference["id"]])]

        if ref_brake is not None and other_brakes:
            # the difference between the reference brake point and the average comparison brake point
            metres = (ref_brake - mean(other_brakes)) / (len(reference["brake"]) - 1) * layout_length

            # if the reference brakes at least ten metres later
            if metres >= 10:
                # round to the nearest 5 metres
                rounded = max(5, round(metres / 5) * 5)
                # create feedback item for a weakness and a tip as well
                items.append(create_feedback("weakness", f"You're braking around {rounded} m earlier than your reference lap in {label}.",
                                      confidence, corner=corner, loss=loss, evidence=evidence,
                                      lap_ids=[reference["id"]]))
                items.append(create_feedback("tip", f"Try braking {rounded} m later in {label}, while preserving a controlled release.",
                                      confidence, corner=corner, loss=loss, evidence=evidence,
                                      lap_ids=[reference["id"]]))

            # if the reference minimum speed is at least 3 km/h faster than the average comparison minimum speed
            elif other_min_speed + 3.0 < ref_min_speed:
                delta = round(ref_min_speed - other_min_speed)
                # create feedback item for a tip
                items.append(create_feedback("tip", f"Focus on carrying roughly {delta} km/h more minimum speed through {label}.",
                                      confidence, corner=corner, loss=loss, evidence=evidence,
                                      lap_ids=[reference["id"]]))

            elif ref_throttle is not None and other_throttles:
                metres = (mean(other_throttles) - ref_throttle) / (len(reference["throttle"]) - 1) * layout_length

                # if the reference reaches full throttle at least ten metres earlier than the average comparison throttle point
                if metres >= 10:
                    # round to the nearest 5 metres
                    rounded = max(5, round(metres / 5) * 5)
                    # create feedback item for a tip
                    items.append(create_feedback("tip", f"Aim to reach full throttle around {rounded} m earlier on the exit of {label}.",
                                          confidence, corner=corner, loss=loss, evidence=evidence,
                                          lap_ids=[reference["id"]]))

        findings.append((loss, items))

    # sort the findings by estimated time loss in descending order and return the top 3 feedback items
    findings.sort(key=lambda finding: finding[0], reverse=True)
    return [item for _, items in findings[:3] for item in items]

# main analysis function that takes a session data and
# returns a dictionary containing the reference lap ID, metrics, and feedback items
def analyze(request: dict) -> dict:
    length = int(request["layout_length"])
    # minimum 400 and maximum 2000 grid points for interpolation, with a target of 1 point per 3 meters of track length
    grid_count = max(400, min(2000, length // 3))
    positions = [index / (grid_count - 1) for index in range(grid_count)]
    # filter the laps to only include valid laps with a positive lap time
    valid_laps = [lap for lap in request["laps"] if lap["is_valid"] and lap["lap_time"] > 0]

    if request["conditions"] == "changable" and valid_laps:
        reference_condition = min(valid_laps, key=lambda lap: lap["lap_time"])["track_conditions"]
    else:
        reference_condition = request["conditions"]

    # filter the valid laps to only include those that match the reference track conditions
    candidates = [lap for lap in valid_laps if lap["track_conditions"] == reference_condition]
    loaded_laps = [loaded for lap in candidates if (loaded := read_lap(lap, positions)) is not None]

    if not loaded_laps:
        raise ValueError("No complete, valid, comparable timed laps were available")

    # reference lap is the fastest lap among all loaded laps
    reference = min(loaded_laps, key=lambda lap: lap["lap_time"])
    corners = load_corners(request.get("corner_map_path"), request["layout_id"])
    metrics = technique_metrics(loaded_laps, length)
    metric_zones = corners or detected_braking_zones(reference)
    metrics.extend(braking_consistency_metrics(loaded_laps, metric_zones, length))
    line = line_metric(loaded_laps)
    if line:
        metrics.append(line)

    feedback_items: list[dict] = []
    for item in metrics:
        # if the metric value is greater than or equal to 80, it is considered a strength
        if item["value"] >= 80:
            feedback_items.append(create_feedback("strength", f"{item['metrics_type'].capitalize()} is a strength at {item['value']}/100.",
                                                   item["confidence"], evidence=f"Based on {item['sample_count']} valid lap(s)."))
        # if the metric value is less than or equal to 60, it is considered a weakness
        elif item["value"] <= 60:
            feedback_items.append(create_feedback("weakness", f"{item['metrics_type'].capitalize()} needs attention ({item['value']}/100).",
                                                   item["confidence"], evidence=f"Measured {item['raw_value']} {item['unit']}."))

    # provide default regions (sectors) if the corner map is not available
    if len(loaded_laps) > 1:
        comparison_regions = corners or [
            {"number": None, "name": "Sector 1", "start": 0.0, "end": 1 / 3},
            {"number": None, "name": "Sector 2", "start": 1 / 3, "end": 2 / 3},
            {"number": None, "name": "Sector 3", "start": 2 / 3, "end": 1.0},
        ]
        feedback_items.extend(corner_feedback(loaded_laps, reference, comparison_regions, length))

    if len(loaded_laps) == 1:
        feedback_items.append(create_feedback("tip", "Complete at least two comparable valid laps to unlock consistency and time-loss feedback.", 1.0,
                                       evidence="Only one comparable valid lap was available."))

    if len(loaded_laps) > 1 and not corners:
        feedback_items.append(create_feedback("tip", "Corner-specific feedback is unavailable for this layout. Session-level scores are still valid.", 1.0,
                                       evidence="No corner map is available for this layout."))

    # rank the feedback items by type and sort them by estimated time loss and confidence, keeping the top 3 of each type
    ranked: list[dict] = []
    for kind in ("strength", "weakness", "time loss", "tip"):
        matching = [item for item in feedback_items if item["feedback_type"] == kind]
        matching.sort(key=lambda item: (item["estimated_time_loss"] or 0, item["confidence"]), reverse=True)
        ranked.extend(matching[:3])

    # if the request contains the required keys, and corners and loaded laps with world coordinates are available,
    # attempt to enhance the feedback using a local ML model
    if (
        all(request.get(key) for key in ("game_id", "car_id", "ended_at", "model_directory"))
        and corners
        and all(lap.get("has_world_coordinates") for lap in loaded_laps)
    ):
        try:
            from ml_analyzer import enhance_feedback

            ranked = enhance_feedback(request, corners, ranked, read_lap)
        except Exception as error:
            print(f"Feedback enhancement skipped: {error}", file=sys.stderr)

    return {"reference_lap_id": reference["id"], "metrics": metrics, "feedback": ranked}


# trains local ML models
def train(request: dict) -> dict:
    from ml_analyzer import train as train_local_models

    return train_local_models(request, read_lap, load_corners)

# main function for command-line invocation
# reads a JSON request from a file and writes the JSON result to stdout
def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("analyze", "train"), default="analyze")
    parser.add_argument("--input", required=True)
    args = parser.parse_args()
    try:
        with open(args.input, encoding="utf-8") as request_file:
            try:
                request = json.load(request_file)
            except json.JSONDecodeError as error:
                raise ValueError(
                    f"Invalid analysis request file '{args.input}': {error}"
                ) from error

            result = train(request) if args.mode == "train" else analyze(request)
        json.dump(result, sys.stdout, separators=(",", ":"))
        return 0
    # return an error to Rust if the analysis fails, so that the Rust code can handle it appropriately
    except Exception as error:
        print(str(error), file=sys.stderr)
        return 1

if __name__ == "__main__":
    raise SystemExit(main())
