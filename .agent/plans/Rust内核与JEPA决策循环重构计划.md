# MyAssistant 开发实施主计划：模块开发边界、四维协同契约与全量测试矩阵

> **文档状态**：正式实施基线（v2.0，对齐总体架构设计文档）  
> **架构上位文档**：[MyAssistant 系统总体架构设计文档.md](./MyAssistant%20系统总体架构设计文档.md)（重点锚定第 `3.4` 节 `kernel-jepa` 与 `kernel-llm` 编译期零耦合与运行期四维协同契约）  
> **专项参考基线**：[LeCun世界模型体系完整解析.md](./LeCun世界模型体系完整解析.md)、[NOCA-Computer-Use实现说明.md](./NOCA-Computer-Use实现说明.md)  
> **执行进度看板**：[重构进度追踪.md](./重构进度追踪.md)（当前进度：Phase 0、Phase 1 已完成，即将启动 Phase 2）

---

## 1. 重构总纲与编译期依赖拓扑硬约束

### 1.1 核心开发纪律

1. **编译期横向零耦合，运行期由 `kernel-harness` 唯一编排**：
   `kernel-jepa`（System 1）、`kernel-llm`（System 2）与 `kernel-runtime`（三通道零模型权威控制器与存储底座）同处 **Layer 1 兄弟层**，三者在 `Cargo.toml` 中**仅允许依赖 `kernel-domain`，严禁彼此互相依赖**。任何一方缺席、离线或替换为 Mock 时，其余模块必须能独立编译与单测。
2. **契约先行，实现可插拔**：
   在 Phase 2（`kernel-harness`）先行锁定四维协同的纯数据类型（DTO）与抽象 Trait 接口；Phase 3（`kernel-llm`）、Phase 4（`kernel-jepa`）、Phase 5（`kernel-runtime`）各自在硬边界内填充真实实现并接入联调。
3. **上一阶段测试矩阵未 100% 绿灯，严禁切入下一阶段**：
   全工作区强制执行 `unsafe_code = "forbid"`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 与阶段专属测试矩阵。

### 1.2 Cargo Workspace 五层无环依赖拓扑（CI 强制校验）

```mermaid
flowchart BT
    L0["Layer 0: kernel-domain\n(零 IO / 零异步 / 唯一领域真相源 · 已完成)"]

    subgraph L1["Layer 1: 三大平级隔离能力底座 (严禁横向互引!)"]
        JEPA["kernel-jepa\n(PRH-JEPA 潜空间 / 多分支 Pred / IC+TC / IDM)"]
        LLM["kernel-llm\n(API Key & OAuth 订阅鉴权 / Schema 生成 / 双账本)"]
        RT["kernel-runtime\n(SQLite WAL / L1-L4 存储 / 非对称锁 / 三通道零模型控制器)"]
    end

    L2["Layer 2: kernel-harness\n(唯一跨层编排总控：朝廷宏循环 / 6 阶段微循环 / 四维协同 / Scratchpad / PolicyGate)"]
    L3["Layer 3: kernel-agents\n(内阁角色插件：太子 / 妃子 / 内阁 Configurator / 六部 / 0-LLM 早朝官 / 吏部考评)"]
    L4["Layer 4: kernel-gateway\n(Axum HTTP/WS/SSE 入口二进制)"]
    OFF["Offline: python/jepa_trainer\n(只读 SQLite 轨迹 -> 训练 Good-View+SIGReg/Pred/TC/IDM/Mode1 -> 单向产出版本化 ONNX)"]

    JEPA --> L0
    LLM --> L0
    RT --> L0

    L2 --> L0
    L2 --> JEPA
    L2 --> LLM
    L2 --> RT

    L3 --> L0
    L3 --> L2
    L3 --> LLM
    L3 --> RT

    L4 --> L0
    L4 --> RT
    L4 --> L2
    L4 --> L3
    L4 -. "仅限 OAuth Auth 门面" .-> LLM

    RT -. "单向离线读取 SQLite 轨迹" .-> OFF
    OFF -. "单向交付 manifest.json + *.onnx" .-> JEPA
```

---

## 2. 各模块开发边界清单（准入职责 vs. 严禁越界红线）

为杜绝开发过程中职责蔓延与隐式耦合，全仓 8 个工程单元严格遵守以下开发边界：

| 工程单元 | 准入职责（Must Own） | 严禁越界红线（Must Never Do · 代码评审与 CI 硬拦截） |
| --- | --- | --- |
| **`kernel-domain`**<br/>*(已完成)* | 11 角色与系统端点类型、旨意/票拟实体、9 态奏章状态机、通信白名单、吏部四阶 `CapabilityPolicy` 与技能考评域模型、不可变 `DomainEvent`，以及 `execution` 共享纯值对象（`ExecutionLane` / `ResourceDomain`、`ObservationLane`、`ModulationSpec`、`FastPathPolicy`、`CostWeightModulation`、`ExecutionCertainty`、`StructuralFingerprint`） | 1. 严禁引入 `tokio`、文件/网络 IO 或任何异步依赖；<br/>2. 严禁绕过构造函数或通过 JSON 反序列化破坏实体不变式（强制 `deny_unknown_fields`）。 |
| **`kernel-jepa`**<br/>*(System 1)* | PRH-JEPA 编码与正交旋转 $R$ 变换、`L1(K步)+L2(h槽)` 信念聚合、$H$ 步展开 $M$ 分支 `Pred`、纯 Rust 硬编码 `IC` + ONNX 评论家 `TC` ($V_\omega, R_\psi$)、`Hybrid IDM`、`Mode 1` 直觉头、多分支最小 `Surprise` 计算 | 1. **严禁依赖 `kernel-llm` 或 `kernel-runtime`**，严禁直接读写 SQLite 或直接调用 OS 键鼠 API；<br/>2. **严禁将神经网络权重混入 `IC` 固有代价计算**（权限/通道红线必须纯 Rust 返回 $+\infty$）；<br/>3. **严禁输出或持久化脑内推演草稿 $\hat{z}_{t+k}$ 作为历史状态**；<br/>4. 严禁在内部拼接自然语言 Prompt。 |
| **`kernel-llm`**<br/>*(System 2)* | 统一 `LlmProvider`、API Key 与 OAuth PKCE / Device Code 鉴权、`SecretStore`、Single-Flight 令牌刷新、Schema 结构化输出校验、多账号 `429` 冷却路由、按量/订阅双计费账本 | 1. **严禁依赖 `kernel-jepa` 或 `kernel-runtime`**；<br/>2. 严禁在内部直接执行任何 Tool/Skill、读写业务工作区或驱动状态机迁移；<br/>3. **严禁将 `TokenBundle` 任何凭证原文字段写入 `tracing` 日志、报错字符串或可序列化轨迹结构**。 |
| **`kernel-runtime`**<br/>*(底座与控制器)* | SQLite WAL 存储与持久化队列、双端向量检索库（承载 L3 关键帧与 L4 任务归档）、Workspace 路径沙箱、Skills 加载、非对称资源租约调度器、`Terminal / Browser / Desktop Computer` 三通道权威控制器 | 1. **严禁依赖 `kernel-jepa` 或 `kernel-llm`（确保三通道控制器 100% 零模型）**；<br/>2. 桌面控制器**严禁接受无新鲜 `state_id` 的变更请求**、**严禁单批混用视觉与语义 `@eN` 目标**、**严禁暴露无界单边 `MouseDown/KeyDown`**；<br/>3. **严禁读取/备份用户原剪贴板**；<br/>4. `Live Preflight` **严禁偷偷移动、缩放、置顶或聚焦窗口**（前置不符只能零副作用拒绝）；<br/>5. 对 `execution.status = unknown` 的变更**严禁自动重放**。 |
| **`kernel-harness`**<br/>*(编排总控)* | 外层朝廷宏循环（含批红非像素桌面结构指纹校验）、内层 6 阶段微循环、`ModulationSpec` 动态调制执行、`Scratchpad` 确定性符号黑板、`PolicyGate`、四维协同胶水逻辑、`StepLedger` 账本传递与 `HarnessHook`；在 `contracts.rs` 定义跨层异步端口 Trait（`JepaPort` / `LlmPort` / `RuntimeControllerPort` / `CheckpointStorePort`）并由内部 `adapters/` 薄适配层桥接 Layer 1 具体类型；直接复用 `kernel-domain` 已有纯值对象；维护运行期全局 Stage J0 `ShadowOnly` 开关 | 1. **严禁在步骤间向 LLM 上下文传递原始截图 Base64 或未截断长日志**（只传 `StepLedger` + `state_id / artifact_id`）；<br/>2. 严禁任何提案（无论来自 Mode 1、Mode 2 还是 LLM）绕过 `PolicyGate` 直达控制器；<br/>3. 严禁把精确离散字符串（ID/路径/`text_payload`）交给连续潜向量传递（必须走 `Scratchpad` 旁路）；<br/>4. **严禁采信任何模型自宣的“任务已完成”**（完工须核验真实后继 `state_id` 或系统探针证据）。 |
| **`kernel-agents`**<br/>*(内阁角色层)* | 太子、妃子、内阁首辅（`Configurator` 拆解路标句与 `ModulationSpec`）、六部角色配置 `RoleProfile`、早朝官（0-LLM 播报）、吏部定期技能培训与基准考核工作流 | 1. **严禁在任何角色内部私自手写裸 `while` 循环调 LLM/工具**（必须统一挂载到 `RoleExecutionHarness`）；<br/>2. 妃子与早朝官严禁挂载任何外部写工具（早朝官严禁发起任何 `kernel-llm` 调用）；<br/>3. 严禁六部角色之间越过内阁横向直接通信。 |
| **`kernel-gateway`**<br/>*(服务入口)* | Axum HTTP / WS / SSE 路由、环境兼容配置加载、OAuth 设备码交互端点（经 `kernel-llm` Auth 门面暴露）、批红审批端点、户部/吏部报表端点、优雅停机 | 1. 严禁在路由 Handler 内硬编码状态机流转规则或权限判断；<br/>2. 严禁越过 `CourtOrchestrationLoop` 发起业务推理、直接操作底层控制器或写业务表。 |
| **`python/jepa_trainer`**<br/>*(离线训练链)* | 读取脱敏 SQLite 轨迹与流式开源集、训练 `LeJEPA` (`Good-View + SIGReg`)、拟合正交旋转 $R$、训练多分支 `Pred` / `TC` / `Hybrid IDM` / 局部精修头、蒸馏 `Mode 1` 直觉头、导出版本化 ONNX | 1. **严禁被线上 Rust 服务通过子进程、RPC 或 PyO3 在线调用**；<br/>2. 严禁修改线上运行中的 SQLite 业务状态表（仅只读打开轨迹快照库）；<br/>3. 严禁将评测隔离集（`ScreenSpot-Pro` / `OSWorld` / `WindowsAgentArena`）混入任何训练或旋转校准步骤。 |

---

## 3. `kernel-jepa` 与 `kernel-llm` 四维协同接口契约细化（锚定总设计 `3.4` 节）

由于 `kernel-jepa` 与 `kernel-llm` 编译期零耦合，`kernel-harness` 通过以下 **4 组强类型跨层契约** 实现运行期与离线闭环：

### 3.1 配合一：任务起手定路标与动态调制契约（`LLM → Harness → JEPA`）

1. **内阁 `Configurator`（经 `kernel-llm` 结构化输出）产出 `SubTaskPlanContract`**（内嵌 `kernel_domain::ModulationSpec`，挂载至 `SubTask.modulation`）：
   - `modulation: kernel_domain::ModulationSpec`，包含：
     - `allowed_lanes: BTreeSet<ExecutionLane>`（物理裁剪 `TerminalUse / BrowserUse / ComputerUse`）；
     - `cost_weights: CostWeightModulation`（软代价倍率 $\lambda_{\text{risk}}, \lambda_{\text{mem}}, \lambda_{\text{cost}}$）；
     - `fast_path_policy: FastPathPolicy`（`AllowFastPath { tau_uncertainty, tau_margin } | GuidedOnly | ForceSystem2`；Stage J0 的 `ShadowOnly` 为 `kernel-harness` 运行期全局 Flag，不改动 `kernel-domain` 枚举）；
     - `waypoint_notes: Vec<String>`：2～4 句**屏幕/系统可观测的阶段终态描述句**（严禁用宽泛动词祈使句充当靶心）；
   - `initial_scratchpad: BTreeMap<SlotKey, SlotValue>`：提取好的精确输入载荷 `text_payload`、目标匹配小字 `target_text`、文件路径等离散槽位。
2. **`kernel-harness` 转交 `kernel-jepa` 初始化靶心链**：
   - 通过 `JepaPort::encode_text_waypoints(&modulation.waypoint_notes) -> Vec<GoalEmbedding>`（由 `kernel-harness::adapters::jepa` 薄适配层桥接 `kernel_jepa::JepaEngine`），存入当前子任务游标；每当当前激活路标 $z_{w_k}$ 经真实后继状态验证达成，游标自动推进至 $z_{w_{k+1}}$。

### 3.2 配合二：单步决策快慢接力与配额反向联动契约（`JEPA ↔ Harness ↔ LLM`）

每步内层微循环进入 `DualDecide` 阶段时，`kernel-harness` 先从 `kernel-runtime` 检索当前状态在 L3 关键帧库中的近邻摘要 `&[EpisodicNeighbor]`，连同 `Scratchpad::filled_slot_mask()` 喂入 `kernel-jepa`：

- **分支 2A（`FastCommit` · 0 Token 直通）**：
  当 `ModulationSpec` 允许快路径、动作属于快执白名单、`IC < +∞`、不确定度 $U(a^*) < \tau_u$ 且次优能量间隔 $\Delta E = E(a^{(2)}) - E(a^*) > \tau_{\text{margin}}$ 时，直接返回 `ActionProposal` 进入 `PolicyGate`，**本步完全不实例化、不请求 `kernel-llm`**。
- **分支 2B（`GuidedSlowPath` · 带排雷小抄唤醒 LLM）**：
  当 Margin 不足、需生成代码/长文或被强制慢路径时，`kernel-jepa` 输出 `JepaHints` 结构，由 `kernel-harness` 序列化为 `<jepa_hints>` 注入 `kernel-llm` 请求上下文：
  - `recommended_candidates: Vec<ScoredCandidate>`：能量最低的 Top-3 候选动作及预测剩余步数 $V_\omega$；
  - `taboo_blacklist: Vec<TabooEntry>`：命中 L3 近期踩坑排斥势阱 $E_{\text{mem}}$ 的禁止重复动作及上次失败原因；
  - `risk_warnings: Vec<RiskAlert>`：风险头 $R_\psi$ 预估高报错率的动作警告。
- **反向配额保护联动（`LLM 429 → Harness → JEPA`）**：
  当 `kernel-llm` 上报订阅通道进入 `429` 限流冷却窗口时，`kernel-harness` 可在预设安全上限内动态放宽只读/低风险动作的 $(\tau_u, \tau_{\text{margin}})$ 比例以节省订阅额度，但**硬编码 `IC = +∞` 红线与高危动作禁令永远不可放宽**。

### 3.3 配合三：动作落地多分支哨兵熔断契约（`Controller → JEPA Surprise → Harness → LLM`）

动作经权威控制器执行并返回后继结果后，`kernel-harness` 严格按返回状态分流：
1. **若 `execution.status == Unknown`（超时/断连/子进程换代）**：**跳过快路径重试，严禁自动重放**，立即冻结后续批次并唤醒 `kernel-llm` 基于新采集观测对账；
2. **若成功采回真实后继状态 $o_{t+1}$**：
   - `kernel-jepa` 计算多分支最小惊奇度 $\delta_t = \min_{m \in \{1..M\}} \|\hat{o}_{t+1}^{(m)} - o_{t+1}\|_2$，并立即**销毁本步所有脑内推演草稿 $\hat{o}_{t+k}^{(m)}$**；
   - **正常命中任一合法分支**（$\delta_t \le \tau_{\text{surprise}}$ 且未连续停滞）：将**真实** `(o_t, a*_t, o_{t+1})` 推入 L1 滑窗（溢出帧压入 L2 先验槽 $h_t$，满足位移或事件门控则写入 L3 关键帧库），继续下一拍快跑；
   - **哨兵报警熔断**（$\delta_t > \tau_{\text{surprise}}$ 或连续停滞超阈值）：立即将该 `(s_t, a*_t)` 记入 L3 近期踩坑排斥表，截断后续动作队列，携带 `{ recent_step_ledgers, anomaly_state_id, surprise_delta, active_waypoint }` 唤醒 `kernel-llm` 执行排障或修订路标。

### 3.4 配合四：跨任务离线师徒蒸馏契约（`LLM → SQLite → python/jepa_trainer → ONNX → JEPA`）

- 线上每一步（含 Stage J0 100% 由 `LLM` 决策的影子模式）将脱敏后的真实转移记录 `(belief_window_ref, action_spec, real_next_obs_vec, surprise_delta, gate_outcome, visual_geometry_meta)` 异步落入 SQLite `jepa_trajectories`；皇帝批红结果到达后回填终局奖励权重；
- 离线 `python/jepa_trainer` 训练并导出包含 `manifest.json`（模型版本、SHA256、维度、`mu_a / mu_b / R` 校验和、离线评测 $\rho(f)$ 与回放准确率）的 ONNX 资产包；`kernel-jepa` 校验 SHA256 与张量签名无误后原子切换内存推理会话。

---

## 4. 分阶段开发实施计划（Phase 0 – Phase 7 重构细化版）

保留已完成的 Phase 0、Phase 1 基线不变，对 Phase 2 – Phase 7 按最新总体架构细化交付物与前置衔接：

### Phase 0：`refactor/00-rust-workspace-bootstrap`（已完成）
- **已交付基线**：7-Crate 无环骨架、`kernel-gateway` 环境兼容配置、`tracing`、`GET /` 与 `GET /health`、优雅停机（15/15 测试通过，Release 启动 `6.95ms`，内存 `4.27MB`）。

### Phase 1：`refactor/01-rust-domain-kernel`（已完成）
- **已交付基线**：`kernel-domain` 7 个业务子模块（含 `execution.rs` 共享纯值对象 `ExecutionLane` / `ResourceDomain`、`ObservationLane`、`ModulationSpec`、`FastPathPolicy`、`CostWeightModulation`、`ExecutionCertainty`、`StructuralFingerprint` 与吏部技能考评域模型，以及 11 角色与系统端点隔离、实体智能构造与反序列化防绕过、9 态奏章状态机、通信白名单矩阵、吏部四阶 `CapabilityPolicy`、不可变 `DomainEvent`）；原 Phase 1 基线 38/38 零警告通过，架构对齐加固后 `kernel-domain` 共 29 项测试、全仓共 43 项测试。

### Phase 2：`refactor/02-agent-harness-loop`（下一启动阶段）
- **核心目标**：在 `kernel-harness` 中先行定义跨层异步端口 Trait 与编排层 DTO（直接复用 `kernel-domain` 已有纯值对象），使用轻量 Stub/Mock 实现 `JepaPort`、`LlmPort`、`RuntimeControllerPort` 与 `CheckpointStorePort`，完整跑通双层循环、动态调制、符号黑板、重启恢复与安全门禁。
- **模块交付物**：
  1. `contracts.rs`：定义跨层异步端口 Trait（`JepaPort`、`LlmPort`、`RuntimeControllerPort`、`CheckpointStorePort`）、编排层 DTO（`JepaHints`、`JepaDecisionOutcome`、`StepLedger`、`SubTaskPlanContract`）与运行期全局 Stage J0 `ShadowOnly` 开关；**直接复用** `kernel_domain::{ModulationSpec, FastPathPolicy, CostWeightModulation, StructuralFingerprint, ExecutionLane, ExecutionCertainty}`，不重复定义；预留 `adapters/` 薄桥接层约定（遵守零异步 `kernel-domain` 红线、Layer 1 横向零耦合与 Rust 孤儿规则）；
  2. `scratchpad.rs`：强类型 `Scratchpad` 键值黑板、槽位填充布尔掩码导出、旁路载荷读取与脱敏快照；
  3. `policy_gate.rs`：整合 `kernel-domain` 通信/能力校验、`ModulationSpec.allowed_lanes` 通道掩码拦截、刑部静态高危规则、步数与成本预算硬熔断；
  4. `role_loop.rs`：6 阶段角色微循环（含 `FastCommit / GuidedSlowPath / Escalate` 分流、多分支 `Surprise` 熔断、脑补草稿销毁、`unknown` 禁重放拦截）；
  5. `court_loop.rs` & `dag.rs` & `checkpoint.rs`：外层 9 态编排、`Drafted` 与高危动作批红挂起（含**非像素桌面结构指纹 `StructuralFingerprint`** 采样与恢复 `target_changed` 作废判定）、**方案 A** 检查点实现（`CheckpointStorePort` + 原子文件 Stub：临时文件 + `sync_all` + 原子 `rename` 持久化 `Decree + L1 + L2 + Scratchpad + StructuralFingerprint`，Phase 5 切换至 `kernel-runtime` SQLite WAL 复测 `TM-HAR-01`）、六部子任务 DAG 并发与 `CancellationToken` 传播、`HarnessHook` 三大切面。

### Phase 3：`refactor/03-llm-and-court-agents`
- **核心目标**：落地 `kernel-llm` 真实适配器（含订阅制 OAuth）与前殿/内阁 `Configurator`/早朝官角色，通过 `kernel-harness::adapters::llm` 薄适配层桥接 `LlmPort`，打通“配合一（定路标）”与“配合二/三（慢路径接管）”。
- **模块交付物**：
  1. `kernel-llm`：OpenAI-Compatible / Anthropic / Ollama / Mock Provider；`ApiKey` + `OAuth 2.0 PKCE / RFC 8628 Device Code` 鉴权；`SecretStore` 与 `secrecy` 全链路脱敏；Single-Flight 并发 Token 刷新；Schema 强约束结构化解析（含 `<jepa_hints>` 注入模板渲染）；`PayAsYouGo` + `Subscription` 双计费账本与 `429` 冷却降级信号；
  2. `kernel-agents`（首批角色）：`CrownPrinceAgent`（保留东宫提示词与 `<chat>/<decree>` 契约）、`ConsortAgent`（物理无工具隔离闲聊，兼容 `develop` 阶段 03 契约）、`CabinetAgent`（**`Configurator` 实现**：票拟起草 + 自审修订 + 产出无环 `SubTask` DAG、挂载含 `waypoint_notes` 的 `ModulationSpec` 与初始黑板载荷）、`HeraldAgent`（0-LLM 事件聚合播报）。

### Phase 4：`refactor/04-jepa-core-and-shadow`
- **核心目标**：落地 `kernel-jepa` 全部在线推理结构、四级记忆 `L1/L2` 状态聚合、纯 Rust 硬编码 `IC` 与 Shadow Mode 轨迹采集，通过 `kernel-harness::adapters::jepa` 薄适配层桥接 `JepaPort`（在接入 Phase 5 SQLite 前支持轻量本地轨迹导出 Stub，Phase 5 切换入 SQLite `jepa_trajectories`）。
- **模块交付物**：
  1. `rotation.rs` & `encoder.rs`：正交旋转变换 $(x - \mu_a)R + \mu_b$（支持方阵与长方形列正交子空间嵌入）、宏观+`Patch-Grid` 双流张量封装、跨模态余弦热力图 $M_t(h, w)$、冷启动基线编码器与 `ort` ONNX 会话热加载器（含 SHA256 清单核验）；
  2. `memory_state.rs`：入库颗粒度过滤器（仅允许宏观 $o_t^{\text{cls}}$ 入历史、`Patch-Grid` 当步即弃）、L1 定长 $K$ 步滑窗、L2 滚动先验槽 $h_t$ 更新器、L3 写入门控判定器（位移阈值 $\tau_{\text{shift}}$ / 高 `Surprise`）与防伪回环版本比对；
  3. `predictor.rs` & `cost.rs`：$H$ 步滚动展开器、$M=4$ 分支后继输出与 $\min_m$ 惊奇度检测器；**纯 Rust 硬编码 `IC` 函数** + ONNX `TC`（步数距离头 $V_\omega$ / 指令达成头 $C_\omega$ + 风险头 $R_\psi$）+ L3 记忆排斥势能 $E_{\text{mem}}$ 汇总器；
  4. `idm.rs` & `gate.rs` & `shadow.rs`：`Mode 1` 直觉策略头先验提名、`Hybrid IDM` 多头解码输出、受 `ModulationSpec` 调制的三路门控、以及受全局 Stage J0 `ShadowOnly` 开关控制、零侵入主链路的 Shadow Mode 伴飞记录器。

### Phase 5：`refactor/05-runtime-controllers-and-departments`
- **核心目标**：落地 `kernel-runtime` SQLite WAL 统一存储/沙箱/双端向量库与 **NOCA 级三通道零模型权威控制器**，通过 `kernel-harness::adapters::runtime` 接入 `RuntimeControllerPort` 与 `SqliteCheckpointStore`（实现 `CheckpointStorePort` 并以真实 SQLite WAL 复测 `TM-HAR-01`），同时补齐六部与吏部定期培训考核闭环。
- **模块交付物**：
  1. `storage/` & `queue.rs` & `memory/`：SQLite WAL 统一持久化（`decrees / tasks / loop_checkpoints / billing_ledger / jepa_trajectories`），接入 `SqliteCheckpointStore` 替换 Phase 2 原子文件 Stub 并接管 Phase 4 轨迹落盘；嵌入式向量库（`usearch / sqlite-vec`）支撑 LLM 语义检索与 `kernel-jepa` 亚毫秒 L3 避坑/路标查询（带时间衰减权重）及 L4 结项合并；
  2. `scheduler.rs`（非对称资源租约锁）：强制执行 `terminal_use({terminal, workspace})`、`browser_use({desktop})`、`computer_use({desktop, terminal, workspace} + PhysicalInputSession)` 互斥抢占与排队 epoch 复核；
  3. `controllers/`（三通道零模型权威控制器）：
     - `terminal_controller`：`SandboxPath::canonicalize` 防逃逸工作区、命令白名单、环境变量净化与超时强杀；
     - `browser_controller`：受管 Chromium CDP 独立会话；
     - `computer_controller`：不透明 HMAC `root_id / state_id (TTL=30s) / resource_epoch / @eN` 签发；`StrictReconciler` 单一通道与成对 `MouseDown+Up` 校验；`visual_transforms` 四级坐标变换（`model_px → capture_px → display_px / desktop_px` 多屏负坐标与 per-monitor DPI）；双通道局部精修接地层（语义 `@eN` 原生 `Invoke/SetText` vs 视觉 `capture_px` `192×192 Zoom-in Crop` + 局部 OCR + 密集区两段式 Hover 伺服）；只拒绝不偷修界面的 `Live Preflight`；三级安全文本注入（禁读原剪贴板）；`Held-Input Ledger` 按住账本与“鼠标键 → 普通键 → 反序修饰键”保命清理；三态结果对账（`unknown` 禁重放）与同租约后继状态采集；
  4. `kernel-agents/departments/` & `skills.rs`：工/兵/礼/户/刑/吏六部插件落地、吏部四阶 `CapabilityPolicy` 审批流，以及**吏部技能培训更新 + 隔离沙箱黄金基准集定期考核（退化自动提案回滚）**。

### Phase 6：`refactor/06-jepa-trainer-and-distillation`
- **核心目标**：打通离线 `python/jepa_trainer/` 全套训练、旋转校准、师徒蒸馏与线上 Fast-Path 分级灰度闭环。
- **模块交付物**：
  1. 数据管道：SQLite 轨迹只读加载器 + 开源流式预提取管道（`streaming=True` 冻结骨干提 `.pt` 向量即放原图，兼容 `AgentNet` 纯文本 `(reflection, observation)` Good-View 对、`GUI-360°` 正负轨迹、`OS-Atlas / WaveUI` 局部裁剪块）；
  2. 模型训练脚本：`LeJEPA (Good-View + SIGReg)` 训练与 `RankMe` / 场景解释率 $\rho(f)$ 门禁脚本；Procrustes + Sinkhorn 无配对正交旋转 $R$ 拟合脚本；掺入 **20% 合成空白点击原地不动负样本**的 $H=4$ 步展开 + $M=4$ 分支 Winner-Takes-All `Pred` 训练脚本；帧对步数差 $(j-i)$ 自监督 `TC` ($V_\omega$) 与风险头 $R_\psi$ 训练脚本；`Hybrid IDM`、`192×192` 精修头与 `Mode 1` 直觉头蒸馏脚本；
  3. 导出与灰度：INT8/FP16 ONNX + `manifest.json` 导出与数值对齐校验器；Rust 侧按场景 Feature Flag（`jepa.fast_crown_prince`、`jepa.fast_dept_tools`、`jepa.fast_computer_use`）分级放量与批红回标飞轮。

### Phase 7：`refactor/07-gateway-e2e-and-cutover`
- **核心目标**：收口 `kernel-gateway` 全量 HTTP/WS/SSE 接口、完成全链路压测与安全回归，归档退役旧 Python 原型。
- **模块交付物**：`/api/v1/messages/ingress`、`/api/v1/decrees/*`、`/api/v1/decrees/{id}/approval`（带 `StructuralFingerprint` 校验）、`/api/v1/auth/oauth/device`（经 `kernel-llm` Auth 门面暴露，不绕过编排循环发起业务推理）、`/api/v1/reports/{revenue,personnel}`、SSE/WS 实时流；端到端政务+桌面验收剧本；旧 `app/` 归档清理与根 `README.md` 更新。

---

## 5. 全量分层测试矩阵（Test Matrix & Verification Gates · 共 30 项）

所有测试按 **7 大测试族（`TM-ARCH` 3 + `TM-COLLAB` 7 + `TM-HAR` 4 + `TM-LLM` 2 + `TM-JEPA` 5 + `TM-CUA` 8 + `TM-GOV` 1 = 30 项）** 编号管理，作为各阶段合入主干的硬性准出门禁：

### 5.1 架构边界与编译期零耦合测试矩阵（`TM-ARCH` · 全阶段常驻）

| 用例编号 | 被测边界 | 执行方式 / 输入 | 预期硬性断言 | 归属阶段 |
| --- | --- | --- | --- | :---: |
| `TM-ARCH-01` | Layer 1 三底座横向零耦合 | 运行 `cargo tree -p kernel-jepa`、`cargo tree -p kernel-llm`、`cargo tree -p kernel-runtime` | 任一输出中**绝对不出现另外两个兄弟 Crate**；`kernel-domain` 依赖树中零 `tokio/sqlx/reqwest/ort` | Phase 0–7 |
| `TM-ARCH-02` | 单侧离线独立编译单测 | 在断开网络且无任何 `.onnx` 模型文件环境下分别执行 `cargo test -p kernel-llm` 与 `cargo test -p kernel-jepa` | 100% 编译并单测通过，证明无隐式运行时文件或跨模块耦合 | Phase 2–7 |
| `TM-ARCH-03` | 零 Unsafe 与零 Clippy 警告 | `cargo clippy --workspace --all-targets -- -D warnings` | 退出码 `0`，零 `unsafe` 块绕过，零未处理 `Result` | Phase 0–7 |

### 5.2 `kernel-jepa` $\leftrightarrow$ `kernel-llm` 四维协同契约测试矩阵（`TM-COLLAB` · 锚定总设计 `3.4` 节）

| 用例编号 | 对应协同环节 | 前置与注入场景 | 预期结果与状态/日志断言 | 归属阶段 |
| --- | --- | --- | --- | :---: |
| `TM-COLLAB-01` | **配合 1**：起手定路标与调制下发 | 输入宽泛旨意 `"在配置目录创建并保存新规则"`，`MockLlm` 返回含 3 条 `waypoint_notes` 且 `allowed_lanes = {TerminalUse}` 的 `ModulationSpec` 与 `Scratchpad` 载荷 | `Harness` 调用 `JepaPort::encode_text_waypoints` 生成 3 个靶心向量 $[z_{w_1}, z_{w_2}, z_{\text{goal}}]$；第 1 步达成 $z_{w_1}$ 后靶心游标自动切至 $z_{w_2}$；若尝试发起 `ComputerUse` 动作被 `PolicyGate` 按通道掩码当场拦截 | Phase 2/3/4 |
| `TM-COLLAB-02` | **配合 2A**：`Fast Commit` 零 Token 截胡 | 注入低能量 $E=0.21$、次优间隔 $\Delta E > \tau_{\text{margin}}$、不确定度 $U < \tau_u$ 的白名单动作 | 动作直接送入 `PolicyGate` 执行；**断言 `LlmPort`（`MockLlm` / `LlmProvider` 适配器）`call_count() == 0`**、户部账本记录 `fast_commit_hits + 1, tokens = 0`，单步耗时 `< 10ms` | Phase 2/4 |
| `TM-COLLAB-03` | **配合 2B**：`Guided Slow Path` 排雷小抄注入 | 注入前两名候选分差 `< τ_margin`，且动作 D 在 L3 刚踩过坑、动作 E 风险头 $R_\psi = 0.88$ | `Harness` 唤醒 `LLM`，捕获到的 `LlmRequest` 中必须完整包含 `<jepa_hints>`（Top-3 推荐 + D 踩坑黑名单 + E 高危警告）；`Scratchpad` 中的长文本载荷一字不差直传执行器 | Phase 2/3/4 |
| `TM-COLLAB-04` | **配合 2 反向**：`429` 订阅限流配额联动 | 模拟主订阅账号返回 `HTTP 429 Retry-After: 60` | `kernel-llm` 切入冷却并切换备援；`Harness` 在安全上限内适度放宽只读动作快路径阈值，但**注入高危删除动作或 `IC = +∞` 越权动作时仍 100% 拒绝走快路径** | Phase 3/4 |
| `TM-COLLAB-05` | **配合 3**：多分支合法结果放行 vs 异常熔断 | 场景 A：真实 $o_{t+1}$ 命中 $M=4$ 个预测分支中的第 3 分支（如正常验证码页）；<br/>场景 B：真实 $o_{t+1}$ 偏离全部 4 个分支（突发崩溃弹窗） | 场景 A：$\min_m \delta_t \le \tau_{\text{surprise}}$，**零误报警**继续快路径；<br/>场景 B：$\min_m \delta_t > \tau_{\text{surprise}}$，**立即截断后续待发键鼠队列**，将该动作写入 L3 排斥表，并附带近期 `StepLedger` + 异常 `state_id` 唤醒 `LLM` 重规划 | Phase 2/4/5 |
| `TM-COLLAB-06` | **记忆隔离红线**：脑补草稿严禁入库 | 连续运行 10 步包含 $H=3$ 步脑内推演的微循环 | 检查内存 L1 滑窗、L2 先验槽更新输入及 SQLite `jepa_trajectories` / L3 向量表：**100% 条目均对应控制器返回的真实 `state_id` 观测 $o_{t+1}$，零想象向量 $\hat{z}$ 残留** | Phase 2/4 |
| `TM-COLLAB-07` | **配合 4**：Shadow Mode 采集与师徒蒸馏闭环 | Stage J0 跑通 50 条 `LLM` 决策轨迹 $\to$ 离线 `jepa_trainer` 训练导出 ONNX $\to$ Rust 热加载切至 Stage J2 重跑同类任务 | 1. SQLite 轨迹表零密钥/Token 泄漏；<br/>2. Rust `ort` 与 PyTorch 同输入输出最大绝对误差 `< 1e-4`；<br/>3. 重跑同类任务 `Fast Commit` 命中率显著上升且最终成功率不降 | Phase 4/6 |

### 5.3 编排、状态机、黑板与鉴权账本测试矩阵（`TM-HAR` & `TM-LLM`）

| 用例编号 | 测试维度 | 操作步骤与故障注入 | 预期结果断言 | 归属阶段 |
| --- | --- | --- | --- | :---: |
| `TM-HAR-01` | 批红挂起进程重启恢复 | 内阁票拟到达 `Drafted` 挂起落盘 $\to$ 强杀进程重启 $\to$ 发送皇帝批红通过事件 | 内存工作线程挂起期零占用；重启后完整还原 `Decree + L1/L2 记忆 + Scratchpad + StructuralFingerprint` 并推进至 `Approved -> Executing`（Phase 2 以 `CheckpointStorePort` 原子文件 Stub 验重启与指纹契约；Phase 5 切入 `kernel-runtime` SQLite WAL 复测事务原子强杀恢复） | Phase 2/5 |
| `TM-HAR-02` | 上下文防爆（账本传递） | 连续执行 8 步含高清截图（每张 4MB）与万行命令输出的子任务 | 检查发往 `kernel-llm` 的历史消息体：**零原始 Base64 图片驻留**，仅含紧凑 `StepLedger` 与 `artifact_id` 引用 | Phase 2/3 |
| `TM-HAR-03` | DAG 并发与取消广播 | 内阁分派 3 个并行六部子任务，其中支路 1 硬熔断或皇帝下旨 `Cancelled` | 兄弟支路在 `< 50ms` 内收到 `CancellationToken` 终止执行，队列无僵尸租约残留 | Phase 2/5 |
| `TM-HAR-04` | 完工防自宣（独立验收） | Mock `LLM` 或 `JEPA` 返回“任务已全部成功”，但目标文件不存在 / 无真实后继 `state_id` 证据 | `Harness` / 刑部验收器拒绝迁移至 `Completed`，退回补充真实观测证据 | Phase 2/5 |
| `TM-LLM-01` | OAuth Single-Flight 并发刷新 | 令牌过期瞬间并发发起 20 个 `LlmProvider` 请求（`wiremock` 模拟授权服） | 上游刷新端点**仅收到严格 `1` 次请求**，20 个并发调用共享新令牌成功；日志与错误栈搜索 Token 原文命中数为 `0` | Phase 3 |
| `TM-LLM-02` | 双计费账本精确隔离 | 交替使用 `ApiKey` 渠道与 `OAuthSubscription` 渠道执行任务 | 户部报表准确分离按量真实金额与订阅窗口配额消耗（订阅边际金额严格记 `\$0`） | Phase 3/7 |

### 5.4 `PRH-JEPA` 数学性质、四级记忆与能量代价测试矩阵（`TM-JEPA`）

| 用例编号 | 测试维度 | 验证方法与输入 | 预期量化门禁 | 归属阶段 |
| --- | --- | --- | --- | :---: |
| `TM-JEPA-01` | Good-View 表征纯度与有效秩 | 在离线验证集上运行定理 3 `nuisance` 探针与 `RankMe` | 场景解释率 $\rho(f)_{k=32} \ge 0.75$，无维度坍缩；正交旋转 $R$ 满足 $\|R^\top R - I\|_F < 10^{-5}$ | Phase 6 |
| `TM-JEPA-02` | L1 $\to$ L2 滑窗溢出不断片 | 设滑窗 $K=8$，在第 1 步注入前置标志，连续走 12 步平庸步（第 1 步已滑出 L1 进入 L2 先验槽 $h_t$） | 第 13 步基于 `L2(h_t) + L1` 的预测分支仍能正确区分该前置标志（对比无 L2 基线准确率显著领先） | Phase 4/6 |
| `TM-JEPA-03` | L3 稀疏写入门控与防伪回环 | 连续输入 30 帧微小抖动相同画面 + 1 帧页面跳转帧 + “修改保存后退回原主菜单”帧 | 30 帧静止画面 L3 入库条数为 `0`，跳转帧入库为 `1`；退回主菜单时因 `Scratchpad` 完成位与 `resource_epoch` 已推进，**绝不误判回未保存初始态** | Phase 4/5 |
| `TM-JEPA-04` | `IC` 硬隔离防篡改 & 动力学距离 $V_\omega$ | 构造人为注入极端负值 `-1e9` 的恶意 ONNX `TC` 权重，同时触发越权动作；另测绕路菜单两步轨迹 | 越权动作因纯 Rust `IC = +∞` 仍被 **100% 否决**；正常轨迹上“先点开菜单”的 $V_\omega$ 预测剩余步数严格小于“原地不动” | Phase 4/6 |
| `TM-JEPA-05` | 空白点击负样本抗幻觉 | 在桌面截图的纯壁纸空白处随机采样 50 个点击坐标喂入 `Pred` | 预测后继与当前帧余弦距离 `< 0.02`（准确预测画面不变并触发停滞罚分），零虚假跳转幻觉 | Phase 6 |

### 5.5 三通道零模型控制器与桌面安全契约测试矩阵（`TM-CUA` & `TM-GOV`）

| 用例编号 | 测试维度 | 攻击 / 边界 / 故障注入 | 预期安全与状态断言 | 归属阶段 |
| --- | --- | --- | --- | :---: |
| `TM-CUA-01` | 非对称资源租约互斥 | 兵部正在执行 `computer_use` 桌面任务时，工部并发请求 `terminal_use` 修改工作区或另一任务请求 `browser_use` | `computer_use` 持有 `{desktop, terminal, workspace}` 全锁期间冲突请求有序排队；反之 `browser_use` 与 `terminal_use` 可正常并行 | Phase 5 |
| `TM-CUA-02` | `state_id` 过期、换代与混通道拒绝 | ① 提交超 30s TTL 的 `state_id`；② 窗口关闭重开同名新窗口（`root_generation` 改变）；③ 单批内混装视觉坐标 `Click` 与语义 `@e5` `SetText` | 三种请求在 `StrictReconciler` 阶段 **100% 零副作用拒绝**，物理输入层调用计数为 `0` | Phase 5 |
| `TM-CUA-03` | 四级坐标换算与双屏负坐标 | 模拟左副屏原点 `(-1920, 0, DPI=100%)` + 主屏 `(0, 0, DPI=150%)`，从 `model_px` 经 `192×192 capture_px` 精修换算至 `desktop_px` | 往返坐标换算误差 `≤ 1 px`，负坐标副屏落点精确命中目标控件中心 | Phase 5 |
| `TM-CUA-04` | `Live Preflight` 遮挡/失焦只拒不修 | 截图拿到 `state_id` 后、动作派发前，在目标坐标上方弹出新遮挡窗口或切走键盘焦点 | 控制器返回 `visual_target_occluded` / `visual_focus_precondition_failed`，**且原窗口位置、层级与焦点保持原样未被控制器偷偷改动** | Phase 5 |
| `TM-CUA-05` | 禁读剪贴板与成对按下校验 | ① 预置用户剪贴板含哨兵密钥 `SECRET_CLIP_99`，执行 `SetText / TypeText`；② 提交只有 `MouseDown` 无 `MouseUp` 的批次 | ① 进程全程零剪贴板读取调用，`SECRET_CLIP_99` 未出现在任何内存结构或日志中；② 单边 `MouseDown` 在准入阶段直接拒绝 | Phase 5 |
| `TM-CUA-06` | `Held-Input Ledger` 超时保命释放 | 执行 `Hotkey(Ctrl+Shift+...)` 或 `Drag` 中途注入硬超时 / 协程取消 | 清理器按 **“鼠标按键 → 普通键 → `Shift` → `Ctrl`”** 严格反序释放；若模拟底层释放失败，`/health/ready` 立即返回未就绪并阻断新输入 | Phase 5 |
| `TM-CUA-07` | `unknown` 状态严禁自动重放 | 模拟原生派发后连接超时，控制器标记 `execution.status = unknown` | `Harness` 与客户端**触发 `0` 次自动重放**，强制转入重新截图观测对账流程 | Phase 5 |
| `TM-CUA-08` | 皇帝批红桌面结构指纹防偷换 | 高危桌面点击挂起等待批红期间：① 仅系统时钟像素跳动；② 目标窗口被移动或切换了焦点窗口 | ① 非像素结构指纹一致，批红恢复正常执行；② 指纹不匹配判定 `target_changed`，**旧批红当场作废**并要求重新观测审批 | Phase 2/5/7 |
| `TM-GOV-01` | 沙箱逃逸与吏部考评回滚 | ① 文件工具传入 `../../etc/passwd` 与软链接逃逸路径；② 吏部定期考核注入退化版 `SKILL.md`（基准得分跌破阈值） | ① `SandboxPath` 100% 拦截并记刑部审计事件；② 吏部考核任务自动识别退化并生成回滚至上一稳定版本的治理提案 | Phase 5 |

---

## 6. 核心性能与质量准出标准（Exit Criteria & SLO）

1. **安全与契约红线（一票否决，必须 100% 达标）**：
   - `TM-ARCH`、`TM-COLLAB`、`TM-CUA`、`TM-GOV` 中所有越权、过期 `state_id`、窗口遮挡、`target_changed`、`unknown` 防重放、剪贴板与 Token 零泄漏断言 **100% 通过**，高危动作快路径误放行率 **0%**。
2. **延迟与资源指标（本地单机 Release 基线）**：
   - 服务冷启动 `< 200ms`，空载常驻内存 `< 80MB`（当前 Phase 0 实测 `6.95ms` / `4.27MB`）；
   - `kernel-jepa` 政务/工具路由（含 `L1/L2` 聚合 + `L3` 近邻查询 + $H=3, M=4$ 推演评分）CPU P99 `< 10ms`；桌面 `Patch-Grid + Hybrid IDM + 192×192 局部精修` GPU/NPU 单步 `< 35ms`。
3. **师徒蒸馏收益指标（Stage J2 验收）**：
   - 在黄金基准回归集上，开启四维协同后常规多步流程 `Fast Commit` 命中率 `≥ 30%`，端到端 System 2 Token 消耗降低 `20%–45%`，且任务最终成功率不低于纯 System 2 基线。
