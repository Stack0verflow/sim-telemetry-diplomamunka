# tyre_temps Schema

```txt
stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps
```

A gumiabroncsok belső hőmérséklete kerékenként. A mező értéke `null` is lehet.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## tyre_temps Type

`object` ([tyre_temps](stored-telemetry-sample-properties-physics-properties-tyre_temps.md))

# tyre_temps Properties

| Property                    | Type     | Required | Nullable       | Defined by                                                                                                                                                                                                                   |
| :-------------------------- | :------- | :------- | :------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [front_left](#front_left)   | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_left.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/front_left")   |
| [front_right](#front_right) | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_right.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/front_right") |
| [rear_left](#rear_left)     | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_left.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/rear_left")     |
| [rear_right](#rear_right)   | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_right.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/rear_right")   |

## front_left

A bal első gumiabroncs hőmérséklete Celsius-fokban.

`front_left`

* is required

* Type: `number` ([front_left](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_left.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_left.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/front_left")

### front_left Type

`number` ([front_left](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_left.md))

## front_right

A jobb első gumiabroncs hőmérséklete Celsius-fokban.

`front_right`

* is required

* Type: `number` ([front_right](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_right.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_right.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/front_right")

### front_right Type

`number` ([front_right](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-front_right.md))

## rear_left

A bal hátsó gumiabroncs hőmérséklete Celsius-fokban.

`rear_left`

* is required

* Type: `number` ([rear_left](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_left.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_left.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/rear_left")

### rear_left Type

`number` ([rear_left](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_left.md))

## rear_right

A jobb hátsó gumiabroncs hőmérséklete Celsius-fokban.

`rear_right`

* is required

* Type: `number` ([rear_right](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_right.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_right.md "stored-telemetry-sample.schema.json#/properties/physics/properties/tyre_temps/properties/rear_right")

### rear_right Type

`number` ([rear_right](stored-telemetry-sample-properties-physics-properties-tyre_temps-properties-rear_right.md))
