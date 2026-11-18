/**
 * Entry point for the model evaluation CLI.
 */
fn main() {
    if let Err(error) = sim_telemetry_lib::evaluation::run_cli(std::env::args_os().skip(1)) {
        eprintln!("model-eval: {error}");
        std::process::exit(1);
    }
}
