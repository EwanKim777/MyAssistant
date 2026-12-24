//! MyAssistant 纯领域内核（`kernel-domain`）。
//!
//! 本 Crate 作为整个 Rust 内核的“唯一真相源（Single Source of Truth）”，
//! 严格保持零 IO、零异步与 100% 确定性，集中承载以下六大领域职责：
//! 1. `error`：强类型领域错误枚举（严格隔离通信越权、治理越权与状态机错误）。
//! 2. `validation`：文本裁剪、空白拒绝与路径/元数据归一化规则。
//! 3. `models`：角色/系统端点隔离、旨意实体、内阁票拟 DAG 与状态变更记录。
//! 4. `permissions`：内阁制通信白名单矩阵与吏部治理的 Fail-Closed 能力策略。
//! 5. `events`：不可变领域审计事件信封（为运行期审计与轨迹采集提供统一载体）。
//! 6. `state_machine`：角色感知的 9 态奏章状态机及原子化迁移入口。

/// 领域内核错误定义模块。
pub mod error;
/// 不可变领域审计事件模块。
pub mod events;
/// 执行通道、资源锁域、Configurator 调制与权威对账契约模块。
pub mod execution;
/// 核心领域实体与值对象模块。
pub mod models;
/// 通信白名单矩阵与能力授权策略模块。
pub mod permissions;
/// 角色感知的 9 态奏章状态机模块。
pub mod state_machine;
/// 纯文本、路径列表与键值映射归一化模块。
pub mod validation;

/// 保留用于工作区 Crate 依赖拓扑与链接验证的规范名称常量。
pub const CRATE_NAME: &str = "kernel-domain";

// 领域错误重导出。
pub use error::DomainError;
// 审计事件类型重导出。
pub use events::{
    AuthoritativeBlockReason, AuthoritativeGateRejection, DomainEvent, DomainEventKind, EventId,
    ExecutionReconciliation,
};
// 执行通道、资源锁、动态调制与结构指纹重导出。
pub use execution::{
    CostWeightModulation, ExecutionCertainty, ExecutionLane, FastPathPolicy, ModulationSpec,
    NonNegativeF32, ObservationLane, ResourceDomain, ScreenRect, StructuralFingerprint,
    StructuralFingerprintInput,
};
// 核心领域模型与时间工具重导出。
pub use models::{
    AgentIdentity, AgentRole, CabinetDraft, CabinetDraftInput, CommunicationEndpoint, Decree,
    DecreeId, DecreeParts, DecreeStatus, DepartmentKind, ImperialApprovalAction,
    ImperialApprovalCommand, ReviewVerdict, SanitizedDecree, StateChange, SubTask, SystemEndpoint,
    utc_now,
};
// 通信权限矩阵、资源标识与策略治理接口重导出。
pub use permissions::{
    AssessmentGrade, CapabilityDecision, CapabilityGrant, CapabilityPolicy, CapabilityScope,
    GovernanceProposalKind, GovernanceStage, PermissionDecision, ResourceId, ResourceKind,
    SkillAssessmentInput, SkillAssessmentReport, allowed_recipients, can_send, ensure_can_send,
    evaluate_communication,
};
// 状态机查询与迁移入口重导出。
pub use state_machine::{
    allowed_status_targets, allowed_transition_actors, allowed_transitions, can_transition,
    ensure_transition, transition_decree, transition_decree_at,
};
// 归一化校验辅助函数重导出。
pub use validation::{
    dedupe_paths, normalize_optional_text, normalize_required_text, normalize_string_mapping,
};

#[cfg(test)]
mod tests {
    use super::CRATE_NAME;

    #[test]
    fn crate_name_matches_package() {
        assert_eq!(CRATE_NAME, "kernel-domain");
    }
}
