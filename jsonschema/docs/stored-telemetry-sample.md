# Mentett telemetriaminta Schema

```txt
stored-telemetry-sample.schema.json
```

A StoredTelemetrySample Rust struktúra által kiírt JSON objektum. Egy ilyen objektum egyetlen JSONL sort alkot. Az érték hiányát a Rust Option típusú mezőinél null jelöli.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                   |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :----------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## Mentett telemetriaminta Type

`object` ([Mentett telemetriaminta](stored-telemetry-sample.md))

## Mentett telemetriaminta Examples

```json
{
  "physics": {
    "throttle": 0.5,
    "brake": 0.25,
    "fuel": 42,
    "gear": 3,
    "rpm": 6500,
    "steering_angle": -0.1,
    "speed": 123,
    "tyre_temps": {
      "front_left": 80,
      "front_right": 81,
      "rear_left": 82,
      "rear_right": 83
    },
    "tc_level": 2,
    "tc_cut_level": 1,
    "engine_map": 4,
    "abs_level": 3,
    "heading": 0.2,
    "pitch": 0.3,
    "roll": 0.4,
    "is_pit_limiter_on": false,
    "air_temp": 24,
    "road_temp": 31,
    "brake_bias": 56.5,
    "is_ignition_on": true,
    "is_starter_engine_on": false,
    "is_engine_running": true
  },
  "session": {
    "game_status": "Live",
    "is_pitting": false,
    "is_in_pit_lane": false,
    "current_sector": 1,
    "tyre_compound": "dry_compound",
    "normalized_track_position": 0.4,
    "active_cars": 20,
    "position": 5,
    "car_coordinates": {
      "x": 1,
      "y": 2,
      "z": 3
    },
    "flag_type": "No Flag",
    "wind_speed": 2.5,
    "wind_direction": 1,
    "fuel_estimated_laps": 15.5,
    "track_grip": "Optimum",
    "rain_intensity": "No Rain"
  },
  "static_info": {
    "max_rpm": 8000,
    "max_fuel": 120
  },
  "timestamp": 123456789,
  "session_id": "session",
  "lap_id": "lap",
  "lap_type": "timed"
}
```

# Mentett telemetriaminta Properties

| Property                    | Type      | Required | Nullable       | Defined by                                                                                                                                 |
| :-------------------------- | :-------- | :------- | :------------- | :----------------------------------------------------------------------------------------------------------------------------------------- |
| [physics](#physics)         | `object`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics.md "stored-telemetry-sample.schema.json#/properties/physics")         |
| [session](#session)         | `object`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session.md "stored-telemetry-sample.schema.json#/properties/session")         |
| [static_info](#static_info) | `object`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info.md "stored-telemetry-sample.schema.json#/properties/static_info") |
| [timestamp](#timestamp)     | `integer` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-timestamp.md "stored-telemetry-sample.schema.json#/properties/timestamp")     |
| [session_id](#session_id)   | `string`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session_id.md "stored-telemetry-sample.schema.json#/properties/session_id")   |
| [lap_id](#lap_id)           | `string`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-lap_id.md "stored-telemetry-sample.schema.json#/properties/lap_id")           |
| [lap_type](#lap_type)       | `string`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-lap_type.md "stored-telemetry-sample.schema.json#/properties/lap_type")       |

## physics

Az autó fizikai állapota és a vezető beavatkozásai a mintavételkor.

`physics`

* is required

* Type: `object` ([physics](stored-telemetry-sample-properties-physics.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics.md "stored-telemetry-sample.schema.json#/properties/physics")

### physics Type

`object` ([physics](stored-telemetry-sample-properties-physics.md))

## session

A szimulátor, az autó pályán elfoglalt helye és a környezet pillanatnyi állapota.

`session`

* is required

* Type: `object` ([session](stored-telemetry-sample-properties-session.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session.md "stored-telemetry-sample.schema.json#/properties/session")

### session Type

`object` ([session](stored-telemetry-sample-properties-session.md))

## static_info

Az autó minták között állandó jellemzői.

`static_info`

* is required

* Type: `object` ([static_info](stored-telemetry-sample-properties-static_info.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info.md "stored-telemetry-sample.schema.json#/properties/static_info")

### static_info Type

`object` ([static_info](stored-telemetry-sample-properties-static_info.md))

## timestamp

A mintavétel UNIX-időbélyege ezredmásodpercben.

`timestamp`

* is required

* Type: `integer` ([timestamp](stored-telemetry-sample-properties-timestamp.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-timestamp.md "stored-telemetry-sample.schema.json#/properties/timestamp")

### timestamp Type

`integer` ([timestamp](stored-telemetry-sample-properties-timestamp.md))

### timestamp Constraints

**minimum**: the value of this number must greater than or equal to: `0`

## session_id

Annak a menetnek az azonosítója, amelyhez a minta tartozik.

`session_id`

* is required

* Type: `string` ([session_id](stored-telemetry-sample-properties-session_id.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session_id.md "stored-telemetry-sample.schema.json#/properties/session_id")

### session_id Type

`string` ([session_id](stored-telemetry-sample-properties-session_id.md))

## lap_id

Annak a körnek az azonosítója, amelyhez a minta tartozik.

`lap_id`

* is required

* Type: `string` ([lap_id](stored-telemetry-sample-properties-lap_id.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-lap_id.md "stored-telemetry-sample.schema.json#/properties/lap_id")

### lap_id Type

`string` ([lap_id](stored-telemetry-sample-properties-lap_id.md))

## lap_type

A kör típusa. Az out a kivezető kört, a timed az időmérés által követett kört jelöli.

`lap_type`

* is required

* Type: `string` ([lap_type](stored-telemetry-sample-properties-lap_type.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-lap_type.md "stored-telemetry-sample.schema.json#/properties/lap_type")

### lap_type Type

`string` ([lap_type](stored-telemetry-sample-properties-lap_type.md))
