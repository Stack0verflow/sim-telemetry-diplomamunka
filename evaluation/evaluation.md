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
  --output evaluation/runs \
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
  --output evaluation/runs
```

Run the command for all models (after setting the model paths):

```bash
pnpm cargo run --release --manifest-path src-tauri/Cargo.toml \
  --features thesis-eval --bin model-eval -- \
  --models qwen3.5-2b-q4-k-m,qwen3.5-4b-q4-k-m,qwen3.5-9b-q4-k-m \
  --cases evaluation/cases/final-v1.json \
  --output evaluation/runs
```

The runner verifies the pinned filename and full SHA-256 before inference. `--attempts` defaults to one and accepts 1 through 10. The deterministic seed is derived from `case_id + attempt`, so a case uses the same seed for every selected model. Production greedy sampling remains greedy; stochastic requests receive the derived seed.

For inference runs, `--output` identifies the run root rather than one specific run. The evaluator creates an immutable UTC timestamp-and-commit directory such as:

```text
evaluation/runs/20261118T143000Z-4a5e5b1ee290/
  manifest.json
  raw-results.jsonl
  charts/
```

`manifest.json` records the full Git commit and dirty-worktree state, input checksums, UTC timestamps, host hardware, actual compute backend and device, production runtime and sampling settings, model provenance, prompt versions, all requested seeds and execution counts. It starts with `running`, becomes `completed` after all records are flushed, and becomes `failed` if the evaluator terminates with a handled error. A process interruption can leave it as `running`, making an incomplete run distinguishable from a completed one.

The manifest also reserves the standard names for `automatic-scores.csv`, `blinded-outputs.csv`, `blind-map.json`, `human-ratings.csv`, `summary.csv` and `report.md`.

## Scoring

Every completed inference run produces the scoring artifacts automatically:

- `automatic-scores.csv` contains per-output routing, dataset, query-plan, schema, failure, truncation, timing, throughput and sampled process-memory values.
- `summary.csv` aggregates those values by model, category and whole run. Latency uses the median and nearest-rank p95, throughput is the median, and cold-load time is reported from cold requests.
- `blinded-outputs.csv` contains the randomized natural-language outputs, case input, synthetic grounding fixture, rubric and opaque IDs, but no model identity.
- `human-ratings.csv` is the rating sheet. `blind-map.json` is the private mapping and must remain hidden until primary scoring is complete.

Required-fact coverage and forbidden-claim matches are deterministic lexical proxies (`normalized_significant_token_presence_v1`), not semantic judgments. Use the blinded human rating for correctness and completeness:

- `1`: wrong, unsupported, hallucinated or unusable
- `2`: partially correct but materially incomplete or inaccurate
- `3`: correct, grounded, relevant and sufficiently complete

Fill every `rater_1_score` in `human-ratings.csv`. A second rater may score every output or a representative subset of at least 25%; leave all `rater_2_score` cells blank when there is no second rater. Do not open `blind-map.json` while rating.

After scoring is complete, validate and unblind the ratings with:

```bash
pnpm cargo run --release --manifest-path src-tauri/Cargo.toml \
  --features thesis-eval --bin model-eval -- \
  --finalize-ratings evaluation/runs/RUN_DIRECTORY
```

Finalization refuses incomplete or invalid primary ratings before reading the blind map. It writes `human-scores.csv`, appends human-score aggregates to `summary.csv`, and calculates quadratic-weighted Cohen's kappa when secondary ratings are present.

## Reporting

Generate the thesis report only after rating finalization succeeds:

```bash
pnpm cargo run --release --manifest-path src-tauri/Cargo.toml \
  --features thesis-eval --bin model-eval -- \
  --generate-report evaluation/runs/RUN_DIRECTORY
```

The command requires one finalized run containing exactly three models. It creates:

- `report.md` with model, environment, human-score, automatic-score and performance tables
- `statistics.json` with the reproducible paired ordinal analysis
- `charts/quality-vs-speed.svg`
- `charts/quality-vs-model-size.svg`
- `charts/human-score-by-category.svg`

The report includes 1/2/3 score distributions, median human scores, category-level results, automatic accuracy and schema validity, median and p95 generation latency, median throughput, cold model-load time and peak sampled process memory. The primary three-model comparison uses the Friedman test with Kendall's W and a deterministic bootstrap confidence interval. Only when the Friedman test is significant, it runs paired Wilcoxon signed-rank comparisons with Holm correction, rank-biserial effect sizes and deterministic bootstrap confidence intervals.

Report artifacts are immutable: generation refuses to overwrite any existing report, statistics or chart file. The manifest records their SHA-256 checksums and changes its derived-artifact status to `report_complete`.
