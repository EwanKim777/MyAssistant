use std::collections::HashMap;
use std::path::Path;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

use kernel_gateway::bootstrap;
use kernel_gateway::config::{ConfigError, Settings};
use kernel_gateway::runtime::{
    ParsedLogLevel, ensure_runtime_directories, parse_log_level, parse_log_level_detailed,
};
use kernel_gateway::workspace_crates;
use tracing::Level;

fn map_lookup(vars: HashMap<&'static str, &'static str>) -> impl Fn(&str) -> Option<String> {
    move |key| vars.get(key).map(|value| (*value).to_string())
}

#[test]
fn default_settings_resolve_expected_paths_and_ports() {
    let base_dir = Path::new("/tmp/myassistant-base");
    let settings = Settings::from_lookup(base_dir, |_| None).expect("defaults should load");

    assert_eq!(settings.app_name, "MyAssistant");
    assert_eq!(settings.environment, "development");
    assert_eq!(settings.host, "0.0.0.0");
    assert_eq!(settings.port, 8000);
    assert_eq!(settings.log_level, "INFO");
    assert_eq!(settings.data_dir, base_dir.join("data"));
    assert_eq!(
        settings.workspace_root,
        base_dir.join("data").join("workspaces")
    );
    assert_eq!(settings.decrees_dir, base_dir.join("data").join("decrees"));
    assert_eq!(settings.project_path, base_dir.join("workspace"));
    assert_eq!(settings.bind_addr(), "0.0.0.0:8000");
}

#[test]
fn env_aliases_override_defaults_with_expected_precedence() {
    let base_dir = Path::new("/tmp/myassistant-base");

    // Primary aliases take precedence over fallback aliases.
    let primary = map_lookup(HashMap::from([
        ("APP_NAME", "CabinetKernel"),
        ("APP_ENVIRONMENT", "staging"),
        ("ENVIRONMENT", "fallback-env"),
        ("FASTAPI_HOST", "127.0.0.1"),
        ("HOST", "10.0.0.1"),
        ("FASTAPI_PORT", "9001"),
        ("PORT", "7000"),
        ("LOG_LEVEL", "debug"),
        ("DATA_DIR", "/var/lib/myassistant/data"),
        ("WORKSPACE_ROOT", "/var/lib/myassistant/workspaces"),
        ("DECREES_DIR", "/var/lib/myassistant/decrees"),
        ("PROJECT_PATH", "/var/lib/myassistant/project"),
    ]));

    let settings = Settings::from_lookup(base_dir, primary).expect("primary aliases should parse");
    assert_eq!(settings.app_name, "CabinetKernel");
    assert_eq!(settings.environment, "staging");
    assert_eq!(settings.host, "127.0.0.1");
    assert_eq!(settings.port, 9001);
    assert_eq!(settings.log_level, "debug");
    assert_eq!(settings.data_dir, Path::new("/var/lib/myassistant/data"));
    assert_eq!(
        settings.workspace_root,
        Path::new("/var/lib/myassistant/workspaces")
    );
    assert_eq!(
        settings.decrees_dir,
        Path::new("/var/lib/myassistant/decrees")
    );
    assert_eq!(
        settings.project_path,
        Path::new("/var/lib/myassistant/project")
    );

    // Whitespace-only primary alias falls back to secondary alias.
    let fallback = map_lookup(HashMap::from([
        ("APP_ENVIRONMENT", "   "),
        ("ENVIRONMENT", "production"),
        ("FASTAPI_HOST", ""),
        ("HOST", "127.0.0.2"),
        ("FASTAPI_PORT", " "),
        ("PORT", "8088"),
    ]));

    let fallback_settings =
        Settings::from_lookup(base_dir, fallback).expect("fallback aliases should parse");
    assert_eq!(fallback_settings.environment, "production");
    assert_eq!(fallback_settings.host, "127.0.0.2");
    assert_eq!(fallback_settings.port, 8088);
}

#[test]
fn invalid_port_returns_structured_error() {
    let base_dir = Path::new("/tmp/myassistant-base");

    let non_numeric = map_lookup(HashMap::from([("FASTAPI_PORT", "not-a-port")]));
    let err = Settings::from_lookup(base_dir, non_numeric).expect_err("non-numeric port must fail");
    assert!(matches!(
        err,
        ConfigError::InvalidPort {
            key: "FASTAPI_PORT",
            ..
        }
    ));

    let out_of_range = map_lookup(HashMap::from([("PORT", "70000")]));
    let err = Settings::from_lookup(base_dir, out_of_range).expect_err("overflow port must fail");
    assert!(matches!(err, ConfigError::InvalidPort { key: "PORT", .. }));
}

#[test]
fn ensure_runtime_directories_creates_all_dirs_idempotently() {
    let temp = TempDir::new().expect("tempdir should create");
    let settings = Settings::from_lookup(temp.path(), |_| None).expect("settings should load");

    let first = ensure_runtime_directories(&settings).expect("first dir creation should pass");
    let second = ensure_runtime_directories(&settings).expect("second dir creation should pass");

    assert_eq!(first.len(), 4);
    assert_eq!(first, second);
    for dir in &first {
        assert!(
            dir.is_dir(),
            "expected directory to exist: {}",
            dir.display()
        );
    }
}

#[tokio::test]
async fn root_and_health_endpoints_match_stage01_contract() {
    let temp = TempDir::new().expect("tempdir should create");
    let settings = Settings::from_lookup(
        temp.path(),
        map_lookup(HashMap::from([
            ("APP_NAME", "MyAssistant"),
            ("APP_ENVIRONMENT", "testing"),
            ("FASTAPI_HOST", "127.0.0.1"),
            ("FASTAPI_PORT", "8123"),
        ])),
    )
    .expect("settings should load");

    let (router, state) = bootstrap(settings).expect("bootstrap should succeed");
    assert_eq!(state.created_paths.len(), 4);

    let root_resp = router
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .expect("GET / should respond");
    assert_eq!(root_resp.status(), StatusCode::OK);
    let root_bytes = root_resp
        .into_body()
        .collect()
        .await
        .expect("body should collect")
        .to_bytes();
    let root_json: Value = serde_json::from_slice(&root_bytes).expect("valid root json");
    assert_eq!(
        root_json,
        json!({
            "name": "MyAssistant",
            "environment": "testing",
            "status": "running",
        })
    );

    let health_resp = router
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .expect("GET /health should respond");
    assert_eq!(health_resp.status(), StatusCode::OK);
    let health_bytes = health_resp
        .into_body()
        .collect()
        .await
        .expect("body should collect")
        .to_bytes();
    let health_json: Value = serde_json::from_slice(&health_bytes).expect("valid health json");
    assert_eq!(
        health_json,
        json!({
            "status": "ok",
            "app_name": "MyAssistant",
            "environment": "testing",
            "host": "127.0.0.1",
            "port": 8123,
        })
    );
}

#[test]
fn workspace_crates_are_wired() {
    assert_eq!(
        workspace_crates(),
        [
            "kernel-domain",
            "kernel-runtime",
            "kernel-harness",
            "kernel-agents",
            "kernel-gateway",
        ]
    );
}

#[test]
fn parse_log_level_handles_single_compound_and_invalid_values() {
    assert_eq!(
        parse_log_level_detailed("trace"),
        ParsedLogLevel {
            level: Level::TRACE,
            approximated: false,
            fell_back: false,
        }
    );
    assert_eq!(parse_log_level("  DeBuG "), Level::DEBUG);
    assert_eq!(parse_log_level("INFO"), Level::INFO);
    assert_eq!(parse_log_level("warn"), Level::WARN);
    assert_eq!(parse_log_level("WARNING"), Level::WARN);
    assert_eq!(parse_log_level("error"), Level::ERROR);

    assert_eq!(
        parse_log_level_detailed("kernel_gateway=debug"),
        ParsedLogLevel {
            level: Level::DEBUG,
            approximated: true,
            fell_back: false,
        }
    );
    assert_eq!(
        parse_log_level_detailed("info,axum=trace"),
        ParsedLogLevel {
            level: Level::TRACE,
            approximated: true,
            fell_back: false,
        }
    );
    assert_eq!(
        parse_log_level_detailed("warn,hyper=debug"),
        ParsedLogLevel {
            level: Level::DEBUG,
            approximated: true,
            fell_back: false,
        }
    );

    for invalid in ["", "   ", "verbose", "foo=bar"] {
        assert_eq!(
            parse_log_level_detailed(invalid),
            ParsedLogLevel {
                level: Level::INFO,
                approximated: false,
                fell_back: true,
            },
            "expected fallback for '{invalid}'"
        );
    }
}

#[test]
fn bind_addr_formats_ipv4_and_ipv6_hosts() {
    let base_dir = Path::new("/tmp/myassistant-base");

    let cases = [
        ("0.0.0.0", "8000", "0.0.0.0:8000"),
        ("127.0.0.1", "8080", "127.0.0.1:8080"),
        ("::", "8000", "[::]:8000"),
        ("::1", "9000", "[::1]:9000"),
        ("[::1]", "9001", "[::1]:9001"),
    ];

    for (host, port, expected) in cases {
        let settings = Settings::from_lookup(
            base_dir,
            map_lookup(HashMap::from([
                ("FASTAPI_HOST", host),
                ("FASTAPI_PORT", port),
            ])),
        )
        .expect("settings should parse");
        assert_eq!(settings.bind_addr(), expected);
    }
}

#[test]
fn relative_path_overrides_resolve_under_base_dir() {
    let base_dir = Path::new("/tmp/myassistant-base");
    let settings = Settings::from_lookup(
        base_dir,
        map_lookup(HashMap::from([
            ("DATA_DIR", "custom/data"),
            ("PROJECT_PATH", "out/proj"),
            ("DECREES_DIR", "/abs/decrees"),
        ])),
    )
    .expect("relative and absolute paths should resolve");

    assert_eq!(settings.data_dir, base_dir.join("custom/data"));
    assert_eq!(settings.project_path, base_dir.join("out/proj"));
    assert_eq!(settings.decrees_dir, Path::new("/abs/decrees"));
    assert_eq!(
        settings.workspace_root,
        base_dir.join("data").join("workspaces")
    );
}
