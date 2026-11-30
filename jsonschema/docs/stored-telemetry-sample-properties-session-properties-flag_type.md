# flag_type Schema

```txt
stored-telemetry-sample.schema.json#/properties/session/properties/flag_type
```

A mintavételkor érvényes zászlójelzés. A mező értéke `null` is lehet.

| Abstract            | Extensible | Status         | Identifiable            | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :---------------------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | Unknown identifiability | Forbidden         | Allowed               | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## flag_type Type

`string` ([flag_type](stored-telemetry-sample-properties-session-properties-flag_type.md))

## flag_type Constraints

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
