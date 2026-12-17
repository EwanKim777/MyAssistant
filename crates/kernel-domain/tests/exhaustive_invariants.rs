use std::collections::BTreeMap;

use chrono::Duration;
use kernel_domain::{
    AgentRole, CommunicationEndpoint, Decree, DecreeStatus, DepartmentKind, DomainError,
    SanitizedDecree, SystemEndpoint, allowed_recipients, allowed_status_targets,
    allowed_transition_actors, allowed_transitions, can_send, can_transition, dedupe_paths,
    ensure_transition, evaluate_communication, normalize_string_mapping, transition_decree_at,
    utc_now,
};

#[test]
fn exhaustive_891_state_transition_triples_are_consistent() {
    assert_eq!(DecreeStatus::ALL.len(), 9);
    assert_eq!(AgentRole::ALL.len(), 11);

    let mut checked = 0usize;
    let base_sanitized = SanitizedDecree::new(
        "原始旨意",
        "标题",
        "说明",
        "清洗文本",
        ["crates/kernel-domain/src/lib.rs"],
        BTreeMap::new(),
    )
    .unwrap();

    for &from in &DecreeStatus::ALL {
        let base_decree = Decree::from_sanitized(&base_sanitized, Some(from));
        let next_ts = base_decree.created_at() + Duration::seconds(1);

        // Terminal states have zero outgoing edges.
        if from.is_terminal() {
            assert!(allowed_status_targets(from).is_empty());
            assert!(allowed_transitions(from, None).is_empty());
        }

        for &to in &DecreeStatus::ALL {
            for &actor in &AgentRole::ALL {
                checked += 1;

                let allowed_bool = can_transition(from, to, Some(actor));
                let transitions_for_actor = allowed_transitions(from, Some(actor));
                let actors_for_edge = allowed_transition_actors(from, to);

                assert_eq!(allowed_bool, transitions_for_actor.contains(&to));
                assert_eq!(allowed_bool, actors_for_edge.contains(&actor));

                // No self-transition is ever permitted.
                if from == to {
                    assert!(!allowed_bool, "self-transition must be forbidden: {from}");
                }

                // Terminal source status must reject every target and actor.
                if from.is_terminal() {
                    assert!(!allowed_bool);
                }

                // Non-emperor cancellation must always fail with OnlyEmperorCanCancel.
                if to == DecreeStatus::Cancelled && actor != AgentRole::Emperor {
                    assert_eq!(
                        ensure_transition(from, to, actor),
                        Err(DomainError::OnlyEmperorCanCancel)
                    );
                }

                let check = ensure_transition(from, to, actor);
                let exec = transition_decree_at(&base_decree, to, actor, Some("audit"), next_ts);

                if allowed_bool {
                    assert!(check.is_ok());
                    let (updated, sc, ev) = exec.expect("allowed transition must succeed");
                    assert_eq!(updated.status(), to);
                    assert_eq!(updated.updated_at(), next_ts);
                    assert_eq!(sc.from_status(), from);
                    assert_eq!(sc.to_status(), to);
                    assert_eq!(sc.actor(), actor);
                    assert_eq!(ev.actor(), actor);
                } else {
                    assert!(check.is_err());
                    assert_eq!(
                        exec.expect_err("disallowed transition must fail"),
                        check.unwrap_err()
                    );
                }
            }
        }
    }

    assert_eq!(checked, 891);
}

#[test]
fn exhaustive_144_communication_endpoint_pairs_enforce_matrix_invariants() {
    assert_eq!(CommunicationEndpoint::ALL.len(), 12);

    let mut checked = 0usize;
    for &sender in &CommunicationEndpoint::ALL {
        let recipients = allowed_recipients(sender);

        // TaskQueue is receive-only.
        if sender == CommunicationEndpoint::System(SystemEndpoint::TaskQueue) {
            assert!(recipients.is_empty());
        }

        for &recipient in &CommunicationEndpoint::ALL {
            checked += 1;

            let decision = evaluate_communication(sender, recipient);
            assert_eq!(decision.allowed, can_send(sender, recipient));

            if sender == recipient {
                assert!(!decision.allowed);
            } else {
                assert_eq!(decision.allowed, recipients.contains(&recipient));
            }

            // No lateral department-to-department communication is ever allowed.
            if let (
                CommunicationEndpoint::Agent(AgentRole::Department(d1)),
                CommunicationEndpoint::Agent(AgentRole::Department(d2)),
            ) = (sender, recipient)
            {
                assert!(
                    !decision.allowed,
                    "lateral department communication must be denied: {d1} -> {d2}"
                );
            }
        }
    }

    assert_eq!(checked, 144);
}

#[test]
fn normalization_is_idempotent_and_json_roundtrips_preserve_invariants() {
    let samples = [
        (
            "  重构 兵部 模块  ",
            " 兵部重构 ",
            " 补充单元测试 ",
            vec![" b.rs ", "a.rs", "b.rs", "  ", " c/d.rs "],
            vec![
                (" priority ", " urgent "),
                ("empty_val", "   "),
                ("  ", "x"),
            ],
        ),
        (
            "\tFix login\n",
            "Fix login",
            "Update handler",
            vec!["src/main.rs", "src/main.rs", "src/lib.rs"],
            vec![("owner", "military"), ("tag", "security")],
        ),
    ];

    for (raw_msg, title, note, paths, meta_pairs) in samples {
        let meta: BTreeMap<String, String> = meta_pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();

        let sanitized =
            SanitizedDecree::new(raw_msg, title, note, raw_msg, paths.clone(), meta.clone())
                .expect("valid sample");

        // Second pass of normalization must be strictly idempotent.
        assert_eq!(
            dedupe_paths(sanitized.extracted_paths()),
            sanitized.extracted_paths()
        );
        assert_eq!(
            normalize_string_mapping(sanitized.extracted_metadata().clone()),
            *sanitized.extracted_metadata()
        );

        let sanitized_json = serde_json::to_string(&sanitized).unwrap();
        let sanitized_back: SanitizedDecree = serde_json::from_str(&sanitized_json).unwrap();
        assert_eq!(sanitized_back, sanitized);

        let decree = Decree::from_sanitized(&sanitized, None);
        let decree_json = serde_json::to_string(&decree).unwrap();
        let decree_back: Decree = serde_json::from_str(&decree_json).unwrap();
        assert_eq!(decree_back, decree);
    }

    // All 6 DepartmentKind values map consistently under AgentRole.
    for dept in DepartmentKind::ALL {
        let role = AgentRole::Department(dept);
        assert!(role.is_department());
        assert_eq!(role.department_kind(), Some(dept));
        assert_eq!(role.category_str(), "department");
    }

    let _now = utc_now();
}
