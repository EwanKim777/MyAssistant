use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use chrono::{Duration, TimeZone, Utc};
use kernel_domain::{
    AgentIdentity, AgentRole, CabinetDraft, CabinetDraftInput, CapabilityGrant, CapabilityPolicy,
    CapabilityScope, CommunicationEndpoint, Decree, DecreeId, DecreeParts, DecreeStatus,
    DepartmentKind, DomainError, DomainEvent, DomainEventKind, GovernanceStage, ResourceKind,
    ReviewVerdict, SanitizedDecree, StateChange, SubTask, SystemEndpoint, allowed_recipients,
    can_send, can_transition, ensure_can_send, evaluate_communication, transition_decree,
    transition_decree_at, utc_now,
};
use serde_json::json;

fn build_sanitized() -> SanitizedDecree {
    SanitizedDecree::new(
        "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]",
        "登录模块重构",
        "重构现有登录模块",
        "登录模块重构",
        ["C:\\Users\\code\\main.py"],
        BTreeMap::from([("priority".to_string(), "urgent".to_string())]),
    )
    .expect("valid sanitized decree")
}

fn build_decree(status: DecreeStatus) -> Decree {
    Decree::from_sanitized(&build_sanitized(), Some(status))
}

#[test]
fn sanitized_decree_deduplicates_paths() {
    let sanitized = SanitizedDecree::new(
        "请帮我处理登录模块",
        "登录模块重构",
        "重构现有登录模块",
        "登录模块重构",
        ["C:\\Users\\code\\main.py", "C:\\Users\\code\\main.py", "  "],
        BTreeMap::new(),
    )
    .expect("valid sanitized decree");

    assert_eq!(sanitized.extracted_paths(), &["C:\\Users\\code\\main.py"]);
}

#[test]
fn sanitized_decree_trims_required_fields_and_metadata() {
    let sanitized = SanitizedDecree::new(
        "  请帮我处理登录模块  ",
        " 登录模块重构 ",
        " 重构现有登录模块 ",
        " 登录模块重构 ",
        Vec::<&str>::new(),
        BTreeMap::from([
            (" priority ".to_string(), " urgent ".to_string()),
            ("owner".to_string(), "   ".to_string()),
            ("   ".to_string(), "ignored".to_string()),
        ]),
    )
    .expect("valid sanitized decree");

    assert_eq!(sanitized.raw_message(), "请帮我处理登录模块");
    assert_eq!(sanitized.title(), "登录模块重构");
    assert_eq!(sanitized.note(), "重构现有登录模块");
    assert_eq!(sanitized.cleaned_text(), "登录模块重构");
    assert_eq!(
        sanitized.extracted_metadata(),
        &BTreeMap::from([("priority".to_string(), "urgent".to_string())])
    );
}

#[test]
fn sanitized_decree_rejects_blank_required_fields_after_strip() {
    let err = SanitizedDecree::new(
        "   ",
        "登录模块重构",
        "重构现有登录模块",
        "登录模块重构",
        Vec::<&str>::new(),
        BTreeMap::new(),
    )
    .expect_err("blank raw_message must fail");

    assert_eq!(
        err,
        DomainError::BlankField {
            field: "raw_message"
        }
    );
}

#[test]
fn decree_from_sanitized_populates_domain_fields() {
    let decree = build_decree(DecreeStatus::Received);

    assert_eq!(decree.status(), DecreeStatus::Received);
    assert_eq!(decree.title(), "登录模块重构");
    assert_eq!(decree.note(), "重构现有登录模块");
    assert_eq!(
        decree.extracted_metadata(),
        &BTreeMap::from([("priority".to_string(), "urgent".to_string())])
    );
    assert_eq!(decree.updated_at(), decree.created_at());
    assert_eq!(decree.decree_id().as_str().len(), 32);
}

#[test]
fn decree_rejects_reversed_timestamps_and_unknown_json_fields() {
    let created_at = Utc.with_ymd_and_hms(2026, 12, 17, 10, 0, 0).unwrap();
    let updated_at = created_at - Duration::seconds(5);

    let err = Decree::from_parts(DecreeParts {
        decree_id: DecreeId::new("decree-1").unwrap(),
        raw_message: "raw".to_string(),
        title: "title".to_string(),
        note: "note".to_string(),
        status: DecreeStatus::Received,
        extracted_paths: vec![],
        extracted_metadata: BTreeMap::new(),
        created_at,
        updated_at,
    })
    .expect_err("updated_at earlier than created_at must fail");

    assert_eq!(
        err,
        DomainError::InvalidTimestampOrder {
            created_at,
            updated_at
        }
    );

    let unknown_field_json = json!({
        "raw_message": "msg",
        "title": "title",
        "note": "note",
        "cleaned_text": "msg",
        "unexpected_extra": true
    });
    assert!(serde_json::from_value::<SanitizedDecree>(unknown_field_json).is_err());

    let bad_decree_json = json!({
        "raw_message": "msg",
        "title": "title",
        "note": "note",
        "created_at": "2026-12-17T10:00:00Z",
        "updated_at": "2026-12-17T09:59:59Z"
    });
    assert!(serde_json::from_value::<Decree>(bad_decree_json).is_err());
}

#[test]
fn state_change_rejects_noop_and_system_endpoint_deserialization() {
    let err = StateChange::new(
        DecreeId::new("decree-1").unwrap(),
        DecreeStatus::Received,
        DecreeStatus::Received,
        AgentRole::Emperor,
        None,
        utc_now(),
    )
    .expect_err("noop transition must fail");

    assert_eq!(
        err,
        DomainError::NoopStateChange {
            status: DecreeStatus::Received
        }
    );

    // SystemEndpoint ("arq" / "task_queue") cannot deserialize as AgentRole actor.
    for raw_actor in ["arq", "task_queue"] {
        let payload = json!({
            "decree_id": "decree-2",
            "from_status": "received",
            "to_status": "drafting",
            "actor": raw_actor
        });
        assert!(serde_json::from_value::<StateChange>(payload).is_err());
    }
}

#[test]
fn system_endpoint_deserializes_legacy_arq_alias() {
    let endpoint: CommunicationEndpoint =
        serde_json::from_value(json!("arq")).expect("legacy 'arq' alias should deserialize");
    assert_eq!(
        endpoint,
        CommunicationEndpoint::System(SystemEndpoint::TaskQueue)
    );
    assert_eq!(serde_json::to_value(endpoint).unwrap(), json!("task_queue"));
}

#[test]
fn cabinet_draft_validates_subtasks_on_approved_verdict() {
    let err = CabinetDraft::new(CabinetDraftInput {
        decree_id: DecreeId::new("decree-1").unwrap(),
        title: "登录重构方案".to_string(),
        analysis: "分析完成".to_string(),
        subtasks: vec![],
        risk_assessment: "低风险".to_string(),
        self_review_notes: "自审通过".to_string(),
        verdict: ReviewVerdict::Approved,
        estimated_files: vec!["app/auth.py".to_string()],
        revision_count: 1,
    })
    .expect_err("approved draft without subtasks must fail");

    assert_eq!(err, DomainError::EmptyDraftSubtasks);

    let subtask = SubTask::new(
        "sub-1",
        "重构登录逻辑",
        "迁移并补充测试",
        DepartmentKind::Military,
        Vec::<&str>::new(),
        ["app/auth.py", "app/auth.py"],
    )
    .expect("valid subtask");

    let draft = CabinetDraft::new(CabinetDraftInput {
        decree_id: DecreeId::new("decree-1").unwrap(),
        title: "登录重构方案".to_string(),
        analysis: "分析完成".to_string(),
        subtasks: vec![subtask],
        risk_assessment: "低风险".to_string(),
        self_review_notes: "自审通过".to_string(),
        verdict: ReviewVerdict::Approved,
        estimated_files: vec![" app/auth.py ".to_string(), "app/auth.py".to_string()],
        revision_count: 1,
    })
    .expect("valid approved cabinet draft");

    assert_eq!(draft.estimated_files(), &["app/auth.py"]);
    assert_eq!(draft.subtasks()[0].department(), DepartmentKind::Military);
}

#[test]
fn allowed_recipients_match_stage02_matrix() {
    assert_eq!(
        allowed_recipients(AgentRole::Emperor.into()),
        BTreeSet::from([
            AgentRole::CrownPrince.into(),
            AgentRole::Consort.into(),
            AgentRole::Cabinet.into(),
        ])
    );

    assert_eq!(
        allowed_recipients(AgentRole::CrownPrince.into()),
        BTreeSet::from([AgentRole::Emperor.into(), SystemEndpoint::TaskQueue.into(),])
    );
}

#[test]
fn permission_denials_and_self_communication_match_stage02_examples() {
    assert!(can_send(
        AgentRole::Emperor.into(),
        AgentRole::Consort.into()
    ));
    assert!(can_send(
        AgentRole::Emperor.into(),
        AgentRole::Cabinet.into()
    ));
    assert!(can_send(
        AgentRole::CrownPrince.into(),
        SystemEndpoint::TaskQueue.into()
    ));
    assert!(!can_send(
        AgentRole::CrownPrince.into(),
        AgentRole::Consort.into()
    ));
    assert!(!can_send(
        AgentRole::Department(DepartmentKind::Military).into(),
        AgentRole::Emperor.into()
    ));
    assert!(!can_send(
        AgentRole::Department(DepartmentKind::Works).into(),
        AgentRole::Department(DepartmentKind::Military).into()
    ));
    assert!(!can_send(
        AgentRole::Consort.into(),
        AgentRole::Cabinet.into()
    ));

    let denied = evaluate_communication(AgentRole::CrownPrince.into(), AgentRole::Consort.into());
    assert!(!denied.allowed);
    assert!(denied.reason.contains("cannot communicate"));

    let self_comm = evaluate_communication(AgentRole::Cabinet.into(), AgentRole::Cabinet.into());
    assert!(!self_comm.allowed);
    assert!(self_comm.reason.contains("cannot communicate with itself"));

    assert!(ensure_can_send(AgentRole::Herald.into(), AgentRole::Emperor.into()).is_ok());
    assert!(matches!(
        ensure_can_send(AgentRole::Herald.into(), AgentRole::Cabinet.into()),
        Err(DomainError::PermissionDenied(_))
    ));
}

#[test]
fn agent_identity_validates_name_and_enforces_permissions() {
    assert!(matches!(
        AgentIdentity::new(AgentRole::Consort, "   ", None),
        Err(DomainError::BlankField { field: "name" })
    ));

    let agent = AgentIdentity::new(
        AgentRole::Consort,
        "  Consort  ",
        Some(PathBuf::from("data/workspaces/consort")),
    )
    .expect("valid agent identity");

    assert_eq!(agent.name(), "Consort");
    assert!(agent.can_send_to(AgentRole::Emperor));
    assert!(!agent.can_send_to(AgentRole::Cabinet));
    assert!(
        agent
            .require_can_send_to(AgentRole::Emperor)
            .unwrap()
            .allowed
    );

    assert!(matches!(
        agent.require_can_send_to(AgentRole::Cabinet),
        Err(DomainError::PermissionDenied(_))
    ));
}

#[test]
fn capability_policy_is_fail_closed_and_governance_follows_strict_sequence() {
    let file_tool = ResourceKind::tool("file_ops").unwrap();
    let policy = CapabilityPolicy::new().with_grant(CapabilityGrant {
        role: AgentRole::Department(DepartmentKind::Military),
        resource: file_tool.clone(),
        scope: CapabilityScope::WorkspaceWrite,
    });

    assert!(
        policy
            .ensure_allowed(
                AgentRole::Department(DepartmentKind::Military),
                &file_tool,
                CapabilityScope::WorkspaceWrite,
            )
            .is_ok()
    );
    assert!(matches!(
        policy.ensure_allowed(
            AgentRole::Department(DepartmentKind::Military),
            &file_tool,
            CapabilityScope::Execute,
        ),
        Err(DomainError::CapabilityDenied(_))
    ));
    assert!(matches!(
        policy.ensure_allowed(AgentRole::Consort, &file_tool, CapabilityScope::ReadOnly),
        Err(DomainError::CapabilityDenied(_))
    ));

    let s1 = GovernanceStage::ProposedByPersonnel;
    let s2 = s1
        .advance(
            GovernanceStage::AuditedByJustice,
            AgentRole::Department(DepartmentKind::Justice),
        )
        .expect("justice audits");
    let s3 = s2
        .advance(GovernanceStage::ApprovedByCabinet, AgentRole::Cabinet)
        .expect("cabinet approves");
    let s4 = s3
        .advance(
            GovernanceStage::DeployedByWorks,
            AgentRole::Department(DepartmentKind::Works),
        )
        .expect("works deploys");
    assert_eq!(s4, GovernanceStage::DeployedByWorks);

    assert!(matches!(
        s1.advance(GovernanceStage::ApprovedByCabinet, AgentRole::Cabinet),
        Err(DomainError::InvalidGovernanceTransition { .. })
    ));
    assert!(matches!(
        s1.advance(GovernanceStage::AuditedByJustice, AgentRole::Cabinet),
        Err(DomainError::UnauthorizedGovernanceActor {
            actor: AgentRole::Cabinet,
            expected: AgentRole::Department(DepartmentKind::Justice),
            stage: GovernanceStage::AuditedByJustice,
        })
    ));
}

#[test]
fn happy_path_reaches_completed_with_immutable_events() {
    let mut decree = build_decree(DecreeStatus::Received);
    let steps = [
        (DecreeStatus::Drafting, AgentRole::Cabinet),
        (DecreeStatus::Drafted, AgentRole::Cabinet),
        (DecreeStatus::Approved, AgentRole::Emperor),
        (
            DecreeStatus::Executing,
            AgentRole::Department(DepartmentKind::Military),
        ),
        (
            DecreeStatus::Reporting,
            AgentRole::Department(DepartmentKind::Military),
        ),
        (DecreeStatus::Completed, AgentRole::Herald),
    ];

    for (next_status, actor) in steps {
        let (next_decree, state_change, event) =
            transition_decree(&decree, next_status, actor, Some("step")).expect("valid transition");
        assert_eq!(next_decree.status(), next_status);
        assert_eq!(state_change.to_status(), next_status);
        assert_eq!(state_change.actor(), actor);
        assert_eq!(event.actor(), actor);
        assert!(matches!(
            event.kind(),
            DomainEventKind::DecreeStatusChanged(sc) if sc == &state_change
        ));

        let roundtrip: DomainEvent =
            serde_json::from_str(&serde_json::to_string(&event).unwrap()).unwrap();
        assert_eq!(roundtrip, event);

        decree = next_decree;
    }

    assert_eq!(decree.status(), DecreeStatus::Completed);
}

#[test]
fn reject_retry_cancel_and_wrong_actor_follow_stage03_rules() {
    assert!(can_transition(
        DecreeStatus::Drafted,
        DecreeStatus::Drafting,
        Some(AgentRole::Emperor)
    ));
    assert!(can_transition(
        DecreeStatus::Failed,
        DecreeStatus::Drafting,
        Some(AgentRole::Cabinet)
    ));
    assert!(can_transition(
        DecreeStatus::Drafting,
        DecreeStatus::Cancelled,
        Some(AgentRole::Emperor)
    ));
    assert!(can_transition(
        DecreeStatus::Failed,
        DecreeStatus::Cancelled,
        Some(AgentRole::Emperor)
    ));
    assert!(!can_transition(
        DecreeStatus::Drafting,
        DecreeStatus::Cancelled,
        Some(AgentRole::Cabinet)
    ));
    assert!(!can_transition(
        DecreeStatus::Completed,
        DecreeStatus::Cancelled,
        Some(AgentRole::Emperor)
    ));
    assert!(!can_transition(
        DecreeStatus::Drafted,
        DecreeStatus::Approved,
        None
    ));

    let drafted = build_decree(DecreeStatus::Drafted);
    assert!(can_transition(
        DecreeStatus::Drafted,
        DecreeStatus::Approved,
        Some(AgentRole::Emperor)
    ));
    assert!(!can_transition(
        DecreeStatus::Drafted,
        DecreeStatus::Approved,
        Some(AgentRole::Cabinet)
    ));

    let err = transition_decree_at(
        &drafted,
        DecreeStatus::Approved,
        AgentRole::Cabinet,
        None,
        utc_now(),
    )
    .expect_err("cabinet cannot approve drafted decree");
    assert_eq!(
        err,
        DomainError::UnauthorizedTransitionActor {
            actor: AgentRole::Cabinet,
            from: DecreeStatus::Drafted,
            to: DecreeStatus::Approved,
        }
    );
    assert_eq!(
        err.to_string(),
        "cabinet cannot transition from drafted to approved"
    );

    let received = build_decree(DecreeStatus::Received);
    let invalid = transition_decree(&received, DecreeStatus::Approved, AgentRole::Cabinet, None)
        .expect_err("received -> approved is invalid");
    assert_eq!(
        invalid,
        DomainError::InvalidStatusTransition {
            from: DecreeStatus::Received,
            to: DecreeStatus::Approved,
        }
    );
}

#[test]
fn resource_kind_enforces_normalization_and_rejects_blank_or_unknown_json() {
    assert!(matches!(
        ResourceKind::tool("   "),
        Err(DomainError::BlankField { field: "tool_id" })
    ));
    assert!(matches!(
        ResourceKind::skill(""),
        Err(DomainError::BlankField { field: "skill_id" })
    ));

    let blank_json = json!({ "kind": "tool", "id": "   " });
    assert!(serde_json::from_value::<ResourceKind>(blank_json).is_err());

    let extra_json = json!({ "kind": "tool", "id": "file_ops", "extra": 1 });
    assert!(serde_json::from_value::<ResourceKind>(extra_json).is_err());

    let padded_json = json!({ "kind": "tool", "id": "  file_ops  " });
    let parsed: ResourceKind =
        serde_json::from_value(padded_json).expect("padded resource id should normalize");
    assert_eq!(parsed.id(), "file_ops");

    let canonical = ResourceKind::tool("file_ops").unwrap();
    let policy = CapabilityPolicy::new().with_grant(CapabilityGrant {
        role: AgentRole::Department(DepartmentKind::Works),
        resource: canonical,
        scope: CapabilityScope::ReadOnly,
    });
    assert!(
        policy
            .ensure_allowed(
                AgentRole::Department(DepartmentKind::Works),
                &parsed,
                CapabilityScope::ReadOnly,
            )
            .is_ok()
    );
}

#[test]
fn capability_scope_admin_covers_all_scopes_while_others_are_strict() {
    let all_scopes = [
        CapabilityScope::ReadOnly,
        CapabilityScope::WorkspaceWrite,
        CapabilityScope::Execute,
        CapabilityScope::Admin,
    ];
    for scope in all_scopes {
        assert!(CapabilityScope::Admin.covers(scope));
    }

    assert!(CapabilityScope::ReadOnly.covers(CapabilityScope::ReadOnly));
    assert!(!CapabilityScope::ReadOnly.covers(CapabilityScope::WorkspaceWrite));
    assert!(!CapabilityScope::WorkspaceWrite.covers(CapabilityScope::ReadOnly));
    assert!(!CapabilityScope::Execute.covers(CapabilityScope::WorkspaceWrite));
    assert!(!CapabilityScope::Execute.covers(CapabilityScope::Admin));

    let tool = ResourceKind::tool("shell").unwrap();
    let policy = CapabilityPolicy::new().with_grant(CapabilityGrant {
        role: AgentRole::Department(DepartmentKind::Works),
        resource: tool.clone(),
        scope: CapabilityScope::Admin,
    });
    for scope in all_scopes {
        assert!(
            policy
                .ensure_allowed(AgentRole::Department(DepartmentKind::Works), &tool, scope)
                .is_ok()
        );
    }
}

#[test]
fn state_change_trims_valid_reason_and_rejects_blank_reason() {
    let sc = StateChange::new(
        DecreeId::new("decree-reason-1").unwrap(),
        DecreeStatus::Received,
        DecreeStatus::Drafting,
        AgentRole::Cabinet,
        Some("  ok  "),
        utc_now(),
    )
    .expect("padded non-empty reason should trim");
    assert_eq!(sc.reason(), Some("ok"));

    let err = StateChange::new(
        DecreeId::new("decree-reason-2").unwrap(),
        DecreeStatus::Received,
        DecreeStatus::Drafting,
        AgentRole::Cabinet,
        Some("   "),
        utc_now(),
    )
    .expect_err("whitespace-only reason must fail");
    assert_eq!(err, DomainError::BlankField { field: "reason" });
}

#[test]
fn decree_transition_rejects_timestamp_regression() {
    let t0 = Utc.with_ymd_and_hms(2026, 12, 17, 10, 0, 0).unwrap();
    let t1 = t0 + Duration::seconds(10);
    let t_backward = t0 + Duration::seconds(5);

    let decree = Decree::from_parts(DecreeParts {
        decree_id: DecreeId::new("decree-ts-1").unwrap(),
        raw_message: "raw".to_string(),
        title: "title".to_string(),
        note: "note".to_string(),
        status: DecreeStatus::Received,
        extracted_paths: vec![],
        extracted_metadata: BTreeMap::new(),
        created_at: t0,
        updated_at: t0,
    })
    .unwrap();

    let (drafting, _, _) = transition_decree_at(
        &decree,
        DecreeStatus::Drafting,
        AgentRole::Cabinet,
        None,
        t1,
    )
    .expect("forward transition should succeed");
    assert_eq!(drafting.updated_at(), t1);

    let regression = transition_decree_at(
        &drafting,
        DecreeStatus::Drafted,
        AgentRole::Cabinet,
        None,
        t_backward,
    )
    .expect_err("transition timestamp earlier than updated_at must fail");
    assert_eq!(
        regression,
        DomainError::TimestampRegression {
            previous_updated_at: t1,
            attempted_at: t_backward,
        }
    );

    // Monotonic equal timestamp (`t1 == t1`) and strictly forward timestamp are allowed.
    let (drafted, _, _) = transition_decree_at(
        &drafting,
        DecreeStatus::Drafted,
        AgentRole::Cabinet,
        None,
        t1,
    )
    .expect("equal timestamp transition should succeed");
    assert_eq!(drafted.updated_at(), t1);
}

#[test]
fn cabinet_draft_enforces_subtask_dag_invariants() {
    let make_draft = |subtasks: Vec<SubTask>| {
        CabinetDraft::new(CabinetDraftInput {
            decree_id: DecreeId::new("decree-dag").unwrap(),
            title: "DAG 校验".to_string(),
            analysis: "分析".to_string(),
            subtasks,
            risk_assessment: "低".to_string(),
            self_review_notes: "通过".to_string(),
            verdict: ReviewVerdict::Approved,
            estimated_files: vec![],
            revision_count: 0,
        })
    };

    // Duplicate subtask_id
    let dup = make_draft(vec![
        SubTask::new(
            "s1",
            "a",
            "d",
            DepartmentKind::Works,
            Vec::<&str>::new(),
            Vec::<&str>::new(),
        )
        .unwrap(),
        SubTask::new(
            "s1",
            "b",
            "d",
            DepartmentKind::Military,
            Vec::<&str>::new(),
            Vec::<&str>::new(),
        )
        .unwrap(),
    ]);
    assert!(matches!(dup, Err(DomainError::DuplicateSubtaskId { .. })));

    // Self-dependency
    let self_dep = make_draft(vec![
        SubTask::new(
            "s1",
            "a",
            "d",
            DepartmentKind::Works,
            ["s1"],
            Vec::<&str>::new(),
        )
        .unwrap(),
    ]);
    assert!(matches!(
        self_dep,
        Err(DomainError::SelfDependentSubtask { .. })
    ));

    // Unknown dependency
    let unknown_dep = make_draft(vec![
        SubTask::new(
            "s1",
            "a",
            "d",
            DepartmentKind::Works,
            ["missing"],
            Vec::<&str>::new(),
        )
        .unwrap(),
    ]);
    assert!(matches!(
        unknown_dep,
        Err(DomainError::UnknownSubtaskDependency { .. })
    ));

    // 2-node dependency cycle
    let cycle = make_draft(vec![
        SubTask::new(
            "s1",
            "a",
            "d",
            DepartmentKind::Works,
            ["s2"],
            Vec::<&str>::new(),
        )
        .unwrap(),
        SubTask::new(
            "s2",
            "b",
            "d",
            DepartmentKind::Military,
            ["s1"],
            Vec::<&str>::new(),
        )
        .unwrap(),
    ]);
    assert_eq!(cycle.unwrap_err(), DomainError::CyclicSubtaskDependencies);

    // Valid multi-node DAG
    let valid = make_draft(vec![
        SubTask::new(
            "s1",
            "infra",
            "setup",
            DepartmentKind::Works,
            Vec::<&str>::new(),
            Vec::<&str>::new(),
        )
        .unwrap(),
        SubTask::new(
            "s2",
            "impl",
            "code",
            DepartmentKind::Military,
            ["s1"],
            Vec::<&str>::new(),
        )
        .unwrap(),
        SubTask::new(
            "s3",
            "docs",
            "doc",
            DepartmentKind::Rites,
            ["s1", "s2"],
            Vec::<&str>::new(),
        )
        .unwrap(),
    ]);
    assert!(valid.is_ok());
}

#[test]
fn domain_event_rejects_unknown_json_fields() {
    let payload = json!({
        "event_id": "evt-1",
        "decree_id": "dec-1",
        "actor": "cabinet",
        "occurred_at": "2026-12-17T10:00:00Z",
        "kind": { "type": "decree_created" },
        "extra_field": "forbidden"
    });
    assert!(serde_json::from_value::<DomainEvent>(payload).is_err());
}
