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

## Evaluation CLI

The `model-eval` binary is available only with the `thesis-eval` Cargo feature. It validates the frozen inputs, builds requests through the production prompt contracts, runs the production local-AI runtime and writes one self-contained JSON record per model, case and attempt.

Validate all 100 requests without loading a model:

```bash
pnpm cargo run --manifest-path src-tauri/Cargo.toml --features thesis-eval --bin model-eval -- \
  --models qwen3.5-2b-q4-k-m,qwen3.5-4b-q4-k-m,qwen3.5-9b-q4-k-m \
  --cases evaluation/cases/final-v1.json \
  --output evaluation/runs/dry-run \
  --dry-run
```

For an inference run, provide each pinned GGUF either with a repeatable `--model-path MODEL_ID=PATH` argument or with these environment variables:

- `SIM_TELEMETRY_MODEL_2B_PATH`
- `SIM_TELEMETRY_MODEL_4B_PATH`
- `SIM_TELEMETRY_MODEL_9B_PATH`

Git Bash example:

```bash
export SIM_TELEMETRY_MODEL_2B_PATH='/h/Qwen/ai/models/qwen3.5-2b-q4-k-m/Qwen3.5-2B-Q4_K_M.gguf'

pnpm cargo run --release --manifest-path src-tauri/Cargo.toml \
  --features thesis-eval --bin model-eval -- \
  --models qwen3.5-2b-q4-k-m \
  --cases evaluation/cases/final-v1.json \
  --output evaluation/runs/2b-initial
```

The runner verifies the pinned filename and full SHA-256 before inference. `--attempts` defaults to one and accepts 1 through 10. The deterministic seed is derived from `case_id + attempt`, so a case uses the same seed for every selected model. Production greedy sampling remains greedy; stochastic requests receive the derived seed. The output file is `raw-results.jsonl`, and an existing file is never overwritten.
