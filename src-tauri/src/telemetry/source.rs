use std::fmt;
use sysinfo::System;

use crate::telemetry::model;
use model::{TelemetrySourceDescriptor, TelemetrySourceError, TelemetrySourceErrorKind};

/**
 * Implementation of helper methods for creating different kinds of `TelemetrySourceError` instances.
 */
impl TelemetrySourceError {
    /**
     * Create a new telemetry source error with the specified kind and message.
     *
     * # Arguments
     * * `kind` - The kind of telemetry source error.
     * * `message` - A descriptive error message.
     *
     * # Returns
     * A new instance of `TelemetrySourceError`.
     */
    pub fn new(kind: TelemetrySourceErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    /**
     * Create a new telemetry source error indicating that the source is unavailable.
     *
     * # Arguments
     * * `message` - A descriptive error message.
     *
     * # Returns
     * A new instance of `TelemetrySourceError` with the kind set to `Unavailable`.
     */
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(TelemetrySourceErrorKind::Unavailable, message)
    }

    /**
     * Create a new telemetry source error indicating a transient failure.
     *
     * # Arguments
     * * `message` - A descriptive error message.
     *
     * # Returns
     * A new instance of `TelemetrySourceError` with the kind set to `Transient`.
     */
    pub fn transient(message: impl Into<String>) -> Self {
        Self::new(TelemetrySourceErrorKind::Transient, message)
    }

    /**
     * Create a new telemetry source error indicating that the source has been disconnected.
     *
     * # Arguments
     * * `message` - A descriptive error message.
     *
     * # Returns
     * A new instance of `TelemetrySourceError` with the kind set to `Disconnected`.
     */
    pub fn disconnected(message: impl Into<String>) -> Self {
        Self::new(TelemetrySourceErrorKind::Disconnected, message)
    }
}

impl fmt::Display for TelemetrySourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

// marks `TelemetrySourceError` as implementing the standard `Error` trait
impl std::error::Error for TelemetrySourceError {}

/**
 * Returns the list of registered telemetry adapters compiled into the application.
 *
 * E.g. if "acc" feature is enabled, the returned list will include the ACC telemetry source descriptor.
 */
pub fn registered_sources() -> &'static [TelemetrySourceDescriptor] {
    &[
        #[cfg(feature = "e2e")]
        super::sources::e2e::DESCRIPTOR,
        #[cfg(feature = "acc")]
        super::sources::acc::DESCRIPTOR,
    ]
}

/**
 * Returns a vector of telemetry source descriptors for sources that are currently running.
 */
pub fn running_sources() -> Vec<TelemetrySourceDescriptor> {
    let system = System::new_all();

    // collect the names of all running processes
    let process_names = system
        .processes()
        .values()
        .map(|process| process.name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();

    // return the list of registered sources that match the running processes
    matching_sources(
        process_names.iter().map(String::as_str),
        registered_sources(),
    )
}

/**
 * Returns a vector of telemetry source descriptors that match the given running process names.
 *
 * # Arguments
 * * `process_names` - An iterator over the names of currently running processes.
 * * `descriptors` - A slice of telemetry source descriptors to match against.
 *
 * # Returns
 * A vector of telemetry source descriptors whose associated process names match any of the running processes.
 */
fn matching_sources<'a>(
    process_names: impl Iterator<Item = &'a str>,
    descriptors: &[TelemetrySourceDescriptor],
) -> Vec<TelemetrySourceDescriptor> {
    let process_names = process_names.collect::<Vec<_>>();

    descriptors
        .iter()
        .copied()
        .filter(|descriptor| {
            descriptor.process_names.iter().any(|candidate| {
                process_names
                    .iter()
                    .any(|process_name| process_name.eq_ignore_ascii_case(candidate))
            })
        })
        .collect()
}

/**
 * Checks if a telemetry source process corresponding to the given descriptor is currently running.
 *
 * # Arguments
 * * `descriptor` - The telemetry source descriptor to check.
 *
 * # Returns
 * `true` if any of the processes associated with the descriptor are running, `false` otherwise.
 */
pub fn is_source_process_running(descriptor: TelemetrySourceDescriptor) -> bool {
    let system = System::new_all();
    system.processes().values().any(|process| {
        let process_name = process.name().to_string_lossy();

        descriptor
            .process_names
            .iter()
            .any(|candidate| process_name.eq_ignore_ascii_case(candidate))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::model::TelemetrySource;

    /**
     * Returns an error indicating that the telemetry source is unavailable.
     */
    fn unavailable_source() -> Result<Box<dyn TelemetrySource>, TelemetrySourceError> {
        Err(TelemetrySourceError::unavailable("not used"))
    }

    /**
     * Returns the error message as a string.
     */
    fn error_message(error: &dyn std::error::Error) -> String {
        error.to_string()
    }

    const FIRST: TelemetrySourceDescriptor = TelemetrySourceDescriptor {
        game_abbreviation: "FIRST",
        process_names: &["first.exe"],
        connect: unavailable_source,
    };
    const SECOND: TelemetrySourceDescriptor = TelemetrySourceDescriptor {
        game_abbreviation: "SECOND",
        process_names: &["second.exe", "second-alt.exe"],
        connect: unavailable_source,
    };

    #[test]
    /**
     * Tests that process matching is case-insensitive and that duplicate descriptors are removed.
     */
    fn process_matching_is_case_insensitive_and_deduplicates_descriptors() {
        let matches = matching_sources(
            ["FIRST.EXE", "second.exe", "second-alt.exe"].into_iter(),
            &[FIRST, SECOND],
        );

        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].game_abbreviation, "FIRST");
        assert_eq!(matches[1].game_abbreviation, "SECOND");
    }

    #[test]
    /**
     * Tests that process matching correctly handles cases with zero or one matching source.
     */
    fn process_matching_handles_zero_and_one_source() {
        assert!(matching_sources(["unrelated.exe"].into_iter(), &[FIRST, SECOND]).is_empty());

        let matches = matching_sources(["SECOND-ALT.EXE"].into_iter(), &[FIRST, SECOND]);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].game_abbreviation, "SECOND");
    }

    #[test]
    /**
     * Tests that the source error constructors correctly set the message and display.
     */
    fn source_error_constructors_set_message_and_display() {
        let cases = [
            TelemetrySourceError::unavailable("unavailable"),
            TelemetrySourceError::transient("transient"),
            TelemetrySourceError::disconnected("disconnected"),
            TelemetrySourceError::new(TelemetrySourceErrorKind::Fatal, "fatal"),
        ];

        assert_eq!(cases[0].kind, TelemetrySourceErrorKind::Unavailable);
        assert_eq!(cases[1].kind, TelemetrySourceErrorKind::Transient);
        assert_eq!(cases[2].kind, TelemetrySourceErrorKind::Disconnected);
        assert_eq!(cases[3].kind, TelemetrySourceErrorKind::Fatal);
        assert_eq!(cases[0].message, "unavailable");
        assert_eq!(cases[1].to_string(), "transient");

        assert_eq!(error_message(&cases[3]), "fatal");
    }
}
