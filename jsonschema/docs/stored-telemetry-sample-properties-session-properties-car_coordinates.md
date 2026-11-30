# car_coordinates Schema

```txt
stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates
```

Az autó háromdimenziós helye a szimulátor koordináta-rendszerében. A mező értéke `null` is lehet.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## car_coordinates Type

`object` ([car_coordinates](stored-telemetry-sample-properties-session-properties-car_coordinates.md))

# car_coordinates Properties

| Property | Type     | Required | Nullable       | Defined by                                                                                                                                                                                                         |
| :------- | :------- | :------- | :------------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [x](#x)  | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-x.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/x") |
| [y](#y)  | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-y.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/y") |
| [z](#z)  | `number` | Required | cannot be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-z.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/z") |

## x

Az x tengely menti koordináta.

`x`

* is required

* Type: `number` ([x](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-x.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-x.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/x")

### x Type

`number` ([x](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-x.md))

## y

Az y tengely menti koordináta.

`y`

* is required

* Type: `number` ([y](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-y.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-y.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/y")

### y Type

`number` ([y](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-y.md))

## z

A z tengely menti koordináta.

`z`

* is required

* Type: `number` ([z](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-z.md))

* cannot be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-z.md "stored-telemetry-sample.schema.json#/properties/session/properties/car_coordinates/properties/z")

### z Type

`number` ([z](stored-telemetry-sample-properties-session-properties-car_coordinates-properties-z.md))
