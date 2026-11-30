# session Schema

```txt
stored-telemetry-sample.schema.json#/properties/session
```

A szimulátor, az autó pályán elfoglalt helye és a környezet pillanatnyi állapota.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## session Type

`object` ([session](stored-telemetry-sample-properties-session.md))

# session Properties

| Property                                                | Type      | Required | Nullable       | Defined by                                                                                                                                                                                                   |
| :------------------------------------------------------ | :-------- | :------- | :------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [game_status](#game_status)                             | `string`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-game_status.md "stored-telemetry-sample.schema.json#/properties/session/properties/game_status")                             |
| [is_pitting](#is_pitting)                               | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-is_pitting.md "stored-telemetry-sample.schema.json#/properties/session/properties/is_pitting")                               |
| [is_in_pit_lane](#is_in_pit_lane)                       | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-is_in_pit_lane.md "stored-telemetry-sample.schema.json#/properties/session/properties/is_in_pit_lane")                       |
| [current_sector](#current_sector)                       | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-current_sector.md "stored-telemetry-sample.schema.json#/properties/session/properties/current_sector")                       |
| [tyre_compound](#tyre_compound)                         | `string`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-tyre_compound.md "stored-telemetry-sample.schema.json#/properties/session/properties/tyre_compound")                         |
| [normalized_track_position](#normalized_track_position) | `number`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-normalized_track_position.md "stored-telemetry-sample.schema.json#/properties/session/properties/normalized_track_position") |
| [active_cars](#active_cars)                             | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-active_cars.md "stored-telemetry-sample.schema.json#/properties/session/properties/active_cars")                             |
| [position](#position)                                   | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-position.md "stored-telemetry-sample.schema.json#/properties/session/properties/position")                                   |
| [car_coordinates](#car_coordinates)                     | `object`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates")                     |
| [flag_type](#flag_type)                                 | `string`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-flag_type.md "stored-telemetry-sample.schema.json#/properties/session/properties/flag_type")                                 |
| [wind_speed](#wind_speed)                               | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-wind_speed.md "stored-telemetry-sample.schema.json#/properties/session/properties/wind_speed")                               |
| [wind_direction](#wind_direction)                       | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-wind_direction.md "stored-telemetry-sample.schema.json#/properties/session/properties/wind_direction")                       |
| [fuel_estimated_laps](#fuel_estimated_laps)             | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-fuel_estimated_laps.md "stored-telemetry-sample.schema.json#/properties/session/properties/fuel_estimated_laps")             |
| [track_grip](#track_grip)                               | `string`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-track_grip.md "stored-telemetry-sample.schema.json#/properties/session/properties/track_grip")                               |
| [rain_intensity](#rain_intensity)                       | `string`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-rain_intensity.md "stored-telemetry-sample.schema.json#/properties/session/properties/rain_intensity")                       |

## game_status

A szimulátor működési állapota.

`game_status`

* is required

* Type: `string` ([game_status](stored-telemetry-sample-properties-session-properties-game_status.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-game_status.md "stored-telemetry-sample.schema.json#/properties/session/properties/game_status")

### game_status Type

`string` ([game_status](stored-telemetry-sample-properties-session-properties-game_status.md))

### game_status Constraints

**enum**: the value of this property must be equal to one of the following values:

| Value       | Explanation |    |    |
| :---------- | :---------- | :- | :- |
| `"Off"`     |             |
| `"Replay"`  |             |
| `"Live"`    |             |
| `"Pause"`   |             |
| `"Unknown"` |             |

## is_pitting

Jelzi, hogy az autó a boxban van-e. A mező értéke `null` is lehet.

`is_pitting`

* is required

* Type: `boolean` ([is_pitting](stored-telemetry-sample-properties-session-properties-is_pitting.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-is_pitting.md "stored-telemetry-sample.schema.json#/properties/session/properties/is_pitting")

### is_pitting Type

`boolean` ([is_pitting](stored-telemetry-sample-properties-session-properties-is_pitting.md))

## is_in_pit_lane

Jelzi, hogy az autó a boxutcában van-e. A mező értéke `null` is lehet.

`is_in_pit_lane`

* is required

* Type: `boolean` ([is_in_pit_lane](stored-telemetry-sample-properties-session-properties-is_in_pit_lane.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-is_in_pit_lane.md "stored-telemetry-sample.schema.json#/properties/session/properties/is_in_pit_lane")

### is_in_pit_lane Type

`boolean` ([is_in_pit_lane](stored-telemetry-sample-properties-session-properties-is_in_pit_lane.md))

## current_sector

Az aktuális pályaszektor indexe (0-2). A mező értéke `null` is lehet.

`current_sector`

* is required

* Type: `integer` ([current_sector](stored-telemetry-sample-properties-session-properties-current_sector.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-current_sector.md "stored-telemetry-sample.schema.json#/properties/session/properties/current_sector")

### current_sector Type

`integer` ([current_sector](stored-telemetry-sample-properties-session-properties-current_sector.md))

## tyre_compound

A gumiabroncs-keverék szimulátorból származó megnevezése. A mező értéke `null` is lehet.

`tyre_compound`

* is required

* Type: `string` ([tyre_compound](stored-telemetry-sample-properties-session-properties-tyre_compound.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-tyre_compound.md "stored-telemetry-sample.schema.json#/properties/session/properties/tyre_compound")

### tyre_compound Type

`string` ([tyre_compound](stored-telemetry-sample-properties-session-properties-tyre_compound.md))

## normalized_track_position

Az autó helye a kör mentén, a pályahosszhoz viszonyítva (0-1).

`normalized_track_position`

* is required

* Type: `number` ([normalized_track_position](stored-telemetry-sample-properties-session-properties-normalized_track_position.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-normalized_track_position.md "stored-telemetry-sample.schema.json#/properties/session/properties/normalized_track_position")

### normalized_track_position Type

`number` ([normalized_track_position](stored-telemetry-sample-properties-session-properties-normalized_track_position.md))

## active_cars

A menetben részt vevő aktív autók száma. A mező értéke `null` is lehet.

`active_cars`

* is required

* Type: `integer` ([active_cars](stored-telemetry-sample-properties-session-properties-active_cars.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-active_cars.md "stored-telemetry-sample.schema.json#/properties/session/properties/active_cars")

### active_cars Type

`integer` ([active_cars](stored-telemetry-sample-properties-session-properties-active_cars.md))

## position

A versenyző aktuális helyezése. A mező értéke `null` is lehet.

`position`

* is required

* Type: `integer` ([position](stored-telemetry-sample-properties-session-properties-position.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-position.md "stored-telemetry-sample.schema.json#/properties/session/properties/position")

### position Type

`integer` ([position](stored-telemetry-sample-properties-session-properties-position.md))

## car_coordinates

Az autó háromdimenziós helye a szimulátor koordináta-rendszerében. A mező értéke `null` is lehet.

`car_coordinates`

* is required

* Type: `object` ([car_coordinates](stored-telemetry-sample-properties-session-properties-car_coordinates.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates")

### car_coordinates Type

`object` ([car_coordinates](stored-telemetry-sample-properties-session-properties-car_coordinates.md))

## flag_type

A mintavételkor érvényes zászlójelzés. A mező értéke `null` is lehet.

`flag_type`

* is required

* Type: `string` ([flag_type](stored-telemetry-sample-properties-session-properties-flag_type.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-flag_type.md "stored-telemetry-sample.schema.json#/properties/session/properties/flag_type")

### flag_type Type

`string` ([flag_type](stored-telemetry-sample-properties-session-properties-flag_type.md))

### flag_type Constraints

**enum**: the value of this property must be equal to one of the following values:

| Value              | Explanation |    |    |
| :----------------- | :---------- | :- | :- |
| `"No Flag"`        |             |
| `"Blue Flag"`      |             |
| `"Yellow Flag"`    |             |
| `"Black Flag"`     |             |
| `"White Flag"`     |             |
| `"Checkered Flag"` |             |
| `"Penalty Flag"`   |             |
| `"Green Flag"`     |             |
| `"Orange Flag"`    |             |
| `"Unknown"`        |             |
| `null`             |             |

## wind_speed

A szél sebessége m/s-ban. A mező értéke `null` is lehet.

`wind_speed`

* is required

* Type: `number` ([wind_speed](stored-telemetry-sample-properties-session-properties-wind_speed.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-wind_speed.md "stored-telemetry-sample.schema.json#/properties/session/properties/wind_speed")

### wind_speed Type

`number` ([wind_speed](stored-telemetry-sample-properties-session-properties-wind_speed.md))

## wind_direction

A szél iránya fokban a szimulátor koordináta-rendszerében. A mező értéke `null` is lehet.

`wind_direction`

* is required

* Type: `number` ([wind_direction](stored-telemetry-sample-properties-session-properties-wind_direction.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-wind_direction.md "stored-telemetry-sample.schema.json#/properties/session/properties/wind_direction")

### wind_direction Type

`number` ([wind_direction](stored-telemetry-sample-properties-session-properties-wind_direction.md))

## fuel_estimated_laps

A rendelkezésre álló üzemanyaggal teljesíthető körök becsült száma. A mező értéke `null` is lehet.

`fuel_estimated_laps`

* is required

* Type: `number` ([fuel_estimated_laps](stored-telemetry-sample-properties-session-properties-fuel_estimated_laps.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-fuel_estimated_laps.md "stored-telemetry-sample.schema.json#/properties/session/properties/fuel_estimated_laps")

### fuel_estimated_laps Type

`number` ([fuel_estimated_laps](stored-telemetry-sample-properties-session-properties-fuel_estimated_laps.md))

## track_grip

A pálya tapadási állapotának megnevezése. A mező értéke `null` is lehet.

`track_grip`

* is required

* Type: `string` ([track_grip](stored-telemetry-sample-properties-session-properties-track_grip.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-track_grip.md "stored-telemetry-sample.schema.json#/properties/session/properties/track_grip")

### track_grip Type

`string` ([track_grip](stored-telemetry-sample-properties-session-properties-track_grip.md))

## rain_intensity

Az eső intenzitásának szimulátorból származó kategóriája. A mező értéke `null` is lehet.

`rain_intensity`

* is required

* Type: `string` ([rain_intensity](stored-telemetry-sample-properties-session-properties-rain_intensity.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-rain_intensity.md "stored-telemetry-sample.schema.json#/properties/session/properties/rain_intensity")

### rain_intensity Type

`string` ([rain_intensity](stored-telemetry-sample-properties-session-properties-rain_intensity.md))
