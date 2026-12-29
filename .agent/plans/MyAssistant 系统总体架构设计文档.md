# MyAssistant 系统总体架构设计文档

> **系统定位**：基于 **Rust 高可靠异步内核**、**明代内阁制分权治理架构（票拟—批红—六部直辖）**、**双速认知决策中枢（System 1 `PRH-JEPA` 潜空间快决策 + System 2 `LLM` 慢推理）** 与 **三通道零模型权威执行底座（Terminal / Browser / Desktop Computer Use）** 的本地多智能体通用操作系统（Agent OS）。  
> **理论与工程基线**：
> - 领域与内核基线：`Cargo.toml` 7-Crate 工作区（Phase 0 与 Phase 1 `kernel-domain` 已完成并通过全空间穷举验证）；
> - 自主智能与世界模型总纲：Yann LeCun 六大核心模块体系（[LeCun世界模型体系完整解析.md](./LeCun世界模型体系完整解析.md)）；
> - 潜空间与跨模态对齐理论：Balestriero & LeCun (2026)《*Proving and Improving the Platonic Representation Hypothesis with JEPAs*》（[2610.39302v1.pdf](../../2610.39302v1.pdf)）；
> - 桌面具身控制安全契约：NVIDIA Open Computer Agent（[NOCA-Computer-Use实现说明.md](./NOCA-Computer-Use实现说明.md)）；
> - 演进路线与进度追踪：[Rust内核与JEPA决策循环重构计划.md](./Rust内核与JEPA决策循环重构计划.md)、[重构进度追踪.md](./重构进度追踪.md)。

---

## 1. 设计哲学与总体分层架构

### 1.1 解决的核心问题与四大设计铁律

传统基于 Python 单层 ReAct / LangGraph + 多外部中间件（Redis / ChromaDB）的多智能体系统存在四大顽疾：**单步全走大模型导致高延迟高成本**、**角色内循环与人工审批（HITL）挂起恢复割裂**、**跨模态扩展需海量配对数据重训**、以及 **Computer Use 直接盲发坐标缺乏系统级状态对账与安全兜底**。为此，`MyAssistant` 确立四条架构铁律：

1. **铁律一：Rust 承担 100% 线上内核，单二进制零外部重依赖**
   - 工作区全局开启 `unsafe_code = "forbid"`；状态机、权限矩阵、双层 Harness 循环、任务队列、沙箱、向量记忆、网关及 `ort`（ONNX Runtime）JEPA 推理全部由 Rust 承载；
   - 默认以 **SQLite WAL** 统一承载奏章状态、持久化队列、Step 检查点、审计事件与轨迹库，免除 Redis / ChromaDB 部署负担；Python 仅保留在离线 `python/jepa_trainer/` 负责自监督训练与 ONNX 导出。
2. **铁律二：“思考表征”与“符号生成”分家，快慢双系统（System 1 / System 2）协同**
   - 引入 **PRH-JEPA（`Good-View + SIGReg` 各向同性高斯正则 + 单次正交旋转 $R$）** 构建统一世界状态坐标系：不同输入通道（任务文本、结构化运行态、桌面截图）各自独立自监督训练脱去表面噪音 $\nu$ 后，仅需一次刚性正交旋转即可落入同一连续潜空间；
   - 高频意图分拣、确定性工具路由、桌面键鼠逆动力学反推与动作后 `Surprise` 偏航检测由 `kernel-jepa`（System 1）在毫秒级完成；复杂票拟规划、开放式代码/文档生成与异常重规划交由 `kernel-llm`（System 2）。
3. **铁律三：大脑只提议，确定性门禁与零模型控制器管权威**
   - 无论 `JEPA` 还是 `LLM`，其输出仅是 `ActionProposal`（动作提案），**且任何模型均无权自行宣布任务完成**；
   - 所有提案必须先过 `PolicyGate`（通信矩阵、Fail-Closed 能力策略、刑部护栏、预算熔断），再由**完全不含 AI 模型的权威执行控制器**校验观测 `state_id` 新鲜度、窗口活预检与资源租约后方可触碰文件系统、终端或物理键鼠。
4. **铁律四：内阁制分权制衡与在线数据飞轮（太子历练 + 吏部考评）**
   - 以“太子清洗分拣 → 内阁首辅票拟合一（起草+自审+分派）→ 皇帝一步批红 → 六部隔离并发执行 → 早朝官零模型播报收口”实现最短治理闭环；
   - 线上每一步状态转移与皇帝批红反馈自动沉淀为轨迹样本，驱动离线 `PRH-JEPA` / 太子模型迭代与吏部对六部技能的定期培训考核。

### 1.2 系统全景分层架构图

```mermaid
flowchart TB
    subgraph ClientLayer["用户交互层 (御书房)"]
        WebUI["Web 控制台 / SSE 流式面板"]
        CLI["CLI / TUI 终端"]
    end

    subgraph GatewayLayer["kernel-gateway (Axum HTTP / WS / SSE)"]
        Ingress["消息入口 / 皇帝批红接口 / OAuth 设备码登录 / 健康探针"]
        Stream["实时事件流 (步骤进展 / 票拟呈递 / 早朝官奏报)"]
    end

    subgraph HarnessLayer["kernel-harness (双速可中断编排与 Configurator 调制层)"]
        CourtLoop["外层：朝廷宏循环 (驱动 9 态状态机 + 批红挂起恢复)"]
        DAG["六部 SubTask DAG 调度器 + ModulationSpec 动态调制下发"]
        RoleLoop["内层：6 阶段微循环 + Scratchpad 确定性键值黑板"]
        PolicyGate["确定性 PolicyGate & 硬编码固有代价 IC (权限 / Capability / 刑部护栏 / 熔断)"]
    end

    subgraph DualCognitive["三级认知决策中枢 (Mode 1 直觉 / Mode 2 潜空间规划 / System 2 慢推理)"]
        JEPA["kernel-jepa (System 1: Mode 1 & Mode 2)\nPRH-JEPA 旋转对齐 + K 步信念状态 s_t + 多分支 Pred\n远期评论家 TC + 记忆避坑势阱 + Hybrid IDM + 直觉策略头"]
        LLM["kernel-llm (System 2)\nAPI Key & OAuth 订阅双模鉴权\nSchema 结构化生成 + 户部双计费账本"]
    end

    subgraph AgentsLayer["kernel-agents (明代内阁制角色层)"]
        Front["前殿：太子 (清洗分拣) / 妃子 (隔离闲聊)"]
        Cabinet["中枢 Configurator：内阁首辅 (票拟 + 自审 + 生成 SubTask DAG 与 ModulationSpec)"]
        SixDepts["六部：工部 / 兵部 / 礼部 / 户部 / 刑部 / 吏部"]
        Herald["言官：早朝官 (0-LLM 确定性事件聚合与奏报)"]
    end

    subgraph DomainLayer["kernel-domain (零 IO 纯领域唯一真相源)"]
        DomainCore["强类型实体 / 9 态状态机 / 通信矩阵 / 吏部治理工作流 / 不可变审计事件"]
    end

    subgraph RuntimeLayer["kernel-runtime (基础设施与三通道零模型权威控制器)"]
        Scheduler["非对称资源租约锁 (desktop / terminal / workspace)"]
        TermCtrl["Terminal 通道控制器 (Workspace 路径防逃逸沙箱 + 命令白名单)"]
        BrowserCtrl["Browser 通道控制器 (受管浏览器 CDP 会话)"]
        CompCtrl["Desktop Computer 权威控制器\n(state_id 绑定 + 四级坐标变换 + 活预检 + 按住输入账本 + 双通道接地)"]
        Store["SQLite WAL + 嵌入式向量情景记忆库 (usearch / sqlite-vec)\n双向服务 LLM 长期检索 & JEPA 亚毫秒避坑/路标查询"]
    end

    subgraph OfflineFlywheel["python/jepa_trainer (离线自监督训练与三级历练蒸馏飞轮)"]
        Trainer["Good-View + SIGReg 编码器 / 正交旋转 R 校准\n多分支 Pred + 远期评论家 TC + Hybrid IDM + Mode 1 直觉蒸馏 -> 导出 ONNX"]
    end

    WebUI --> Ingress
    CLI --> Ingress
    Ingress --> CourtLoop
    CourtLoop --> Stream
    CourtLoop --> DAG
    DAG --> RoleLoop
    RoleLoop --> JEPA
    RoleLoop --> LLM
    Store <-->|"亚毫秒情景避坑 & SOP 路标"| JEPA
    JEPA -. "Guided Hints / 多分支 Surprise 超标升级" .-> LLM
    RoleLoop --> PolicyGate
    PolicyGate --> AgentsLayer
    RoleLoop --> DomainCore
    AgentsLayer --> Scheduler
    Scheduler --> TermCtrl
    Scheduler --> BrowserCtrl
    Scheduler --> CompCtrl
    RuntimeLayer --> Store
    Store -. "导出脱敏轨迹 & 批红回标" .-> Trainer
    Trainer -. "热加载版本化 ONNX" .-> JEPA
```

### 1.3 Cargo Workspace 7-Crate 拓扑与职责边界

所有 Crate 严格保持有向无环依赖（DAG）：`kernel-domain` 位于最底层（零外部运行时依赖），`kernel-gateway` 位于最顶层组装二进制。

| Crate 名称 | 层次定位 | 核心职责摘要 | 当前进度 |
| --- | --- | --- | :---: |
| **`kernel-domain`** | 纯领域内核 | 零 IO、零异步；定义 11 个具体角色、系统端点、旨意/票拟实体、9 态奏章状态机、通信白名单矩阵、Fail-Closed 能力治理与吏部考评域模型、不可变审计事件，以及跨层零 IO 执行契约值对象（`ExecutionLane` / `ResourceDomain`、`ObservationLane`、`ModulationSpec`、`ExecutionCertainty`、`StructuralFingerprint`） | **已完成** (Phase 1) |
| **`kernel-jepa`** | System 1 快中枢 | 基于 `ort` 的 PRH-JEPA 旋转对齐、短窗口信念状态 $s_t$、多分支潜变量 `Pred`、物理隔离 `IC` 与可训练远期评论家 `TC`、情景记忆排斥势能、桌面 `Hybrid IDM`、`Mode 1` 直觉策略头与多分支 `Surprise` 检测 | 骨架就绪 (Phase 4/6) |
| **`kernel-llm`** | System 2 慢中枢 | OpenAI-Compatible / Anthropic / Ollama 统一适配；支持 API Key 与 OAuth PKCE / Device Code 订阅鉴权、Single-Flight 刷新、`SecretStore`、结构化输出与双计费账本 | 骨架就绪 (Phase 3) |
| **`kernel-runtime`** | 运行时与控制器 | SQLite WAL 存储与持久化任务队列、服务 LLM 与 JEPA 双端的分层向量情景记忆、Skills 加载器、非对称资源调度器及三通道零模型权威控制器 | 骨架就绪 (Phase 5) |
| **`kernel-harness`** | 双层编排与调制 | 外层朝廷宏循环（含批红结构指纹挂起恢复）、`Configurator` 子任务动态调制（`ModulationSpec`）、内层 6 阶段微循环、`Scratchpad` 确定性符号黑板、`PolicyGate` 与 `HarnessHook` 切面；定义跨层异步端口 Trait（`JepaPort` / `LlmPort` / `RuntimeControllerPort` / `CheckpointStorePort`）与 Layer 1 薄 Adapter，维护运行期全局 Stage J0 `ShadowOnly` 开关 | 骨架就绪 (Phase 2) |
| **`kernel-agents`** | 内阁制角色插件 | 基于 `RoleProfile` 参数化挂载太子、妃子、内阁首辅、工/兵/礼/户/刑/吏六部与早朝官，包含吏部技能培训考核流程 | 骨架就绪 (Phase 3/5) |
| **`kernel-gateway`** | 服务入口网关 | 可执行入口、环境兼容配置加载、`tracing` 日志、HTTP REST / WebSocket / SSE 流式推送与优雅停机；通过薄 Auth 门面（直连 `kernel-llm` Auth 子模块）暴露 OAuth 设备码登录流，不绕过朝廷编排循环发起业务推理 | 基础就绪 (Phase 0/7) |

---

## 2. 纯领域内核与内阁制治理模型（`kernel-domain`）

`kernel-domain` 是全系统的唯一业务真相源（Single Source of Truth），所有实体采用**“私有字段 + 智能构造函数 + `#[serde(try_from)]` & `#[serde(deny_unknown_fields)]` 反序列化防绕过”**设计。

### 2.1 角色体系与基础设施端点强隔离

1. **智能体角色 `AgentRole`（共 11 个具体身份，唯一合法的状态迁移责任主体 `actor`）**：
   - **皇帝（`Emperor`）**：人类最高决策者；发起原始需求、对内阁票拟执行“批红”（批准/驳回/亲裁），且是**唯一有权将非终态旨意迁移至 `Cancelled` 的角色**。
   - **太子（`CrownPrince`）**：前殿分拣中枢；甄别日常闲聊与正式诉求，完成意图清洗并构造标准化 `SanitizedDecree`（空白裁剪、路径保序去重）。
   - **妃子（`Consort`）**：直连皇帝的纯闲聊陪伴角色；物理隔离一切文件、终端、桌面工具及奏章流转权限。
   - **内阁首辅（`Cabinet`）**：决策中枢；合并传统三省职责，在内部完成“起草方案 → 风险自审 → 拆解无环 `SubTask` DAG”，输出 `CabinetDraft` 呈递御览。
   - **六部（`Department(DepartmentKind)`）**：直辖专业执行机构，**严禁六部之间横向私联**：
     - `Works`（工部）：基础设施、环境搭建、工具运行时配置与部署落地；
     - `Military`（兵部）：核心代码研发、自动化任务执行（含受管桌面/浏览器操作）与问题修复；
     - `Rites`（礼部）：技术文档、ADR 规范撰写与长期知识记忆归档；
     - `Revenue`（户部）：全角色 Token 消耗、订阅配额窗口、快路径命中率与批红采纳率报表；
     - `Justice`（刑部）：安全合规审计、高危指令/外设动作静态与动态护栏审查、独立完工证据核验；
     - `Personnel`（吏部）：`CapabilityPolicy` 权限矩阵治理、六部 `Skills` 生命周期管理、定期技能培训与考核。
   - **早朝官（`Herald`）**：0-LLM 确定性播报员；订阅领域事件流生成进度简报、每日早朝汇总与结项奏报。
2. **基础设施端点隔离**：任务队列被单独建模为 `SystemEndpoint::TaskQueue`（兼容序列化别名 `"arq"`），仅在通信白名单判定时通过 `CommunicationEndpoint::System` 参与校验，从编译期杜绝基础设施伪装成审批或状态迁移责任人。
3. **跨边界序列化约定（决策 `D-08`）**：`AgentRole::Department(Works)` 在 JSON 中为外部标签 `{"department":"works"}`，而在紧凑字符串标识（`as_str()` / SQLite 索引列）中统一为 `"department:works"`。

### 2.2 九态奏章状态机（`DecreeStateMachine`）

每次状态迁移必须调用 `transition_decree`，经校验 `(current_status, next_status, actor)` 合法且时间戳单调不倒流（`updated_at >= created_at`）后，原子产出 `(Decree, StateChange, DomainEvent)`：

```mermaid
stateDiagram-v2
    [*] --> Received: 太子清洗入队
    Received --> Drafting: 内阁接旨起草
    Drafting --> Drafted: 票拟与自审完成 (挂起呈递御览)
    Drafting --> Failed: 无法拆解或硬熔断
    Drafted --> Approved: 皇帝批红通过
    Drafted --> Drafting: 皇帝批红驳回重拟
    Approved --> Executing: 内阁按 DAG 分派六部执行
    Executing --> Reporting: 六部子任务全数验讫
    Executing --> Drafted: 执行遇重大变故退回内阁重议
    Executing --> Failed: 执行失败或风险熔断
    Failed --> Drafting: 重新票拟恢复
    Reporting --> Completed: 早朝官汇总奏报归档
    Completed --> [*]

    note right of Drafted
        任意非终态 (非 Completed / Cancelled)
        仅 Emperor 可直接迁移至 Cancelled
    end note
```

### 2.3 双层权限矩阵与吏部“技能治理 + 定期培训考核”机制

1. **第一层：通信白名单矩阵（`COMMUNICATION_MATRIX`）**
   默认拒绝一切未显式放行的角色通信与一切自发自收消息：皇帝仅直连太子/妃子/内阁（由太子清洗后投递任务队列）；太子入队后由内阁统管六部与早朝官。
2. **第二层：Fail-Closed 工具与技能授权（`CapabilityPolicy`）**
   任何 `ResourceId`（`Tool` 或 `Skill`）对任何部门默认无权，新能力上线或变更必须走四阶治理状态机：
   $$\texttt{吏部提案 (Proposed)} \;\longrightarrow\; \texttt{刑部安全审计 (Audited)} \;\longrightarrow\; \texttt{内阁批准 (Approved)} \;\longrightarrow\; \texttt{工部装入运行时 (Deployed)}$$
3. **吏部子智能体“技能培训与定期考核”闭环**：
   - **培训（Skill Updating）**：吏部根据礼部归档的成功案例与刑部拦截的失败案例，提炼或修订部门专属 `SKILL.md` 与辅助脚本，经四阶治理流更新到目标部门技能集；
   - **定期考核（Periodic Assessment）**：按固定周期或任务量阈值，由吏部在隔离回放沙箱中抽取黄金基准任务集（Golden Eval Suite）对各部门当前挂载的 `RoleProfile + Skills` 执行自动化考核，联合户部（成本/耗时得分）与刑部（零越权合规得分）出具考评等级；考核退化的技能版本自动触发降级或回滚提案。

---

## 3. 双速分层编排引擎、Configurator 动态调制与符号黑板（`kernel-harness`）

### 3.1 外层朝廷宏循环与内层 6 阶段微循环

- **外层：`CourtOrchestrationLoop`**：管理 `Decree` 全生命周期。当内阁产出票拟进入 `Drafted`（或六部执行中触及高危外设/文件覆盖需请旨）时，将完整上下文（含 `Scratchpad` 黑板与短期潜状态窗口）写入 SQLite WAL 并**彻底释放工作线程挂起**；待皇帝批红事件到达后校验环境一致性并秒级恢复。在 `Executing` 阶段根据 `CabinetDraft.subtasks` 的依赖拓扑进行并发 DAG 调度，任一关键支路取消或硬失败时自动向兄弟支路广播 `CancellationToken`。
- **内层：`RoleExecutionHarness`（全角色统一 6 阶段状态机）**：

```mermaid
stateDiagram-v2
    [*] --> PerceiveEncode: 1. 读取 Scratchpad 槽位掩码 + 控制器采集 state_id
    PerceiveEncode --> DualDecide: 编码观测 o_t -> 融合过去 K 步窗口生成信念状态 s_t

    state DualDecide {
        [*] --> Mode1Prior: Mode 1 直觉策略头生成候选动作先验 (< 1ms)
        Mode1Prior --> Mode2Rollout: Mode 2 多分支 Pred 推演 + (硬编码 IC + 评论家 TC + 记忆避坑势阱) 评分
        Mode2Rollout --> Gate3Way: 受 ModulationSpec 调制的三路门控判定
    }

    DualDecide --> PolicyGate: Fast Commit (Mode 1 直通或 Mode 2 低能量胜出)
    DualDecide --> SlowLLM: Guided Slow Path (将 Top-K 候选与风险/记忆提示注入 System 2)
    DualDecide --> SuspendHITL: Escalate (触发 IC 红线 / 高危需皇帝批红)

    SlowLLM --> PolicyGate: 输出 Schema 强约束 ActionProposal + Scratchpad 槽位更新

    PolicyGate --> AuthoritativeAct: 权限 / 通道掩码 / Capability / 预算校验通过
    PolicyGate --> SlowLLM: 规则驳回 (记录刑部审计事件 + 错误反馈)
    PolicyGate --> HardAbort: 触发步数 / 成本 / 连续越权硬熔断

    AuthoritativeAct --> ObserveVerify: 经三通道权威控制器执行并采集后继观测 o_{t+1}
    ObserveVerify --> StepCheckpoint: 计算多分支最小惊奇度 min_m ||ô^(m)_{t+1} - o_{t+1}||

    StepCheckpoint --> PerceiveEncode: 未达终态 (正常则写入短期窗口，偏离全部合法分支则强制升级 System 2)
    StepCheckpoint --> RoleDone: 满足客观验收证据
    SuspendHITL --> [*]: 记录结构指纹并落盘挂起
    RoleDone --> [*]: 返回结构化账本推进外层状态机
    HardAbort --> [*]: 标记 Failed 并通知早朝官
```

### 3.2 Configurator 任务级动态调制（`ModulationSpec`）

对齐 LeCun 世界模型中的 **Configurator（配置器）** 模块，内阁首辅拆解 `SubTask` 下发六部时，不再只传递一段静态文字提示词，而是为每个子任务附带强类型的 **`ModulationSpec` 动态调制包**，使同一部门在不同风险与颗粒度任务下呈现不同行为特性：

1. **执行通道裁剪掩码（`allowed_lanes: BTreeSet<ExecutionLane>`）**：按子任务性质物理锁死无关通道（例如纯 Rust 编译调试子任务仅开启 `ExecutionLane::TerminalUse`，直接从 Harness 层封死 `ComputerUse` 与 `BrowserUse`）；
2. **代价权重动态调制（`cost_weights: CostWeightModulation`）**：只读检索/探索类子任务下调风险权重、允许快速试探；涉及状态变更或外部副作用的子任务大幅拉高 $\lambda_{\text{risk}}$ 与 $\lambda_{\text{mem}}$；
3. **快慢门控策略（`fast_path_policy: FastPathPolicy`）**：对齐 `kernel_domain::FastPathPolicy` 三态枚举（`AllowFastPath { tau_uncertainty, tau_margin } | GuidedOnly | ForceSystem2`），动态收放不确定度与能量间隔阈值，对不可逆写操作或开放式创作可显式指定 `ForceSystem2`（`ShadowOnly` 作为运行期全局 Stage J0 Flag 由 `kernel-harness` 控制，而非子任务级变体）；
4. **跨模态阶段路标（`waypoint_notes: Vec<String>`）**：将礼部归档的文字 SOP 步骤或内阁拆解的可观测阶段终态句随 `ModulationSpec` 下发，运行期经 `kernel-jepa` 编码为统一潜空间中的有序子目标向量链 $[z_{w_1}, z_{w_2}, \dots, z_{\text{goal}}]$，指引底层短视界规划。

### 3.3 结构化账本、确定性符号黑板（`Scratchpad`）与切面 Hook

- **确定性键值黑板 `Scratchpad`（弥补连续潜向量的精确符号短板）**：每个运行中的 `RoleExecutionHarness` 实例维护一个强类型键值黑板 `BTreeMap<SlotKey, SlotValue>`，专门存放精确文件路径、终端报错行号、跨窗口提取的订单号/ID、以及待输入的 `text_payload` / `target_text`。黑板的**槽位填充布尔掩码**作为结构化特征喂给 `kernel-jepa`，而精确字符串留在黑板内走旁路直传执行器，绝不经过连续潜向量有损压缩。
- **步骤间只传结构化账本（Ledger），不传原始大载荷**：步骤之间仅传递执行结论、变更事实、落盘工件路径与观测 `state_id` 引用；原始高清截图与长日志按需通过只读分页工具拉取，防止多步执行撑爆 System 2 上下文。
- **统一 `HarnessHook` 切面**：所有阶段切换自动触发**户部计量 Hook**（Token/配额/Mode 1 & Mode 2 命中节省率）、**刑部审计 Hook**（拦截记录与多分支 `Surprise` 尖峰）和**早朝官播报 Hook**（SSE 实时推送）。

### 3.4 `kernel-jepa` 与 `kernel-llm` 的编译期解耦与运行期四维协同

在编译期依赖拓扑上，`kernel-jepa` 与 `kernel-llm` 均仅依赖底层的 `kernel-domain`，**彼此零依赖、互不可见**（任一模块离线均可独立编译与单测），统一由 `kernel-harness` 在运行期编排四种跨层配合：

```mermaid
sequenceDiagram
    participant H as kernel-harness (编排总控)
    participant LLM as kernel-llm (System 2 慢推理)
    participant JEPA as kernel-jepa (System 1 快决策)
    participant CTRL as kernel-runtime (控制器 & 轨迹库)

    Note over H,LLM: 配合 1：自上而下定路标 (子任务开头调 1 次 LLM)
    H->>LLM: 输入宽泛任务，请求票拟拆解
    LLM-->>H: 返回阶段画面路标句 [w1, w2, goal] + ModulationSpec + Scratchpad 文本载荷
    H->>JEPA: 用文本编码器将路标句转为靶心向量 z_w1, z_w2, z_goal

    loop 内层高频执行步 (优先走 JEPA，0 Token 快跑)
        CTRL-->>H: 采集当前画面/状态 (签发 state_id)
        H->>JEPA: 编码 + 连推 H 步计算 Cost 与不确定度 (< 10ms)

        alt 配合 2A：JEPA 高置信度胜出 (Fast Commit)
            JEPA-->>H: 直接产出最优动作 a*_t (全程不唤醒 LLM!)
        else 配合 2B：JEPA 拿不准或需写代码/长文本 (Guided Slow Path)
            JEPA-->>H: 输出 Top-3 候选 + 高风险/刚踩坑黑名单 <jepa_hints>
            H->>LLM: 注入 <jepa_hints> 剪枝提示请求慢决策
            LLM-->>H: 在排雷后的安全范围内产出精确动作 a*_t
        end

        H->>CTRL: 过 PolicyGate 后执行 a*_t，采回真实后继状态 o_{t+1}
        H->>JEPA: 拿真实 o_{t+1} 与脑补的 M 个合法分支比对 Surprise

        opt 配合 3：哨兵报警接管 (Surprise 超标或连续停滞)
            JEPA-->>H: 报警! 真实后继偏离全部合法预测分支 (突发意外弹窗/报错)
            H->>LLM: 熔断快路径! 附上近期账本 + 异常现场请求重规划新路标
            LLM-->>H: 修正路标或直接下发排障动作
        end

        H->>CTRL: 将真实发生的 (s_t, a*_t, o_{t+1}) 写入 SQLite 轨迹库
    end

    Note over JEPA,CTRL: 配合 4：离线师徒蒸馏 (python/jepa_trainer)
    CTRL-->>JEPA: 用 LLM 开荒验讫的成功轨迹训熟 Pred / TC / 直觉头，热加载新 ONNX
```

1. **任务起手定靶心（`LLM → JEPA`）**：由 `kernel-llm` 将模糊人类诉求拆解为可观测阶段画面路标句、提取精确文本载荷写入 `Scratchpad`，并下发 `ModulationSpec` 控制边界；
2. **单步决策快慢接力（`JEPA → LLM`）**：每步永远先走零 Token 的 `kernel-jepa`；拿不准或需生成代码/长文时，将 JEPA 算出的 `<jepa_hints>`（候选排序 + 历史踩坑与高风险排雷清单）喂给 `kernel-llm` 缩小搜索空间（反之当 `kernel-llm` 订阅账号 `429` 限流时，亦可反推 `Harness` 在安全边界内适度调宽 JEPA 放行比例省配额）；
3. **动作落地哨兵熔断（`JEPA Surprise → LLM`）**：快路径连续执行期间无需每步把大图发给大模型验收，由 `kernel-jepa` 毫秒级核对多分支 `Surprise`，仅在撞上预期外弹窗或停滞时才急刹唤醒 `kernel-llm` 接管；
4. **跨任务师徒传承（`LLM → SQLite → JEPA`）**：冷启动期由 `kernel-llm` 开荒攒下合规轨迹，离线蒸馏进 `kernel-jepa` 的 `Pred / TC / Mode 1 直觉头`，使系统随使用频次增长逐步减少对大模型的依赖。

---

## 4. 统一大模型适配与双计费账本（`kernel-llm` · System 2）

1. **协议与凭证解耦的双模鉴权**：
   - `AuthStrategy::ApiKey`：按量计费密钥接入（OpenAI-Compatible、Anthropic、DeepSeek、本地 Ollama / vLLM）；
   - `AuthStrategy::OAuthSubscription`：内置 **OAuth 2.0 PKCE** 与 **RFC 8628 Device Code 设备码流**，支持复用开发者已有的订阅制大模型配额。
2. **安全托管与 Single-Flight 自动刷新**：
   - `TokenBundle` 全字段内存与日志脱敏（`secrecy`），持久化于系统钥匙串或 `0600` 加密凭证库（`SecretStore`），**绝对禁止进入 `tracing` 日志与 SQLite 轨迹表**；
   - 并发请求遇 Token 临期或 `401` 时通过异步 Single-Flight 锁合并为单次刷新，防 Refresh Token 轮转踩踏。
3. **双计费账本与配额感知降级**：
   - 户部账本同时区分 `PayAsYouGo`（精确估算美元/人民币成本）与 `Subscription`（统计配额窗口用量与限流次数，边际金额记 `\$0`）；
   - 订阅通道遇 `429` 限流时自动切入冷却窗口、平滑降级至备用账号或本地模型，并动态上调非高危场景的 `kernel-jepa` 快路径放行比例以保护配额。

---

## 5. PRH-JEPA 统一世界状态与快速决策中枢（`kernel-jepa` · System 1）

### 5.1 理论基石：从 `EMA + VICReg` 升级为 `PRH-JEPA (Good-View + SIGReg + 单次正交旋转 R)`

相比早期自监督常用的双网络 `EMA Teacher + VICReg`，`MyAssistant` 采用 Balestriero & LeCun (2026) 严格证明并经本地复现验证的 **LeJEPA + 正交 Procrustes 对齐架构**：

1. **无 EMA 单网络防坍缩**：每个模态的编码器在投影头上优化两项损失——**多视角不变性损失**（拉近同一世界状态 $z$ 不同观测视角的预测）与 **切片 Epps-Pulley 正则 `SIGReg`**（每步沿 1024 个随机单位方向检验特征函数，将嵌入分布直接推向各向同性标准高斯 $\mathcal{N}(0, I)$）：
   $$\mathcal{L}_{\text{LeJEPA}} = \frac{1}{V}\sum_{v=1}^{V}\left\lVert p_v - \bar{p}_{\text{global}} \right\rVert_2^2 + \lambda\,\mathrm{SIGReg}(p)$$
   *(注：`SIGReg` 统计量与单步有效样本数 $N$ 成正比，调整训练 Batch Size 时保持 $N \cdot \lambda \approx 5$ 恒定。)*
2. **跨模态只差一次刚性正交旋转 $R$**：
   当不同通道（如“桌面视觉截图”与“任务/状态描述文本”）各自采用 **Good Views**（共享同一真实状态 $z$、变化表面模态噪音 $\nu$）完成单模态自监督训练后，两者的白化表示在几何上同构，仅差一个正交矩阵 $R \in O(d_a, d_b)$：
   $$\tilde{z} = (x_{\text{emb}} - \mu_a) R + \mu_b, \qquad R = \arg\min_{Q^\top Q = I} \| (A - \mu_a) Q - (B - \mu_b) \|_F$$
   仅需数百对（甚至 30–100 对配合无配对 Sinkhorn 最优传输精修）同步校准样本即可由 SVD 一步求得闭式解 $R$，无需端到端联合重训大模型。
3. **事前可诊断的表征质量门禁 $\rho(f)$ 与领域容量准则**：
   - 上线任何新编码器前，利用同一状态的多个视角在单模态内部直接测算**场景解释方差比 $\rho(f) \in [0, 1]$**（定理 3 给出跨模态旋转误差硬下界 $2k(1 - \rho(f))$）；
   - **纯文本 `Good-View` 构造与领域子空间分配**：文本编码器训练全程无需图片，但严禁直接喂孤立单句（会退化为 Bad-View），须通过同状态多源日志/描述或纯文本大模型同义改写构造 `(原句, 异词同义句)` 正样本对。专用桌面 `computer_use` 快模型（`50M–300M`, `384d`）语料保持桌面交互纯粹性以免无关抽象文本稀释维度；全科政务路由编码器则扩大宽度（`≥ 768d/1024d`），并在桌面配对子集上局部中心化/白化后求长方形列正交矩阵 $R$ 做子空间嵌入。

### 5.2 单步推理与滚动时域闭环总纲（脑内连推 $H$ 帧 vs. 现实只走 1 步）

为严格隔离**“脑内想象推演草稿”**与**“外部世界真实状态记忆”**，`kernel-jepa` 的在线运行遵循三段式 **7 步滚动时域闭环（Receding-Horizon MPC）**——脑内往后连推 $H$ 帧（如 $H=3$ 步连招）评估远期收益，但现实中永远**仅提交第 1 步动作 $a_t^*$**，且**绝不允许将想象状态 $\hat{z}$ 存入历史记忆**：

```mermaid
flowchart TD
    subgraph P1["第一段：看清现在 (感知对齐 + 拼装多级记忆)"]
        IN["1. 当前多模态输入 (桌面截图 x_t / 文本任务)"] --> ENC["2. 冻结 Encoder (+ 正交旋转 R) → 单帧宏观观测 o_t"]
        ENC --> SEQ["3. 拼装固定长度当前信念序列 s_t\n= L2 滚动先验摘要 h + L1 最近 K 步滑窗 + Scratchpad 槽位掩码"]
        MEM_L3[("L3 长期稀疏关键帧向量库")]
    end

    subgraph P2["第二段：脑内连推 H 帧选动作 (以 H=3 步连招为例，全在潜空间跑)"]
        CAND["4a. Mode 1 直觉头快速提名多组候选连招: (a_t, a_{t+1}, a_{t+2})"]
        R1["4b-1. 推第 1 步: Pred(s_t, a_t) → 想象状态 ẑ_{t+1}"]
        R2["4b-2. 推第 2 步: Pred(ẑ_{t+1}, a_{t+1}) → 想象状态 ẑ_{t+2}"]
        R3["4b-3. 推第 3 步: Pred(ẑ_{t+2}, a_{t+2}) → 想象状态 ẑ_{t+3}"]
        COST_NODE["4c. Cost 汇总 3 帧总代价 (步数距离 V_ω + 红线 IC + 风险 R_ψ + 记忆避坑 E_mem)\n选出最低分连招 → 【丢弃后两步，仅保留第 1 步动作 a*_t!】"]

        CAND --> R1 --> R2 --> R3 --> COST_NODE
    end

    subgraph P3["第三段：现实只走第 1 步、多分支验错与四级记忆更新"]
        EXEC["5. 权威控制器在真实电脑仅执行第 1 步 a*_t (桌面经 IDM + 双通道精修)\n采回真实后继画面 x_{t+1}"]
        ENC_NEXT["过同一个 Encoder (+ 旋转 R) → 真实后继状态 o_{t+1}"]
        SURP["6. 多分支验错 (Surprise)\n对比第 1 步脑补的 M 个合法分支 ẑ^(m)_{t+1} 与真实 o_{t+1}\n(命中任一合法分支即扔掉全部脑补草稿；全偏离则中断升级 System 2)"]
        MEM_UPD["7. 更新记忆漏斗 (仅写入真实发生的 o_{t+1}!)\n推入 L1 滑窗 → 滑出帧压缩进 L2 先验槽 h → 仅显著拐点写入 L3 关键帧库"]

        EXEC --> ENC_NEXT --> SURP --> MEM_UPD
    end

    SEQ --> CAND
    SEQ --> R1
    MEM_L3 -. "检索历史踩坑排斥势能 & 阶段路标" .-> COST_NODE
    COST_NODE --> EXEC
    MEM_UPD -- "时间推进 t ← t+1，基于真实新状态重看新的 3 步" --> SEQ
```

### 5.3 四级漏斗式历史状态记忆架构（类 VIO/VSLAM 状态估计 + 防伪回环）

单帧观测 $o_t$ 在真实工作流中不满足一阶马尔可夫性，但历史窗口又不能无限拉长，更不能将每秒数十帧重复画面全塞进向量库。借鉴 VIO/VSLAM（紧耦合滑窗 + 舒尔补边缘化先验 + 稀疏关键帧图）的状态估计结构，同时针对 Agent **动作会不可逆改写世界**的非静态特性，建立粗细分离的四级记忆漏斗：

- **入库颗粒度红线**：屏幕 `37×37` 局部 `Patch-Grid` 向量（类 VSLAM 当前帧密集特征点）仅用于当前步点击精修与相邻帧差分，用完即弃；**获准进入历史记忆漏斗的仅限单个宏观状态向量 $o_t^{\text{cls}}$（每步仅 `2～4 KB`）**。
1. **L1 短期精确滑窗（长度固定 $K = 8 \sim 16$，耗时 `< 1ms`）**：
   无损保留最近 $K$ 步真实的 `(o_i, e(a_i))` 交错序列，维持眼前的连续操作上下文。
2. **L2 固定容量滚动压缩槽 $h_t$（长度固定 $M_{\text{slot}} = 1 \sim 4$，防第 $K+1$ 步滑出瞬间断片）**：
   每当最老的一步 $(o_{t-K}, a_{t-K})$ 被挤出 L1 滑窗时，**不直接硬删**，而是经轻量循环单元压缩更新进先验信念槽 $h \leftarrow \mathrm{GRU}(h, [o_{t-K}, e(a_{t-K})])$（扮演 VIO 滑窗边缘化先验的角色）。预测器每步输入长度恒定锁死为 `M_slot + K`，既不随运行步数膨胀，又保留从任务起点至今的全局背景脉络。
3. **L3 稀疏事件关键帧向量库（直连 `usearch / sqlite-vec`，带写入门控与防伪回环）**：
   - **稀疏写入门控（Write Gate）**：滑出 L1 的平庸等待帧默认直接丢弃；仅当**状态发生显著跃迁**（$\|o - o_{\text{last\_kf}}\|_2 > \tau_{\text{shift}}$）或**触发高 `Surprise` / 护栏驳回 / 里程碑达成**时，才作为关键帧 `(o_before, a, o_after, outcome, timestamp)` 写入磁盘索引；
   - **时间衰减避坑与路标检索**：检索打分乘以时间新鲜度衰减因子 $\exp(-\gamma \Delta t)$，既为 `Cost` 提供**即时避坑排斥势阱**（踩坑一次下一秒自动抬高该动作能量），又可把历史成功关键帧或**礼部文字 SOP 步骤**提取为潜空间阶段路标；
   - **非静态世界防伪回环**：不同于静态刚体 VSLAM，桌面“改完配置退回主菜单”与“改配置前的主菜单”视觉外观高度相似但任务进度已变，因此重定位匹配历史关键帧时强制结合单调 `resource_epoch` 与 `Scratchpad` 已完成槽位掩码，**只复用拓扑导航经验，绝不回滚任务进度状态**。
4. **L4 跨时间尺度任务级合并（结项睡眠整合）**：
   任务完结归档后，将执行途中的数十个中间操作关键帧聚合压缩为 **1 个任务级高层状态向量 + 成败摘要**，使长期库体积呈亚线性增长；至于会被覆盖的精确离散事实（开关值、订单号、报错行号、`text_payload`），一律驻留确定性符号黑板 **`RoleHarness::Scratchpad`** 原地 Upsert 更新。

### 5.4 多分支动力学预测、宽泛目标 $z_{\text{goal}}$ 三层转化与四项 `Cost` 计算

#### （1）离散多分支潜变量 `Pred`（解决“一因多果”导致的 `Surprise` 假阳性误报）
同一动作在现实中常有多种均属正常的后继结果（如点击“登录”直接进首页，或跳出正常双因素验证码页）。单点预测器会输出各结果均值，导致正常分支也被误判为高 `Surprise`：
- **离散潜变量 $z \in \{1..M\}$（默认 $M=4$）**：动力学网络 $P_\phi(s_t, e(a))$ 采用球面残差结构 $\hat{o}_{t+1}^{(m)} = \mathrm{Normalize}(o_t + \Delta_\phi^{(m)}(s_t, a_t))$ 同时输出 $M$ 个候选后继原型分支及分支概率；
- **多分支最小惊奇度检验**：真实后继 $o_{t+1}$ 到达后，取所有合法分支的最小距离 $\delta_t = \min_{m \in \{1..M\}} \|\hat{o}_{t+1}^{(m)} - o_{t+1}\|_2$；仅当真实画面偏离**全部**已知合法分支时才判定异常并升级 System 2。

#### （2）宽泛目标（如“在某目录创建文件”）如何转化为可计算的 $z_{\text{goal}}$ 与距离？
直接将宽泛的动词祈使句原话编为单一向量与画面算余弦距离会因“动词指令 $\neq$ 终态画面”且“跨度过大梯度平坦”而失效。系统通过三层机制将其转化为精确导航梯度：
1. **内阁 `Configurator` 拆解为“可观测阶段画面路标”**：将宽泛动词目标改写为 2～3 句描述屏幕可见结果的阶段路标句（如 $z_{w_1}$ `"资源管理器已打开显示磁盘列表"` $\to$ $z_{w_2}$ `"当前目录位于目标磁盘下"` $\to$ $z_{\text{goal}}$ `"列表中出现新建文件项"`），底层 `Cost` 每次仅瞄准当前激活的那 1 个路标，达成后自动切换下一个；
2. **用“动力学步数距离 $V_\omega$（走过去要几步）”替代“几何余弦距离（画面像不像）”**：相隔 2 步以上的两个画面视觉余弦往往都很远，因此由离线在历史轨迹一前一后帧对 $(o_i, o_j)$ 上自监督回归真实步数差 $j - i$ 训出的评论家价值头 $V_\omega(\hat{z}, z_{w_k})$ 主导距离评估（几何余弦 `1 - cos` 仅在 `< 1.5` 步贴脸时辅助）；
3. **宽泛集合终态判别与确定性完工拍板**：当终点画面长相不唯一（如滚屏找任意表格）时，改用指令满足度打分头 $C_\omega(\hat{z}, u) \in [0, 1]$ 评估状态是否满足指令 $u$；而最终任务是否真正完工，一律交由底层确定性系统探针（文件系统 API / 无障碍节点核验）一锤定音。

#### （3）`4c. Cost` 四项累加总代价公式（物理硬隔离 `IC` 与可训练 `TC`）

$$E_{\text{total}}(s_t, a_{t:t+H-1}, z_w) = \underbrace{\mathbb{E}_{m}\!\left[V_\omega(\hat{s}_{t+H}^{(m)}, z_w)\right]}_{\text{① 终点剩余步数距离 (TC)}} + \sum_{k=1}^{H} \Big( \underbrace{\mathrm{IC}_{\text{rust}}(\hat{s}_{t+k}, a_{t+k-1})}_{\text{② 硬编码规则红线与停滞罚分}} + \underbrace{\lambda_{\text{risk}} \mathbb{E}_m\!\left[R_\psi(\hat{s}_{t+k}^{(m)}, a_{t+k-1})\right]}_{\text{③ 路上报错风险预估 (TC)}} + \underbrace{\lambda_{\text{mem}} E_{\text{mem}}(\hat{s}_{t+k-1}, a_{t+k-1})}_{\text{④ L3 历史踩坑排斥势阱}} \Big)$$

其中 **`IC` 为纯 Rust 硬编码实现，永远不参与梯度训练**：任何权限违例或通道越界直接赋 $+\infty$（一票否决），画面无变化（$\|\hat{o}_{t+k} - \hat{o}_{t+k-1}\|_2 < \epsilon$）叠加停滞罚分，从根源杜绝神经网络训歪后绕过安全护栏。

### 5.5 桌面具身操控扩展：双流旋转对齐、Hybrid IDM 与双通道精修接地

当兵部/工部执行原生桌面 `computer_use` 任务（**桌面截图 + 文字任务 → 预测下一桌面状态 → 驱动物理鼠标与键盘**）时，在统一坐标系之上通过三级具身模块补齐空间精度与全外设控制：

#### （1）全局 + 网格（`Patch-Grid`）双流旋转与桌面 Good-View 规范
- **双流输出**：视觉编码器同时输出宏观状态向量 $z_t^{\text{cls}} \in \mathbb{R}^d$（判断当前应用、弹窗开关、报错态及计算 `Surprise`）与 `model_px` 空间网格特征图 $\tilde{Z}_t^{\text{patch}} \in \mathbb{R}^{H \times W \times d}$（逐网格乘同一旋转矩阵 $R$ 并叠加二维屏幕位置编码）；
- **跨模态屏幕定位热力图**：文字目标向量 $z_{\text{target}}$ 与旋转后网格做中心化余弦点积 $M_t(h, w) = \cos(\tilde{Z}_t^{\text{patch}}(h, w) - \mu_b, z_{\text{target}} - \mu_b)$，毫秒级生成粗略控件响应锚点；
- **桌面 UI 专属视角禁忌**：训练桌面视觉 JEPA 时**严禁水平翻转、严禁抹除坐标的大比例随机裁剪、严禁曝光反转/强模糊**；正样本视角（Good Views）采用同一界面状态下的**深浅色主题切换、壁纸/阴影微扰、DPI 缩放与远程编码压缩噪点**，并以同屏「截图 $\leftrightarrow$ 可见无障碍快照」校准旋转矩阵 $R$。

#### （2）混合逆动力学模型（Hybrid IDM）：键鼠多头反推与安全文本载荷分离
给定当前双流状态 $(z_t^{\text{cls}}, \tilde{Z}_t^{\text{patch}})$、预测下一状态 $(\hat{z}_{t+1}^{\text{cls}}, \hat{Z}_{t+1}^{\text{patch}})$ 与热力图 $M_t(h, w)$，由采集的无人工标注操作轨迹 $(\text{VisualState}_t, \text{CanonicalAction}_t, \text{VisualState}_{t+1})$ 训练多头网络：
- **多头物理控制输出**：
  1. `Primitive Head`：分类动作原语（点击 / 悬停移动 / 拖拽 / 滚轮 / 单键 / 组合快捷键 / 聚焦输入 / 等待）；
  2. `Grid Spatial Head`：在 $H \times W$ 网格做 Softmax 分类选出粗锚点 $(h^*, w^*)$ 及初始偏移（杜绝全屏坐标直接回归在多按钮间取均值点到空白处）；
  3. `Keyboard & Scalar Head`：4 维 Sigmoid 预测修饰键掩码 `[Ctrl, Shift, Alt, Meta]` + 虚拟主键码分类 + 滚轮步进量/按键时长回归。
- **自由文本载荷与控制分离（严禁“读备份原剪贴板再写回”）**：
  IDM 只负责聚焦目标输入框与提交按键，具体字符串 `text_payload` 由任务指令槽位直传。为杜绝读取用户剪贴板造成密码/密钥泄露及异步粘贴读到旧值的竞态 Bug，文本注入严格按三级优先级执行：
  1. **语义通道首选 `SetText(@eN, utf8_str)`**：直接通过系统无障碍节点原子设值，零剪贴板触碰、零输入法（IME）候选词干扰；
  2. **视觉通道常规 `TypeText(focused=true, utf8_str)`**：活预检确认输入框持有焦点后，经平台原生 Unicode 事件注入（Win32 `KEYEVENTF_UNICODE` / X11 keysym）；
  3. **显式授权兜底 `ClipboardWriteOnlyPaste`**：默认禁用；仅在显式授予 `computer.clipboard.write` 能力时单向写入粘贴，**绝不读取原剪贴板**。

#### （3）双通道隔离局部精修接地层（Local Grounding Refiner）
由于 `model_px` 粗网格单格约占 `1080p` 屏幕 `52×29` 像素，IDM 输出 $(h^*, w^*)$ 后必须择一进入单批隔离精修通道（**同一批次严禁混用视觉坐标目标与语义 `@eN` 目标**）：
- **语义通道分支**：在保留无障碍快照中匹配邻域可交互节点 `@eN` 并核对 `target_text`（严格区分 `present` 值与 `redacted / not_collected`），命中且底层 `native look` 有效时直接生成 `Invoke(@eN)` / `SetText(@eN)` 原生语义事务（失败直接拒绝，不静默退回物理盲点）；
- **视觉通道分支（`Zoom-in Crop` + 四级坐标系换算）**：纯视觉黑盒窗口（远程桌面、自绘客户端、Canvas）按四级显式变换链落点：
  $$\texttt{model\_px} \;\xrightarrow{\text{逆缩放}}\; \texttt{capture\_px} \;\xrightarrow{+\,\text{窗口/显示器原点 + per-monitor DPI}}\; \texttt{display\_px / desktop\_px}$$
  先在未缩放的 `capture_px` 原图上裁剪 `192×192` 原生高清像素块，跑毫秒级轻量局部 OCR（核对小字编号如 `#8492` vs `#8493`）或亚像素图标定位头，再换算为全局 `desktop_px`（支持副屏负坐标）；遇到控件间距 `< 24 px` 或紧邻破坏性按钮时，自动拆为“先 `MovePointer` 采新状态确认 Hover 高亮、再 `Click`”的两段式伺服。

### 5.6 三级认知蒸馏飞轮（System 2 → Mode 2 规划 → Mode 1 直觉）与渐进演进

将项目规划中的**“太子历练”与“六部熟练度进化”**精确落地为 LeCun `Actor` 的三级执行与策略内化阶梯：

1. **三级推理与蒸馏漏斗**：
   - **第三级（生手破局 · `System 2 LLM`）**：处理陌生复杂任务、开放式生成、高风险决策或 `Surprise` 异常恢复，产出经控制器与刑部验讫的高质量成功轨迹；
   - **第二级（熟手推演 · `JEPA Mode 2` 潜空间滚动 MPC）**：面对半熟结构化流程，利用多分支 `Pred + (IC + TC) + 情景记忆` 并行推演候选动作序列（耗时 `~10ms`），按滚动时域原则**仅向控制器提交第 1 步最优动作 $a_t^*$**，随即根据真实新观测重规划；
   - **第一级（肌肉记忆 · `JEPA Mode 1` 直觉策略头 `ReactivePolicy`）**：离线将 `System 2` 与 `Mode 2` 验证成功的 $(s_t, z_{\text{goal}}, a_t^*)$ 持续监督蒸馏进单步轻量策略头 $\pi_\theta(a \mid s_t, z_{\text{goal}})$。在线运行时，`Mode 1` 一方面在超高置信度固定套路下 `< 1ms` 直接输出提案免去多步展开，另一方面为 `Mode 2` MPC 提供**候选动作采样先验（Proposal Prior）**，避免在大动作空间中盲目穷举。
2. **受调制的三路门控**：在当前子任务 `ModulationSpec` 允许的前提下，满足动作白名单、不确定度 $U(a^*) < \tau_u$、次优能量间隔 $\Delta E > \tau_{\text{margin}}$ 且 `IC` 合规时走 **Fast Commit**（Mode 1 直出或 Mode 2 胜出）；中等不确定度走 **Guided Slow Path**（向 LLM 注入 `<jepa_hints>`）；触及高危红线或多分支最小 `Surprise` 超标走 **Escalate**。
3. **三阶段冷启动演进（Stage J0 – J2）**：**Stage J0**（冷启动基线 + 100% Shadow Mode 影子伴飞采集轨迹）→ **Stage J1**（离线训练 `PRH-JEPA + 多分支 Pred + 评论家 TC + IDM + Mode 1 策略头`、检验 $\rho(f)$ 与有效秩 `RankMe`、导出 ONNX 离线回放达标）→ **Stage J2**（按 Feature Flag 分场景灰度放量 + 皇帝批红奖励回标持续驱动三级蒸馏飞轮）。

---

## 6. 运行时基础设施与三通道零模型权威控制器（`kernel-runtime`）

### 6.1 本地一体化持久化、L1–L4 状态记忆存储与文件沙箱

- **SQLite WAL 统一存储**：单库承载 `decrees`、`state_changes`、`domain_events`、`tasks`（支持优先级、租约回收、指数退避与皇帝取消联动的持久化队列）、`loop_checkpoints`（原子持久化 L1 最近 $K$ 步潜向量窗口、L2 滚动先验摘要槽 $h_t$ 与 `Scratchpad` 确定性符号黑板）、`billing_ledger` 与 `jepa_trajectories`。
- **服务 LLM 与 JEPA 双端的分层记忆索引**：短期按会话维护文本滑窗与 `L1 + L2` 潜状态序列；中长期基于嵌入式向量库（`sqlite-vec` / `usearch`）按写入门控存储 **L3 稀疏事件关键帧**（带时间戳衰减与 `resource_epoch` 防伪回环版本）与 **L4 结项合并任务向量**，同时支撑 System 2 的经验检索与 System 1 `kernel-jepa` 的亚毫秒踩坑排斥及文字 SOP 路标提取。
- **Workspace 路径防逃逸沙箱**：为内阁与六部划分物理隔离工作区（`data/workspaces/<role>/`），所有文件访问强制经 `SandboxPath::canonicalize` 前缀核验，严防 `../` 与软链接越界。

### 6.2 跨部并发的非对称资源租约锁（`BoundedResourceScheduler`）

六部按 DAG 并行执行子任务时，必须按通道申请非对称资源租约，防止后台命令与前台 GUI 操作互相踩踏：

| 执行通道 Profile | 必须持有的资源锁集合 | 并发互斥规则与独立命名空间 |
| --- | --- | --- |
| **`terminal_use`** | `{terminal, workspace}` | 可与受管 `browser_use` 并行；绑定独立 `operation_id` |
| **`browser_use`** | `{desktop}` | 走受管 Chromium CDP，不跑 Shell、不直改工作区文件；绑定 `session_id` |
| **`computer_use`** | **`{desktop, terminal, workspace}` 全锁** | 独占全部桌面与工作区锁；物理键鼠还须额外持有进程唯一的 `PhysicalInputSession` 令牌；绑定观测 `state_id` |

### 6.3 桌面 Computer Use 五级闭环与权威控制器五大硬契约

```mermaid
flowchart TD
    OBS["1. 权威采集观测\n签发 HMAC 签名 state_id (TTL=30s)\n绑定主体 / root_id / root_gen / epoch"] --> BRAIN["2. System 1 (PRH-JEPA + IDM + 双通道精修)\n或 System 2 (LLM) 生成绑定 state_id 的动作批"]
    BRAIN --> RECON["3. StrictReconciler 准入调和\n核对 state_id 存活 / 通道一致 / 成对 MouseDown+Up / 时间预算"]
    RECON -- "过期 / 换代 / 越权" --> REJ["零副作用拒绝 (ModelRetry)\n强制重新采集新 state_id"]
    RECON -- "计划有效" --> LEASE["4. 获取聚合资源租约 + 桌面物理输入令牌\n派发前执行 Live Preflight 活预检\n(几何未变 / 未被遮挡 / 键盘焦点在位)"]
    LEASE -- "活预检不通过 (绝不偷挪窗口)" --> REJ
    LEASE -- "通过 -> 登记按住输入账本" --> EXEC["5. 提交原生事件 (Win32 SendInput / XTest / Quartz / 无障碍 API)\n推进 resource_epoch -> 反序强制清理释放按键\n同租约采集后继状态 state_{t+1}"]
    EXEC -- "超时 / 断连 / 子进程换代" --> UNK["标记 execution.status = unknown\n严禁自动重放! 转编排层重新观测对账"]
    EXEC -- "返回 state_{t+1}" --> VERIFY["kernel-jepa 计算 Surprise 误差\n刑部/编排器基于真实 state_id 证据验收"]
```

吸收 NOCA 生产经验，`kernel-runtime` 的桌面控制器严格执行五条硬边界：
1. **不透明 HMAC 身份体系**：`root_id`（窗口/显示器）、`state_id`（单次观测）、`resource_epoch`（进程内变更计数）、`@eN`（单份快照节点）与底层子进程 `native look`（最多保留有限槽位，可先于快照失效）生命周期严格分离；进程重启密钥轮换，旧 ID 全数作废。
2. **`Live Preflight` 只拒绝、不偷修界面**：派发前一刻核对窗口未移动缩放、落点未被新弹窗遮挡、键盘输入焦点未丢失；任何前置条件失败直接拒绝，绝不擅自帮调用方置顶或聚焦窗口。
3. **`Held-Input Ledger` 按住输入账本保命释放**：任何按下动作先入账本；无论正常结束、超时还是取消，清理器在独立时间预算内严格按**“① 鼠标按键 → ② 普通非修饰键 → ③ 反序修饰键（`Meta/Alt/Shift/Ctrl`）”**释放；存在未决残留时 `/health/ready` 直接挂红阻断后续输入。
4. **三态结果对账与 `unknown` 禁重放**：HTTP `200` 不代表业务成功，须逐动作检查 `admitted / grounded / dispatched`；超时、5xx 或断连对变更操作一律记为 `unknown`（视为可能已点下），**严禁换幂等键自动重打**，彻底杜绝重复点击转账/删除。
5. **皇帝批红暂停期间的“非像素桌面结构指纹”**：挂起等待人工批红时，仅对结构元数据 `(service_instance_id, lane, root_id, root_generation, resource_key, resource_epoch, geometry, root_bounds, focused_window)` 计算哈希指纹（不哈希随时间跳字的像素）；批红恢复时一旦指纹不匹配即判定 `target_changed`，**原批红自动作废**并强制重采重审。

---

## 7. 对外网关（`kernel-gateway`）、离线训练飞轮与分阶段验收标准

### 7.1 对外服务接口契约（`kernel-gateway`）

- **基础与探活**：`GET /`（元信息）、`GET /health/live`（进程存活）、`GET /health/ready`（SQLite、密钥库及桌面控制器物理账本清理就绪）。
- **政务与交互 API**：
  - `POST /api/v1/messages/ingress`：皇帝统一输入入口（路由至太子或妃子）；
  - `GET /api/v1/decrees` / `GET /api/v1/decrees/{id}`：查询奏章状态、票拟详情、子任务 DAG 与审计账本；
  - `POST /api/v1/decrees/{id}/approval`：皇帝批红接口（批准 / 驳回附意见 / 亲裁修改 / 取消，携带结构指纹版本核验）；
  - `POST /api/v1/auth/oauth/device`：触发 `kernel-llm` 订阅制账号设备码登录流；
  - `GET /api/v1/reports/revenue` & `GET /api/v1/reports/personnel`：户部双计费报表与吏部技能考评看板；
  - `GET /api/v1/decrees/{id}/events`（SSE）与 `/ws`：实时流式推送内层步骤、JEPA 能量/惊奇度指标与早朝官播报。

### 7.2 离线训练实战规范、开源数据集分工与三级蒸馏工具链（`python/jepa_trainer/`）

完全与线上二进制解耦，读取 SQLite `jepa_trajectories`、本机录制轨迹与流式开源数据集，按以下工程规范完成离线训练与导出：

1. **单模态 `LeJEPA` 训练与正交旋转 $R$ 校准**：
   - 按桌面/任务 Good-View 规范 + `SIGReg` 独立训练编码器，以 `RankMe`（有效秩）与定理 3 **场景解释率 $\rho(f)$** 为硬门禁；随后用数百对同步样本（如「截图 $\leftrightarrow$ 可见无障碍快照/阶段状态描述」）+ 无配对 Sinkhorn 最优传输求闭式正交旋转 $R$。
2. **`Pred` 与评论家 `TC` 的四步防崩训练法（适配 8GB 消费级显卡）**：
   - **① 彻底冻结 `Enc + R` 并流式预提特征**：开启 `streaming=True` 边拉取图像边过冻结编码器转存为几百字节的 `.pt` 潜向量序列后立即释放原图（仅保留少量 `192×192` 局部控件小切片供精修头训练），彻底免除百 GB 原图落盘与反向传播显存开销；
   - **② 正负轨迹配比与合成空白点击负样本**：除专家成功轨迹与真实报错轨迹外，训练时随机抽取 20% 批次将动作坐标替换为远离控件的空白区坐标 $a_{\text{blank}}$ 并令目标 $o_{t+1} = o_t$，消除 MPC 规划对无效点击的分布外幻觉；
   - **③ 因果交错 Transformer + 球面残差结构**：输入长度 $2K$ 的 `[o, e(a)]` 交错序列（叠加 L2 先验槽 $h$），预测残差增量 $\hat{o}_{t+1} = \mathrm{Normalize}(o_t + \Delta_\phi)$；
   - **④ 多步自回归展开（Multi-Step Rollout）+ 多分支 Winner-Takes-All 损失**：训练时将模型自预测的 $\hat{o}_{t+1}$ 塞回输入连推 $H=4$ 步累加损失 $\sum_{h=1}^H \gamma^{h-1}(1 - \cos(\hat{o}_{t+h}, o_{t+h}))$，并对 $M=4$ 个后继分支仅回传最接近真实后继的赢家分支梯度（辅以批次分支熵正则）；同时在轨迹帧对 $(o_i, o_j)$ 上自监督回归真实步数差 $j - i$ 训出动力学距离头 $V_\omega$ 及风险头 $R_\psi$。
3. **`Hybrid IDM`、局部精修头与 `Mode 1` 直觉策略蒸馏 + ONNX 导出**：
   - 训练多头键鼠逆动力学网络与 `192×192` 局部亚像素定位头，将 `System 2 / Mode 2` 验证通过的最优动作蒸馏至 `ReactivePolicy` 直觉头，最后导出 INT8 / FP16 ONNX 与 `manifest.json`（含 SHA256、`mu_a/mu_b/R` 参数及 PyTorch 数值误差 `< 1e-4` 校验）。

#### 开源 Computer Use 训练与评测数据集模块分工表

| 数据集类别 | 推荐开源项目（HuggingFace / GitHub） | 核心内容与特点 | 对应训练/验证的 `MyAssistant` 模块 |
| --- | --- | --- | --- |
| **多步交互轨迹类**<br/>*(含连续前后帧)* | **`AgentNet`** (`xlangai/AgentNet` / `xlang-ai/OpenCUA`) | 2.26 万条跨 Win/macOS/Ubuntu 真实桌面轨迹，含高清截图、底层键鼠动作与每步子目标描述 | `Pred` 多步动力学、动力学距离 `TC` ($V_\omega$)、`Hybrid IDM`、正交旋转 $R$ 校准 |
| | **`GUI-360°`** (`vyokky/GUI-360`) | 120 万+ 桌面办公动作步，**同步含高清截图 + Windows 无障碍树 + 成功与失败报错轨迹** | `Pred` 异常分支、失败风险头 $R_\psi$、「截图 $\leftrightarrow$ 无障碍树」旋转校准 |
| | **`Aguvis`** / **`Multimodal-Mind2Web`** | 跨桌面、网页、移动端的多步纯视觉与 DOM 动作序列 | 补充 `computer_use` 与 `browser_use` 状态转移泛化 |
| **单帧控件定位类**<br/>*(无前后帧序列)* | **`OS-Atlas`** / **`WaveUI`** (`agentsea/wave-ui`) / **`ShowUI`** | 百万级跨平台 UI 截图与 `(自然语言指代, 精确 bbox)` 对 | 第 4 级局部精修接地层（`192×192 Zoom-in` 亚像素落点定位头）与跨模态热力图 |
| **本土增量微调** | 自采无标注钩子轨迹 + 本地 LLM 中文同义改写 | 数百条本机中文软件 `(截图_t, 动作_t, 截图_{t+1})` + 中文界面状态多写法 Good Views | 弥合开源集英文 UI 偏差，对齐中文桌面软件生态 |
| **严格隔离评测集** | **`ScreenSpot-Pro`** / **`OSWorld`** / **`WindowsAgentArena`** | 高分屏专业软件小图标单步定位基准 + 真实虚拟机端到端任务基准 | **严禁混入训练**，专供离线门禁与吏部定期考核打分 |

### 7.3 八阶段实施路线图与核心验收 SLO

> 各模块准入/禁入开发边界、四维协同跨层 DTO 契约及 30 项分层测试矩阵（`TM-ARCH` / `TM-COLLAB` / `TM-HAR` / `TM-LLM` / `TM-JEPA` / `TM-CUA` / `TM-GOV`）详见实施主计划：[Rust内核与JEPA决策循环重构计划.md](./Rust内核与JEPA决策循环重构计划.md)，实时门禁状态见 [重构进度追踪.md](./重构进度追踪.md)。

| 阶段 | 核心交付目标 | 当前状态 |
| --- | --- | :---: |
| **Phase 0** | 7-Crate Rust Workspace 骨架、`kernel-gateway` 配置加载、`tracing` 与健康探针 | **已完成** (`6.95ms` 启动 / `4.27MB` 内存) |
| **Phase 1** | `kernel-domain` 7 个业务子模块（含 `execution.rs` 领域执行契约与吏部考评域模型）、9 态状态机、通信矩阵与全空间数学穷举测试（原基线 38/38 全绿；架构对齐加固后 `kernel-domain` 29 项测试、全仓共 43 项测试） | **已完成** |
| **Phase 2** | `kernel-harness` 复用 `kernel-domain` 已有 `ModulationSpec` / `StructuralFingerprint`，定义跨层异步端口 Trait（含 `CheckpointStorePort`）与薄 Adapter 骨架，落地双层循环、`Scratchpad`、`PolicyGate`、子任务 DAG 与原子文件 Stub 检查点重启验证（Phase 5 切换 SQLite WAL 复测 `TM-HAR-01`） | 计划已就绪 |
| **Phase 3** | `kernel-llm`（API Key + OAuth 订阅双模鉴权、双计费账本）与太子/妃子/内阁 Configurator/早朝官角色闭环 | 计划已就绪 |
| **Phase 4** | `kernel-jepa`（PRH-JEPA 旋转接口、L1/L2 状态记忆联动、多分支 `Pred` 与多分支 `Surprise`、硬编码 `IC` + `TC`、`Hybrid IDM` 与 Shadow Mode） | 计划已就绪 |
| **Phase 5** | `kernel-runtime`（SQLite WAL 统一存储并接入 `SqliteCheckpointStore` 复测 `TM-HAR-01`、持久化队列、L3/L4 双端向量库、沙箱、非对称资源锁、三通道零模型权威控制器）+ 六部与吏部培训考核闭环 | 计划已就绪 |
| **Phase 6** | `python/jepa_trainer/`（`Good-View + SIGReg` + 旋转 $R$ + 多分支 `Pred` + `TC` + `IDM` + `Mode 1` 蒸馏导出与灰度） | 计划已就绪 |
| **Phase 7** | `kernel-gateway` 全量流式 API、桌面与政务 E2E 回归压测、旧 Python 原型归档退役 | 计划已就绪 |

**系统收口硬性 SLO**：
1. **安全与确定性 100%**：越权通信、未授权 Tool/Skill、过期 `state_id`、窗口遮挡、批红后 `target_changed` 拦截率 **100%**，高风险动作 Fast-Path 误放行率 **0%**，所有拦截留存不可变 `DomainEvent`。
2. **性能与成本指标**：网关冷启动 `< 200ms`，空载内存 `< 80MB`；`kernel-jepa` 政务路由单步 CPU P99 `< 10ms`、桌面 `Patch-Grid + IDM` GPU/NPU 单步推理 `< 35ms`；Stage J2 稳定期常规工作流 Fast-Path 命中率 `≥ 30%`，端到端 Token 消耗降低 `20%–45%`。
3. **工程质量门禁**：全工作区 `unsafe_code = "forbid"`，`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace` 零警告 100% 通过。
