# static_info Schema

```txt
stored-telemetry-sample.schema.json#/properties/static_info
```

Az autó minták között állandó jellemzői.

| Abstract            | Extensible | Status         | Identifiable | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :----------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | No           | Forbidden         | Forbidden             | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## static_info Type

`object` ([static_info](stored-telemetry-sample-properties-static_info.md))

# static_info Properties

| Property              | Type      | Required | Nullable    | Defined by                                                                                                                                                                         |
| :-------------------- | :-------- | :------- | :---------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [max_rpm](#max_rpm)   | `integer` | Required | can be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info-properties-max_rpm.md "stored-telemetry-sample.schema.json#/properties/static_info/properties/max_rpm")   |
| [max_fuel](#max_fuel) | `number`  | Required | can be null | [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info-properties-max_fuel.md "stored-telemetry-sample.schema.json#/properties/static_info/properties/max_fuel") |

## max_rpm

A motor maximális fordulatszáma percenkénti fordulatban. A mező értéke `null` is lehet.

`max_rpm`

* is required

* Type: `integer` ([max_rpm](stored-telemetry-sample-properties-static_info-properties-max_rpm.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info-properties-max_rpm.md "stored-telemetry-sample.schema.json#/properties/static_info/properties/max_rpm")

### max_rpm Type

`integer` ([max_rpm](stored-telemetry-sample-properties-static_info-properties-max_rpm.md))

## max_fuel

Az üzemanyagtartály maximális kapacitása. A mező értéke `null` is lehet.

`max_fuel`

* is required

* Type: `number` ([max_fuel](stored-telemetry-sample-properties-static_info-properties-max_fuel.md))

* can be null

* defined in: [Mentett telemetriaminta](stored-telemetry-sample-properties-static_info-properties-max_fuel.md "stored-telemetry-sample.schema.json#/properties/static_info/properties/max_fuel")

### max_fuel Type

`number` ([max_fuel](stored-telemetry-sample-properties-static_info-properties-max_fuel.md))
