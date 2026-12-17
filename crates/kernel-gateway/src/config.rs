use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

/// Errors that can occur when loading gateway configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Port value could not be parsed as an unsigned 16-bit integer.
    #[error("invalid port in {key}: '{value}'")]
    InvalidPort { key: &'static str, value: String },

    /// Failed to determine the current working directory.
    #[error("failed to resolve base directory: {0}")]
    CurrentDir(#[from] std::io::Error),
}

/// Application runtime configuration matching the Phase 0 / stage-01 Python settings contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub app_name: String,
    pub environment: String,
    pub host: String,
    pub port: u16,
    pub log_level: String,
    pub data_dir: PathBuf,
    pub workspace_root: PathBuf,
    pub decrees_dir: PathBuf,
    pub project_path: PathBuf,
}

impl Settings {
    /// Loads settings from `.env` (non-overwriting) and process environment variables.
    pub fn from_env() -> Result<Self, ConfigError> {
        let base_dir = if let Some(custom) = env_lookup("MYASSISTANT_BASE_DIR") {
            let dir = PathBuf::from(custom);
            let custom_env = dir.join(".env");
            if custom_env.is_file() {
                let _ = dotenvy::from_path(&custom_env);
            } else {
                let _ = dotenvy::dotenv();
            }
            dir
        } else {
            let _ = dotenvy::dotenv();
            match env_lookup("MYASSISTANT_BASE_DIR") {
                Some(custom) => PathBuf::from(custom),
                None => std::env::current_dir()?,
            }
        };

        Self::from_lookup(&base_dir, env_lookup)
    }

    /// Resolves settings from an arbitrary key-lookup function without mutating process state.
    pub fn from_lookup<F>(base_dir: &Path, lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let app_name = first_non_empty(&lookup, &["APP_NAME"])
            .map(|(_, val)| val)
            .unwrap_or_else(|| "MyAssistant".to_string());

        let environment = first_non_empty(&lookup, &["APP_ENVIRONMENT", "ENVIRONMENT"])
            .map(|(_, val)| val)
            .unwrap_or_else(|| "development".to_string());

        let host = first_non_empty(&lookup, &["FASTAPI_HOST", "HOST"])
            .map(|(_, val)| val)
            .unwrap_or_else(|| "0.0.0.0".to_string());

        let port = match first_non_empty(&lookup, &["FASTAPI_PORT", "PORT"]) {
            Some((key, val)) => val
                .parse::<u16>()
                .map_err(|_| ConfigError::InvalidPort { key, value: val })?,
            None => 8000,
        };

        let log_level = first_non_empty(&lookup, &["LOG_LEVEL"])
            .map(|(_, val)| val)
            .unwrap_or_else(|| "INFO".to_string());

        let data_dir = first_non_empty(&lookup, &["DATA_DIR"])
            .map(|(_, val)| resolve_path(base_dir, val))
            .unwrap_or_else(|| base_dir.join("data"));

        let workspace_root = first_non_empty(&lookup, &["WORKSPACE_ROOT"])
            .map(|(_, val)| resolve_path(base_dir, val))
            .unwrap_or_else(|| base_dir.join("data").join("workspaces"));

        let decrees_dir = first_non_empty(&lookup, &["DECREES_DIR"])
            .map(|(_, val)| resolve_path(base_dir, val))
            .unwrap_or_else(|| base_dir.join("data").join("decrees"));

        let project_path = first_non_empty(&lookup, &["PROJECT_PATH"])
            .map(|(_, val)| resolve_path(base_dir, val))
            .unwrap_or_else(|| base_dir.join("workspace"));

        Ok(Self {
            app_name,
            environment,
            host,
            port,
            log_level,
            data_dir,
            workspace_root,
            decrees_dir,
            project_path,
        })
    }

    /// Returns the runtime directories that must exist when the gateway boots.
    pub fn runtime_directories(&self) -> [&Path; 4] {
        [
            self.data_dir.as_path(),
            self.workspace_root.as_path(),
            self.decrees_dir.as_path(),
            self.project_path.as_path(),
        ]
    }

    /// Formats the socket bind address (`host:port`), bracketing bare IPv6 hosts.
    pub fn bind_addr(&self) -> String {
        if self.host.contains(':') && !self.host.starts_with('[') && !self.host.ends_with(']') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn resolve_path(base_dir: &Path, raw: String) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        base_dir.join(path)
    }
}

fn env_lookup(key: &str) -> Option<String> {
    std::env::var(key).ok().and_then(trim_non_empty)
}

fn first_non_empty<F>(lookup: &F, keys: &[&'static str]) -> Option<(&'static str, String)>
where
    F: Fn(&str) -> Option<String>,
{
    for &key in keys {
        if let Some(raw) = lookup(key)
            && let Some(cleaned) = trim_non_empty(raw)
        {
            return Some((key, cleaned));
        }
    }
    None
}

fn trim_non_empty(raw: String) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
