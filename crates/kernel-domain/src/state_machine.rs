//! 角色感知的 9 态奏章状态机模块。
//!
//! # 模块详细描述
//! 本模块 1:1 复刻并强化原 Python 阶段 02/03（`app/core/state_machine.py`）的三大状态流转不变量，
//! 经 `tests/exhaustive_invariants.rs` 对全部 `9 × 9 × 11 = 891` 个 `(from, to, actor)` 三元组做数学穷举验证：
//! 1. **结构合法边（`ALLOWED_TRANSITIONS`）**：定义 9 个 [`DecreeStatus`] 之间的有向流转图；
//!    不存在任何原地自环（`from == to` 恒拒绝），终态（`Completed` / `Cancelled`）出度恒为 `0`；
//! 2. **法定责任角色约束（`TRANSITION_ACTORS`）**：每条合法迁移边绑定唯一有权触发的 [`AgentRole`] 集合：
//!    - 内阁（`Cabinet`）：`Received -> Drafting`、`Drafting -> Drafted | Failed`、`Failed -> Drafting`；
//!    - 皇帝（`Emperor`）：`Drafted -> Approved | Drafting`（批红准奏或驳回重拟）；
//!    - 六部（`Department(_)`）：`Approved -> Executing`、`Executing -> Reporting | Failed | Drafted`；
//!    - 早朝官（`Herald`）：`Reporting -> Completed`；
//! 3. **皇帝非终态取消特权**：任意非终态旨意均可由 `AgentRole::Emperor` 直接迁移至 `Cancelled`，
//!    任何非皇帝角色尝试向 `Cancelled` 迁移均优先以 [`DomainError::OnlyEmperorCanCancel`] 拦截。
//!
//! > **Phase 2 编排层对接提示**：`Approved -> Executing` 与 `Executing -> Reporting | Failed | Drafted`
//! > 的法定 `actor` 为具体执行部门 `AgentRole::Department(kind)`（而非 `AgentRole::Cabinet`）。
//! > 外层 `CourtOrchestrationLoop` 按 DAG 分派首波六部任务或汇总完结时，应以对应承接部门身份记录状态跃迁。
//!
//! # 调用与依赖关系
//! - **引用了什么**：
//!   - 外部库：`chrono::{DateTime, Utc}`、`std::collections::BTreeSet`；
//!   - 本 Crate 内部：[`crate::error::DomainError`]、[`crate::events::{DomainEvent, DomainEventKind}`]、
//!     [`crate::models::{AgentRole, Decree, DecreeStatus, DepartmentKind, StateChange, utc_now}`]（含 `pub(crate)` 方法 `Decree::with_transitioned_status`）。
//! - **被什么引用**：
//!   - 集成测试 `tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`；
//!   - 下游 `kernel-harness::CourtOrchestrationLoop`（唯一状态推进总控）与 `kernel-gateway`（状态可操作性查询）。

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};

use crate::error::DomainError;
use crate::events::{DomainEvent, DomainEventKind};
use crate::models::{AgentRole, Decree, DecreeStatus, DepartmentKind, StateChange, utc_now};

/// 返回从 `current` 出发在常规状态流转图上结构可达的目标状态集合（纯拓扑视图）。
///
/// # 详细描述
/// 对应原 Python `ALLOWED_TRANSITIONS` 静态邻接表：仅描述常规工作流中的有向边，
/// **不校验**操作者角色，也**不包含**“任意非终态 -> `Cancelled`”的皇帝特权取消边。
/// 当 `current` 为终态（`Completed` 或 `Cancelled`）时固定返回空集。
///
/// # 参数
/// - `current`：当前旨意所处的 [`DecreeStatus`]。
///
/// # 返回值
/// - `BTreeSet<DecreeStatus>`：按枚举定义序排列的常规可达下一状态集合（`0` 至 `3` 个元素，永不失败）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DecreeStatus`]。
/// - **被什么引用**：
///   - 本模块：[`allowed_transitions`]；
///   - 集成测试：`tests/exhaustive_invariants.rs`（校验终态出度为 `0`）；
///   - 下游 Crate：`kernel-harness` / `kernel-gateway`（无特定角色上下文时的流程拓扑展示）。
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
/// # 详细描述
/// 统一收口“状态边是否存在”与“谁有权触发该边”两层规则（对应 Python `TRANSITION_ACTORS` + 皇帝取消特权）：
/// 1. 若 `target == DecreeStatus::Cancelled`：仅当 `!current.is_terminal()` 时返回 `{AgentRole::Emperor}`，
///    若 `current` 已是 `Completed` 或 `Cancelled`（含 `Cancelled -> Cancelled` 自环）则返回空集；
/// 2. 其余常规迁移边按内阁制职责返回对应角色集合（其中六部执行环节展开为 [`DepartmentKind::ALL`] 全部 6 个具体部门）；
/// 3. 对任何非法边或原地迁移（`current == target`），返回空集。
///
/// # 参数
/// - `current`：迁移前的源状态 [`DecreeStatus`]。
/// - `target`：试图跃迁到达的目标状态 [`DecreeStatus`]。
///
/// # 返回值
/// - `BTreeSet<AgentRole>`：被授权触发该迁移的角色有序集合；为空集即表示任何角色均不可执行该迁移。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DecreeStatus::is_terminal`]、[`DepartmentKind::ALL`]、[`AgentRole`]。
/// - **被什么引用**：
///   - 本模块：[`allowed_transitions`]、[`can_transition`]、[`ensure_transition`]（状态机全部判定入口的共同真值底座）；
///   - 集成测试：`tests/exhaustive_invariants.rs`（891 三元组交叉一致性校验）。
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

/// 返回指定源状态 `current` 在给定操作者 `actor` 视角下允许到达的全部目标状态集合。
///
/// # 详细描述
/// - 当 `actor` 为 `None` 时：退回不带角色过滤的常规拓扑视图，完全等价于 [`allowed_status_targets`]；
/// - 当 `actor` 为 `Some(role)` 时：从 [`allowed_status_targets`] 中筛出 `role` 有权触发的目标状态；
///   若 `role == AgentRole::Emperor` 且 `current` 为非终态，额外并入 [`DecreeStatus::Cancelled`]。
///
/// # 参数
/// - `current`：当前旨意所处的 [`DecreeStatus`]。
/// - `actor`：可选的查询角色视角 `Option<AgentRole>`。
///
/// # 返回值
/// - `BTreeSet<DecreeStatus>`：该视角下所有合法下一状态的有序集合。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`allowed_status_targets`]、[`allowed_transition_actors`]、[`DecreeStatus::is_terminal`]。
/// - **被什么引用**：
///   - 集成测试：`tests/exhaustive_invariants.rs`；
///   - 下游 Crate：`kernel-gateway` / Web 控制台（计算当前角色在界面上可点击的审批或流转动作）。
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

/// 轻量级布尔判断：检查操作者 `actor` 是否被允许执行 `current -> target` 状态迁移。
///
/// # 详细描述
/// 与原 Python 阶段 02/03 `can_transition` 语义严格一致：任何真实状态迁移必须具备明确责任人，
/// 因此当 `actor` 传 `None` 时固定返回 `false`（默认拒绝）。
///
/// # 参数
/// - `current`：迁移前的源状态 [`DecreeStatus`]。
/// - `target`：目标状态 [`DecreeStatus`]。
/// - `actor`：可选责任角色 `Option<AgentRole>`。
///
/// # 返回值
/// - `true`：`actor` 为 `Some(role)` 且 `role` 在 [`allowed_transition_actors(current, target)`](allowed_transition_actors) 集合内；
/// - `false`：`actor` 为 `None`，或该边不存在，或该角色无权触发。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`allowed_transition_actors`]。
/// - **被什么引用**：
///   - 集成测试：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`；
///   - 下游 Crate：`kernel-harness`（非抛错条件分支预检）。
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

/// 强制校验 `(current -> target)` 状态迁移对 `actor` 是否合法，违规时返回精确分级的 [`DomainError`]。
///
/// # 详细描述
/// 若 `(current, target, actor)` 不在合法集合中，按以下**严格四级优先级**依次归因（与 Python 阶段 03 完全一致）：
/// 1. `target == Cancelled && actor != Emperor` -> [`DomainError::OnlyEmperorCanCancel`]
///    （即使 `current` 已是终态，也优先定性为非皇帝越权取消，供刑部精准审计）；
/// 2. `current.is_terminal()` -> [`DomainError::TransitionFromTerminal`]；
/// 3. `allowed_transition_actors(current, target).is_empty()` -> [`DomainError::InvalidStatusTransition`]（结构无边或自环）；
/// 4. 其余情况（边存在但角色不符） -> [`DomainError::UnauthorizedTransitionActor`]。
///
/// # 参数
/// - `current`：迁移前的源状态 [`DecreeStatus`]。
/// - `target`：目标状态 [`DecreeStatus`]。
/// - `actor`：发起本次迁移的具体智能体角色 [`AgentRole`]。
///
/// # 返回值
/// - `Ok(())`：状态迁移边存在且 `actor` 具备法定触发权限。
/// - `Err(DomainError)`：按上述四级优先级返回对应的强类型状态机错误变体。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`allowed_transition_actors`]、[`DecreeStatus::is_terminal`]、[`DomainError`]。
/// - **被什么引用**：
///   - 本模块：[`transition_decree_at`]；
///   - 集成测试：`tests/exhaustive_invariants.rs`；
///   - 下游 Crate：`kernel-harness::PolicyGate`（状态推进前置护栏）。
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

/// 使用当前系统 UTC 时间戳执行旨意状态迁移，原子产出 `(新 Decree, StateChange, DomainEvent)`。
///
/// # 详细描述
/// [`transition_decree_at`] 的实时时钟便捷封装：自动获取 [`utc_now()`] 作为迁移时间点。
/// 原 `decree` 保持不可变借用，若任一校验失败则原实体与系统状态零副作用。
///
/// # 参数
/// - `decree`：待迁移的当前旨意实体只读引用 `&Decree`。
/// - `new_status`：期望进入的目标状态 [`DecreeStatus`]。
/// - `actor`：执行本次迁移的责任角色 [`AgentRole`]。
/// - `reason`：可选的迁移原因说明 `Option<&str>`（若为 `Some`，将自动裁剪首尾空白并拒绝纯空白串）。
///
/// # 返回值
/// - `Ok((Decree, StateChange, DomainEvent))`：
///   1. 状态已更新为 `new_status`、`updated_at` 已推进的新 [`Decree`] 副本；
///   2. 记录 `(from_status -> to_status, actor, reason, changed_at)` 的 [`StateChange`]；
///   3. 载荷为 [`DomainEventKind::DecreeStatusChanged`] 的不可变审计事件 [`DomainEvent`]。
/// - `Err(DomainError)`：当迁移边/角色非法、系统时钟回拨导致时间戳早于 `decree.updated_at()`、或 `reason` 为纯空白字符串时返回。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`transition_decree_at`]、[`utc_now`]。
/// - **被什么引用**：
///   - 集成测试：`tests/domain_contracts.rs`；
///   - 下游 Crate：`kernel-harness::CourtOrchestrationLoop`（线上实时状态推进主入口）。
pub fn transition_decree(
    decree: &Decree,
    new_status: DecreeStatus,
    actor: AgentRole,
    reason: Option<&str>,
) -> Result<(Decree, StateChange, DomainEvent), DomainError> {
    transition_decree_at(decree, new_status, actor, reason, utc_now())
}

/// 使用显式注入的 UTC 时间戳 `changed_at` 执行确定性旨意状态迁移，原子产出三元组。
///
/// # 详细描述
/// 全系统唯一能调用 `Decree::with_transitioned_status`（`pub(crate)`）推进旨意状态的权威函数。
/// 按顺序执行三道原子校验，任一步失败均直接中止且不产生部分产物：
/// 1. 调用 [`ensure_transition`] 校验 `(decree.status() -> new_status, actor)` 权限与图结构；
/// 2. 调用 `Decree::with_transitioned_status` 校验时间单调不倒流（`changed_at >= decree.updated_at()`）；
/// 3. 构造 [`StateChange`]（校验非原地变更与可选 `reason` 非空白）及绑定同一 `decree_id`、`actor`、`changed_at` 的 [`DomainEvent`]。
///
/// # 参数
/// - `decree`：待迁移的当前旨意实体只读引用 `&Decree`。
/// - `new_status`：期望进入的目标状态 [`DecreeStatus`]。
/// - `actor`：执行本次迁移的责任角色 [`AgentRole`]。
/// - `reason`：可选的迁移说明 `Option<&str>`（`None` 表示无附加说明；`Some("...")` 会自动裁剪并拒绝纯空白）。
/// - `changed_at`：显式指定的迁移发生时间 `DateTime<Utc>`（用于单测固定时钟、检查点恢复与事件溯源回放）。
///
/// # 返回值
/// - `Ok((Decree, StateChange, DomainEvent))`：状态已推进的新 [`Decree`]、[`StateChange`] 审计记录与 [`DomainEvent`] 信封。
/// - `Err(DomainError)`：
///   - [`DomainError::OnlyEmperorCanCancel`] / [`DomainError::TransitionFromTerminal`] /
///     [`DomainError::InvalidStatusTransition`] / [`DomainError::UnauthorizedTransitionActor`]（状态机校验未过）；
///   - [`DomainError::TimestampRegression`]（`changed_at < decree.updated_at()`）；
///   - [`DomainError::BlankField`]（`reason` 为 `Some("   ")` 纯空白字符串）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ensure_transition`]、`Decree::with_transitioned_status`、[`StateChange::new`]、
///   [`DomainEvent::new`]、[`DomainEventKind::DecreeStatusChanged`]。
/// - **被什么引用**：
///   - 本模块：[`transition_decree`]；
///   - 集成测试：`tests/domain_contracts.rs`、`tests/exhaustive_invariants.rs`；
///   - 下游 Crate：`kernel-harness`（确定性回放测试与状态机推进）。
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
