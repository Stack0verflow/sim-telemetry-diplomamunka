use tauri::State;

use crate::structs::{AnalysisFeedbackGroup, AppState, DailyChallenge, TrainingPlan, TrainingWeek, Workout};

#[tauri::command]
pub fn get_all_training_plans(state: State<'_, AppState>) -> Result<Vec<TrainingPlan>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, user_id, game_id, name, description, status, created_at, last_updated_at, started_at, ended_at FROM training_plans")
        .map_err(|e| e.to_string())?;

    let training_plans = statement
        .query_map([], |row| {
            Ok(TrainingPlan {
                id: row.get(0)?,
                user_id: row.get(1)?,
                game_id: row.get(2)?,
                name: row.get(3)?,
                description: row.get(4)?,
                status: row.get(5)?,
                created_at: row.get(6)?,
                last_updated_at: row.get(7)?,
                started_at: row.get(8)?,
                ended_at: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(training_plans)
}

#[tauri::command]
pub fn get_all_training_weeks(state: State<'_, AppState>) -> Result<Vec<TrainingWeek>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, training_id, week_number, name, description, status, last_updated_at, started_at, ended_at FROM training_weeks")
        .map_err(|e| e.to_string())?;

    let training_weeks = statement
        .query_map([], |row| {
            Ok(TrainingWeek {
                id: row.get(0)?,
                training_id: row.get(1)?,
                week_number: row.get(2)?,
                name: row.get(3)?,
                description: row.get(4)?,
                status: row.get(5)?,
                last_updated_at: row.get(6)?,
                started_at: row.get(7)?,
                ended_at: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(training_weeks)
}

#[tauri::command]
pub fn get_all_workouts(state: State<'_, AppState>) -> Result<Vec<Workout>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, training_week_id, order_number, name, description, duration, layout_id, status, last_updated_at, started_at, ended_at FROM workouts")
        .map_err(|e| e.to_string())?;

    let workouts = statement
        .query_map([], |row| {
            Ok(Workout {
                id: row.get(0)?,
                training_week_id: row.get(1)?,
                order_number: row.get(2)?,
                name: row.get(3)?,
                description: row.get(4)?,
                duration: row.get(5)?,
                layout_id: row.get(6)?,
                status: row.get(7)?,
                last_updated_at: row.get(8)?,
                started_at: row.get(9)?,
                ended_at: row.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(workouts)
}

#[tauri::command]
pub fn get_all_daily_challenges(state: State<'_, AppState>) -> Result<Vec<DailyChallenge>, String> {
    let conn = state.db_connection.lock().unwrap();

    let mut statement = conn
        .prepare("SELECT id, name, description, type, layout_id, target_value, current_value, last_updated_at FROM daily_challenges")
        .map_err(|e| e.to_string())?;

    let daily_challenges = statement
        .query_map([], |row| {
            Ok(DailyChallenge {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                challenge_type: row.get(3)?,
                layout_id: row.get(4)?,
                target_value: row.get(5)?,
                current_value: row.get(6)?,
                last_updated_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;

    Ok(daily_challenges)
}

#[tauri::command]
pub fn get_overall_feedbacks(state: State<'_, AppState>) -> Result<AnalysisFeedbackGroup, String> {
    // TODO: update this functionality in the future after the session analysis is calculated
    let feedbacks = AnalysisFeedbackGroup {
        strengths: vec![],
        weaknesses: vec![],
        tips: vec![],
    };

    Ok(feedbacks)
}
