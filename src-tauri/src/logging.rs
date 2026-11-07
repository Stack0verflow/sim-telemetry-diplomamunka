use tracing_subscriber::EnvFilter;

/**
 * Initializes structured application logging.
 *
 * `RUST_LOG` can override the default filter. By default, application events are
 * shown at `info` and above, dependency events at `warn` and above, and native
 * llama.cpp events only at `error`.
 */
pub(crate) fn initialize() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new("warn,sim_telemetry_lib=info,llama-cpp-2=error,llama_cpp_2=error")
    });

    tracing_subscriber::fmt()
        .compact()
        .with_target(false)
        .with_env_filter(filter)
        .init();
}
