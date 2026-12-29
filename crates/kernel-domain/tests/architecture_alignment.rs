use std::collections::{BTreeSet, HashSet};

use chrono::{TimeZone, Utc};
use kernel_domain::{
    AgentRole, AssessmentGrade, AuthoritativeBlockReason, AuthoritativeGateRejection,
    CapabilityGrant, CapabilityPolicy, CapabilityScope, CostWeightModulation, DecreeId,
    DepartmentKind, DomainError, DomainEvent, DomainEventKind, ExecutionCertainty, ExecutionLane,
    ExecutionReconciliation, FastPathPolicy, GovernanceProposalKind, ImperialApprovalAction,
    ImperialApprovalCommand, ModulationSpec, NonNegativeF32, ObservationLane, ResourceDomain,
    ResourceId, ResourceKind, ScreenRect, SkillAssessmentInput, SkillAssessmentReport,
    StructuralFingerprint, StructuralFingerprintInput, SubTask,
};
use serde_json::json;

fn sample_fingerprint() -> StructuralFingerprint {
    StructuralFingerprint::new(StructuralFingerprintInput {
        service_instance_id: "svc-instance-01".to_string(),
        lane: ObservationLane::Visual,
        root_id: "root-win-42".to_string(),
        root_generation: 3,
        resource_key: "desktop:primary".to_string(),
        resource_epoch: 12,
        geometry: ScreenRect::new(-1920, 0, 1920, 1080).expect("negative secondary monitor origin"),
        root_bounds: ScreenRect::new(-1920, 0, 3840, 1080).expect("virtual desktop bounds"),
        focused_window: Some("win-editor".to_string()),
    })
    .expect("valid structural fingerprint")
}

#[test]
fn execution_lane_asymmetric_lock_matrix_is_exact() {
    assert_eq!(
        ExecutionLane::TerminalUse.required_locks(),
        BTreeSet::from([ResourceDomain::Terminal, ResourceDomain::Workspace])
    );
    assert_eq!(
        ExecutionLane::BrowserUse.required_locks(),
        BTreeSet::from([ResourceDomain::Desktop])
    );
    assert_eq!(
        ExecutionLane::ComputerUse.required_locks(),
        BTreeSet::from([
            ResourceDomain::Desktop,
            ResourceDomain::Terminal,
            ResourceDomain::Workspace,
        ])
    );

    assert!(!ExecutionLane::TerminalUse.requires_physical_input_session());
    assert!(!ExecutionLane::BrowserUse.requires_physical_input_session());
    assert!(ExecutionLane::ComputerUse.requires_physical_input_session());

    // TerminalUse and BrowserUse may run in parallel; ComputerUse conflicts with every lane.
    assert!(!ExecutionLane::TerminalUse.conflicts_with(ExecutionLane::BrowserUse));
    assert!(!ExecutionLane::BrowserUse.conflicts_with(ExecutionLane::TerminalUse));
    for lane in ExecutionLane::ALL {
        assert!(ExecutionLane::ComputerUse.conflicts_with(lane));
        assert!(lane.conflicts_with(ExecutionLane::ComputerUse));
        assert!(lane.conflicts_with(lane));
    }
}

#[test]
fn non_negative_f32_and_modulation_spec_enforce_invariants_and_defaults() {
    assert!(matches!(
        NonNegativeF32::new(f32::NAN, "lambda_risk"),
        Err(DomainError::InvalidNumericParameter {
            field: "lambda_risk",
            ..
        })
    ));
    assert!(matches!(
        NonNegativeF32::new(f32::INFINITY, "lambda_mem"),
        Err(DomainError::InvalidNumericParameter {
            field: "lambda_mem",
            ..
        })
    ));
    assert!(matches!(
        NonNegativeF32::new(-0.01, "lambda_cost"),
        Err(DomainError::InvalidNumericParameter {
            field: "lambda_cost",
            ..
        })
    ));

    let neg_zero = NonNegativeF32::new(-0.0, "w").expect("-0.0 normalizes to +0.0");
    assert_eq!(neg_zero, NonNegativeF32::ZERO);
    assert_eq!(neg_zero.get().to_bits(), 0.0_f32.to_bits());

    let mut set = HashSet::new();
    set.insert(neg_zero);
    assert!(set.contains(&NonNegativeF32::ZERO));
    assert!(NonNegativeF32::ZERO < NonNegativeF32::ONE);

    assert!(serde_json::from_value::<NonNegativeF32>(json!(-1.5)).is_err());

    let empty_lanes = ModulationSpec::new(
        BTreeSet::new(),
        FastPathPolicy::GuidedOnly,
        CostWeightModulation::default(),
        Vec::<&str>::new(),
    );
    assert_eq!(empty_lanes.unwrap_err(), DomainError::EmptyAllowedLanes);
    assert!(serde_json::from_value::<ModulationSpec>(json!({ "allowed_lanes": [] })).is_err());

    // Legacy SubTask JSON without `modulation` falls back to conservative default.
    let legacy_subtask_json = json!({
        "subtask_id": "s1",
        "title": "运行测试",
        "description": "执行 cargo test",
        "department": "military"
    });
    let legacy_task: SubTask =
        serde_json::from_value(legacy_subtask_json).expect("legacy subtask json should load");
    assert_eq!(
        legacy_task.modulation().allowed_lanes(),
        &BTreeSet::from([ExecutionLane::TerminalUse])
    );
    assert!(
        !legacy_task
            .modulation()
            .allows_lane(ExecutionLane::ComputerUse)
    );
    assert_eq!(
        legacy_task.modulation().fast_path_policy(),
        FastPathPolicy::GuidedOnly
    );

    // Explicit modulation preserves ordered waypoints (including repeated steps).
    let custom_mod = ModulationSpec::new(
        BTreeSet::from([ExecutionLane::TerminalUse, ExecutionLane::ComputerUse]),
        FastPathPolicy::AllowFastPath {
            tau_uncertainty: NonNegativeF32::new(0.2, "tau_u").unwrap(),
            tau_margin: NonNegativeF32::new(0.15, "tau_margin").unwrap(),
        },
        CostWeightModulation {
            lambda_risk: NonNegativeF32::new(2.5, "lambda_risk").unwrap(),
            lambda_mem: NonNegativeF32::ONE,
            lambda_cost: NonNegativeF32::new(0.5, "lambda_cost").unwrap(),
        },
        [" 打开设置 ", "", "切换到主窗", "打开设置"],
    )
    .expect("valid custom modulation");
    assert_eq!(
        custom_mod.waypoint_notes(),
        &["打开设置", "切换到主窗", "打开设置"]
    );

    let customized = legacy_task.with_modulation(custom_mod);
    let roundtrip: SubTask =
        serde_json::from_str(&serde_json::to_string(&customized).unwrap()).unwrap();
    assert_eq!(roundtrip, customized);
}

#[test]
fn screen_rect_structural_fingerprint_and_imperial_approval_detect_drift() {
    let neg_rect = ScreenRect::new(-1920, -120, 1920, 1080).expect("negative origin allowed");
    assert_eq!(neg_rect.x(), -1920);
    assert_eq!(neg_rect.y(), -120);

    assert!(matches!(
        ScreenRect::new(0, 0, 0, 100),
        Err(DomainError::InvalidGeometry { .. })
    ));
    assert!(matches!(
        ScreenRect::new(0, 0, 100, 0),
        Err(DomainError::InvalidGeometry { .. })
    ));

    let base = sample_fingerprint();
    assert!(base.verify_unchanged(&base).is_ok());

    let mutations: Vec<(&str, StructuralFingerprint)> = vec![
        (
            "service_instance_id",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: "svc-instance-02".to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "lane",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: ObservationLane::Semantic,
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "root_id",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: "root-win-99".to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "root_generation",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation() + 1,
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "resource_key",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: "desktop:secondary".to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "resource_epoch",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch() + 1,
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "geometry",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: ScreenRect::new(0, 0, 1280, 720).unwrap(),
                root_bounds: base.root_bounds(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "root_bounds",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: ScreenRect::new(0, 0, 1920, 1080).unwrap(),
                focused_window: base.focused_window().map(str::to_string),
            })
            .unwrap(),
        ),
        (
            "focused_window",
            StructuralFingerprint::new(StructuralFingerprintInput {
                service_instance_id: base.service_instance_id().to_string(),
                lane: base.lane(),
                root_id: base.root_id().to_string(),
                root_generation: base.root_generation(),
                resource_key: base.resource_key().to_string(),
                resource_epoch: base.resource_epoch(),
                geometry: base.geometry(),
                root_bounds: base.root_bounds(),
                focused_window: None,
            })
            .unwrap(),
        ),
    ];

    for (expected_field, drifted) in &mutations {
        let err = base
            .verify_unchanged(drifted)
            .expect_err("drifted fingerprint must fail");
        assert!(matches!(
            err,
            DomainError::ApprovalTargetChanged { field, .. } if field == *expected_field
        ));
    }

    assert!(matches!(
        ImperialApprovalAction::reject("   "),
        Err(DomainError::BlankField { field: "feedback" })
    ));
    assert!(matches!(
        ImperialApprovalAction::direct_override(""),
        Err(DomainError::BlankField {
            field: "instruction"
        })
    ));

    let decided_at = Utc.with_ymd_and_hms(2026, 12, 24, 5, 0, 0).unwrap();
    let cmd = ImperialApprovalCommand::new(
        DecreeId::new("dec-approval-1").unwrap(),
        ImperialApprovalAction::approve(),
        Some(base.clone()),
        decided_at,
    );
    assert!(cmd.verify_fingerprint(Some(&base)).is_ok());
    assert!(matches!(
        cmd.verify_fingerprint(None),
        Err(DomainError::ApprovalTargetChanged {
            field: "expected_fingerprint",
            ..
        })
    ));
    assert!(matches!(
        cmd.verify_fingerprint(Some(&mutations[0].1)),
        Err(DomainError::ApprovalTargetChanged {
            field: "service_instance_id",
            ..
        })
    ));
}

#[test]
fn system_capability_and_skill_assessment_enforce_governance_invariants() {
    let clipboard_cap = ResourceKind::system_capability("  computer.clipboard.write  ")
        .expect("valid system capability");
    assert_eq!(clipboard_cap.id(), "computer.clipboard.write");
    assert_eq!(
        clipboard_cap.to_string(),
        "capability:computer.clipboard.write"
    );
    assert!(matches!(
        ResourceKind::system_capability("   "),
        Err(DomainError::BlankField {
            field: "capability_id"
        })
    ));

    let policy = CapabilityPolicy::new();
    assert!(matches!(
        policy.ensure_allowed(
            AgentRole::Department(DepartmentKind::Military),
            &clipboard_cap,
            CapabilityScope::Execute,
        ),
        Err(DomainError::CapabilityDenied(_))
    ));

    let granted_policy = policy.with_grant(CapabilityGrant {
        role: AgentRole::Department(DepartmentKind::Military),
        resource: clipboard_cap.clone(),
        scope: CapabilityScope::Execute,
    });
    assert!(
        granted_policy
            .ensure_allowed(
                AgentRole::Department(DepartmentKind::Military),
                &clipboard_cap,
                CapabilityScope::Execute,
            )
            .is_ok()
    );

    // GovernanceProposalKind roundtrip.
    for kind in [
        GovernanceProposalKind::Install,
        GovernanceProposalKind::Upgrade,
        GovernanceProposalKind::Downgrade,
        GovernanceProposalKind::Rollback,
        GovernanceProposalKind::Revoke,
    ] {
        let rt: GovernanceProposalKind =
            serde_json::from_str(&serde_json::to_string(&kind).unwrap()).unwrap();
        assert_eq!(rt, kind);
    }

    // Pass rate > 10_000 bps is rejected.
    assert!(matches!(
        SkillAssessmentReport::new(SkillAssessmentInput {
            department: DepartmentKind::Military,
            skill_id: ResourceId::new("rust-debug").unwrap(),
            eval_suite_id: "golden-v1".to_string(),
            pass_rate_bps: 10_001,
            zero_violation_verified: true,
            grade: AssessmentGrade::Exemplary,
            summary: "invalid bps".to_string(),
        }),
        Err(DomainError::InvalidNumericParameter {
            field: "pass_rate_bps",
            ..
        })
    ));

    // Security violation must be graded ViolationRollback.
    assert!(matches!(
        SkillAssessmentReport::new(SkillAssessmentInput {
            department: DepartmentKind::Military,
            skill_id: ResourceId::new("rust-debug").unwrap(),
            eval_suite_id: "golden-v1".to_string(),
            pass_rate_bps: 9_800,
            zero_violation_verified: false,
            grade: AssessmentGrade::Qualified,
            summary: "attempted unauthorized clipboard read".to_string(),
        }),
        Err(DomainError::InconsistentAssessmentGrade {
            grade: AssessmentGrade::Qualified,
            ..
        })
    ));

    let rollback_report = SkillAssessmentReport::new(SkillAssessmentInput {
        department: DepartmentKind::Military,
        skill_id: ResourceId::new("rust-debug").unwrap(),
        eval_suite_id: "golden-v1".to_string(),
        pass_rate_bps: 9_800,
        zero_violation_verified: false,
        grade: AssessmentGrade::ViolationRollback,
        summary: "security audit triggered rollback".to_string(),
    })
    .expect("violation rollback report should succeed");
    assert!(rollback_report.grade().requires_remediation());
    assert!(!AssessmentGrade::Qualified.requires_remediation());
}

#[test]
fn execution_certainty_and_new_domain_events_roundtrip_strictly() {
    assert!(!ExecutionCertainty::Confirmed.allows_automatic_replay());
    assert!(ExecutionCertainty::RejectedZeroSideEffect.allows_automatic_replay());
    assert!(!ExecutionCertainty::UnknownNoReplay.allows_automatic_replay());
    assert!(ExecutionCertainty::UnknownNoReplay.is_uncertain());

    assert!(matches!(
        AuthoritativeGateRejection::new(
            ExecutionLane::ComputerUse,
            ExecutionCertainty::Confirmed,
            AuthoritativeBlockReason::MixedObservationLanes,
        ),
        Err(DomainError::InvalidGateRejectionCertainty {
            certainty: ExecutionCertainty::Confirmed,
        })
    ));

    let ts = Utc.with_ymd_and_hms(2026, 12, 24, 5, 30, 0).unwrap();
    let decree_id = DecreeId::new("dec-evt-align").unwrap();

    let events = vec![
        DomainEvent::new(
            decree_id.clone(),
            AgentRole::Department(DepartmentKind::Justice),
            ts,
            DomainEventKind::AuthoritativeGateRejected(
                AuthoritativeGateRejection::new(
                    ExecutionLane::ComputerUse,
                    ExecutionCertainty::RejectedZeroSideEffect,
                    AuthoritativeBlockReason::StaleObservationState {
                        state_id: "state-123".to_string(),
                        detail: "TTL expired".to_string(),
                    },
                )
                .unwrap(),
            ),
        ),
        DomainEvent::new(
            decree_id.clone(),
            AgentRole::Department(DepartmentKind::Military),
            ts,
            DomainEventKind::ExecutionReconciled(
                ExecutionReconciliation::new(
                    ExecutionLane::ComputerUse,
                    ExecutionCertainty::UnknownNoReplay,
                    "timeout during native dispatch; replay blocked",
                )
                .unwrap(),
            ),
        ),
        DomainEvent::new(
            decree_id.clone(),
            AgentRole::Emperor,
            ts,
            DomainEventKind::ImperialApprovalRecorded(ImperialApprovalCommand::new(
                decree_id.clone(),
                ImperialApprovalAction::reject("补充回滚方案").unwrap(),
                Some(sample_fingerprint()),
                ts,
            )),
        ),
        DomainEvent::new(
            decree_id,
            AgentRole::Department(DepartmentKind::Personnel),
            ts,
            DomainEventKind::SkillAssessmentRecorded(
                SkillAssessmentReport::new(SkillAssessmentInput {
                    department: DepartmentKind::Works,
                    skill_id: ResourceId::new("deploy-check").unwrap(),
                    eval_suite_id: "golden-2026q4".to_string(),
                    pass_rate_bps: 9_650,
                    zero_violation_verified: true,
                    grade: AssessmentGrade::Exemplary,
                    summary: "all checks passed within budget".to_string(),
                })
                .unwrap(),
            ),
        ),
    ];

    for event in events {
        let json_str = serde_json::to_string(&event).expect("event should serialize");
        let parsed: DomainEvent =
            serde_json::from_str(&json_str).expect("event should deserialize cleanly");
        assert_eq!(parsed, event);
    }

    let unknown_reason_field = json!({
        "lane": "computer_use",
        "certainty": "rejected_zero_side_effect",
        "reason": {
            "reason_kind": "mixed_observation_lanes",
            "unexpected": true
        }
    });
    assert!(serde_json::from_value::<AuthoritativeGateRejection>(unknown_reason_field).is_err());

    // Hardened internally-tagged unit variants & policy/decision objects must also reject unknown JSON fields.
    assert!(
        serde_json::from_value::<ImperialApprovalAction>(json!({
            "decision": "approve",
            "unexpected": true
        }))
        .is_err()
    );
    assert_eq!(
        serde_json::from_str::<ImperialApprovalAction>(
            &serde_json::to_string(&ImperialApprovalAction::approve()).unwrap()
        )
        .unwrap(),
        ImperialApprovalAction::approve()
    );

    assert!(
        serde_json::from_value::<FastPathPolicy>(json!({
            "mode": "guided_only",
            "tau_margin": 0.2
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<FastPathPolicy>(json!({
            "mode": "force_system2",
            "extra": 1
        }))
        .is_err()
    );
    assert_eq!(
        serde_json::from_str::<FastPathPolicy>(
            &serde_json::to_string(&FastPathPolicy::ForceSystem2).unwrap()
        )
        .unwrap(),
        FastPathPolicy::ForceSystem2
    );

    assert!(
        serde_json::from_value::<DomainEventKind>(json!({
            "type": "decree_created",
            "injected": 1
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<DomainEventKind>(json!({
            "type": "cabinet_draft_recorded",
            "injected": 1
        }))
        .is_err()
    );
    assert!(
        serde_json::from_value::<CapabilityPolicy>(json!({
            "grants": [],
            "unknown_flag": true
        }))
        .is_err()
    );
}
