#[cfg(not(debug_assertions))]
use tauri::Manager;
#[cfg(not(debug_assertions))]
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};
use tracing_subscriber::EnvFilter;

#[cfg(not(debug_assertions))]
const LOG_FILE_PREFIX: &str = "sim-telemetry.log";
#[cfg(not(debug_assertions))]
const MAX_LOG_FILES: usize = 7;

pub(crate) struct LoggingGuard {
    #[cfg(not(debug_assertions))]
    _worker_guard: WorkerGuard,
}

/**
 * Initializes structured application logging and returns its flush guard.
 *
 * `RUST_LOG` can override the default filter. By default, application events are
 * shown at `info` and above, dependency events at `warn` and above, and native
 * llama.cpp events only at `error`.
 */
pub(crate) fn initialize(_app_handle: &tauri::AppHandle) -> Result<LoggingGuard, String> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new("warn,sim_telemetry_lib=info,llama-cpp-2=error,llama_cpp_2=error")
    });

    #[cfg(debug_assertions)]
    {
        let subscriber = tracing_subscriber::fmt()
            .compact()
            .with_target(false)
            .with_env_filter(filter);

        #[cfg(feature = "e2e")]
        let _ = subscriber.try_init();

        #[cfg(not(feature = "e2e"))]
        subscriber.init();

        Ok(LoggingGuard {})
    }

    #[cfg(not(debug_assertions))]
    {
        let log_directory = _app_handle
            .path()
            .app_log_dir()
            .map_err(|error| format!("Could not resolve the application log directory: {error}"))?;

        let file_appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix(LOG_FILE_PREFIX)
            .max_log_files(MAX_LOG_FILES)
            .build(&log_directory)
            .map_err(|error| format!("Could not initialize file logging: {error}"))?;
        let (non_blocking_writer, worker_guard) = tracing_appender::non_blocking(file_appender);

        let subscriber = tracing_subscriber::fmt()
            .compact()
            .with_ansi(false)
            .with_target(false)
            .with_env_filter(filter)
            .with_writer(non_blocking_writer);

        #[cfg(feature = "e2e")]
        let _ = subscriber.try_init();

        #[cfg(not(feature = "e2e"))]
        subscriber.init();

        tracing::info!(
            log_directory = %log_directory.display(),
            "File logging initialized"
        );

        Ok(LoggingGuard {
            _worker_guard: worker_guard,
        })
    }
}
