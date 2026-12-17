use std::path::PathBuf;

use tracing::Level;

use crate::config::Settings;

/// Detailed result of parsing a log level or `RUST_LOG`-style filter directive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedLogLevel {
    pub level: Level,
    pub approximated: bool,
    pub fell_back: bool,
}

/// Parses a log level string or `RUST_LOG`-style directive into a global `tracing::Level`.
pub fn parse_log_level(raw: &str) -> Level {
    parse_log_level_detailed(raw).level
}

/// Parses a log level string with approximation and fallback diagnostics.
///
/// Single-level tokens (`TRACE`, `DEBUG`, `INFO`, `WARN`, `WARNING`, `ERROR`) match
/// directly. Compound `RUST_LOG` directives (containing `,` or `=`) extract the most
/// verbose valid directive level so target-scoped debug logs are not silently dropped.
pub fn parse_log_level_detailed(raw: &str) -> ParsedLogLevel {
    let trimmed = raw.trim();
    if let Some(level) = parse_single_level(trimmed) {
        return ParsedLogLevel {
            level,
            approximated: false,
            fell_back: false,
        };
    }

    if trimmed.contains(',') || trimmed.contains('=') {
        let mut most_verbose: Option<Level> = None;
        for segment in trimmed.split(',') {
            let segment = segment.trim();
            if segment.is_empty() {
                continue;
            }
            let level_part = segment
                .rsplit_once('=')
                .map(|(_, rhs)| rhs)
                .unwrap_or(segment)
                .trim();
            if let Some(level) = parse_single_level(level_part) {
                most_verbose = Some(match most_verbose {
                    Some(current) if verbosity_rank(current) >= verbosity_rank(level) => current,
                    _ => level,
                });
            }
        }

        if let Some(level) = most_verbose {
            return ParsedLogLevel {
                level,
                approximated: true,
                fell_back: false,
            };
        }
    }

    ParsedLogLevel {
        level: Level::INFO,
        approximated: false,
        fell_back: true,
    }
}

fn parse_single_level(token: &str) -> Option<Level> {
    match token.to_ascii_uppercase().as_str() {
        "TRACE" => Some(Level::TRACE),
        "DEBUG" => Some(Level::DEBUG),
        "INFO" => Some(Level::INFO),
        "WARN" | "WARNING" => Some(Level::WARN),
        "ERROR" => Some(Level::ERROR),
        _ => None,
    }
}

fn verbosity_rank(level: Level) -> u8 {
    match level {
        Level::ERROR => 1,
        Level::WARN => 2,
        Level::INFO => 3,
        Level::DEBUG => 4,
        Level::TRACE => 5,
    }
}

/// Initializes structured tracing output once per process.
///
/// Respects `RUST_LOG` if set and non-empty; otherwise falls back to `settings.log_level`
/// (case-insensitive) and defaults to `INFO` if invalid.
pub fn init_tracing(log_level: &str) {
    let raw_level = std::env::var("RUST_LOG")
        .ok()
        .filter(|val| !val.trim().is_empty())
        .unwrap_or_else(|| log_level.to_string());

    let parsed = parse_log_level_detailed(&raw_level);
    if parsed.fell_back {
        eprintln!("warning: unrecognized log level '{raw_level}', falling back to INFO");
    } else if parsed.approximated {
        eprintln!(
            "info: target-scoped RUST_LOG '{raw_level}' approximated as global max level {}",
            parsed.level
        );
    }

    let _ = tracing_subscriber::fmt()
        .with_max_level(parsed.level)
        .with_target(true)
        .try_init();
}

/// Idempotently creates all required runtime directories and returns their paths.
pub fn ensure_runtime_directories(settings: &Settings) -> std::io::Result<Vec<PathBuf>> {
    let mut created = Vec::with_capacity(4);
    for dir in settings.runtime_directories() {
        std::fs::create_dir_all(dir)?;
        created.push(dir.to_path_buf());
    }
    Ok(created)
}
