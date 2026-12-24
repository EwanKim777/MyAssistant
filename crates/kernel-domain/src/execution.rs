//! 执行通道、非对称资源锁、Configurator 符号调制与权威对账契约模块。
//!
//! 本模块仅承载跨 `kernel-jepa`、`kernel-harness` 与 `kernel-runtime` 共享的
//! 零 IO、零异步纯领域值对象：
//! - 执行通道 [`ExecutionLane`] 与资源域 [`ResourceDomain`] 的非对称互斥锁映射；
//! - 观测通道 [`ObservationLane`] 与支持副屏负原点的几何矩形 [`ScreenRect`]；
//! - Configurator 任务级符号调制规约 [`ModulationSpec`]（及安全浮点封装 [`NonNegativeF32`]）；
//! - 三态结果确定性 [`ExecutionCertainty`]（含类型级禁重放语义）；
//! - 非像素桌面结构指纹 [`StructuralFingerprint`]（批红挂起恢复 `target_changed` 校验）。
//!
//! 连续潜向量、正交旋转矩阵、HMAC `state_id` 签发与 OS 原生外设提交均不属于本模块。

use std::collections::BTreeSet;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::validation::{normalize_optional_text, normalize_required_text};

/// 跨部门并发调度器保护的三类非对称资源锁域。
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
    /// 全部资源锁域的穷举数组。
    pub const ALL: [Self; 3] = [Self::Desktop, Self::Terminal, Self::Workspace];

    /// 返回规范 `snake_case` 字符串标识。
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
    /// 全部执行通道的穷举数组。
    pub const ALL: [Self; 3] = [Self::TerminalUse, Self::BrowserUse, Self::ComputerUse];

    /// 返回进入该通道前必须取得的非对称资源锁集合。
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

    /// 标识该通道是否需要额外持有进程唯一的桌面 `PhysicalInputSession` 令牌。
    pub const fn requires_physical_input_session(self) -> bool {
        matches!(self, Self::ComputerUse)
    }

    /// 判断两个执行通道的资源锁是否存在交集（有交集即并发互斥）。
    pub fn conflicts_with(self, other: Self) -> bool {
        !self.required_locks().is_disjoint(&other.required_locks())
    }

    /// 返回规范 `snake_case` 字符串标识。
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationLane {
    /// 视觉像素通道（截图、坐标变换与 `Zoom-in Crop` 精修）。
    Visual,
    /// 语义无障碍通道（保留快照与 `@eN` 原生节点事务）。
    Semantic,
}

impl ObservationLane {
    /// 全部观测通道的穷举数组。
    pub const ALL: [Self; 2] = [Self::Visual, Self::Semantic];

    /// 返回规范 `snake_case` 字符串标识。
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

/// 屏幕或窗口几何矩形，支持多屏环境下的负坐标原点（`x, y: i32`），强制宽高严格为正。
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
    /// 构造并校验屏幕矩形：允许负坐标，但 `width` 与 `height` 必须均大于 0。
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

    /// 返回正宽度（像素）。
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 返回正高度（像素）。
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

/// 有限、非负且规整化 `-0.0` 的 `f32` 值对象，可安全实现 `Eq` / `Ord` / `Hash`。
///
/// 在 JSON 中透明序列化为普通浮点数（如 `1.0`、`0.15`），并在构造与反序列化期
/// 拒绝 `NaN`、`±Infinity` 与任何负数，防止异常权重污染领域实体或破坏等价关系。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "f32")]
pub struct NonNegativeF32(f32);

impl NonNegativeF32 {
    /// 常量 `0.0`。
    pub const ZERO: Self = Self(0.0);
    /// 常量 `1.0`。
    pub const ONE: Self = Self(1.0);

    /// 构造并校验非负有限浮点数，同时将 `-0.0` 归一化为 `+0.0`。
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

    /// 返回底层规范化后的 `f32` 数值。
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

/// Configurator 动态调制的代价权重倍率集合（作用于 JEPA 软代价与记忆势阱）。
///
/// 注意：纯 Rust 硬编码固有代价 `IC` 中的安全/权限红线永远为 `+∞`，不受本权重影响。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostWeightModulation {
    /// 预测失败/高风险惩罚倍率 $\lambda_{\text{risk}}$。
    pub lambda_risk: NonNegativeF32,
    /// 非参数情景记忆避坑排斥倍率 $\lambda_{\text{mem}}$。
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

/// 子任务级快慢双系统门控策略。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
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

/// 内阁 Configurator 随 [`crate::models::SubTask`] 下发的符号层动态调制规约。
///
/// 连续潜向量路标链 `[z_w1, z_w2, ...]` 留在 `kernel-jepa` / `kernel-harness` 中维护，
/// 本结构仅携带可审计、可序列化的符号约束与文字 SOP 路标提示。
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
    /// 构造并校验 [`ModulationSpec`]：禁止空的 `allowed_lanes`；路标文本保留顺序与重复项。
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

    /// 返回允许的执行通道集合。
    pub fn allowed_lanes(&self) -> &BTreeSet<ExecutionLane> {
        &self.allowed_lanes
    }

    /// 检查给定执行通道是否在子任务允许掩码内。
    pub fn allows_lane(&self, lane: ExecutionLane) -> bool {
        self.allowed_lanes.contains(&lane)
    }

    /// 返回快慢门控策略。
    pub const fn fast_path_policy(&self) -> FastPathPolicy {
        self.fast_path_policy
    }

    /// 返回代价权重调制倍率。
    pub const fn cost_weights(&self) -> CostWeightModulation {
        self.cost_weights
    }

    /// 返回有序文字 SOP 路标提示列表。
    pub fn waypoint_notes(&self) -> &[String] {
        &self.waypoint_notes
    }
}

/// 权威执行结果的三态确定性分类（对齐 NOCA 事务对账红线）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionCertainty {
    /// 动作已确认提交并取得权威后继观测证据。
    Confirmed,
    /// 在产生任何原生副作用之前已被准入调和或活预检明确拒绝（可安全重规划）。
    RejectedZeroSideEffect,
    /// 超时、断连、5xx 或子进程换代导致结果未知，**严禁自动重放**，必须先重采对账。
    UnknownNoReplay,
}

impl ExecutionCertainty {
    /// 判断该结果是否允许自动重放（仅零副作用拒绝允许；`UnknownNoReplay` 恒为 `false`）。
    pub const fn allows_automatic_replay(self) -> bool {
        matches!(self, Self::RejectedZeroSideEffect)
    }

    /// 判断结果是否处于需要人工或重新观测调和的不确定状态。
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

/// 构造 [`StructuralFingerprint`] 所需的输入参数结构体。
///
/// 字段精确对应 NOCA 恢复契约定义的 9 个非像素桌面结构元数据字段，
/// 不包含会随时间/光标自然变化的 PNG 像素、`state_id` 或墙上时钟时间戳。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuralFingerprintInput {
    /// 目标机控制器服务实例标识。
    pub service_instance_id: String,
    /// 采集该指纹时的观测通道（视觉或语义）。
    pub lane: ObservationLane,
    /// 被操作窗口或显示器的不透明 `root_id`。
    pub root_id: String,
    /// 该 `root_id` 的生命周期代际号。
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

/// 非像素桌面结构指纹，用于在皇帝批红挂起与恢复之间检测目标是否已被替换或移动。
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
    /// 构造并校验 [`StructuralFingerprint`]，确保所有结构标识文本非空且无首尾空白。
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

    /// 逐字段核对当前桌面结构指纹是否与挂起快照 `self` 完全一致。
    ///
    /// 一旦检测到任意字段漂移，立即返回 [`DomainError::ApprovalTargetChanged`] 并指出首个差异字段。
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
