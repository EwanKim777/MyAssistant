//! 角色感知的 9 态奏章状态机模块。
//!
//! 1:1 复刻并强化原 Python 阶段 02/03 的三大状态流转不变量：
//! 1. **结构合法边（`ALLOWED_TRANSITIONS`）**：定义 9 个状态间的有向流转图，终态出度恒为 0；
//! 2. **责任角色约束（`TRANSITION_ACTORS`）**：明确每条合法迁移边唯一允许触发的智能体角色
//!    （例如 `Drafted -> Approved` 仅限皇帝，`Approved -> Executing` 仅限六部）；
//! 3. **皇帝取消特权**：任意非终态旨意均可由 `AgentRole::Emperor` 迁移至 `Cancelled`，
//!    其余角色一概禁止发起取消。
//!
//! 所有状态推进统一经由 [`transition_decree`] / [`transition_decree_at`] 执行，
//! 原子化返回 `(更新后的 Decree, StateChange, DomainEvent)`。

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};

use crate::error::DomainError;
use crate::events::{DomainEvent, DomainEventKind};
use crate::models::{AgentRole, Decree, DecreeStatus, DepartmentKind, StateChange, utc_now};

/// 返回从 `current` 出发在结构上可达的常规目标状态集合。
///
/// 该函数对应原 Python `ALLOWED_TRANSITIONS` 映射表，暂不校验操作者角色，
/// 也不包含“任意非终态 -> `Cancelled`”的皇帝特权取消边。
pub fn allowed_status_targets(current: DecreeStatus) -> BTreeSet<DecreeStatus> {
    let mut targets = BTreeSet::new();
    match current {
        DecreeStatus::Received => {
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Drafting => {
            targets.insert(DecreeStatus::Drafted);
            targets.insert(DecreeStatus::Failed);
        }
        DecreeStatus::Drafted => {
            targets.insert(DecreeStatus::Approved);
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Approved => {
            targets.insert(DecreeStatus::Executing);
        }
        DecreeStatus::Executing => {
            targets.insert(DecreeStatus::Reporting);
            targets.insert(DecreeStatus::Failed);
            targets.insert(DecreeStatus::Drafted);
        }
        DecreeStatus::Reporting => {
            targets.insert(DecreeStatus::Completed);
        }
        DecreeStatus::Failed => {
            targets.insert(DecreeStatus::Drafting);
        }
        DecreeStatus::Completed | DecreeStatus::Cancelled => {}
    }
    targets
}

/// 返回有权触发 `(current -> target)` 状态迁移的所有 [`AgentRole`] 集合。
///
/// 整合原 Python `TRANSITION_ACTORS` 映射与皇帝非终态取消特权：
/// - `Cancelled` 仅当 `current` 非终态时返回 `{Emperor}`，否则返回空集；
/// - 其余边按法定责任角色返回对应集合（六部环节对全部 6 个部门开放）。
pub fn allowed_transition_actors(
    current: DecreeStatus,
    target: DecreeStatus,
) -> BTreeSet<AgentRole> {
    let mut actors = BTreeSet::new();
    // 取消迁移优先单独判定：仅限非终态且仅允许皇帝本人触发。
    if target == DecreeStatus::Cancelled {
        if !current.is_terminal() {
            actors.insert(AgentRole::Emperor);
        }
        return actors;
    }

    match (current, target) {
        (DecreeStatus::Received, DecreeStatus::Drafting)
        | (DecreeStatus::Drafting, DecreeStatus::Drafted)
        | (DecreeStatus::Drafting, DecreeStatus::Failed)
        | (DecreeStatus::Failed, DecreeStatus::Drafting) => {
            actors.insert(AgentRole::Cabinet);
        }
        (DecreeStatus::Drafted, DecreeStatus::Approved)
        | (DecreeStatus::Drafted, DecreeStatus::Drafting) => {
            actors.insert(AgentRole::Emperor);
        }
        (DecreeStatus::Approved, DecreeStatus::Executing)
        | (DecreeStatus::Executing, DecreeStatus::Reporting)
        | (DecreeStatus::Executing, DecreeStatus::Failed)
        | (DecreeStatus::Executing, DecreeStatus::Drafted) => {
            for dept in DepartmentKind::ALL {
                actors.insert(AgentRole::Department(dept));
            }
        }
        (DecreeStatus::Reporting, DecreeStatus::Completed) => {
            actors.insert(AgentRole::Herald);
        }
        _ => {}
    }

    actors
}

/// 返回指定状态 `current` 在给定 `actor` 视角下允许跃迁的全部目标状态集合。
///
/// - 当 `actor` 为 `None` 时，退回纯结构视图（等价于 [`allowed_status_targets`]）；
/// - 当 `actor` 为 `Some(role)` 时，仅保留该角色有权触发的边；若 `role == Emperor`
///   且 `current` 为非终态，额外并入 [`DecreeStatus::Cancelled`]。
pub fn allowed_transitions(
    current: DecreeStatus,
    actor: Option<AgentRole>,
) -> BTreeSet<DecreeStatus> {
    let Some(actor) = actor else {
        return allowed_status_targets(current);
    };

    let mut transitions: BTreeSet<DecreeStatus> = allowed_status_targets(current)
        .into_iter()
        .filter(|&target| allowed_transition_actors(current, target).contains(&actor))
        .collect();

    if actor == AgentRole::Emperor && !current.is_terminal() {
        transitions.insert(DecreeStatus::Cancelled);
    }
    transitions
}

/// 判断指定操作者 `actor` 是否被允许执行 `current -> target` 迁移。
///
/// 与阶段 03 `can_transition` 保持一致：未指定操作者（`actor == None`）时固定返回 `false`。
pub fn can_transition(
    current: DecreeStatus,
    target: DecreeStatus,
    actor: Option<AgentRole>,
) -> bool {
    let Some(actor) = actor else {
        return false;
    };
    allowed_transition_actors(current, target).contains(&actor)
}

/// 校验 `(current -> target)` 迁移对 `actor` 是否合法，失败时返回精确语义的 [`DomainError`]。
///
/// 四级失败原因按严格优先级依次判定（与阶段 03 Python 状态机完全一致）：
/// 1. 非皇帝尝试迁移至 `Cancelled` -> [`DomainError::OnlyEmperorCanCancel`]（即便源状态为终态也优先拦截非皇帝取消）；
/// 2. 源状态已是终态 -> [`DomainError::TransitionFromTerminal`]；
/// 3. 该状态对不存在任何合法责任角色（结构无边） -> [`DomainError::InvalidStatusTransition`]；
/// 4. 迁移边存在但操作者角色不匹配 -> [`DomainError::UnauthorizedTransitionActor`]。
pub fn ensure_transition(
    current: DecreeStatus,
    target: DecreeStatus,
    actor: AgentRole,
) -> Result<(), DomainError> {
    let allowed_actors = allowed_transition_actors(current, target);
    if allowed_actors.contains(&actor) {
        return Ok(());
    }

    // 1. 优先拦截非皇帝角色的取消意图。
    if target == DecreeStatus::Cancelled && actor != AgentRole::Emperor {
        return Err(DomainError::OnlyEmperorCanCancel);
    }

    // 2. 终态（Completed / Cancelled）出度恒为空。
    if current.is_terminal() {
        return Err(DomainError::TransitionFromTerminal { status: current });
    }

    // 3. 结构上不存在从 current 到 target 的迁移边。
    if allowed_actors.is_empty() {
        return Err(DomainError::InvalidStatusTransition {
            from: current,
            to: target,
        });
    }

    // 4. 迁移边存在，但传入的 actor 无权执行。
    Err(DomainError::UnauthorizedTransitionActor {
        actor,
        from: current,
        to: target,
    })
}

/// 使用当前 UTC 时间戳推进旨意状态，原子产出 `(Decree, StateChange, DomainEvent)`。
pub fn transition_decree(
    decree: &Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<&str>,
) -> Result<(Decree, StateChange, DomainEvent), DomainError> {
    transition_decree_at(decree, new_status, actor, reason, utc_now())
}

/// 使用显式指定的时间戳 `changed_at` 推进旨意状态（确定性版本，便于单测与事件回放）。
///
/// 依次校验：
/// 1. 状态机流转边与责任角色合法性（[`ensure_transition`]）；
/// 2. 迁移时间戳不早于旨意当前 `updated_at`（`Decree::with_transitioned_status`）；
/// 3. `StateChange` 与不可变 `DomainEvent` 审计记录构造（含可选 `reason` 非空裁剪）。
pub fn transition_decree_at(
    decree: &Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<&str>,
    changed_at: DateTime<Utc>,
) -> Result<(Decree, StateChange, DomainEvent), DomainError> {
    ensure_transition(decree.status(), new_status, actor)?;

    let updated_decree = decree.with_transitioned_status(new_status, changed_at)?;
    let state_change = StateChange::new(
        decree.decree_id().clone(),
        decree.status(),
        new_status,
        actor,
        reason,
        changed_at,
    )?;
    let event = DomainEvent::new(
        decree.decree_id().clone(),
        actor,
        changed_at,
        DomainEventKind::DecreeStatusChanged(state_change.clone()),
    );

    Ok((updated_decree, state_change, event))
}
