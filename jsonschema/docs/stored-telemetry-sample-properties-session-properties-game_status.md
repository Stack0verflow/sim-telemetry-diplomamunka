# game_status Schema

```txt
stored-telemetry-sample.schema.json#/properties/session/properties/game_status
```

A szimulátor működési állapota.

| Abstract            | Extensible | Status         | Identifiable            | Custom Properties | Additional Properties | Access Restrictions | Defined In                                                                                                     |
| :------------------ | :--------- | :------------- | :---------------------- | :---------------- | :-------------------- | :------------------ | :------------------------------------------------------------------------------------------------------------- |
| Can be instantiated | No         | Unknown status | Unknown identifiability | Forbidden         | Allowed               | none                | [stored-telemetry-sample.schema.json\*](../schemas/stored-telemetry-sample.schema.json "open original schema") |

## game_status Type

`string` ([game_status](stored-telemetry-sample-properties-session-properties-game_status.md))

## game_status Constraints

**enum**: the value of this property must be equal to one of the following values:

| Value       | Explanation |    |    |
| :---------- | :---------- | :- | :- |
| `"Off"`     |             |
| `"Replay"`  |             |
| `"Live"`    |             |
| `"Pause"`   |             |
| `"Unknown"` |             |
