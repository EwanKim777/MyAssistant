//! MyAssistant 纯领域内核（`kernel-domain` · Layer 0）。
//!
//! # 模块详细描述
//! 本 Crate 位于 7-Crate 无环工作区的最底层（**Layer 0**），是整个 Rust 内核的
//! **唯一业务真相源（Single Source of Truth）**。全模块严格遵守三条编译期铁律：
//! - **零 IO / 零异步**：禁止引入 `tokio`、网络客户端、数据库驱动或文件系统读写；
//! - **零 `unsafe`**：继承工作区 `unsafe_code = "forbid"`，100% 内存安全与确定性；
//! - **不变式防绕过**：所有领域实体均采用“私有字段 + 智能构造函数 + `#[serde(try_from = "...Raw")]`
//!   + `#[serde(deny_unknown_fields)]`”封装，确保无论从 Rust 代码构造还是从外部 JSON 反序列化，
//!   均无法绕过空白裁剪、时间单调性、权限白名单或子任务 DAG 无环校验。
//!
//! 本 Crate 集中承载以下 **七大领域职责子模块**：
//! 1. [`error`]：强类型领域错误枚举 [`DomainError`]（严格隔离通信越权、治理越权、状态机违规与结构指纹漂移）。
//! 2. [`validation`]：必填/可选文本裁剪拒空、路径保序去重与有序键值映射归一化纯函数。
//! 3. [`models`]：11 个具体 [`AgentRole`] 与基础设施 [`SystemEndpoint`] 编译期隔离、旨意生命周期实体、
//!    内阁票拟无环 [`SubTask`] DAG、状态变更记录 [`StateChange`] 与皇帝批红命令 [`ImperialApprovalCommand`]。
//! 4. [`permissions`]：明代内阁制通信白名单矩阵、Fail-Closed 工具/技能 [`CapabilityPolicy`]、
//!    四阶段能力治理状态机 [`GovernanceStage`] 与吏部定期技能考核报告 [`SkillAssessmentReport`]。
//! 5. [`events`]：不可变领域审计事件信封 [`DomainEvent`] 与 9 类事件载荷 [`DomainEventKind`]
//!    （含权威门禁拦截 [`AuthoritativeGateRejection`] 与三态结果对账 [`ExecutionReconciliation`]）。
//! 6. [`state_machine`]：角色感知的 9 态奏章状态机及唯一原子迁移入口 [`transition_decree`] / [`transition_decree_at`]。
//! 7. [`execution`]：跨层共享的零 IO 执行契约值对象——非对称资源锁域 [`ResourceDomain`] 与执行通道 [`ExecutionLane`]、
//!    观测通道 [`ObservationLane`]、Configurator 任务级动态调制规约 [`ModulationSpec`]、
//!    三态执行确定性 [`ExecutionCertainty`] 以及批红防偷换非像素桌面结构指纹 [`StructuralFingerprint`]。
//!
//! # 调用与依赖关系
//! - **引用了什么（外部依赖）**：仅依赖纯数据/时间/序列化基础库 `chrono`、`serde`、`thiserror`、`uuid`
//!   （开发测试期额外使用 `serde_json`）。
//! - **被什么引用（下游消费者）**：
//!   - **Layer 1 能力底座**：`kernel-jepa`（读取 `ModulationSpec`、`ExecutionLane`、纯 Rust `IC` 规则）、
//!     `kernel-llm`（角色身份与结构化票拟 Schema 对齐）、`kernel-runtime`（非对称资源锁、三态对账、结构指纹与 SQLite 持久化）；
//!   - **Layer 2 编排总控**：`kernel-harness`（驱动 9 态朝廷宏循环、`PolicyGate`、子任务 DAG 调度与检查点恢复）；
//!   - **Layer 3 角色插件**：`kernel-agents`（太子清洗产出 `SanitizedDecree`、内阁产出 `CabinetDraft`、吏部产出 `SkillAssessmentReport`）；
//!   - **Layer 4 服务网关**：`kernel-gateway`（REST/WS/SSE DTO 反序列化、批红命令接入与 `DomainError` HTTP 状态码映射）。

/// 领域内核错误定义模块（[`DomainError`]）。
pub mod error;
/// 不可变领域审计事件模块（[`DomainEvent`]、[`DomainEventKind`]）。
pub mod events;
/// 执行通道、资源锁域、Configurator 调制与权威对账契约模块（[`ModulationSpec`]、[`StructuralFingerprint`] 等）。
pub mod execution;
/// 核心领域实体与值对象模块（[`AgentRole`]、[`Decree`]、[`CabinetDraft`] 等）。
pub mod models;
/// 通信白名单矩阵、能力授权策略与吏部考评治理模块（[`CapabilityPolicy`]、[`GovernanceStage`] 等）。
pub mod permissions;
/// 角色感知的 9 态奏章状态机模块（[`transition_decree`] 等）。
pub mod state_machine;
/// 纯文本、路径列表与键值映射归一化工具模块。
pub mod validation;

/// 工作区 Crate 规范名称常量，用于编译期无环依赖拓扑（DAG）与冒烟链接校验。
///
/// # 返回值 / 常量值
/// - 固定静态字符串切片 `"kernel-domain"`。
///
/// # 调用与依赖关系
/// - **引用了什么**：无任何内外部依赖。
/// - **被什么引用**：
///   - 本模块内单元测试 `tests::crate_name_matches_package`；
///   - `kernel-jepa`、`kernel-llm`、`kernel-runtime`、`kernel-harness::upstream_crates`、
///     `kernel-agents`、`kernel-gateway` 的跨 Crate 连通性冒烟校验。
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
