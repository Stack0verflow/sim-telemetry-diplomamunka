# Thesis evaluation data

This directory separates held-out thesis inputs from development and regression data.

## Data sets

- `src-tauri/src/ai_chat_eval_cases.json` remains the 50-case prompt-development and regression collection. It is not a held-out thesis result set.
- `cases/final-v1.json` is the frozen 100-case thesis set.
- `fixtures/synthetic-v1.json` contains the frozen synthetic data referenced by the final cases. It contains no user data.

The final set contains:

| Category | Cases |
| --- | ---: |
| Tool routing | 20 |
| Query planning and retrieval | 20 |
| Grounded telemetry chat | 25 |
| Session analysis and coaching | 20 |
| Training-plan personalization | 15 |

The set covers straightforward, ambiguous, missing-data, multi-turn and difficult inputs. Case IDs and fixture IDs are stable within version 1.

## Freeze policy

Do not use `final-v1.json` or outputs generated from it to tune prompts, schemas, retrieval behavior or scoring rules. After any final-model output has been inspected, a change to a case, fixture, prompt contract or scorer requires a new case-set version and a complete rerun for every model.

## Validation

The Rust test `evaluation::final_thesis_case_set_has_the_frozen_schema_distribution_and_fixtures` validates:

- JSON schemas and frozen metadata
- exactly 100 unique versioned case IDs
- the required category distribution
- all five difficulty classes
- unique, non-empty expectations
- complete fixture references with no unused fixtures
- routing and query-planning expectations required for later automatic scoring

Run it with:

```bash
pnpm cargo test --manifest-path src-tauri/Cargo.toml evaluation::
```
