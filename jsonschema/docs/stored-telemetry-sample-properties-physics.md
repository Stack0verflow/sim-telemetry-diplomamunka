# physics Schema

```txt
stored-telemetry-sample.schema.json#/properties/physics
```

Az autó fizikai állapota és a vezető beavatkozásai a mintavételkor.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## physics Type

`object` ([physics](stored-telemetry-sample-properties-physics.md))

# physics Properties

| Property                                      | Type      | Required | Nullable       | Defined by                                                                                                                                                                                         |
| :-------------------------------------------- | :-------- | :------- | :------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [throttle](#throttle)                         | `number`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-throttle.md "stored-telemetry-sample.schema.json#/properties/physics/properties/throttle")                         |
| [brake](#brake)                               | `number`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-brake.md "stored-telemetry-sample.schema.json#/properties/physics/properties/brake")                               |
| [fuel](#fuel)                                 | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-fuel.md "stored-telemetry-sample.schema.json#/properties/physics/properties/fuel")                                 |
| [gear](#gear)                                 | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-gear.md "stored-telemetry-sample.schema.json#/properties/physics/properties/gear")                                 |
| [rpm](#rpm)                                   | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-rpm.md "stored-telemetry-sample.schema.json#/properties/physics/properties/rpm")                                   |
| [steering_angle](#steering_angle)             | `number`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-steering_angle.md "stored-telemetry-sample.schema.json#/properties/physics/properties/steering_angle")             |
| [speed](#speed)                               | `number`  | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-speed.md "stored-telemetry-sample.schema.json#/properties/physics/properties/speed")                               |
| [tyre_temps](#tyre_temps)                     | `object`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps")                     |
| [tc_level](#tc_level)                         | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tc_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tc_level")                         |
| [tc_cut_level](#tc_cut_level)                 | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tc_cut_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tc_cut_level")                 |
| [engine_map](#engine_map)                     | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-engine_map.md "stored-telemetry-sample.schema.json#/properties/physics/properties/engine_map")                     |
| [abs_level](#abs_level)                       | `integer` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-abs_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/abs_level")                       |
| [heading](#heading)                           | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-heading.md "stored-telemetry-sample.schema.json#/properties/physics/properties/heading")                           |
| [pitch](#pitch)                               | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-pitch.md "stored-telemetry-sample.schema.json#/properties/physics/properties/pitch")                               |
| [roll](#roll)                                 | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-roll.md "stored-telemetry-sample.schema.json#/properties/physics/properties/roll")                                 |
| [is_pit_limiter_on](#is_pit_limiter_on)       | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_pit_limiter_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_pit_limiter_on")       |
| [air_temp](#air_temp)                         | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-air_temp.md "stored-telemetry-sample.schema.json#/properties/physics/properties/air_temp")                         |
| [road_temp](#road_temp)                       | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-road_temp.md "stored-telemetry-sample.schema.json#/properties/physics/properties/road_temp")                       |
| [brake_bias](#brake_bias)                     | `number`  | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-brake_bias.md "stored-telemetry-sample.schema.json#/properties/physics/properties/brake_bias")                     |
| [is_ignition_on](#is_ignition_on)             | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_ignition_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_ignition_on")             |
| [is_starter_engine_on](#is_starter_engine_on) | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_starter_engine_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_starter_engine_on") |
| [is_engine_running](#is_engine_running)       | `boolean` | Required | can be null    | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_engine_running.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_engine_running")       |

## throttle

A gázpedál pillanatnyi állása százalékban.

`throttle`

* is required

* Type: `number` ([throttle](stored-telemetry-sample-properties-physics-properties-throttle.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-throttle.md "stored-telemetry-sample.schema.json#/properties/physics/properties/throttle")

### throttle Type

`number` ([throttle](stored-telemetry-sample-properties-physics-properties-throttle.md))

## brake

A fékpedál pillanatnyi állása százalékban.

`brake`

* is required

* Type: `number` ([brake](stored-telemetry-sample-properties-physics-properties-brake.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-brake.md "stored-telemetry-sample.schema.json#/properties/physics/properties/brake")

### brake Type

`number` ([brake](stored-telemetry-sample-properties-physics-properties-brake.md))

## fuel

Az autóban lévő üzemanyag mennyisége. A mező értéke `null` is lehet.

`fuel`

* is required

* Type: `number` ([fuel](stored-telemetry-sample-properties-physics-properties-fuel.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-fuel.md "stored-telemetry-sample.schema.json#/properties/physics/properties/fuel")

### fuel Type

`number` ([fuel](stored-telemetry-sample-properties-physics-properties-fuel.md))

## gear

Az aktuális sebességfokozat. A mező értéke `null` is lehet.

`gear`

* is required

* Type: `integer` ([gear](stored-telemetry-sample-properties-physics-properties-gear.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-gear.md "stored-telemetry-sample.schema.json#/properties/physics/properties/gear")

### gear Type

`integer` ([gear](stored-telemetry-sample-properties-physics-properties-gear.md))

## rpm

A motor pillanatnyi fordulatszáma percenkénti fordulatban. A mező értéke `null` is lehet.

`rpm`

* is required

* Type: `integer` ([rpm](stored-telemetry-sample-properties-physics-properties-rpm.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-rpm.md "stored-telemetry-sample.schema.json#/properties/physics/properties/rpm")

### rpm Type

`integer` ([rpm](stored-telemetry-sample-properties-physics-properties-rpm.md))

## steering_angle

A kormány pillanatnyi elfordulása fokban.

`steering_angle`

* is required

* Type: `number` ([steering_angle](stored-telemetry-sample-properties-physics-properties-steering_angle.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-steering_angle.md "stored-telemetry-sample.schema.json#/properties/physics/properties/steering_angle")

### steering_angle Type

`number` ([steering_angle](stored-telemetry-sample-properties-physics-properties-steering_angle.md))

## speed

Az autó pillanatnyi sebessége kilométer per órában.

`speed`

* is required

* Type: `number` ([speed](stored-telemetry-sample-properties-physics-properties-speed.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-speed.md "stored-telemetry-sample.schema.json#/properties/physics/properties/speed")

### speed Type

`number` ([speed](stored-telemetry-sample-properties-physics-properties-speed.md))

## tyre_temps

A gumiabroncsok belső hőmérséklete kerékenként. A mező értéke `null` is lehet.

`tyre_temps`

* is required

* Type: `object` ([tyre_temps](stored-telemetry-sample-properties-physics-properties-tyre_temps.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps")

### tyre_temps Type

`object` ([tyre_temps](stored-telemetry-sample-properties-physics-properties-tyre_temps.md))

## tc_level

A kipörgésgátló beállított fokozata. A mező értéke `null` is lehet.

`tc_level`

* is required

* Type: `integer` ([tc_level](stored-telemetry-sample-properties-physics-properties-tc_level.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tc_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tc_level")

### tc_level Type

`integer` ([tc_level](stored-telemetry-sample-properties-physics-properties-tc_level.md))

## tc_cut_level

A kipörgésgátló teljesítménycsökkentésének beállított fokozata. A mező értéke `null` is lehet.

`tc_cut_level`

* is required

* Type: `integer` ([tc_cut_level](stored-telemetry-sample-properties-physics-properties-tc_cut_level.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tc_cut_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tc_cut_level")

### tc_cut_level Type

`integer` ([tc_cut_level](stored-telemetry-sample-properties-physics-properties-tc_cut_level.md))

## engine_map

A kiválasztott motormód azonosítója. A mező értéke `null` is lehet.

`engine_map`

* is required

* Type: `integer` ([engine_map](stored-telemetry-sample-properties-physics-properties-engine_map.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-engine_map.md "stored-telemetry-sample.schema.json#/properties/physics/properties/engine_map")

### engine_map Type

`integer` ([engine_map](stored-telemetry-sample-properties-physics-properties-engine_map.md))

## abs_level

A blokkolásgátló beállított fokozata. A mező értéke `null` is lehet.

`abs_level`

* is required

* Type: `integer` ([abs_level](stored-telemetry-sample-properties-physics-properties-abs_level.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-abs_level.md "stored-telemetry-sample.schema.json#/properties/physics/properties/abs_level")

### abs_level Type

`integer` ([abs_level](stored-telemetry-sample-properties-physics-properties-abs_level.md))

## heading

Az autó tájolása a függőleges tengely körül. A mező értéke `null` is lehet.

`heading`

* is required

* Type: `number` ([heading](stored-telemetry-sample-properties-physics-properties-heading.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-heading.md "stored-telemetry-sample.schema.json#/properties/physics/properties/heading")

### heading Type

`number` ([heading](stored-telemetry-sample-properties-physics-properties-heading.md))

## pitch

Az autó hosszirányú dőlése. A mező értéke `null` is lehet.

`pitch`

* is required

* Type: `number` ([pitch](stored-telemetry-sample-properties-physics-properties-pitch.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-pitch.md "stored-telemetry-sample.schema.json#/properties/physics/properties/pitch")

### pitch Type

`number` ([pitch](stored-telemetry-sample-properties-physics-properties-pitch.md))

## roll

Az autó oldalirányú dőlése. A mező értéke `null` is lehet.

`roll`

* is required

* Type: `number` ([roll](stored-telemetry-sample-properties-physics-properties-roll.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-roll.md "stored-telemetry-sample.schema.json#/properties/physics/properties/roll")

### roll Type

`number` ([roll](stored-telemetry-sample-properties-physics-properties-roll.md))

## is_pit_limiter_on

Jelzi, hogy aktív-e a boxutcai sebességkorlátozó. A mező értéke `null` is lehet.

`is_pit_limiter_on`

* is required

* Type: `boolean` ([is_pit_limiter_on](stored-telemetry-sample-properties-physics-properties-is_pit_limiter_on.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_pit_limiter_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_pit_limiter_on")

### is_pit_limiter_on Type

`boolean` ([is_pit_limiter_on](stored-telemetry-sample-properties-physics-properties-is_pit_limiter_on.md))

## air_temp

A környezeti levegő hőmérséklete. A mező értéke `null` is lehet.

`air_temp`

* is required

* Type: `number` ([air_temp](stored-telemetry-sample-properties-physics-properties-air_temp.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-air_temp.md "stored-telemetry-sample.schema.json#/properties/physics/properties/air_temp")

### air_temp Type

`number` ([air_temp](stored-telemetry-sample-properties-physics-properties-air_temp.md))

## road_temp

A pályafelület hőmérséklete. A mező értéke `null` is lehet.

`road_temp`

* is required

* Type: `number` ([road_temp](stored-telemetry-sample-properties-physics-properties-road_temp.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-road_temp.md "stored-telemetry-sample.schema.json#/properties/physics/properties/road_temp")

### road_temp Type

`number` ([road_temp](stored-telemetry-sample-properties-physics-properties-road_temp.md))

## brake_bias

Az első tengelyre jutó fékerő aránya a szimulátor által megadott formában. A mező értéke `null` is lehet.

`brake_bias`

* is required

* Type: `number` ([brake_bias](stored-telemetry-sample-properties-physics-properties-brake_bias.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-brake_bias.md "stored-telemetry-sample.schema.json#/properties/physics/properties/brake_bias")

### brake_bias Type

`number` ([brake_bias](stored-telemetry-sample-properties-physics-properties-brake_bias.md))

## is_ignition_on

Jelzi, hogy be van-e kapcsolva a gyújtás. A mező értéke `null` is lehet.

`is_ignition_on`

* is required

* Type: `boolean` ([is_ignition_on](stored-telemetry-sample-properties-physics-properties-is_ignition_on.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_ignition_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_ignition_on")

### is_ignition_on Type

`boolean` ([is_ignition_on](stored-telemetry-sample-properties-physics-properties-is_ignition_on.md))

## is_starter_engine_on

Jelzi, hogy működik-e az indítómotor. A mező értéke `null` is lehet.

`is_starter_engine_on`

* is required

* Type: `boolean` ([is_starter_engine_on](stored-telemetry-sample-properties-physics-properties-is_starter_engine_on.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_starter_engine_on.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_starter_engine_on")

### is_starter_engine_on Type

`boolean` ([is_starter_engine_on](stored-telemetry-sample-properties-physics-properties-is_starter_engine_on.md))

## is_engine_running

Jelzi, hogy jár-e a motor. A mező értéke `null` is lehet.

`is_engine_running`

* is required

* Type: `boolean` ([is_engine_running](stored-telemetry-sample-properties-physics-properties-is_engine_running.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-is_engine_running.md "stored-telemetry-sample.schema.json#/properties/physics/properties/is_engine_running")

### is_engine_running Type

`boolean` ([is_engine_running](stored-telemetry-sample-properties-physics-properties-is_engine_running.md))
