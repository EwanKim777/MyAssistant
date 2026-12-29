//! 执行通道、非对称资源锁、Configurator 符号调制与权威对账契约模块。
//!
//! # 模块详细描述
//! 本模块专门承载跨 `kernel-jepa`（System 1）、`kernel-llm`（System 2）、`kernel-runtime`（三通道控制器）
//! 与 `kernel-harness`（编排总控）共享的**零 IO、零异步纯领域值对象**，使 Layer 1 三大平级底座无需横向互引
//! 即可共享完全一致的执行约束与安全契约：
//! 1. **非对称资源租约锁映射**：定义 [`ResourceDomain`]（`Desktop` / `Terminal` / `Workspace`）与
//!    [`ExecutionLane`]（`TerminalUse` / `BrowserUse` / `ComputerUse`）之间的互斥矩阵（`TerminalUse` 与 `BrowserUse` 可并行，
//!    `ComputerUse` 独占三把全锁并额外要求 `PhysicalInputSession`）；
//! 2. **双观测通道与多屏负坐标几何**：定义视觉/语义隔离通道 [`ObservationLane`] 与支持副屏负原点的正宽高矩形 [`ScreenRect`]；
//! 3. **Configurator 任务级动态调制**：通过具备完备 `Eq / Ord / Hash` 语义的非负有限浮点数 [`NonNegativeF32`]，
//!    组装代价倍率 [`CostWeightModulation`]、三态快慢门控策略 [`FastPathPolicy`]（`ShadowOnly` 由 `kernel-harness` 运行期全局 Flag 控制）
//!    与子任务调制包 [`ModulationSpec`]；
//! 4. **三态结果确定性与防重放语义**：定义 [`ExecutionCertainty`]（`UnknownNoReplay` 在类型层面恒禁止自动重放）；
//! 5. **批红挂起恢复的桌面防偷换指纹**：定义 9 字段非像素桌面结构指纹 [`StructuralFingerprint`]，支持逐字段精准漂移检测。
//!
//! > **边界说明**：连续潜向量、正交旋转矩阵 $R$、HMAC `state_id` 密钥签发与 OS 原生键鼠提交均不属于本纯领域模块。
//!
//! # 调用与依赖关系
//! - **引用了什么**：标准库（`BTreeSet`、`fmt`、`Hash`、`Infallible`）、`serde`、[`crate::error::DomainError`]、
//!   [`crate::validation::{normalize_optional_text, normalize_required_text}`]。
//! - **被什么引用**：
//!   - 本 Crate 内部：[`crate::error::DomainError`]、[`crate::models::{SubTask, ImperialApprovalCommand}`]、
//!     [`crate::events::{AuthoritativeBlockReason, AuthoritativeGateRejection, ExecutionReconciliation}`]；
//!   - 集成测试：`tests/architecture_alignment.rs`；
//!   - 下游 Crate：`kernel-harness`（`PolicyGate` 通道裁剪、三路门控与检查点指纹校验）、
//!     `kernel-jepa`（读取 `CostWeightModulation` 与 `FastPathPolicy` 阈值）、
//!     `kernel-runtime`（`BoundedResourceScheduler` 租约调度、坐标变换与 `Live Preflight`）。

use std::collections::BTreeSet;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::validation::{normalize_optional_text, normalize_required_text};

/// 跨部门并发调度器保护的三类非对称资源锁域。
///
/// # 详细描述
/// 对齐 NOCA `orchestrator.py` 的资源互斥域划分：六部按 DAG 并发推进多个子任务时，
/// 调度器按子任务所属 [`ExecutionLane::required_locks`] 一次性原子授予所需的锁域集合，防止前台桌面动作踩踏后台终端或工作区文件。
///
/// # 调用与依赖关系
/// - **引用了什么**：`serde::{Deserialize, Serialize}`。
/// - **被什么引用**：[`ExecutionLane::required_locks`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-runtime::BoundedResourceScheduler`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceDomain {
    /// 目标机桌面会话锁（窗口焦点、视觉截屏与物理输入）。
    Desktop,
    /// 目标机终端会话锁（持久化 Shell 执行上下文）。
    Terminal,
    /// 隔离工作区文件锁（`data/workspaces/<role>/` 与交付目录）。
    Workspace,
}

impl ResourceDomain {
    /// 全部 3 个资源锁域的穷举常量数组。
    pub const ALL: [Self; 3] = [Self::Desktop, Self::Terminal, Self::Workspace];

    /// 返回规范 `snake_case` 字符串标识（`"desktop"` / `"terminal"` / `"workspace"`）。
    ///
    /// # 参数
    /// - `self`：按值传入的 [`ResourceDomain`]。
    ///
    /// # 返回值
    /// - `&'static str`：静态规范标识字符串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Terminal => "terminal",
            Self::Workspace => "workspace",
        }
    }
}

impl fmt::Display for ResourceDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 三条隔离的权威执行通道（对应 `BoundedResourceScheduler` Profile）。
///
/// # 详细描述
/// 标识子任务或单步动作通过哪一条零模型权威控制器落地：
/// - `TerminalUse` 与 `BrowserUse` 锁集合无交集（`{Terminal, Workspace}` vs `{Desktop}`），允许跨部安全并行；
/// - `ComputerUse` 同时接触屏幕窗口、终端窗口与工作区，必须独占全部三把锁并额外持有 `PhysicalInputSession`。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ResourceDomain`]、`std::collections::BTreeSet`。
/// - **被什么引用**：[`ModulationSpec`]、[`crate::events::AuthoritativeBlockReason`]、
///   [`crate::events::AuthoritativeGateRejection`]、[`crate::events::ExecutionReconciliation`]、
///   下游 `kernel-harness::PolicyGate` 与 `kernel-runtime` 调度器/三通道控制器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionLane {
    /// 终端与文件通道：占用 `{terminal, workspace}`，可与 `browser_use` 并行。
    TerminalUse,
    /// 受管浏览器 CDP 通道：占用 `{desktop}`，禁止直接跑 Shell 或改工作区文件。
    BrowserUse,
    /// 原生桌面具身控制通道：独占 `{desktop, terminal, workspace}` 全锁并需物理输入令牌。
    ComputerUse,
}

impl ExecutionLane {
    /// 全部 3 条执行通道的穷举常量数组。
    pub const ALL: [Self; 3] = [Self::TerminalUse, Self::BrowserUse, Self::ComputerUse];

    /// 返回进入该执行通道前必须一次性取得的非对称资源锁集合。
    ///
    /// # 参数
    /// - `self`：目标执行通道 [`ExecutionLane`]。
    ///
    /// # 返回值
    /// - `BTreeSet<ResourceDomain>`：非空资源锁域有序集合（1 至 3 个锁域）。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`ResourceDomain`]。
    /// - **被什么引用**：[`ExecutionLane::conflicts_with`]、`tests/architecture_alignment.rs`、
    ///   下游 `kernel-runtime::BoundedResourceScheduler::acquire`。
    pub fn required_locks(self) -> BTreeSet<ResourceDomain> {
        let mut locks = BTreeSet::new();
        match self {
            Self::TerminalUse => {
                locks.insert(ResourceDomain::Terminal);
                locks.insert(ResourceDomain::Workspace);
            }
            Self::BrowserUse => {
                locks.insert(ResourceDomain::Desktop);
            }
            Self::ComputerUse => {
                locks.insert(ResourceDomain::Desktop);
                locks.insert(ResourceDomain::Terminal);
                locks.insert(ResourceDomain::Workspace);
            }
        }
        locks
    }

    /// 标识该通道是否需要额外持有进程唯一的桌面 `PhysicalInputSession` 物理键鼠令牌。
    ///
    /// # 参数
    /// - `self`：目标执行通道 [`ExecutionLane`]。
    ///
    /// # 返回值
    /// - `true`：仅当 `self == ExecutionLane::ComputerUse` 时；
    /// - `false`：`TerminalUse` 与 `BrowserUse`。
    pub const fn requires_physical_input_session(self) -> bool {
        matches!(self, Self::ComputerUse)
    }

    /// 判断两个执行通道的资源锁集合是否存在交集（有交集即并发互斥，必须排队）。
    ///
    /// # 参数
    /// - `self`：第一个执行通道。
    /// - `other`：第二个执行通道。
    ///
    /// # 返回值
    /// - `true`：两通道锁集合存在至少一个公共 [`ResourceDomain`]（不可并发）；
    /// - `false`：两通道锁集合完全不相交（如 `TerminalUse` 与 `BrowserUse`，可安全并行）。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`ExecutionLane::required_locks`]、`BTreeSet::is_disjoint`。
    /// - **被什么引用**：`tests/architecture_alignment.rs`、下游 `kernel-harness` DAG 并行度规划与 `kernel-runtime` 调度器。
    pub fn conflicts_with(self, other: Self) -> bool {
        !self.required_locks().is_disjoint(&other.required_locks())
    }

    /// 返回规范 `snake_case` 字符串标识（`"terminal_use"` / `"browser_use"` / `"computer_use"`）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TerminalUse => "terminal_use",
            Self::BrowserUse => "browser_use",
            Self::ComputerUse => "computer_use",
        }
    }
}

impl fmt::Display for ExecutionLane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 桌面观测与动作接地的双隔离通道（同一动作批次严禁混用）。
///
/// # 详细描述
/// 对齐 NOCA `StrictReconciler` 单通道铁律：桌面交互分为视觉像素通道（`Visual`）与无障碍语义树通道（`Semantic`），
/// 单个动作批次必须落在同一条观测通道上，语义节点引用 `@eN` 绝不可跨通道点击视觉截图。
///
/// # 调用与依赖关系
/// - **引用了什么**：`serde::{Deserialize, Serialize}`。
/// - **被什么引用**：[`StructuralFingerprintInput`]、[`StructuralFingerprint`]、
///   下游 `kernel-runtime::computer_controller`（观测头 `state.header.lane` 与 `StrictReconciler`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationLane {
    /// 视觉像素通道（截图、四级坐标变换与 `192×192 Zoom-in Crop` 精修）。
    Visual,
    /// 语义无障碍通道（保留快照与 `@eN` 原生节点事务）。
    Semantic,
}

impl ObservationLane {
    /// 全部 2 条观测通道的穷举常量数组。
    pub const ALL: [Self; 2] = [Self::Visual, Self::Semantic];

    /// 返回规范 `snake_case` 字符串标识（`"visual"` / `"semantic"`）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Visual => "visual",
            Self::Semantic => "semantic",
        }
    }
}

impl fmt::Display for ObservationLane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 屏幕或窗口几何矩形，支持多屏环境下的负坐标原点（`x, y: i32`），强制宽高严格为正（`> 0`）。
///
/// # 详细描述
/// 在主显示器左上角为 `(0, 0)` 的虚拟桌面坐标系（`desktop_px`）中，位于主屏左侧或上方的副屏具有负数 `x` 或 `y` 原点，
/// 因此 `x, y` 使用有符号 `i32`；而零面积或退化矩形在截屏、命中测试和四级坐标换算中会导致除零错误，
/// 因此构造与反序列化期均强制 `width > 0 && height > 0`。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DomainError::InvalidGeometry`]。
/// - **被什么引用**：[`StructuralFingerprintInput`]、[`StructuralFingerprint`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-runtime` 视觉采集几何与四级坐标变换器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ScreenRectRaw")]
pub struct ScreenRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// `ScreenRect` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScreenRectRaw {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl TryFrom<ScreenRectRaw> for ScreenRect {
    type Error = DomainError;

    fn try_from(raw: ScreenRectRaw) -> Result<Self, Self::Error> {
        Self::new(raw.x, raw.y, raw.width, raw.height)
    }
}

impl ScreenRect {
    /// 构造并校验屏幕几何矩形：允许负数左上角坐标，但 `width` 与 `height` 必须均严格大于 `0`。
    ///
    /// # 参数
    /// - `x`：左上角水平像素坐标 `i32`（支持左副屏负坐标）。
    /// - `y`：左上角垂直像素坐标 `i32`（支持上副屏负坐标）。
    /// - `width`：矩形像素宽度 `u32`（必须 `> 0`）。
    /// - `height`：矩形像素高度 `u32`（必须 `> 0`）。
    ///
    /// # 返回值
    /// - `Ok(ScreenRect)`：合法正面积屏幕矩形。
    /// - `Err(DomainError::InvalidGeometry)`：当 `width == 0` 或 `height == 0` 时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`DomainError::InvalidGeometry`]。
    /// - **被什么引用**：`TryFrom<ScreenRectRaw>`、`tests/architecture_alignment.rs`、下游控制器视觉几何封装。
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Result<Self, DomainError> {
        if width == 0 || height == 0 {
            return Err(DomainError::InvalidGeometry {
                field: "screen_rect",
                width,
                height,
            });
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// 返回左上角 X 坐标（允许副屏负坐标）。
    pub const fn x(self) -> i32 {
        self.x
    }

    /// 返回左上角 Y 坐标（允许副屏负坐标）。
    pub const fn y(self) -> i32 {
        self.y
    }

    /// 返回正宽度（像素，`> 0`）。
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 返回正高度（像素，`> 0`）。
    pub const fn height(self) -> u32 {
        self.height
    }
}

impl fmt::Display for ScreenRect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "({}, {}, {}x{})",
            self.x, self.y, self.width, self.height
        )
    }
}

/// 有限、非负且将 `-0.0` 归一化为 `+0.0` 的 `f32` 值对象，具备完备的 `Eq` / `Ord` / `Hash` 数学等价语义。
///
/// # 详细描述
/// 裸 `f32` 因包含 `NaN`（不自反）和 `-0.0 == +0.0`（位模式不同但浮点相等破坏 `Hash` 一致性）无法直接派生 `Eq` 与 `Hash`。
/// 本类型在构造与 JSON 反序列化（`#[serde(try_from = "f32")]`）入口强制拦截 `NaN`、`±Infinity` 与一切负数，
/// 并将 `-0.0` 统一规整为 `+0.0` 位模式，随后按 `to_bits()` 实现精确的 `PartialEq / Eq / Hash`、按 `f32::total_cmp` 实现全序 `Ord`。
/// 在 JSON 中透明序列化为普通数字字面量（如 `1.0`、`0.15`）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`DomainError::InvalidNumericParameter`]。
/// - **被什么引用**：[`CostWeightModulation`]、[`FastPathPolicy::AllowFastPath`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-jepa`（能量软代价加权与三路门控阈值比较）及 `kernel-harness`。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "f32")]
pub struct NonNegativeF32(f32);

impl NonNegativeF32 {
    /// 预定义常量 `0.0`。
    pub const ZERO: Self = Self(0.0);
    /// 预定义常量 `1.0`（默认代价权重基准倍率）。
    pub const ONE: Self = Self(1.0);

    /// 构造并校验非负有限浮点数，同时将 IEEE-754 `-0.0` 规整为 `+0.0`。
    ///
    /// # 参数
    /// - `raw`：待校验的原始 `f32` 数值。
    /// - `field`：所属参数字段静态名称（用于报错定位，如 `"lambda_risk"`、`"tau_u"`）。
    ///
    /// # 返回值
    /// - `Ok(NonNegativeF32)`：保证满足 `0.0 <= val < +∞` 且位模式无 `-0.0` 的受控浮点值对象。
    /// - `Err(DomainError::InvalidNumericParameter)`：当 `raw` 为 `NaN`、`±Infinity` 或 `< 0.0` 时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：`f32::is_finite`、[`DomainError::InvalidNumericParameter`]。
    /// - **被什么引用**：`TryFrom<f32> for NonNegativeF32`、`tests/architecture_alignment.rs`、下游 `Configurator` 调制构建代码。
    pub fn new(raw: f32, field: &'static str) -> Result<Self, DomainError> {
        if !raw.is_finite() {
            return Err(DomainError::InvalidNumericParameter {
                field,
                reason: "must be finite (not NaN or infinity)",
            });
        }
        if raw < 0.0 {
            return Err(DomainError::InvalidNumericParameter {
                field,
                reason: "must be non-negative",
            });
        }
        let normalized = if raw == 0.0 { 0.0 } else { raw };
        Ok(Self(normalized))
    }

    /// 返回底层规范化后的 `f32` 原始数值。
    ///
    /// # 返回值
    /// - `f32`：有限非负浮点数。
    pub const fn get(self) -> f32 {
        self.0
    }
}

impl TryFrom<f32> for NonNegativeF32 {
    type Error = DomainError;

    fn try_from(value: f32) -> Result<Self, Self::Error> {
        Self::new(value, "non_negative_f32")
    }
}

impl PartialEq for NonNegativeF32 {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for NonNegativeF32 {}

impl PartialOrd for NonNegativeF32 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NonNegativeF32 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Hash for NonNegativeF32 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl fmt::Display for NonNegativeF32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Configurator 动态调制的软代价权重倍率集合（作用于 `kernel-jepa` 的可训练评论家 `TC` 与记忆势阱 `E_mem`）。
///
/// # 详细描述
/// 内阁拆解不同风险等级的子任务时，通过调整本结构体缩放软能量项倍率（默认全为 `1.0`）。
/// > **安全硬隔离不变量**：纯 Rust 硬编码固有代价 `IC` 中的权限/通道红线违例恒返回 $+\infty$，**绝不受本权重缩放或清零影响**。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`NonNegativeF32`]。
/// - **被什么引用**：[`ModulationSpec`]、下游 `kernel-jepa::cost` 四项累加能量评估器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostWeightModulation {
    /// 预测路上报错/高风险惩罚倍率 $\lambda_{\text{risk}}$（乘在风险头 $R_\psi$ 前）。
    pub lambda_risk: NonNegativeF32,
    /// L3 情景记忆近期踩坑排斥势阱倍率 $\lambda_{\text{mem}}$（乘在 $E_{\text{mem}}$ 前）。
    pub lambda_mem: NonNegativeF32,
    /// 动作延迟与配额成本倍率 $\lambda_{\text{cost}}$。
    pub lambda_cost: NonNegativeF32,
}

impl Default for CostWeightModulation {
    fn default() -> Self {
        Self {
            lambda_risk: NonNegativeF32::ONE,
            lambda_mem: NonNegativeF32::ONE,
            lambda_cost: NonNegativeF32::ONE,
        }
    }
}

/// 子任务级快慢双系统门控策略（参见架构决策 `D-17`）。
///
/// # 详细描述
/// 控制内层微循环 `DualDecide` 阶段如何协调 `kernel-jepa`（System 1）与 `kernel-llm`（System 2）：
/// - `AllowFastPath`：当动作在白名单内、`IC < +∞`、不确定度 `< tau_uncertainty` 且次优能量间隔 `> tau_margin` 时允许 0-Token 直通；
/// - `GuidedOnly`（默认保守策略）：禁止跳过大模型，仅将 JEPA 评估的 `<jepa_hints>` 排雷小抄注入 `System 2`；
/// - `ForceSystem2`：完全由 `System 2` 主导决策（用于不可逆写操作或开放式代码/长文创作）。
///
/// *(注：Stage J0 冷启动期的 `ShadowOnly` 静默伴飞作为 `kernel-harness` 运行期全局配置开关维护，不属于子任务级枚举变体。)*
///
/// 反序列化通过影子枚举 `FastPathPolicyRaw` 的空结构体变体 `{}` 强制拦截未知字段（防止如 `{"mode":"guided_only","tau_margin":0.2}` 的配置拼写错误被静默吞掉）。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`NonNegativeF32`]。
/// - **被什么引用**：[`ModulationSpec`]、下游 `kernel-harness::RoleExecutionHarness` 与 `kernel-jepa` 三路门控器。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", from = "FastPathPolicyRaw")]
pub enum FastPathPolicy {
    /// 允许 `Mode 1 / Mode 2` 在满足不确定度与能量间隔阈值时直接 Fast Commit。
    AllowFastPath {
        /// 允许直通的最大预测不确定度阈值 $\tau_u$。
        tau_uncertainty: NonNegativeF32,
        /// 允许直通的最小次优能量间隔 $\tau_{\text{margin}}$。
        tau_margin: NonNegativeF32,
    },
    /// 保守默认：JEPA 仅输出引导提示（Guided Hints）辅助 System 2，不跳过大模型。
    #[default]
    GuidedOnly,
    /// 强制走 System 2 慢推理（适用于不可逆写操作或开放式创作）。
    ForceSystem2,
}

/// `FastPathPolicy` 的反序列化影子枚举，为无载荷变体使用 `{}` 以确保内部标签下严格执行 `deny_unknown_fields`。
#[derive(Debug, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum FastPathPolicyRaw {
    AllowFastPath {
        tau_uncertainty: NonNegativeF32,
        tau_margin: NonNegativeF32,
    },
    GuidedOnly {},
    ForceSystem2 {},
}

impl From<FastPathPolicyRaw> for FastPathPolicy {
    fn from(raw: FastPathPolicyRaw) -> Self {
        match raw {
            FastPathPolicyRaw::AllowFastPath {
                tau_uncertainty,
                tau_margin,
            } => Self::AllowFastPath {
                tau_uncertainty,
                tau_margin,
            },
            FastPathPolicyRaw::GuidedOnly {} => Self::GuidedOnly,
            FastPathPolicyRaw::ForceSystem2 {} => Self::ForceSystem2,
        }
    }
}

/// 内阁 Configurator 随 [`crate::models::SubTask`] 下发的符号层动态调制规约。
///
/// # 详细描述
/// 对齐 LeCun 世界模型中的 **Configurator** 模块，使同一六部执行角色在不同子任务下具备受控的通道边界、
/// 代价偏好、快慢门控与可观测阶段画面路标提示（`waypoint_notes`）。
/// 核心不变式：
/// - `allowed_lanes` **绝不允许为空集**（否则子任务在任何控制器通道均无法派发，违反 [`DomainError::EmptyAllowedLanes`]）；
/// - `waypoint_notes` 裁剪首尾空白并剔除空串，但**有意保留顺序与重复项**（允许工作流多次往返同一界面状态）；
/// - 缺省（`Default`）采用最保守最小权限：仅开启 `{TerminalUse}` 且门控为 `FastPathPolicy::GuidedOnly`。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ExecutionLane`]、[`FastPathPolicy`]、[`CostWeightModulation`]、[`DomainError::EmptyAllowedLanes`]。
/// - **被什么引用**：[`crate::models::SubTask`]（内嵌 `modulation` 字段）、`tests/architecture_alignment.rs`、
///   下游 `kernel-agents::CabinetAgent`（票拟生成）、`kernel-harness::PolicyGate`（通道掩码硬拦截）与 `kernel-jepa`（路标编码与能量评分）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ModulationSpecRaw")]
pub struct ModulationSpec {
    allowed_lanes: BTreeSet<ExecutionLane>,
    fast_path_policy: FastPathPolicy,
    cost_weights: CostWeightModulation,
    waypoint_notes: Vec<String>,
}

/// `ModulationSpec` 的反序列化影子结构，拒绝未知字段并保持缺省保守最小权限。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModulationSpecRaw {
    #[serde(default = "default_allowed_lanes")]
    allowed_lanes: BTreeSet<ExecutionLane>,
    #[serde(default)]
    fast_path_policy: FastPathPolicy,
    #[serde(default)]
    cost_weights: CostWeightModulation,
    #[serde(default)]
    waypoint_notes: Vec<String>,
}

fn default_allowed_lanes() -> BTreeSet<ExecutionLane> {
    BTreeSet::from([ExecutionLane::TerminalUse])
}

impl Default for ModulationSpec {
    /// 默认采用最保守最小权限：仅允许 `TerminalUse` 通道且 `FastPathPolicy::GuidedOnly`。
    fn default() -> Self {
        Self {
            allowed_lanes: default_allowed_lanes(),
            fast_path_policy: FastPathPolicy::default(),
            cost_weights: CostWeightModulation::default(),
            waypoint_notes: Vec::new(),
        }
    }
}

impl TryFrom<ModulationSpecRaw> for ModulationSpec {
    type Error = DomainError;

    fn try_from(raw: ModulationSpecRaw) -> Result<Self, Self::Error> {
        Self::new(
            raw.allowed_lanes,
            raw.fast_path_policy,
            raw.cost_weights,
            raw.waypoint_notes,
        )
    }
}

impl ModulationSpec {
    /// 构造并校验 [`ModulationSpec`]：禁止空的 `allowed_lanes`；路标文本裁剪去空并保留顺序与重复项。
    ///
    /// # 参数
    /// - `allowed_lanes`：允许子任务使用的执行通道集合 `BTreeSet<ExecutionLane>`（至少包含 1 条通道）。
    /// - `fast_path_policy`：快慢双系统门控策略 [`FastPathPolicy`]。
    /// - `cost_weights`：软代价调制倍率 [`CostWeightModulation`]。
    /// - `waypoint_notes`：可观测阶段终态路标描述序列（自动裁剪首尾空白并过滤空项，保留原始顺序及合法重复步骤）。
    ///
    /// # 返回值
    /// - `Ok(ModulationSpec)`：合法的子任务动态调制规约。
    /// - `Err(DomainError::EmptyAllowedLanes)`：当 `allowed_lanes` 为空集合时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`DomainError::EmptyAllowedLanes`]、`str::trim`。
    /// - **被什么引用**：`TryFrom<ModulationSpecRaw>`、`tests/architecture_alignment.rs`、下游 `CabinetAgent` 票拟拆解器。
    pub fn new(
        allowed_lanes: BTreeSet<ExecutionLane>,
        fast_path_policy: FastPathPolicy,
        cost_weights: CostWeightModulation,
        waypoint_notes: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Result<Self, DomainError> {
        if allowed_lanes.is_empty() {
            return Err(DomainError::EmptyAllowedLanes);
        }

        let normalized_waypoints = waypoint_notes
            .into_iter()
            .filter_map(|note| {
                let trimmed = note.as_ref().trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            })
            .collect();

        Ok(Self {
            allowed_lanes,
            fast_path_policy,
            cost_weights,
            waypoint_notes: normalized_waypoints,
        })
    }

    /// 返回允许的执行通道有序集合只读引用。
    pub fn allowed_lanes(&self) -> &BTreeSet<ExecutionLane> {
        &self.allowed_lanes
    }

    /// 检查给定执行通道 `lane` 是否在当前子任务允许掩码内。
    ///
    /// # 参数
    /// - `lane`：待核验的执行通道 [`ExecutionLane`]。
    ///
    /// # 返回值
    /// - `true`：允许走该执行通道；`false`：必须由 `PolicyGate` 或纯 Rust `IC = +∞` 拦截。
    pub fn allows_lane(&self, lane: ExecutionLane) -> bool {
        self.allowed_lanes.contains(&lane)
    }

    /// 返回快慢门控策略。
    pub const fn fast_path_policy(&self) -> FastPathPolicy {
        self.fast_path_policy
    }

    /// 返回软代价权重调制倍率。
    pub const fn cost_weights(&self) -> CostWeightModulation {
        self.cost_weights
    }

    /// 返回有序文字阶段路标提示切片。
    pub fn waypoint_notes(&self) -> &[String] {
        &self.waypoint_notes
    }
}

/// 权威执行结果的三态确定性分类（对齐 NOCA 事务对账红线）。
///
/// # 详细描述
/// HTTP 响应返回或异常中断后，控制器按实际原生派发进展将副作用确定性严格划分为三态，
/// 从类型层面根除“把超时当没发生过而自动重打一遍点击/转账/删除”的高危隐患。
///
/// # 调用与依赖关系
/// - **引用了什么**：`serde::{Deserialize, Serialize}`。
/// - **被什么引用**：[`crate::error::DomainError::InvalidGateRejectionCertainty`]、
///   [`crate::events::AuthoritativeGateRejection`]、[`crate::events::ExecutionReconciliation`]、
///   下游 `kernel-harness::RoleExecutionHarness`（`UnknownNoReplay` 冻结快路径转 `System 2` 对账）与 `kernel-runtime` 控制器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionCertainty {
    /// 动作已确认提交至操作系统/目标服务，并已采回同租约后继观测证据。
    Confirmed,
    /// 在产生任何原生副作用之前已被 `PolicyGate`、`StrictReconciler` 或 `Live Preflight` 明确拒绝（可安全重采重规划）。
    RejectedZeroSideEffect,
    /// 原生派发途中发生超时、断连、5xx 或语义子进程换代，副作用是否已生效未知，**严禁自动重放**。
    UnknownNoReplay,
}

impl ExecutionCertainty {
    /// 判断当前结果状态是否允许调用方在调整参数或重采状态后自动重放该意图。
    ///
    /// # 参数
    /// - `self`：三态执行确定性 [`ExecutionCertainty`]。
    ///
    /// # 返回值
    /// - `true`：**仅当** `self == RejectedZeroSideEffect`（确证零副作用）；
    /// - `false`：`Confirmed`（已完成无需重放）或 `UnknownNoReplay`（严禁自动重放！）。
    pub const fn allows_automatic_replay(self) -> bool {
        matches!(self, Self::RejectedZeroSideEffect)
    }

    /// 判断结果是否处于必须重新截图/观测调和的不确定状态（`UnknownNoReplay`）。
    pub const fn is_uncertain(self) -> bool {
        matches!(self, Self::UnknownNoReplay)
    }

    /// 返回规范 `snake_case` 字符串标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::RejectedZeroSideEffect => "rejected_zero_side_effect",
            Self::UnknownNoReplay => "unknown_no_replay",
        }
    }
}

impl fmt::Display for ExecutionCertainty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 构造 [`StructuralFingerprint`] 所需的 9 字段输入参数结构体。
///
/// # 详细描述
/// 字段 1:1 对应 NOCA 恢复契约（`orchestrator.py`）的非像素桌面结构元数据：
/// 故意排除随系统时钟跳字、闪烁光标或每次截屏刷新的 PNG 像素、`state_id` 和墙上时间戳，
/// 既避免正常待机画面微变引起假阳性误判，又能 100% 捕获窗口关闭重开、挪位缩放、切走焦点或控制器重启。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`ObservationLane`]、[`ScreenRect`]。
/// - **被什么引用**：[`StructuralFingerprint::new`]、`TryFrom<StructuralFingerprintRaw>`、`tests/architecture_alignment.rs`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuralFingerprintInput {
    /// 目标机控制器服务实例标识（进程重启换新后即失配）。
    pub service_instance_id: String,
    /// 采集该指纹时的观测通道（视觉或语义）。
    pub lane: ObservationLane,
    /// 被操作窗口或显示器的不透明 `root_id`。
    pub root_id: String,
    /// 该 `root_id` 的生命周期代际号（同名新窗口重开后递增）。
    pub root_generation: u64,
    /// 调度器保护的资源键。
    pub resource_key: String,
    /// 该资源在服务实例内的已知变更计数 `resource_epoch`。
    pub resource_epoch: u64,
    /// 目标窗口/显示器几何矩形。
    pub geometry: ScreenRect,
    /// 根容器全局边界矩形。
    pub root_bounds: ScreenRect,
    /// 当前聚焦窗口标识（无焦点窗口时为 `None`）。
    pub focused_window: Option<String>,
}

/// 非像素桌面结构指纹不可变值对象，用于在皇帝批红挂起与恢复之间防目标偷换（`TM-CUA-08`）。
///
/// # 详细描述
/// 在高危桌面动作进入 HITL 挂起等待批红前采集并随检查点落盘；皇帝批红送达恢复执行前实时重采一份当前指纹，
/// 调用 [`Self::verify_unchanged`] 逐字段核对。任一结构属性变化即触发 `target_changed` 作废旧批红。
///
/// # 调用与依赖关系
/// - **引用了什么**：[`StructuralFingerprintInput`]、[`ObservationLane`]、[`ScreenRect`]、
///   [`normalize_required_text`]、[`normalize_optional_text`]、[`DomainError::ApprovalTargetChanged`]。
/// - **被什么引用**：[`crate::models::ImperialApprovalCommand`]、`tests/architecture_alignment.rs`、
///   下游 `kernel-harness` 检查点挂起恢复与 `kernel-gateway` `/api/v1/decrees/{id}/approval`。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "StructuralFingerprintRaw")]
pub struct StructuralFingerprint {
    service_instance_id: String,
    lane: ObservationLane,
    root_id: String,
    root_generation: u64,
    resource_key: String,
    resource_epoch: u64,
    geometry: ScreenRect,
    root_bounds: ScreenRect,
    focused_window: Option<String>,
}

/// `StructuralFingerprint` 的反序列化影子结构，拒绝未知字段。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StructuralFingerprintRaw {
    service_instance_id: String,
    lane: ObservationLane,
    root_id: String,
    root_generation: u64,
    resource_key: String,
    resource_epoch: u64,
    geometry: ScreenRect,
    root_bounds: ScreenRect,
    #[serde(default)]
    focused_window: Option<String>,
}

impl TryFrom<StructuralFingerprintRaw> for StructuralFingerprint {
    type Error = DomainError;

    fn try_from(raw: StructuralFingerprintRaw) -> Result<Self, Self::Error> {
        Self::new(StructuralFingerprintInput {
            service_instance_id: raw.service_instance_id,
            lane: raw.lane,
            root_id: raw.root_id,
            root_generation: raw.root_generation,
            resource_key: raw.resource_key,
            resource_epoch: raw.resource_epoch,
            geometry: raw.geometry,
            root_bounds: raw.root_bounds,
            focused_window: raw.focused_window,
        })
    }
}

impl StructuralFingerprint {
    /// 构造并校验 [`StructuralFingerprint`]，确保所有结构标识字符串裁剪后非空。
    ///
    /// # 参数
    /// - `input`：包含 9 项非像素桌面结构元数据的 [`StructuralFingerprintInput`]。
    ///
    /// # 返回值
    /// - `Ok(StructuralFingerprint)`：归一化后的不可变桌面结构指纹。
    /// - `Err(DomainError::BlankField)`：`service_instance_id`、`root_id`、`resource_key` 为空白，
    ///   或 `focused_window` 为 `Some("   ")` 纯空白时返回。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：[`normalize_required_text`]、[`normalize_optional_text`]。
    /// - **被什么引用**：`TryFrom<StructuralFingerprintRaw>`、`tests/architecture_alignment.rs`、下游控制器快照提取器。
    pub fn new(input: StructuralFingerprintInput) -> Result<Self, DomainError> {
        Ok(Self {
            service_instance_id: normalize_required_text(
                &input.service_instance_id,
                "service_instance_id",
            )?,
            lane: input.lane,
            root_id: normalize_required_text(&input.root_id, "root_id")?,
            root_generation: input.root_generation,
            resource_key: normalize_required_text(&input.resource_key, "resource_key")?,
            resource_epoch: input.resource_epoch,
            geometry: input.geometry,
            root_bounds: input.root_bounds,
            focused_window: normalize_optional_text(
                input.focused_window.as_deref(),
                "focused_window",
            )?,
        })
    }

    /// 按固定优先级逐字段核对恢复现场指纹 `current` 是否与挂起基准快照 `self` 完全一致。
    ///
    /// # 参数
    /// - `&self`：批红挂起时记录的期望桌面结构指纹。
    /// - `current`：批红恢复执行前实时采集到的当前桌面结构指纹 `&StructuralFingerprint`。
    ///
    /// # 返回值
    /// - `Ok(())`：全部 9 个结构字段完全吻合，桌面目标未被偷换，可放行恢复。
    /// - `Err(DomainError::ApprovalTargetChanged { field, expected, actual })`：发现漂移时立即短路返回首个失配字段及前后值对比。
    ///
    /// # 调用与依赖关系
    /// - **引用了什么**：私有辅助函数 `target_changed`、[`DomainError::ApprovalTargetChanged`]。
    /// - **被什么引用**：[`crate::models::ImperialApprovalCommand::verify_fingerprint`]、
    ///   `tests/architecture_alignment.rs`（覆盖全部 9 个字段的单点变异测试）、下游 `kernel-harness` 恢复门禁。
    pub fn verify_unchanged(&self, current: &Self) -> Result<(), DomainError> {
        if self.service_instance_id != current.service_instance_id {
            return Err(target_changed(
                "service_instance_id",
                &self.service_instance_id,
                &current.service_instance_id,
            ));
        }
        if self.lane != current.lane {
            return Err(target_changed("lane", self.lane, current.lane));
        }
        if self.root_id != current.root_id {
            return Err(target_changed("root_id", &self.root_id, &current.root_id));
        }
        if self.root_generation != current.root_generation {
            return Err(target_changed(
                "root_generation",
                self.root_generation,
                current.root_generation,
            ));
        }
        if self.resource_key != current.resource_key {
            return Err(target_changed(
                "resource_key",
                &self.resource_key,
                &current.resource_key,
            ));
        }
        if self.resource_epoch != current.resource_epoch {
            return Err(target_changed(
                "resource_epoch",
                self.resource_epoch,
                current.resource_epoch,
            ));
        }
        if self.geometry != current.geometry {
            return Err(target_changed("geometry", self.geometry, current.geometry));
        }
        if self.root_bounds != current.root_bounds {
            return Err(target_changed(
                "root_bounds",
                self.root_bounds,
                current.root_bounds,
            ));
        }
        if self.focused_window != current.focused_window {
            return Err(target_changed(
                "focused_window",
                self.focused_window.as_deref().unwrap_or("<none>"),
                current.focused_window.as_deref().unwrap_or("<none>"),
            ));
        }
        Ok(())
    }

    /// 返回目标机控制器服务实例 ID。
    pub fn service_instance_id(&self) -> &str {
        &self.service_instance_id
    }

    /// 返回观测通道。
    pub const fn lane(&self) -> ObservationLane {
        self.lane
    }

    /// 返回窗口/显示器 `root_id`。
    pub fn root_id(&self) -> &str {
        &self.root_id
    }

    /// 返回 `root_id` 的生命周期代际号。
    pub const fn root_generation(&self) -> u64 {
        self.root_generation
    }

    /// 返回资源锁键名。
    pub fn resource_key(&self) -> &str {
        &self.resource_key
    }

    /// 返回资源变更 epoch。
    pub const fn resource_epoch(&self) -> u64 {
        self.resource_epoch
    }

    /// 返回目标几何矩形。
    pub const fn geometry(&self) -> ScreenRect {
        self.geometry
    }

    /// 返回根容器边界矩形。
    pub const fn root_bounds(&self) -> ScreenRect {
        self.root_bounds
    }

    /// 返回当前聚焦窗口标识（如有）。
    pub fn focused_window(&self) -> Option<&str> {
        self.focused_window.as_deref()
    }
}

/// 构造 [`DomainError::ApprovalTargetChanged`] 的内部格式化辅助函数。
fn target_changed(
    field: &'static str,
    expected: impl fmt::Display,
    actual: impl fmt::Display,
) -> DomainError {
    DomainError::ApprovalTargetChanged {
        field,
        expected: expected.to_string(),
        actual: actual.to_string(),
    }
}
