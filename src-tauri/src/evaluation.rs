#[cfg(test)]
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(feature = "thesis-eval")]
mod artifacts;
#[cfg(feature = "thesis-eval")]
mod report;
#[cfg(feature = "thesis-eval")]
mod runner;
#[cfg(feature = "thesis-eval")]
mod scoring;
#[cfg(feature = "thesis-eval")]
pub use runner::run_cli;

#[cfg(test)]
const FINAL_CASE_SET: &str = include_str!("../../evaluation/cases/final-v1.json");
#[cfg(test)]
const FROZEN_FIXTURE_SET: &str = include_str!("../../evaluation/fixtures/synthetic-v1.json");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationCaseSet {
    schema_version: u32,
    case_set_id: String,
    fixture_set_id: String,
    status: String,
    created_at: String,
    cases: Vec<EvaluationCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationCase {
    id: String,
    version: u32,
    category: EvaluationCategory,
    difficulty: EvaluationDifficulty,
    fixture_id: String,
    input: Value,
    expected: EvaluationExpectation,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum EvaluationCategory {
    ToolRouting,
    QueryPlanningRetrieval,
    GroundedChat,
    SessionAnalysisCoaching,
    TrainingPlanPersonalization,
}

impl EvaluationCategory {
    #[cfg(test)]
    fn id_prefix(self) -> &'static str {
        match self {
            Self::ToolRouting => "routing-",
            Self::QueryPlanningRetrieval => "query-",
            Self::GroundedChat => "grounded-",
            Self::SessionAnalysisCoaching => "analysis-",
            Self::TrainingPlanPersonalization => "training-",
        }
    }

    #[cfg(feature = "thesis-eval")]
    fn as_str(self) -> &'static str {
        match self {
            Self::ToolRouting => "tool_routing",
            Self::QueryPlanningRetrieval => "query_planning_retrieval",
            Self::GroundedChat => "grounded_chat",
            Self::SessionAnalysisCoaching => "session_analysis_coaching",
            Self::TrainingPlanPersonalization => "training_plan_personalization",
        }
    }
}

/**
 * Represents the difficulty level of an evaluation case.
 *
 * # Variants
 * - `Straightforward`: The case is clear and unambiguous.
 * - `Ambiguous`: The case has some ambiguity or uncertainty.
 * - `MissingData`: The case lacks sufficient data for a definitive evaluation.
 * - `MultiTurn`: The case involves multiple turns or steps.
 * - `Difficult`: The case is challenging and may require advanced reasoning.
 */
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "snake_case")]
enum EvaluationDifficulty {
    Straightforward,
    Ambiguous,
    MissingData,
    MultiTurn,
    Difficult,
}

#[cfg(feature = "thesis-eval")]
impl EvaluationDifficulty {
    fn as_str(self) -> &'static str {
        match self {
            Self::Straightforward => "straightforward",
            Self::Ambiguous => "ambiguous",
            Self::MissingData => "missing_data",
            Self::MultiTurn => "multi_turn",
            Self::Difficult => "difficult",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct EvaluationExpectation {
    required_facts: Vec<String>,
    forbidden_claims: Vec<String>,
    expected_action: Option<String>,
    expected_dataset: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationFixtureSet {
    schema_version: u32,
    fixture_set_id: String,
    status: String,
    created_at: String,
    fixtures: Vec<EvaluationFixture>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EvaluationFixture {
    id: String,
    kind: String,
    data: Value,
}

/** The list of supported actions for evaluation cases. */
#[cfg(test)]
const ACTIONS: [&str; 5] = [
    "respond",
    "query_user_data",
    "summarize_lap_telemetry",
    "summarize_session_telemetry",
    "compare_lap_telemetry",
];

/** The list of supported datasets (tables or collections) for evaluation cases. */
#[cfg(test)]
const DATASETS: [&str; 14] = [
    "sessions",
    "laps",
    "analysis_metrics",
    "analysis_feedback",
    "setups",
    "setup_values",
    "training_plans",
    "training_weeks",
    "workouts",
    "daily_challenges",
    "preferences",
    "games",
    "track_layouts",
    "cars",
];

/** Assert that the given slice of strings contains non-empty and unique values. */
#[cfg(test)]
fn assert_non_empty_unique_strings(values: &[String], context: &str) {
    let mut unique = HashSet::new();
    for value in values {
        assert!(
            !value.trim().is_empty(),
            "{context} contains an empty value"
        );
        assert!(
            unique.insert(value),
            "{context} contains duplicate value {value}"
        );
    }
}

/**
 * Assert that the given evaluation case has valid actions and datasets,
 * and they conform to the expected category constraints.
 */
#[cfg(test)]
fn assert_supported_expectation(case: &EvaluationCase) {
    if let Some(action) = case.expected.expected_action.as_deref() {
        assert!(
            ACTIONS.contains(&action),
            "{} has unsupported action {action}",
            case.id
        );
    }
    if let Some(dataset) = case.expected.expected_dataset.as_deref() {
        assert!(
            DATASETS.contains(&dataset),
            "{} has unsupported dataset {dataset}",
            case.id
        );
    }

    match case.category {
        EvaluationCategory::ToolRouting => {
            let action = case.expected.expected_action.as_deref().unwrap();
            assert_eq!(
                case.expected.expected_dataset.is_some(),
                action == "query_user_data",
                "{} has an action/dataset mismatch",
                case.id
            );
        }
        EvaluationCategory::QueryPlanningRetrieval => {
            assert_eq!(
                case.expected.expected_action.as_deref(),
                Some("query_user_data")
            );
            assert!(case.expected.expected_dataset.is_some());
        }
        EvaluationCategory::GroundedChat
        | EvaluationCategory::SessionAnalysisCoaching
        | EvaluationCategory::TrainingPlanPersonalization => {
            assert!(case.expected.expected_action.is_none());
            assert!(case.expected.expected_dataset.is_none());
        }
    }
}

#[test]
fn final_thesis_case_set_has_the_frozen_schema_distribution_and_fixtures() {
    let case_set: EvaluationCaseSet = serde_json::from_str(FINAL_CASE_SET).unwrap();
    let fixture_set: EvaluationFixtureSet = serde_json::from_str(FROZEN_FIXTURE_SET).unwrap();

    assert_eq!(case_set.schema_version, 1);
    assert_eq!(case_set.case_set_id, "final-v1");
    assert_eq!(case_set.fixture_set_id, "synthetic-v1");
    assert_eq!(case_set.status, "frozen");
    assert_eq!(case_set.created_at, "2026-11-17");
    assert_eq!(fixture_set.schema_version, 1);
    assert_eq!(fixture_set.fixture_set_id, case_set.fixture_set_id);
    assert_eq!(fixture_set.status, "frozen");
    assert_eq!(fixture_set.created_at, case_set.created_at);

    let mut fixture_ids = HashSet::new();
    for fixture in &fixture_set.fixtures {
        assert!(!fixture.id.trim().is_empty());
        assert!(
            fixture_ids.insert(fixture.id.as_str()),
            "duplicate fixture {}",
            fixture.id
        );
        assert!(!fixture.kind.trim().is_empty());
        assert!(fixture
            .data
            .as_object()
            .is_some_and(|data| !data.is_empty()));
    }

    assert_eq!(case_set.cases.len(), 100);
    let mut case_ids = HashSet::new();
    let mut category_counts = HashMap::new();
    let mut difficulties = HashSet::new();
    let mut referenced_fixtures = HashSet::new();

    for case in &case_set.cases {
        assert!(
            case_ids.insert(case.id.as_str()),
            "duplicate case {}",
            case.id
        );
        assert!(case.id.starts_with(case.category.id_prefix()));
        assert_eq!(case.version, 1, "{} has an unsupported version", case.id);
        assert!(
            fixture_ids.contains(case.fixture_id.as_str()),
            "{} has unknown fixture {}",
            case.id,
            case.fixture_id
        );
        assert!(case
            .input
            .as_object()
            .is_some_and(|input| !input.is_empty()));
        assert_non_empty_unique_strings(
            &case.expected.required_facts,
            &format!("{} required_facts", case.id),
        );
        assert_non_empty_unique_strings(
            &case.expected.forbidden_claims,
            &format!("{} forbidden_claims", case.id),
        );
        if let Some(action) = &case.expected.expected_action {
            assert!(!action.trim().is_empty());
        }
        if let Some(dataset) = &case.expected.expected_dataset {
            assert!(!dataset.trim().is_empty());
        }
        assert_supported_expectation(case);

        *category_counts.entry(case.category).or_insert(0_usize) += 1;
        difficulties.insert(case.difficulty);
        referenced_fixtures.insert(case.fixture_id.as_str());
    }

    assert_eq!(category_counts[&EvaluationCategory::ToolRouting], 20);
    assert_eq!(
        category_counts[&EvaluationCategory::QueryPlanningRetrieval],
        20
    );
    assert_eq!(category_counts[&EvaluationCategory::GroundedChat], 25);
    assert_eq!(
        category_counts[&EvaluationCategory::SessionAnalysisCoaching],
        20
    );
    assert_eq!(
        category_counts[&EvaluationCategory::TrainingPlanPersonalization],
        15
    );
    assert_eq!(difficulties.len(), 5);
    assert_eq!(referenced_fixtures, fixture_ids);

    for (prefix, count) in [
        ("routing", 20),
        ("query", 20),
        ("grounded", 25),
        ("analysis", 20),
        ("training", 15),
    ] {
        for number in 1..=count {
            let expected_id = format!("{prefix}-{number:03}");
            assert!(
                case_ids.contains(expected_id.as_str()),
                "missing case {expected_id}"
            );
        }
    }
}
