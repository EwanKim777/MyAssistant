# MyAssistant 重构改造计划：Rust 内核、分层 Agent Harness Loop 与 JEPA 快速决策架构

> **文档状态**：方案草案（待评审）  
> **适用仓库**：`MyAssistant`（内阁制多智能体通用助手）  
> **基线提交**：`cb141e3`（当前处于原 Python 路线图阶段 02 完成态）  
> **目标形态**：Rust 核心运行时内核 + 双速可中断 Agent Harness Loop + 潜空间 JEPA 快速决策引擎

---

## 1. 背景、现状盘点与重构动机

### 1.1 当前代码库基线盘点

经对现有仓库的完整排查，项目目前停留在原 10 阶段路线图的 **阶段 02（核心领域内核）**，尚未进入阶段 03–10（网关、内阁、LangGraph、六部、队列、记忆、UI）：

| 现有文件 | 当前职责 | 资产价值与迁移策略 |
|---|---|---|
| `app/core/models.py` | `AgentRole`、`SystemEndpoint`、`DecreeStatus`、`SanitizedDecree`、`Decree`、`StateChange` | **高价值领域契约**，100% 迁移至 Rust `kernel-domain`，强化编译期类型约束 |
| `app/core/permissions.py` | 内阁制通信白名单矩阵 `COMMUNICATION_MATRIX`、禁止自发自收判定、`PermissionDeniedError` | **高价值安全规则**，迁移至 Rust `kernel-domain` 并扩展为“通信 + 工具/技能 Capability”双层门禁 |
| `app/core/state_machine.py` | 9 态奏章流转图、`ALLOWED_TRANSITIONS`、仅皇帝可取消非终态旨意 | **高价值业务不变量**，迁移至 Rust `kernel-domain` 并与外层 Harness 状态机合一 |
| `app/agents/base.py` | `AgentIdentity`、`BaseAgent`、通信权限前置校验 | 重构为 Rust `AgentRoleProfile` + `AgentActor` Trait，剥离继承层次 |
| `app/agents/crown_prince.py` | `CROWN_PRINCE_SYSTEM_PROMPT`、`CrownPrinceDecision`、`<chat>/<decree>` 渲染协议、`CrownPrinceLLMBackend` | 提示词与输出契约完整保留，接入新型 Harness + JEPA 快路径分流 |
| `app/config.py` / `app/main.py` | 环境变量加载、运行目录自动初始化、`/` 与 `/health` 探活 | 迁移至 Rust `kernel-gateway`（`axum` + `figment`/`config`），保持探活接口兼容 |
| `tests/test_*.py`（6 个文件） | 模型、权限、状态机、太子契约、smoke 单元测试 | 转化为 Rust 单元测试与黄金契约测试集（Golden Contract Tests），保证行为零回归 |

### 1.2 为什么在此时彻底重构？

1. **最低迁移成本窗口期**：阶段 03–10 尚未编码，此时将内核切换至 Rust 并重塑 Agent Loop，几乎零历史包袱，能彻底避免后续在 Python/LangGraph/arq/ChromaDB 上堆叠技术债。
2. **解决多智能体系统运行时的核心瓶颈**：
   - **性能与并发隔离**：Python 受限于 GIL 与多进程部署复杂度；Rust 基于 `tokio` 的零成本异步并发、强类型状态机与内存安全，更适合作为长期驻留、并发调度六部与沙箱工具的 Agent OS 内核。
   - **部署极简化**：原方案强依赖 Redis + arq + ChromaDB + FastAPI + Chainlit 五套组件；Rust 内核默认内置 SQLite WAL（状态/队列/轨迹/事件账本）与嵌入式向量索引，单二进制即可本地启动，重型外部中间件降级为可选插件。
3. **解决传统 Agent Loop 的结构性缺陷**：
   - 传统单层 ReAct / LangGraph 编排在每一步都触发高延迟、高成本的慢速 LLM 推理（System 2），缺乏前瞻推演（Lookahead）和确定性门禁；
   - 角色内部循环（如内阁票拟自审修订、六部多步执行）与外部流程编排（如皇帝批红暂停/恢复）割裂，难以做到统一的断点续跑、回放与细粒度预算熔断。
4. **引入 JEPA 实现毫秒级快速决策（System 1）与“太子历练”闭环**：
   - 利用 **JEPA（Joint Embedding Predictive Architecture）** 在潜空间而非 Token 空间建模环境动力学，使系统能够在 `< 10ms` 内评估候选动作的目标可达性与风险能量，实现高频确定性路由/工具调用的零 Token 快决策，以及运行期异常/死循环的实时检出；
   - 运行期采集的状态-动作-观测轨迹天然服务于 README 中规划的“太子历练系统”，形成“在线执行 -> 轨迹沉淀 -> 自监督/蒸馏迭代 -> 越来越快且准”的飞轮。

### 1.3 设计原则与非目标

- **原则 1（Rust 负责全部线上内核）**：状态机、权限矩阵、Harness Loop、工具沙箱、记忆检索、队列调度、网关与 JEPA 推理全部由 Rust 承担，线上运行零 Python 运行时依赖。
- **原则 2（Python 专注离线训练与评测）**：仅保留 `python/jepa_trainer/` 用于 JEPA 模型的自监督训练、离线回放评测与 ONNX 权重导出（以及未来太子本地模型微调）。
- **原则 3（安全与确定性优先于智能）**：JEPA 与 LLM 的任何决策输出都只是 `ActionProposal`，必须通过 Rust 确定性 Policy Gate（白名单、Capability、沙箱边界、预算熔断）才能执行。
- **原则 4（渐进可验收，拒绝大爆炸重写）**：沿用项目现有的分阶段测试门禁制，每个阶段可编译、可测试、可本地独立运行。
- **非目标（本轮不做）**：暂不从零手写通用深度学习训练框架（训练侧复用 PyTorch）；暂不做多机分布式集群调度（优先把单机多 Agent 内核做到极致稳定）。

---

## 2. 总体架构设计

### 2.1 分层架构总览

```mermaid
flowchart TB
    subgraph ClientLayer["用户交互层（御书房）"]
        WebUI["Web UI / Chainlit 兼容前端"]
        CLI["CLI / TUI 客户端"]
    end

    subgraph GatewayLayer["kernel-gateway（Axum HTTP / WS / SSE）"]
        Ingress["消息入口 / 批红审批接口 / 健康检查"]
        Stream["实时事件流（步骤/状态/指标推送）"]
    end

    subgraph HarnessLayer["kernel-harness（双速分层 Agent Loop 引擎）"]
        CourtLoop["外层：朝廷宏循环（绑定 DecreeStatus 状态机 + HITL 挂起）"]
        RoleLoop["内层：角色微循环（Perceive -> Decide -> Gate -> Act -> Verify -> Checkpoint）"]
        PolicyGate["确定性 Policy & Capability Gate（权限矩阵 + 刑部护栏 + 预算熔断）"]
    end

    subgraph DualProcess["双速决策中枢"]
        JEPA["kernel-jepa（System 1：潜空间编码 + 动力学预测 + 能量规划 + Surprise 检测）"]
        LLM["kernel-llm（System 2：多模型路由 + 结构化生成 + Token 账本）"]
    end

    subgraph AgentsLayer["kernel-agents（内阁制角色插件）"]
        Front["太子（清洗/分拣） / 妃子（闲聊）"]
        Cabinet["内阁首辅（票拟/自审/分派）"]
        Depts["六部（工/兵/礼/户/刑/吏） + 早朝官"]
    end

    subgraph CoreRuntime["Rust 基础内核与持久化层"]
        Domain["kernel-domain（领域模型 / 状态机 / 权限矩阵 / 不可变事件）"]
        Runtime["kernel-runtime（持久化任务队列 / Workspace 沙箱 / 工具与技能注册表 / 分层记忆）"]
        Storage["SQLite WAL（奏章/检查点/队列/审计/轨迹） + 嵌入式向量索引"]
    end

    subgraph OfflineTrain["python/jepa_trainer（离线训练侧）"]
        Trainer["JEPA 自监督训练（EMA + VICReg） / 太子历练蒸馏 -> 导出 ONNX"]
    end

    WebUI --> Ingress
    CLI --> Ingress
    Ingress --> CourtLoop
    CourtLoop --> Stream
    CourtLoop --> RoleLoop
    RoleLoop --> JEPA
    RoleLoop --> LLM
    JEPA -.->|"Guided Hints / Fallback"| LLM
    RoleLoop --> PolicyGate
    PolicyGate --> AgentsLayer
    AgentsLayer --> Runtime
    RoleLoop --> Domain
    Runtime --> Storage
    Storage -.->|"导出轨迹样本"| Trainer
    Trainer -.->|"热加载 ONNX 权重"| JEPA
```

### 2.2 Cargo Workspace 目录规划

```text
MyAssistant/
├── Cargo.toml                         # Workspace 根配置（统一的依赖版本与 profile）
├── rust-toolchain.toml                # 锁定 Rust 工具链版本（建议 1.85+ / 当前环境 1.100.1）
├── crates/
│   ├── kernel-domain/                 # 纯领域内核（零 IO、零异步、100% 确定性）
│   │   └── src/
│   │       ├── models.rs              # AgentRole, Department, SystemEndpoint, Decree, SanitizedDecree, CabinetDraft, SubTask
│   │       ├── permissions.rs         # 通信白名单矩阵 + 工具/技能 Capability 模型
│   │       ├── state_machine.rs       # DecreeStatus 状态机、合法边表、取消特权校验、StateChange
│   │       ├── events.rs              # 不可变领域事件与审计记录（Event Sourcing）
│   │       └── error.rs               # 强类型领域错误（thiserror）
│   │
│   ├── kernel-jepa/                   # JEPA 快速决策引擎（System 1）
│   │   └── src/
│   │       ├── latent.rs              # 潜空间状态 LatentState(z_t) 与目标编码 GoalEmbedding(z_g)
│   │       ├── action_space.rs        # 离散/参数化宏动作空间 ActionSpec 与编码
│   │       ├── encoder.rs             # ContextEncoder Trait（冷启动基线 + ONNX 实现）
│   │       ├── predictor.rs           # LatentPredictor Trait（动力学一步/K步推演 + 不确定度估计）
│   │       ├── energy.rs              # EnergyFunction（目标距离 + 风险惩罚 + 成本项）与 MPC Planner
│   │       ├── gate.rs                # System 1 / System 2 三路分流策略 + Surprise 异常检测
│   │       └── shadow.rs              # Shadow Mode 影子对照评估器与在线指标统计
│   │
│   ├── kernel-harness/                # 新型 Agent Harness Loop 核心引擎
│   │   └── src/
│   │       ├── court_loop.rs          # 外层朝廷宏循环（驱动 Decree 生命周期 + 批红 HITL 挂起恢复）
│   │       ├── role_loop.rs           # 内层 6 阶段角色微循环（泛型 AgentHarness）
│   │       ├── policy_gate.rs         # 确定性门禁中间件（通信权限、工具授权、刑部风险拦截、熔断）
│   │       ├── checkpoint.rs          # Step 级 Checkpoint 快照、恢复与时间旅行回放
│   │       ├── trajectory.rs          # 执行轨迹记录器（输出供 JEPA 训练的 (s_t, a_t, s_{t+1}, r_t, delta_t)）
│   │       ├── hooks.rs               # 统一 Hook / Middleware 扩展面（日志、审计、追踪、户部计量）
│   │       └── dag.rs                 # 六部子任务 DAG 并发调度器与取消传播
│   │
│   ├── kernel-llm/                    # 统一大模型适配层（System 2）
│   │   └── src/
│   │       ├── auth.rs                # 双模认证抽象（API Key + OAuth 2.0 PKCE / RFC 8628 Device Code 订阅鉴权）
│   │       ├── token_store.rs         # TokenBundle 托管、Single-Flight 并发预刷新、SecretStore 安全存储
│   │       ├── provider.rs            # LlmProvider Trait（OpenAI / Anthropic / Ollama / Copilot 等订阅与 API 协议）
│   │       ├── structured.rs          # JSON Schema 强约束结构化输出与自动修复重试
│   │       ├── router.rs              # 角色模型分级路由、多账号切换与订阅限流冷却降级
│   │       └── ledger.rs              # 双计费账本（PayAsYouGo 费用 vs Subscription 配额窗口，直连户部统计）
│   │
│   ├── kernel-runtime/                # 本地运行时基础设施
│   │   └── src/
│   │       ├── storage/               # SQLite WAL 存储（奏章、事件、检查点、轨迹、审计、账本）
│   │       ├── queue.rs               # 内置持久化异步任务队列（取代 arq+Redis 强依赖，保留 Trait 扩展）
│   │       ├── sandbox.rs             # 角色独立 Workspace 沙箱（路径规范化防穿越、命令白名单、超时与资源限额）
│   │       ├── tools/                 # 固定化工具集（file_ops, search, shell, test_runner, linter, doc_gen）
│   │       ├── skills.rs              # 技能包加载器（SKILL.md + scripts/）与吏部策略绑定
│   │       └── memory/                # 分层记忆（短期会话窗口 + 摘要压缩 + 嵌入式向量长期检索）
│   │
│   ├── kernel-agents/                 # 内阁制各角色实现（基于 Harness 插件化）
│   │   └── src/
│   │       ├── profile.rs             # RoleProfile（系统提示词、动作空间、JEPA 阈值、步数/Token 预算）
│   │       ├── crown_prince.rs        # 太子（意图分类 + 旨意清洗 + 东宫口吻渲染）
│   │       ├── consort.rs             # 妃子（直连闲聊，无文件工具权限）
│   │       ├── cabinet.rs             # 内阁首辅（票拟：起草 + 自审 + 分派规划 + 内部修订）
│   │       ├── departments/           # 六部实现（works / military / rites / revenue / justice / personnel）
│   │       └── herald.rs              # 早朝官（无 LLM 确定性事件聚合与奏报生成）
│   │
│   └── kernel-gateway/                # 对外服务入口与可执行二进制
│       └── src/
│           ├── main.rs                # 服务启动、tracing 初始化、目录准备、优雅停机
│           ├── config.rs              # 兼容既有环境变量（APP_NAME/FASTAPI_PORT/WORKSPACE_ROOT 等）
│           ├── routes.rs              # `/`, `/health`, `/api/v1/messages`, `/api/v1/decrees/*`, `/ws`
│           └── sse.rs                 # 流式输出与批红交互事件推送
│
├── python/
│   └── jepa_trainer/                  # 离线训练工具链（不参与线上运行）
│       ├── pyproject.toml             # PyTorch / ONNX 导出依赖
│       ├── dataset.py                 # 读取 Rust SQLite Trajectory Store
│       ├── model.py                   # ContextEncoder / EMA TargetEncoder / Predictor / VICReg Loss
│       ├── train.py                   # 自监督训练与交叉验证脚本
│       └── export_onnx.py             # 导出量化/FP32 ONNX 权重与校验清单
│
├── legacy_python/                     # 过渡期归档原 `app/` 与 `tests/`（Phase 7 验收通过后可移除）
└── .agent/
    └── plans/
        └── Rust内核与JEPA决策循环重构计划.md
```

### 2.3 技术栈替换对照表

| 能力层 | 原 Python 方案 | 新 Rust 内核方案 | 重构收益 |
|---|---|---|---|
| **领域与状态机** | Pydantic + Python Enum | Rust Algebraic Data Types + `serde` + 强类型校验 | 编译期穷尽匹配，消除隐式状态非法组合 |
| **Agent 编排循环** | LangGraph | `kernel-harness`（双速分层 + Checkpoint + Policy Gate） | 支持毫秒级 JEPA 接入、可中断批红、细粒度熔断与时间旅行回放 |
| **快速决策** | 无（全部走 LLM） | `kernel-jepa`（`ort` ONNX 推理 + 潜空间 MPC 规划） | 高频路由/确定性动作 `< 10ms` 零 Token 决策，运行期实时偏航检测 |
| **Web 网关** | FastAPI + Uvicorn | `axum` + `tokio` + `tower` | 低内存占用、原生高并发 WS/SSE、零 GIL 阻塞 |
| **任务队列** | arq + Redis（强外部依赖） | SQLite WAL 持久化队列（默认）+ 可选 Redis Trait | 零外置依赖开箱即用，天然事务一致性与重启恢复 |
| **记忆与向量检索** | Redis + ChromaDB | 内存 LRU/SQLite 会话记忆 + 嵌入式向量检索（`sqlite-vec` / `usearch`） | 消除重型 Python 向量库依赖，检索与状态同库事务管理 |
| **LLM 接入** | LiteLLM | `kernel-llm`（`reqwest` 直连 + API Key / OAuth Device Code 双模订阅鉴权） | 同时支持按量 API Key 与订阅账号额度，强类型结构化解析、Single-Flight 刷新与双计费账本 |
| **可观测性** | 标准库 `logging` | `tracing` + 结构化 JSON 日志 + OpenTelemetry 预留 | 全链路 TraceID 串联旨意、Harness Step、JEPA 得分与工具耗时 |

---

## 3. Rust 内核核心模块详细设计

### 3.1 `kernel-domain`：零 IO 纯领域内核

严格保持并增强阶段 02 已验证的全部领域规则：

1. **角色与端点强分离**：
   - `AgentRole` 枚举：`Emperor`、`CrownPrince`、`Consort`、`Cabinet`、`Department(DepartmentKind)`、`Herald`。
   - 其中 `DepartmentKind` 细分为 `Works`（工部）、`Military`（兵部）、`Rites`（礼部）、`Revenue`（户部）、`Justice`（刑部）、`Personnel`（吏部），在权限矩阵中既支持按大类 `Department` 兼容旧规则，也支持在工具/技能层面按具体部门精细授权。
   - `SystemEndpoint` 枚举：`TaskQueue`（对应原 `arq`，序列化保留兼容别名 `arq`）。
   - `CommunicationEndpoint` 统一枚举：`Agent(AgentRole) | System(SystemEndpoint)`。
   - `StateChange.actor` 字段类型锁定为 `AgentRole`，在编译期彻底杜绝 `SystemEndpoint` 伪装为状态迁移责任主体。
2. **领域对象不变式校验（Smart Constructors）**：
   - `SanitizedDecree::new(...)` 自动执行空白裁剪、非空校验与 `extracted_paths` 保序去重（对齐 `test_sanitized_decree_deduplicates_paths`）。
   - `Decree::from_sanitized(...)` 使用无横线 UUID v4、UTC 时间戳，并强制校验 `updated_at >= created_at`。
   - `CabinetDraft` 落地 README 定义：包含 `decree_id`、`title`、`analysis`、`subtasks: Vec<SubTask>`、`risk_assessment`、`self_review_notes`、`verdict: ReviewVerdict`、`estimated_files`、`revision_count`。
3. **白名单通信权限矩阵与能力令牌**：
   - 完整复刻 `COMMUNICATION_MATRIX` 的全部允许边与“禁止自发自收”规则。
   - 新增 `CapabilityPolicy`（归口吏部治理）：定义 `(DepartmentKind, ToolId | SkillId, Scope)` 授权表，并将 `吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地` 建模为独立治理工作流。
4. **奏章状态机（`DecreeStateMachine`）**：
   - 保留 9 个状态及完整合法迁移边：
     - `Received -> Drafting`
     - `Drafting -> Drafted | Failed`
     - `Drafted -> Approved | Drafting`
     - `Approved -> Executing`
     - `Executing -> Reporting | Failed | Drafted`
     - `Reporting -> Completed`
     - `Failed -> Drafting`
     - 非终态（非 `Completed`/`Cancelled`）且 `actor == AgentRole::Emperor` 时额外允许 `-> Cancelled`。
   - 每次合法迁移原子性产出 `(Decree, StateChange, DomainEvent)`。

### 3.2 `kernel-runtime`：沙箱、队列、技能与记忆

1. **Workspace 隔离沙箱（`sandbox.rs`）**：
   - 为每个角色绑定独立目录（`data/workspaces/{cabinet,works,military,justice,rites,personnel,revenue}`）及最终交付目录 `workspace/`。
   - 所有文件读写工具必须通过 `SandboxPath::resolve(role, rel_path)` 规范化路径并校验 canonical prefix，杜绝 `../` 或软链接逃逸。
   - Shell 执行器默认启用命令白名单、工作目录锁定、环境变量净化、超时强杀与输出截断。
2. **持久化任务队列（`queue.rs`）**：
   - 默认基于 SQLite `tasks` 表实现 `TaskQueue` Trait（支持优先级、`urgent` 插队、租约超时回收、指数退避重试、皇帝取消联动、死信归档）。
   - 保留 `TaskQueue` Trait 抽象，未来如需多节点扩展可无缝挂载 Redis 实现。
3. **Tools & Skills 治理（`tools/` + `skills.rs`）**：
   - Tools 固定化注册在 `ToolRegistry`，按吏部发布的策略表动态挂载到角色上下文，严禁在 Agent 代码中硬编码工具权限。
   - Skills 扫描 `data/workspaces/personnel/skills/<skill_name>/`，解析 `SKILL.md` 元信息与 `scripts/` 可执行资产，执行前经过工部运行时环境检查与刑部静态安全规则校验。
4. **分层记忆与轨迹库（`memory/` + `storage/`）**：
   - **短期会话记忆**：按 `session_id / decree_id` 维护滑动窗口 + 自动摘要压缩，TTL 过期清理。
   - **长期向量记忆**：持久化在本地嵌入式向量表（存储历史旨意、票拟经验、礼部归档文档、失败教训），供内阁与六部检索。
   - **JEPA 轨迹库（Trajectory Store）**：专门记录每一步 Harness 的脱敏特征快照、动作、观测、奖励信号与预测误差，供离线训练与回放评测。

### 3.3 `kernel-llm`：统一大模型适配与订阅制 OAuth 鉴权

将“传输协议”与“凭证来源”解耦，使同一套 `LlmProvider` 可无缝工作在 **按量 API Key 模式** 与 **订阅制账号额度模式** 下：

1. **双模认证抽象（`auth.rs`）**：
   - `AuthStrategy::ApiKey`：传统环境变量/配置注入的按量计费密钥。
   - `AuthStrategy::OAuthSubscription`：内置 **OAuth 2.0 PKCE 授权码流** 与 **RFC 8628 Device Code 设备码流**（适用于 GitHub Copilot、支持 OAuth 订阅接入的云端大模型厂商），支持多账号 Profile 配置与隔离。
2. **Token 生命周期与安全托管（`token_store.rs`）**：
   - 统一建模 `TokenBundle`（`access_token`、`refresh_token`、`expires_at`、`scopes`、`account_id`、`plan_tier`），敏感字段全部封装脱敏类型（禁止出现在 `tracing` 日志、报错信息与 SQLite 轨迹库中）；
   - **Single-Flight 自动刷新**：并发请求遇到 Token 临期（提前 60–120s 预刷新）或上游返回 `401` 时，通过异步 Single-Flight 锁合并为单次刷新，避免 Refresh Token 轮转并发失效；刷新彻底失效时显式返回 `AuthError::ReauthRequired` 引导重新授权；
   - **凭证安全存储**：抽象 `SecretStore` Trait，默认支持系统钥匙串（Linux Secret Service / macOS Keychain）及 `0600` 权限加密本地凭证文件；`kernel-gateway` / CLI 在 Phase 3/7 提供设备码登录（输出 `verification_uri` + `user_code` 并后台轮询）与账号状态管理接口。
3. **双计费账本与配额路由（`ledger.rs` + `router.rs`）**：
   - `BillingMode` 区分 `PayAsYouGo`（按 Token 估算真实费用）与 `Subscription { plan_tier, quota_window }`（追踪订阅窗口请求数、Token 用量与限流冷却状态，增量费用记 `$0`），直连户部统计报表；
   - 遇到订阅 `429` / `Retry-After` 限流时自动标记账号进入冷却窗口，按配置回落到备用订阅账号、本地 Ollama 或 API Key 备援，并可通知 Harness 提高 JEPA Fast-Path 权重以节省订阅额度。

---

## 4. Agent Harness Loop 结构重构方案

### 4.1 传统 Agent Loop 的核心问题

原方案计划以 LangGraph 串联各节点，各 Agent 内部再用传统 `Prompt -> LLM -> Tool -> Observation` 循环，存在四个结构性缺陷：

1. **快慢不分（单速循环）**：简单路由、确定性工具执行、重复状态判断全部调用大模型，延迟与 Token 成本随步骤线性膨胀。
2. **缺少潜空间前瞻与偏航检测**：传统循环只能在出错后再把报错喂给 LLM“事后补救”，容易陷入反复改错或上下文污染导致的死循环。
3. **内外循环割裂**：外层朝廷流转（尤其“票拟完成 -> 挂起等皇帝批红 -> 恢复执行/驳回重拟”）与内层角色多步推理状态不统一，重启即丢上下文。
4. **治理切面缺失**：权限拦截、刑部审计、户部 Token 计量、预算熔断容易散落在各 Agent 代码中，难以保证“零绕过”。

### 4.2 全新双速分层 Harness 架构

将系统重构为 **两层统一、事件驱动、可持久化中断** 的 Harness 引擎：

- **外层：朝廷宏循环（`CourtOrchestrationLoop`）**
  - 以 `Decree` 为调度单元，严格受 `DecreeStateMachine` 驱动；
  - 负责把旨意派发给对应角色的 `RoleHarness`，在 `Drafted` 节点执行 **HITL（Human-in-the-Loop）确定性挂起**（Checkpoint 落盘释放工作线程），待皇帝“批红通过 / 驳回 / 亲裁 / 取消”事件到达后再秒级恢复；
  - 在 `Executing` 阶段支持将内阁拆解的 `SubTask` 列表构造成 **有向无环图（DAG）**，由多个部门并行执行，并在任一子任务触发重大风险时支持退回 `Drafted`。

- **内层：角色微循环（`RoleExecutionHarness<R>`）**
  - 所有角色（太子、内阁首辅、六部）共用同一套 **6 阶段确定性状态化 Loop**，通过 `RoleProfile` 注入角色差异，杜绝重复造轮子：

```mermaid
stateDiagram-v2
    [*] --> PerceiveEncode: 载入 Checkpoint / 输入事件
    PerceiveEncode --> JepaFastDecide: 生成潜状态 z_t 与目标 z_g

    state JepaFastDecide {
        [*] --> Rollout: 候选动作潜空间 K 步推演
        Rollout --> ScoreEnergy: 计算能量 E 与不确定度 U
        ScoreEnergy --> RouteGate: 三路门控分流
    }

    JepaFastDecide --> PolicyGate: Fast Commit（低能量 + 低不确定度）
    JepaFastDecide --> SlowPathLLM: Guided Slow Path（注入剪枝提示调用 System 2）
    JepaFastDecide --> InterruptPause: Escalate（高风险 / 需皇帝批红）

    SlowPathLLM --> PolicyGate: 产出结构化 ActionProposal

    PolicyGate --> SandboxAct: 校验通过（权限/能力/预算/熔断）
    PolicyGate --> SlowPathLLM: 越权或规则驳回（写审计日志 + 反馈修正）
    PolicyGate --> AbortFail: 触发硬熔断（步数/成本/连续越权超限）

    SandboxAct --> ObserveVerify: 执行工具 / 技能 / 子任务
    ObserveVerify --> CheckpointStep: 编码 z_{t+1} 并计算 Surprise 误差 delta_t

    CheckpointStep --> PerceiveEncode: 未终结（delta_t 正常则继续，突增则强制升级 System 2）
    CheckpointStep --> RoleComplete: 达成角色终结条件
    InterruptPause --> [*]: 落盘等待外部事件恢复
    RoleComplete --> [*]: 触发外层状态跃迁
    AbortFail --> [*]: 迁移至 FAILED 并上报早朝官
```

### 4.3 内层 6 阶段职责与数据结构

| 阶段 | 核心操作 | 关键产出 | 延迟目标 |
|---|---|---|---|
| **1. Perceive & Encode** | 聚合当前 `Decree`、工作区摘要、近期 `StepHistory`、工具错误统计、剩余预算；调用 `ContextEncoder` 生成潜状态 $z_t$ 与目标向量 $z_g$ | `ObservationFrame`, `LatentState(z_t)` | `< 3ms` |
| **2. Decide（Dual-Process）** | 先走 `kernel-jepa` 对候选宏动作做潜空间推演与能量评分；按 `(E, U)` 阈值执行 **Fast Commit / Guided Slow Path / Escalate** 三路分流 | `ActionProposal` + `DecisionTrace` | Fast: `< 10ms`<br/>Slow: LLM 耗时 |
| **3. Policy & Capability Gate** | 确定性硬校验：通信矩阵白名单、角色 Tool/Skill Capability、沙箱路径边界、刑部高危操作规则（如删除/破坏性命令需审批）、步数与 Token 预算熔断 | `ApprovedAction` 或 `GateRejection` | `< 1ms` |
| **4. Sandbox Act** | 在角色独立沙箱中执行单个工具、技能脚本、派发子任务或产出结构化文本；受 `CancellationToken` 与单步超时控制 | `ExecutionOutcome` | 视工具而定 |
| **5. Observe & Verify** | 将真实执行结果编码为 $z_{t+1}$，计算 JEPA 预测误差（Surprise）$\delta_t = \|\hat{z}_{t+1} - z_{t+1}\|_2$；检测死循环/停滞（连续多步潜状态位移过小或重复同类错误）；异步写入 Trajectory Store | `VerifiedStep`, `SurpriseMetric` | `< 3ms` |
| **6. Checkpoint & Transition** | 将 `LoopState` 与事件原子写入 SQLite WAL；若达到终结条件则产出 `RoleResult` 驱动外层 `DecreeStateMachine` 迁移，否则进入下一 Tick | `LoopCheckpoint`, `LoopControl` | `< 2ms` |

### 4.4 各角色在新 Harness 中的具体映射

1. **太子（Crown Prince）**：
   - `max_steps = 2`，工具集为空；
   - **JEPA Fast Path**：对明确闲聊模式与高频标准化指令先做意图置信度快判；若属于明确闲聊且配置了快速回话路径，或直接路由给轻量本地模型，避免调用昂贵推理模型；同时严格校验 `<chat>/<decree>` 渲染与 `SanitizedDecree` 契约。
2. **内阁首辅（Cabinet）**：
   - `max_steps = 6`（支持最多 3 轮内部 `起草 -> 自审 -> 修订`）；
   - **JEPA 介入点**：在自审与分派阶段，JEPA 根据历史票拟采纳率与各部失败率预测“该拆解方案的返工能量”和最优部门路由，直接给出风险提示并过滤不合理分派，减少昂贵强推理模型的无效返工。
   - 票拟完成后自动产出 `Interrupt::AwaitImperialApproval(CabinetDraft)`，外层宏循环进入 `Drafted` 并挂起。
3. **六部（Departments）**：
   - **兵部/工部/刑部/礼部/户部/吏部**分别挂载受控 Tool/Skill 子集与独立 Workspace；
   - **JEPA 介入点**：在高频多步执行中，对确定性下一动作（例如“修改代码后运行指定测试”、“测试失败且错误类型命中已知模式时定位检索”、“连续 3 步无进展触发退回内阁 `Executing -> Drafted`”）提供毫秒级 Fast Commit 或提前止损。
4. **早朝官（Herald）**：
   - 保持 **0 LLM 调用**，通过订阅 `kernel-harness` Hook 事件流确定性聚合进度播报与最终奏报，自动触发 `Reporting -> Completed`。

### 4.5 统一 Hook / Middleware 切面

在 `RoleExecutionHarness` 中定义 `HarnessHook` Trait（`before_step` / `after_decide` / `on_gate_reject` / `after_act` / `on_checkpoint`），统一承载横切关注点：
- **户部计量 Hook**：精确统计每个角色每一步的 Token 消耗、Fast-Path 节省率、延迟与皇帝批红采纳率；
- **刑部审计 Hook**：记录全部越权拦截、高危工具调用与异常 Surprise 尖峰；
- **早朝官播报 Hook**：将关键节点流式推送至 `kernel-gateway` WebSocket/SSE。

---

## 5. JEPA 快速决策子系统详细设计（`kernel-jepa`）

### 5.1 为什么选用 JEPA 而不是单纯分类器或生成式世界模型？

| 方案对比 | 局限性 | JEPA 的核心优势 |
|---|---|---|
| 纯 LLM（全量 System 2） | 每步数百至数千 ms，Token 成本高，易受上下文噪音干扰 | 在抽象潜空间做预测，丢弃无关文本表面细节，推理仅数毫秒 |
| 传统监督分类器（Router） | 只能做单步静态分类，无法评估动作后果，依赖大量人工标注 | **联合嵌入预测架构**建模状态演化动力学，支持多步反事实推演（What-if Rollout） |
| 生成式 World Model | 需在 Token 空间自回归预测完整下一观测，算力大且误差累积严重 | 只预测低维潜向量 $\hat{z}_{t+1}$，自带 **预测误差（Surprise）** 用于运行期异常与死循环检测 |

### 5.2 数学建模与网络结构

`kernel-jepa` 包含四个核心组件（默认潜空间维度 $d = 256$）：

1. **Context Encoder $E_\theta(s_t) \to z_t \in \mathbb{R}^{256}$**：
   - 输入特征 `StateFeatures` 由两部分拼接：
     - **语义向量**：旨意标题/核心文本与最近一步观测摘要的轻量本地 Embedding（如量化版 `bge-small-zh-v1.5` 或 `MiniLM`，ONNX 推理 `< 2ms`）；
     - **结构化状态特征**：当前角色 One-hot、`DecreeStatus` One-hot、已执行步数比例、预算消耗比例、最近 4 步动作类型与成败编码、连续失败计数、当前子任务 DAG 完成度。
   - 经 2 层 LayerNorm + SiLU Residual MLP 投影至单位超球面潜空间 $z_t$。
2. **Target Encoder $E_{\bar{\theta}}(s_{t+1}) \to z_{t+1}$（仅训练期使用 EMA 更新）**：
   - 训练阶段通过指数移动平均 $\bar{\theta} \leftarrow \tau \bar{\theta} + (1 - \tau) \theta$（$\tau \in [0.99, 0.999]$）更新参数并阻断梯度，结合 **VICReg（Variance-Invariance-Covariance）正则项** 彻底防止潜空间表征坍缩。
3. **Latent Dynamics Predictor $P_\phi(z_t, e(a_t)) \to (\hat{z}_{t+1}, \hat{\sigma}_{t+1})$**：
   - 输入当前潜状态 $z_t$ 与候选宏动作嵌入 $e(a_t)$；
   - 输出预测的下一潜状态 $\hat{z}_{t+1}$ 与预测不确定度（通过轻量多头 Ensemble 方差或 Heteroscedastic Head 估计 $\hat{\sigma}_{t+1}$）。
4. **Energy & Cost Evaluator $E(z_t, a_k, z_g)$**：
   - 对每个候选动作序列 $a_{t:t+H-1}$（规划视野 $H \in \{1, 2, 3\}$）递归调用 Predictor 做潜空间推演，计算综合自由能：

$$
E(z_t, a, z_g) = \underbrace{\| \hat{z}_{t+H} - z_g \|_2^2}_{\text{目标距离能量}} + \lambda_{\text{risk}} \cdot \underbrace{R_\psi(\hat{z}_{t+1}, a)}_{\text{失败/越权风险能量}} + \lambda_{\text{cost}} \cdot \underbrace{C(a)}_{\text{延迟与 Token 成本}} + \lambda_{\text{stall}} \cdot \underbrace{\mathbb{I}(\|\hat{z}_{t+1} - z_t\|_2 < \epsilon)}_{\text{原地停滞惩罚}}
$$

### 5.3 动作空间设计（Action Space）

JEPA 不直接生成自由自然语言，而是作用于**有限、可校验的宏动作空间（Macro-Action Space）**，按角色裁剪合法子集：

- **入口分流类（太子）**：`ReplyDirectChat`、`NormalizeToDecree`、`EscalateToLargeModel`
- **内阁决策类（内阁）**：`DraftPlan`、`SelfReviewRevise`、`RouteToDepartment(DepartmentKind)`、`SubmitForImperialApproval`、`RejectAsAmbiguous`
- **执行控制类（六部）**：`InvokeToolTemplate(ToolId, Preset)`、`RunSkillScript(SkillId)`、`RunVerificationTests`、`SummarizeAndReport`、`BounceBackToCabinet`、`EscalateToSlowLLM`

### 5.4 三路分流门控与运行期安全护栏

给定最优候选动作 $a^* = \arg\min_a E(z_t, a, z_g)$ 及其不确定度 $U(a^*)$、次优能量间隔（Margin）$\Delta E = E(a^{(2)}) - E(a^*)$：

1. **Fast Commit（System 1 直接执行）**：当且仅当同时满足：
   - 动作 $a^*$ 属于**允许快路径执行的确定性/模板化动作集合**（涉及开放式代码编写、长文档创作、不可逆写操作时永久禁止跳过 System 2）；
   - $U(a^*) < \tau_u$ 且 $\Delta E > \tau_{\text{margin}}$ 且风险能量 $R_\psi < \tau_{\text{risk}}$；
   - 且当前处于非 Shadow Mode。
2. **Guided Slow Path（JEPA 辅助 System 2）**：
   - 将 JEPA 排序后的 Top-3 候选动作、预测风险原因与停滞告警作为结构化 `<jepa_hints>` 注入 LLM 上下文，缩小推理搜索空间，显著降低幻觉与无效工具尝试。
3. **Escalate / Interrupt（安全升级或人工介入）**：
   - 当风险能量超标、所有候选动作均触发停滞惩罚、或运行期实测 **Surprise 误差** $\delta_t = \|\hat{z}_{t+1} - z_{t+1}\|_2 > \tau_{\text{surprise}}$ 时，立即中止快路径、切换至强推理模型重规划或触发皇帝批红介入。

### 5.5 冷启动与三阶段渐进演进策略

为避免项目初期缺乏真实轨迹导致 JEPA 无法工作，设计三阶段平滑演进：

- **Stage J0（零样本冷启动 + Shadow Mode 影子模式）**：
  - 使用本地轻量文本 Embedding 相似度 + 规则先验特征构成 `PrototypeJepaEngine`（纯 Rust `ndarray` / `ort` 即可运行）；
  - 系统开启 **Shadow Mode**：JEPA 每步都执行编码、推演与打分，但 **100% 决策权仍归 System 2 / 确定性规则**，仅对比记录 JEPA 建议与实际结果的一致率，同时持续积累高质量轨迹数据。
- **Stage J1（自监督离线训练 + 回放验收）**：
  - 当轨迹库积累到首批基准数据（含单元测试/模拟任务合成轨迹 + 真实使用轨迹，建议 ≥ 2,000 条完整 Episode）后，运行 `python/jepa_trainer/` 进行 JEPA 自监督训练（EMA + VICReg + 风险/能量头联合微调）；
  - 导出 ONNX 模型至 `models/jepa/v1/`（附带 SHA256 与版本元数据），在离线回放集上达到门禁指标（路由 Top-1 准确率 ≥ 90%，高风险误放行率 = 0%，P99 推理耗时 < 10ms）。
- **Stage J2（分级灰度放量 + 太子历练融合）**：
  - 按场景逐项开启 Fast Commit 开关（Feature Flags）：`jepa.fast_crown_prince` -> `jepa.fast_stall_detection` -> `jepa.fast_dept_routing` -> `jepa.fast_deterministic_tools`；
  - 每次皇帝批红结果（通过/驳回/亲裁）自动回标到对应 Episode 的最终奖励，定期触发增量微调，实现真正意义上的“太子历练 -> 决策内化”。

---

## 6. 分阶段实施路线图（测试门禁驱动）

沿用原仓库“上一阶段未通过测试门禁，不进入下一阶段”的严格工程纪律，共划分为 **8 个阶段（Phase 0 – Phase 7）**：

| 阶段 | 建议分支 | 核心目标 | 前置依赖 | 最小交付物 | 测试与验收门禁 |
|---|---|---|---|---|---|
| **Phase 0** | `refactor/00-rust-workspace-bootstrap` | 搭建 Rust Workspace 骨架与基础运行态 | 本地 Rust 工具链（已确认 `rustc 1.100.1` 可用） | `Cargo.toml`、`rust-toolchain.toml`、7 个 crate 空骨架、`kernel-gateway` 配置加载 + `tracing` + 运行目录自动初始化 + `/` 与 `/health` 路由；更新 `.gitignore`（加入 `target/`） | `cargo check --workspace`、`cargo test --workspace` 全通；启动后 `/health` 返回 200 且字段与旧 `app/main.py` 兼容；环境变量覆盖单测通过 |
| **Phase 1** | `refactor/01-rust-domain-kernel` | 完整迁移并强化领域内核 | Phase 0 完成 | `kernel-domain` 全部模块：角色/部门/端点枚举、`SanitizedDecree`、`Decree`、`CabinetDraft`、`StateChange`、通信白名单矩阵、奏章状态机、不可变领域事件 | 100% 复刻并超越原 `tests/test_{models,permissions,state_machine,base_agent}.py` 全部断言；新增 `proptest` 属性测试覆盖状态机不可达非法边与越权矩阵穷举 |
| **Phase 2** | `refactor/02-agent-harness-loop` | 落地新一代分层 Harness Loop 核心 | Phase 1 完成 | `kernel-harness`：`CourtOrchestrationLoop`、`RoleExecutionHarness`（6 阶段循环）、`PolicyGate`、SQLite `CheckpointStore`、`TrajectoryRecorder`、`HarnessHook`、子任务 DAG 调度与取消传播 | 使用 Mock Decision Engine 跑通：完整正常流转、皇帝批红挂起与重启后断点恢复、驳回重拟、越权拦截审计、步数/死循环硬熔断、并发子任务取消测试 |
| **Phase 3** | `refactor/03-llm-and-court-agents` | 落地 LLM 适配层（含订阅 OAuth）与前殿/内阁角色 | Phase 2 完成 | `kernel-llm`（OpenAI/Anthropic/Ollama/Mock Provider、API Key + OAuth PKCE/Device Code 订阅鉴权、Single-Flight Token 刷新与 `SecretStore`、结构化输出校验、双计费账本与限流降级）；`kernel-agents`：`CrownPrinceAgent`、`ConsortAgent`、`CabinetAgent`、`HeraldAgent` | 复刻原 `test_crown_prince.py` 全部测试；`wiremock` 覆盖 Device Code 轮询、并发 Single-Flight 刷新去重、`401` 重试、`429` 冷却降级与 Token 零日志泄漏；Mock Provider 跑通前殿/内阁/批红/早朝官闭环 |
| **Phase 4** | `refactor/04-jepa-core-and-shadow` | 落地 JEPA 推理引擎与 Shadow Mode 接入 | Phase 2、3 完成 | `kernel-jepa`：潜状态编码器、动作空间定义、能量函数与 K 步 MPC Planner、Surprise 检测器、冷启动 `PrototypeJepaEngine`、`ort` ONNX 推理后端接口、Harness Shadow Mode 集成与轨迹采集落盘 | JEPA 单元测试（能量单调性、停滞惩罚、Surprise 触发、门控三路分流）；Shadow Mode 集成测试验证零侵入主链路、每步轨迹完整写入 SQLite 且 P99 额外开销 < 15ms |
| **Phase 5** | `refactor/05-runtime-departments-sandbox` | 落地六部、工具/技能治理、沙箱与队列 | Phase 2、3 完成 | `kernel-runtime`：SQLite 持久化任务队列、Workspace 沙箱隔离、固定化首批工具（文件/检索/Shell/测试/文档）、技能包加载器（`SKILL.md + scripts/`）、分层记忆（短期会话 + 嵌入式向量）；`kernel-agents/departments` 六部实现与吏部权限策略表 | 沙箱越界逃逸防护专项测试（`../`、软链接、超限命令）；六部授权工具成功执行测试 + 未授权调用被 `PolicyGate` 拒绝并留审计日志测试；队列重试与皇帝取消集成测试 |
| **Phase 6** | `refactor/06-jepa-training-and-fastpath` | 打通 JEPA 训练闭环与 Fast-Path 灰度放量 | Phase 4、5 完成 | `python/jepa_trainer/`（轨迹读取、Context/EMA Target/Predictor 模型、VICReg 防坍缩损失、训练与离线回放评测脚本、ONNX 导出脚本）；Rust 侧 ONNX 权重热加载与分级 Feature Flag 灰度控制 | 合成 + 实采轨迹完成端到端训练并导出 ONNX；Rust `ort` 成功加载推理且与 PyTorch 数值误差 `< 1e-4`；对比基准报告验证 Fast-Path 延迟下降与 Token 节省，且高风险动作零误放行 |
| **Phase 7** | `refactor/07-gateway-e2e-and-cutover` | 完善交互网关、观测收口与旧代码退役 | Phase 0–6 全部通过 | `kernel-gateway` 完整 HTTP/WS/SSE API（消息提交、流式步骤、票拟展示、批红审批、户部统计报表、早朝官播报）；端到端演示脚本与更新后的 `README.md`；将原 Python `app/` 归档清理 | 全量回归测试（`cargo test --workspace` + E2E 剧本）；长跑稳定性与内存泄漏基线压测；安全/权限/沙箱回归清单 100% 通过 |

---

## 7. 关键技术选型与依赖建议

| 维度 | 推荐 Crate / 工具 | 选型理由 |
|---|---|---|
| 异步运行时 | `tokio`（`full` 按需裁剪） | Rust 生态事实标准，支持高并发、超时、取消（`tokio-util::CancellationToken`） |
| Web / WS / SSE | `axum` + `tower-http` | 与 `tokio` 原生契合，类型安全，易与前端或原 Chainlit 客户端对接 |
| 序列化与 Schema | `serde` + `serde_json` + `schemars` | 领域模型序列化与 LLM Structured Output JSON Schema 自动生成 |
| 本地持久化 | `sqlx`（SQLite WAL）或 `rusqlite` | 单文件事务安全、零运维，同时承载状态、队列、Checkpoint、审计与 JEPA 轨迹 |
| 向量检索 | `sqlite-vec` 或 `usearch` | 嵌入式轻量向量近邻检索，彻底取代重型外部向量服务 |
| JEPA 推理 | `ort`（ONNX Runtime Rust 绑定）+ `ndarray` | 推理性能顶尖、支持 INT8/FP16 量化、完美对接 PyTorch 导出产物，无需 Python 运行时 |
| LLM 鉴权与凭证 | `reqwest` + `oauth2`（或轻量自研 PKCE/Device Code）+ `secrecy` + `keyring` | 统一支持 API Key 与 OAuth 订阅刷新，内存与日志自动脱敏，系统钥匙串/加密文件托管凭证 |
| 错误与日志 | `thiserror` + `anyhow` + `tracing` + `tracing-subscriber` | 领域层强类型错误、应用层结构化链路追踪 |
| 测试与验证 | `tokio::test` + `proptest` + `wiremock` + `criterion` | 异步测试、状态机属性测试、LLM HTTP 契约 Mock、JEPA 推理微基准压测 |

---

## 8. 风险评估与缓解策略

| 风险项 | 潜在影响 | 缓解措施 |
|---|---|---|
| **1. JEPA 表征坍缩（Collapse）或过拟合** | 潜向量退化为常数，导致能量评分失效、误判路由 | 训练强制加入 EMA Target Encoder + VICReg（方差/协方差正则）；离线验收必须检查表征有效秩（Effective Rank）与余弦相似度分布；线上开启 Surprise 阈值自动熔断回退 System 2 |
| **2. 冷启动阶段 JEPA 决策准确率不足** | 过早放开 Fast Commit 导致错分旨意或错误调用工具 | 强制遵循 `Shadow Mode -> 离线回放门禁 -> 按场景 Feature Flag 分级放量`；高风险与开放式生成任务永久禁止走 Fast Commit |
| **3. 本地 Embedding 模型体积与 CPU 延迟** | 无 GPU 机器上编码耗时过高，削弱快速决策优势 | 选用 INT8 量化小型模型（20–40MB 级别）+ 进程内 Embedding 缓存（按文本 Hash 复用），保证单步编码 `< 3ms` |
| **4. Rust LLM SDK 生态不如 Python LiteLLM 丰富** | 接入新厂商模型时需自行维护协议适配 | `kernel-llm` 以 OpenAI-Compatible 协议为默认底座（天然覆盖 OpenAI、Ollama、vLLM、DeepSeek 等绝大多数后端），再单独维护 Anthropic 原生适配器，接口面极窄 |
| **5. 沙箱命令执行安全边界被绕过** | 兵部/工部执行破坏性命令影响宿主机 | 路径强制 canonicalize 边界校验；Shell 工具默认白名单模式 + 刑部高危模式拦截 + 破坏性操作强制挂起等皇帝批红；Phase 7 可选集成 Linux namespace / bubblewrap 隔离 |
| **6. 迁移期间代码双轨维护成本** | Python 与 Rust 规则漂移 | Phase 1 起确立 Rust `kernel-domain` 为唯一真相源（Single Source of Truth），Python `app/` 冻结不再新增功能，仅保留对照参考直至 Phase 7 退役 |

---

## 9. 核心验收标准与目标 SLO

重构全部完成（Phase 7 收口）时，系统须达到以下可量化验收标准：

1. **正确性与安全（硬门禁，100% 达标）**：
   - 原阶段 01/02 全部领域不变量、权限矩阵规则、状态机合法/非法迁移与太子输出契约 100% 在 Rust 测试中通过；
   - 权限矩阵与工具 Capability 拦截覆盖率 100%，所有拒绝均产出可追溯的不可变审计日志；
   - 皇帝批红挂起后重启进程，Checkpoint 恢复成功率 100%，状态轨迹可完整回放。
2. **性能与快速决策指标（SLO）**：
   - `kernel-jepa` 单步潜空间编码 + 候选动作推演（$H \le 3$）CPU P99 延迟 `< 15ms`（目标 `< 10ms`）；
   - 服务冷启动耗时 `< 200ms`，空闲常驻内存 `< 80MB`（不含本地大语言模型本身）；
   - 开启 Stage J2 灰度后，典型多步工作流中 **Fast-Path 命中率 ≥ 30%**，同等任务端到端 LLM Token 消耗下降 **20%–45%**，且任务最终成功率不低于纯 System 2 基线。
3. **可维护性与交付形态**：
   - 本地零 Docker/零 Redis/零 Python 运行时依赖即可单命令启动完整服务（`cargo run -p kernel-gateway`）；
   - `cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace` 零警告全绿。

---

## 10. 建议的评审确认点（启动 Phase 0 前）

在开始进入 **Phase 0（`refactor/00-rust-workspace-bootstrap`）** 编码前，建议确认以下 3 项偏好（若无特殊偏好，将直接按括号内推荐方案执行）：

1. **旧 Python 代码处置方式**：过渡期移至 `legacy_python/` 对照保留，待 Phase 7 全量验收后清理（**推荐**），还是直接从 Phase 0 清理？
2. **前端交互形态**：保留轻量 Web API + SSE/WebSocket 供任意前端/TUI 接入，同时先提供内置 CLI/Web 调试页（**推荐**），还是保留 Chainlit 作为薄前端调用 Rust Gateway？
3. **JEPA 推理后端首选**：默认使用 `ort`（ONNX Runtime，CPU 量化性能最优且与 PyTorch 训练无缝衔接，**推荐**），还是纯 Rust `candle`？
