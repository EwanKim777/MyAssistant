# 🤖 MyAssistant - 内阁制多智能体通用助手

> 基于 FastAPI + LangGraph + Chainlit 的本地多智能体通用助手平台
> 以明代内阁制为原型，构建票拟批红、高效决策的 Multi-Agent 系统

## 📋 项目简介

这是一个**完全使用 Python 构建的本地多智能体通用助手**。你只需像皇帝一样提出需求（"旨意"），内阁自动完成需求分析、方案规划与审查，六部按职责执行研发、自动化、文档、统计、审计、治理与协同等任务。代码开发只是其中一个执行场景，而不再是唯一目标：

- 👑 **内阁制架构**：皇帝（用户）可直连太子与妃子；旨意由太子清洗后进入内阁（票拟+自审+分派），再由六部直接执行
- 📜 **票拟批红制**：内阁提出完整方案（票拟），皇帝一步审批（批红），决策链最短
- 🌐 **通用任务覆盖**：支持代码、文档、知识问答、流程执行、分析汇总与治理协同
- 🔒 **严格权限矩阵**：白名单通信，越权消息直接拒绝
- 🔄 **简化状态流转**：8 个状态替代原 10 个状态，取消三省间的反复退回环节
- 🧩 **独立沙箱隔离**：每个 Agent 拥有独立 Workspace、Skills、LLM 模型配置
- 🧹 **旨意数据清洗**：由太子 Agent 结合大模型完成意图分类与结构化清洗，产出标准化旨意数据
- 💾 **分层记忆系统**：Redis 短期记忆 + ChromaDB 向量长期记忆
- 📋 **arq 任务队列**：多需求并发排队、状态追踪、中断重试
- 🎓 **太子历练系统**：太子Agent是本地模型的时候，会在不断完成任务的时候进行微调，直到太子登基！皇帝你就可以退休了。

---

## 🏛️ 为什么从三省六部制改为内阁制？

### 三省六部制的历史缺陷

| 缺陷 | 具体表现 |
|------|---------|
| **三省反复退回** | 中书省起草 → 门下省驳回 → 中书省重写 → 门下省再驳回... 循环往复 |
| **尚书省冗余中转** | 门下省审议通过后，还要经尚书省转发到六部，多一层延迟 |
| **决策链过长** | 旨意 → 中书省 → 门下省 → 尚书省 → 六部，5+ 个流转节点 |
| **名义分权实权分散** | 三省长官各自为政，难以统一协调 |

### 内阁制的历史改进

明代朱元璋废除三省（中书省+门下省+尚书省），设内阁大学士，核心改进：

1. **票拟合一**：内阁首辅一人完成 起草(原中书) + 审查(原门下) + 分派(原尚书)，内部迭代不外泄
2. **六部直辖**：内阁直接向六部下达任务，取消尚书省中转层
3. **票拟批红**：内阁票拟（提方案）→ 皇帝批红（最终决策），仅两步
4. **首辅统筹**：一个内阁首辅统一代替三个省级长官的协调工作

### 映射到智能体架构

| 三省六部制 Agent | → | 内阁制 Agent | 改进效果 |
|:---:|:---:|:---:|:---:|
| 中书省(规划) + 门下省(审议) + 尚书省(派发) | → | **内阁首辅**(票拟+自审+分派) | 3→1 Agent，消除反复退回 |
| 中书→门下→尚书→六部 (4步) | → | 内阁→六部 (1步) | 分派链路缩短 75% |
| 10 个状态 | → | 8 个状态 | 减少中间状态 |
| 三省各自的工作区 | → | 内阁统一工作区 | 减少上下文切换 |

---

## 🏗️ 系统架构

### 内阁制总览

```
👑 皇帝（Emperor）          ── 你，用户本人
├── 👸 妃子（Consort）       ── 直连闲聊：娱乐、趣味问答
├── 🤴 太子（Crown Prince）  ── 前殿分拣：与皇帝闲聊、旨意清洗与入队
│
└── 📜 内阁（Cabinet）       ── 核心决策中枢（合并原三省）
    │   ├── 票拟：需求分析 + 任务拆解（原中书省）
    │   ├── 自审：方案审查 + 风险评估（原门下省）
    │   └── 分派：任务路由到六部（原尚书省）
    │
    ├── 🔨 工部（Works）       ── 基础设施、部署、工具运行时维护、工具生命周期管理
    ├── ⚔️ 兵部（Military）    ── 任务执行、自动化实现、功能开发、问题修复
    ├── 📖 礼部（Rites）       ── 所有文档生成以及归档、任务记忆归档、规范制定
    ├── 💰 户部（Revenue）     ── 所有Agent（六部+早朝官）的token消耗统计、皇帝采纳率统计、数据处理、报表生成、成本分析
    ├── ⚖️ 刑部（Justice）     ── 安全审计、规范检查、风险扫描、草拟治理规范
    ├── 👥 吏部（Personnel）   ── 权限策略治理、所有Agent（六部+早朝官）技能维护、技能学习+考核、技能发布审批
    └── 📢 早朝官（Herald）    ── 状态汇报、进度播报、日志聚合、每日早朝、新闻聚合
```

### 对比：三省六部制 vs 内阁制决策链路

```
旧制（三省六部）：
太子 → 中书省(起草) → 门下省(审议) ←→ 驳回循环 → 尚书省(中转) → 六部 → 门下省(复审) → 完成
                    ↑_____________________________↓
                       可能循环多次，节点 7+

新制（内阁制）：
太子 → 内阁(票拟: 起草+自审+分派) → 皇帝(批红) → 六部(直接执行) → 完成
            ↑___内部修订___↓
          对外仅 4 个节点，内部循环不暴露
```

### Mermaid 架构图

```mermaid
graph TB
    subgraph "用户交互层"
        UI[Chainlit Web UI]
        CLI[CLI / API Client]
    end

    subgraph "FastAPI Gateway"
        WS[WebSocket /ws]
        HTTP[HTTP API /api/v1/*]
    end

    subgraph "👑 皇帝 Emperor"
        EMP["消息入口 + 批红审批"]
    end

    subgraph "前殿直连交互"
        CP["🤴 太子 Crown Prince<br/>闲聊 + 旨意清洗"]
        CON["👸 妃子 Consort<br/>闲聊 / 趣味问答"]
    end

    subgraph "📜 内阁 — 决策中枢"
        CAB["内阁首辅<br/>票拟(起草+自审+分派)"]
    end

    subgraph "六部 — 执行层"
        HB["💰 户部 — 统计/报表"]
        LB["📖 礼部 — 文档/归档"]
        BB["⚔️ 兵部 — 执行/实现"]
        XB["⚖️ 刑部 — 审计/治理"]
        GB["🔨 工部 — 基建/工具"]
        LIB["👥 吏部 — 权限/技能"]
        HC["📢 早朝官 — 状态汇报"]
    end

    subgraph "基础设施"
        REDIS[(Redis - 短期记忆 + 任务队列)]
        CHROMA[(ChromaDB - 长期记忆)]
        ARQ[arq Task Queue]
    end

    UI --> WS
    CLI --> HTTP
    WS --> EMP
    HTTP --> EMP
    EMP -->|闲聊 / 旨意| CP
    CP -->|回话| EMP
    EMP -->|闲聊| CON
    CON -->|回复| EMP
    CP -->|旨意入队| ARQ
    ARQ --> CAB
    CAB -->|"票拟（内部: 起草→自审→分派）"| CAB
    CAB -->|票拟完成| EMP
    EMP -->|批红通过| CAB
    CAB -->|直接下达| HB & LB & BB & XB & GB
    LIB -.->|Agent 能力管理| CAB
    HC -.->|状态汇报| EMP
    GB --> REDIS
    GB --> CHROMA
    BB --> REDIS
```

---

## 📜 票拟批红制 — 核心决策流程

### 票拟（内阁首辅执行）

```python
async def piao_ni(self, decree: Decree) -> CabinetDraft:
    """
    票拟 = 起草(原中书省) + 自审(原门下省) + 分派规划(原尚书省)

    1. 起草：需求分析 + 任务拆解
    2. 自审：方案审查 + 风险评估
    3. 若自审不通过 → 内部修订重来（不对外暴露退回状态）
    4. 若通过 → 生成分派方案
    """
```

### 批红（皇帝/自动审批）

```python
# 内阁票拟完成后，呈送皇帝批红
# 皇帝可以：
#   - 批红通过 → 六部立即执行
#   - 驳回 → 内阁重新票拟
#   - 亲裁 → 皇帝直接给出指示
```

### 对比三省制的效率提升

| 环节 | 三省六部制 | 内阁制 | 节省 |
|------|----------|--------|------|
| 起草+审议 | 中书→门下(可能退回N次) | 内阁内部一次完成 | 消除外部循环 |
| 派发 | 门下→尚书→六部 | 内阁→六部 | 减少1层中转 |
| 复审 | 六部→门下省→中书省 | 六部→内阁(统一处理) | 减少1个节点 |
| 总节点数 | 7+ | 4 | ~43% |

---

## 👑 Agent 角色详细设计

### 1. 皇帝（Emperor）— 用户交互入口

| 属性 | 说明 |
|------|------|
| **身份** | 用户本人 |
| **职责** | 下发旨意、**批红审批**、接收奏章汇报 |
| **新增能力** | 批红——对内阁票拟做最终决策 |

### 2. 太子（Crown Prince）— 消息分拣 Agent

| 属性 | 说明 |
|------|------|
| **职责** | 意图分类 + 旨意数据清洗（由大模型直接输出结构化结果） |
| **直连对象** | 皇帝（闲聊 / 接旨） |
| **执行下游** | arq 任务队列（旨意） |
| **模型** | 轻量快速模型 |

### 3. 妃子（Consort）— 娱乐 Agent

| 属性 | 说明 |
|------|------|
| **职责** | 闲聊、趣味问答 |
| **直连对象** | 皇帝 |
| **Workspace** | 无文件操作权限 |

### 4. 📜 内阁首辅（Cabinet）— 核心决策 Agent

| 属性 | 说明 |
|------|------|
| **历史原型** | 明代内阁首辅（如张居正、杨廷和） |
| **职责** | **票拟**：需求分析 + 任务拆解 + 方案自审 + 任务分派 |
| **合并了** | 中书省(起草) + 门下省(审议) + 尚书省(派发) |
| **上游** | arq 任务队列（旨意） |
| **下游** | 皇帝（呈送票拟等批红）、六部（直接下达任务） |
| **模型** | 强推理模型（如 `claude-3-sonnet` / `gpt-4o`） |
| **独立 Skills** | 需求分析、任务拆解、方案审查、风险评估、任务路由 |

**票拟格式**：
```python
@dataclass
class CabinetDraft:
    decree_id: str              # 旨意 ID
    title: str                  # 清洗后的需求标题
    analysis: str               # 需求分析（原中书省）
    subtasks: list[SubTask]     # 拆解后的子任务列表
    risk_assessment: str        # 风险评估（原门下省的审查）
    self_review_notes: str      # 自审意见（原门下省的封驳意见）
    verdict: ReviewVerdict      # 票拟自审结论
    estimated_files: list[str]  # 预计涉及的文件
    revision_count: int         # 内部修订次数
```

### 5. 六部 — 执行层 Agent

| 部门 | 职责 | 模型建议 |
|------|------|---------|
| 🔨 **工部** | 基础设施、部署、工具运行时维护、工具生命周期管理 | 强执行模型 |
| ⚔️ **兵部** | 任务执行、自动化实现、功能开发、问题修复 | 最强执行模型 |
| 📖 **礼部** | 所有文档生成以及归档、任务记忆归档、规范制定 | 通用对话模型 |
| 💰 **户部** | 所有Agent（六部+早朝官）的token消耗统计、皇帝采纳率统计、数据处理、报表生成、成本分析 | 轻量分析模型 |
| ⚖️ **刑部** | 安全审计、规范检查、风险扫描、草拟治理规范 | 强推理模型 |
| 👥 **吏部** | 权限策略治理、所有Agent（六部+早朝官）技能维护、技能学习+考核、技能发布审批 | 轻量管理模型 |
| 📢 **早朝官** | 状态汇报、进度播报 | 无需 LLM |

**内阁制改进**：六部直接从内阁接收任务、直接向内阁汇报，不再经过尚书省中转。

### 6. Tools 与 Skills 治理（推荐）

- **Tools 固定化**：优先维护稳定工具集（`app/tools/`），按权限策略挂载，不按部门硬编码分配。
- **映射关系归口**：`谁可用哪些 tools / skills` 由吏部维护策略清单并发布，工部负责执行环境与可用性，不负责分配决策。
- **技能包形态**：skills 以技能包维护，最小结构为 `SKILL.md + scripts/`，其中 `scripts/` 存放可执行脚本资产。
- **跨部学习闭环**：吏部发起技能学习任务，工部提供运行时与依赖，兵部实现/验证脚本，礼部沉淀文档与归档。
- **治理流程**：策略变更遵循 `吏部提案 -> 刑部审计 -> 内阁批准 -> 工部落地`，运行时做越权拦截与审计记录。

---

## 🔒 权限矩阵

内阁制的通信权限更加扁平，取消了三省之间的通信链路：

| 发送方 ↓ / 接收方 → | 皇帝 | 太子 | 妃子 | 内阁 | 六部 | 早朝官 | arq |
|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| **皇帝** | — | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| **太子** | ✅ | — | ❌ | ❌ | ❌ | ❌ | ✅ |
| **妃子** | ✅ | ❌ | — | ❌ | ❌ | ❌ | ❌ |
| **内阁** | ✅ | ❌ | ❌ | — | ✅ | ✅ | ❌ |
| **六部** | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ | ❌ |
| **早朝官** | ✅ | ❌ | ❌ | ❌ | ❌ | — | ❌ |

**关键变化**（对比三省六部制）：
- ❌ 删除：中书↔门下、门下↔尚书、尚书↔六部 的三层通信
- ❌ 删除：太子→妃子 的闲聊中转通信
- ✅ 明确：皇帝↔太子、皇帝↔妃子 均可直接闲聊
- ✅ 新增：内阁↔六部 的直接通信（扁平化）
- ✅ 新增：皇帝↔内阁 的直接通信（票拟批红）

---

## 🔄 奏章状态流转

### 状态定义（内阁制简化版）

```python
class DecreeStatus(Enum):
    RECEIVED    = "received"      # 太子已接收旨意
    DRAFTING    = "drafting"      # 内阁票拟中（规划+自审合一）
    DRAFTED     = "drafted"       # 票拟完成，等待皇帝批红
    APPROVED    = "approved"      # 皇帝批红通过
    EXECUTING   = "executing"     # 六部执行中
    REPORTING   = "reporting"     # 早朝官汇报中
    COMPLETED   = "completed"     # 已完成
    FAILED      = "failed"        # 执行失败
    CANCELLED   = "cancelled"     # 皇帝取消
```

**对比三省六部制**：取消了 `PLANNING`/`REVIEWING`/`REJECTED`/`DISPATCHING` 四个状态，用 `DRAFTING`/`DRAFTED`/`APPROVED` 三个状态替代，减少了中间环节。

### 合法转换路径

```mermaid
stateDiagram-v2
    [*] --> RECEIVED: 太子接收旨意
    RECEIVED --> DRAFTING: 进入内阁票拟
    DRAFTING --> DRAFTED: 票拟完成
    DRAFTING --> FAILED: 票拟失败
    DRAFTED --> APPROVED: 皇帝批红通过
    DRAFTED --> DRAFTING: 皇帝驳回，内阁重拟
    APPROVED --> EXECUTING: 六部开始执行
    EXECUTING --> REPORTING: 执行完成
    EXECUTING --> FAILED: 执行异常
    EXECUTING --> DRAFTED: 退回内阁追加审查
    REPORTING --> COMPLETED: 早朝官汇报完毕
    FAILED --> DRAFTING: 重试（内阁重新票拟）
    COMPLETED --> [*]
    CANCELLED --> [*]
```

---

## 🧹 旨意数据清洗

太子在将用户消息转为旨意时，通过一次大模型推理同时完成意图分类、对皇帝的回话与结构化清洗：

```python
# app/agents/crown_prince.py

class CrownPrinceAgent:
    """太子 Agent — 意图分类 + 回话生成 + 旨意数据清洗"""

    async def classify_and_sanitize(self, raw_message: str) -> CrownPrinceDecision:
        """
        输入: "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]"
        输出:
            intent: "decree"
            chat_reply: "父皇所命，儿臣已将要务整理如下。"
            decree_text: "请重构登录模块，优先处理 C:\\Users\\code\\main.py 中的登录逻辑，并按 urgent 优先级推进。"
            sanitized_decree.title: "登录模块重构"
            sanitized_decree.note:  "重构现有登录模块"
            sanitized_decree.extracted_paths: ["C:\\Users\\code\\main.py"]
            sanitized_decree.extracted_metadata: {"priority": "urgent"}
        """
```

当 `intent="chat"` 时，系统最终直接输出 `chat_reply`。

当 `intent="decree"` 时，系统最终输出：

```text
<chat>父皇所命，儿臣已将要务整理如下。</chat>
<decree>请重构登录模块，优先处理 C:\Users\code\main.py 中的登录逻辑，并按 urgent 优先级推进。</decree>
```

---

## 🧩 Agent 独立 Workspace 设计

每个 Agent 拥有隔离的工作空间，避免执行冲突：

```
data/workspaces/
├── cabinet/                # 内阁工作区（合并原三省）
│   ├── drafts/             # 票拟草案
│   └── analysis/           # 需求分析与自审记录
├── works/                  # 工部工作区（基础设施、部署与工具编排）
│   ├── pipelines/          # 流水线与部署脚本
│   └── registry/           # 工具清单与分配记录
├── military/               # 兵部工作区
│   ├── patches/            # 任务实现与问题修复
│   └── reviews/            # 执行复盘与审查记录
├── justice/                # 刑部工作区
│   ├── audit_reports/      # 审计报告
│   └── policies/           # 规范与整改建议
├── rites/                  # 礼部工作区
│   ├── docs/               # 文档产出
│   └── archives/           # 任务记忆与资料归档
├── personnel/              # 吏部工作区
│   ├── permissions/        # 权限策略
│   └── skills/             # 技能包仓库（SKILL.md + scripts/）
└── revenue/                # 户部工作区
    ├── analytics/         # 统计分析结果
    └── reports/           # 成本与采纳率报表
```

---

## 🛠️ 技术栈

| 层 | 技术 | 说明 |
|----|------|------|
| **Web 框架** | FastAPI | 高性能异步 WebSocket + HTTP API |
| **交互界面** | Chainlit | Agent 对话 UI，原生支持步骤可视化与流式输出 |
| **Agent 编排** | LangGraph | 图结构状态管理，内阁制流水线 |
| **短期记忆** | Redis | 会话上下文缓存 (TTL 策略) |
| **长期记忆** | ChromaDB | 嵌入式向量数据库，零配置本地存储 |
| **LLM 接口** | LiteLLM | 统一模型调用接口 (Ollama / OpenAI / Claude) |
| **任务队列** | arq | 基于 Redis 的轻量异步任务队列 |

---

## 🚀 快速开始

### 1️⃣ 前置要求

```bash
# Python 3.10+
python --version

# 系统依赖
pip install uv  # 推荐使用 uv 包管理器
```

### 2️⃣ 环境配置

#### Redis 服务（短期记忆 + 任务队列）
```bash
docker run -d --name agent-redis -p 6379:6379 redis:latest
```

> ChromaDB 为嵌入式数据库，无需额外部署，`pip install` 后自动使用本地文件存储。

### 3️⃣ 克隆与安装

```bash
git clone <your-repo-url>
cd MyAssistant

# 创建虚拟环境
python -m venv venv
source venv/bin/activate  # Windows: venv\Scripts\activate

# 使用 uv 快速安装 (推荐)
uv pip install --dev .

# 或使用 pip
pip install -e ".[dev,test]"
```

### 4️⃣ 环境变量配置

```bash
cp .env.example .env
```

```bash
# .env 配置示例
FASTAPI_HOST=0.0.0.0
FASTAPI_PORT=8000

# Redis (短期记忆 + arq 任务队列)
REDIS_URL=redis://localhost:6379/0

# ChromaDB (长期记忆，本地文件存储)
CHROMA_PERSIST_DIR=./data/chroma

# LLM 配置（内阁制各角色独立模型）
CABINET_MODEL=claude-3-sonnet            # 内阁首辅 — 强推理
CODING_MODEL=claude-3-sonnet             # 工部/兵部 — 复杂任务执行
CHAT_MODEL=gpt-4o-mini                   # 妃子/太子 — 快速响应
LITELLM_API_KEY=your_api_key_or_empty_for_ollama

# Chainlit 配置
CHAINLIT_HOST=0.0.0.0
CHAINLIT_PORT=8080

# 工作区根路径
WORKSPACE_ROOT=./data/workspaces
PROJECT_PATH=./workspace
```

### 5️⃣ 启动服务

```bash
# 启动 FastAPI 入口服务（当前阶段已落地 HTTP ingress）
uvicorn app.main:app --host 0.0.0.0 --port 8000 --reload

# 启动 Chainlit 交互界面 (新终端)
chainlit run app/ui/chat.py --port 8080

# 访问界面
# http://localhost:8080       (Chainlit 聊天界面 — 皇帝的御书房)
# http://localhost:8000/docs  (FastAPI API 文档)
```

---

## 📂 项目结构

```
MyAssistant/
├── app/
│   ├── __init__.py
│   ├── main.py                      # FastAPI 应用入口
│   ├── config.py                    # 配置管理
│   │
│   ├── ui/                          # Chainlit 交互界面 (御书房)
│   │   ├── chat.py                  # Chainlit 主入口
│   │   └── callbacks.py             # LangGraph 步骤回调展示
│   │
│   ├── gateway/                     # HTTP 入口路由与消息分发层
│   │   ├── __init__.py
│   │   ├── routes.py                # `/api/v1/messages/ingress` 路由定义
│   │   └── handlers.py              # 入口请求模型、路由决策与 fake queue adapter
│   │
│   ├── core/                        # 核心机制
│   │   ├── __init__.py
│   │   ├── permissions.py           # 权限矩阵定义与校验
│   │   ├── state_machine.py         # 奏章状态流转与校验
│   │   ├── models.py                # SanitizedDecree/Decree/StateChange 等数据模型
│   │   └── validation.py            # 通用文本/映射规范化工具
│   │
│   ├── agents/                      # 朝廷各角色 Agent
│   │   ├── __init__.py
│   │   ├── base.py                  # Agent 基类
│   │   ├── crown_prince.py          # 🤴 太子 — 消息分拣 + 意图分类/旨意清洗
│   │   ├── consort.py               # 👸 妃子 — 娱乐闲聊
│   │   ├── herald.py                # 📢 早朝官 — 状态汇报
│   │   │
│   │   ├── cabinet/                 # 📜 内阁（合并原三省）
│   │   │   ├── __init__.py
│   │   │   └── cabinet.py           # 内阁首辅 — 票拟+自审+分派
│   │   │
│   │   └── departments/             # 六部 — 执行层
│   │       ├── __init__.py
│   │       ├── works.py             # 🔨 工部 — 基础设施、部署与工具编排
│   │       ├── military.py          # ⚔️ 兵部 — 任务执行、修复与审查
│   │       ├── rites.py             # 📖 礼部 — 文档与归档
│   │       ├── revenue.py           # 💰 户部 — 统计分析与报表
│   │       ├── justice.py           # ⚖️ 刑部 — 安全审计与规范治理
│   │       └── personnel.py         # 👥 吏部 — 权限与技能管理
│   │
│   ├── orchestrator/                # LangGraph 编排
│   │   ├── __init__.py
│   │   └── graph.py                 # 内阁制流水线状态图定义
│   │
│   ├── tasks/                       # 任务管理
│   │   ├── queue.py                 # arq 任务队列配置
│   │   └── manager.py               # 任务状态追踪与调度
│   │
│   ├── memory/                      # 记忆系统
│   │   ├── session.py               # Redis 会话管理
│   │   └── vector_store.py          # ChromaDB 向量检索
│   │
│   ├── tools/                       # Agent 工具集 (按权限策略挂载)
│   │   ├── file_ops.py              # 文件读写操作 (兵部)
│   │   ├── shell.py                 # 终端命令执行 (工部/兵部/刑部)
│   │   ├── search.py                # 任务检索与审查辅助 (兵部/刑部)
│   │   ├── test_runner.py           # 回归验证执行 (兵部)
│   │   ├── linter.py                # ruff/bandit 规范与安全检查 (刑部)
│   │   ├── dep_manager.py           # pip/uv 环境与依赖编排 (工部)
│   │   └── doc_generator.py         # 文档生成与归档工具 (礼部)
│
├── data/
│   ├── chroma/                      # ChromaDB 持久化数据
│   ├── workspaces/                  # 各 Agent 独立工作区
│   │   ├── cabinet/
│   │   ├── works/
│   │   ├── military/
│   │   ├── justice/
│   │   ├── rites/
│   │   ├── personnel/
│   │   └── revenue/
│   └── decrees/                     # 旨意/奏章归档
│
├── workspace/                       # 项目执行目录 (Agent 最终产出与交付物)
│
├── docker-compose.yml
├── pyproject.toml
└── README.md
```

---

## 🎯 开发计划

### 执行原则

为避免开发计划停留在“路线图”层面，后续执行统一遵循以下约束：

1. 上一阶段未通过测试门禁，不进入下一阶段开发。
2. 每个阶段必须同时满足“前置依赖已具备 + 最小交付物已落地 + 测试门禁已通过”三个条件，才允许标记为完成。
3. 能用规则、Mock 或本地依赖完成验收的阶段，不提前绑定真实外部服务，降低调试面。
4. 每个阶段合并前必须同步更新 README、相关测试与必要的运行说明，避免文档和实现脱节。

### 分支命名约定

建议统一使用：`feature/序号-能力名`

### 阶段状态表

| 阶段 | 状态 | 当前判断依据 |
|------|------|--------------|
| 01 | 已完成 | `pyproject.toml`、`app/main.py`、`app/config.py`、健康检查与运行目录初始化已落地，并有 smoke 验证 |
| 02 | 已完成 | `app/core/`、`agents/base.py`、`agents/crown_prince.py` 与对应单元测试已落地，当前 `pytest` 通过 |
| 03 | 已完成 | `app/gateway/`、`agents/consort.py`、入口请求/响应模型、皇帝直连太子/妃子路由与 decree 入队适配层已落地；HTTP/服务层测试已覆盖 |
| 04 | 未开始 | 尚未实现内阁票拟模型、票拟接口与批红回路 |
| 05 | 未开始 | 尚未实现 `app/orchestrator/graph.py` 与主流程图执行 |
| 06 | 未开始 | 尚未实现六部基类、工具注册表、权限挂载与首批工具模块 |
| 07 | 未开始 | 尚未实现 arq worker、任务管理器、奏章归档与早朝官播报 |
| 08 | 未开始 | 尚未实现 LiteLLM、Redis 会话记忆、ChromaDB 长期记忆接入 |
| 09 | 未开始 | 尚未实现 Chainlit UI、步骤回调与批红交互界面 |
| 10 | 未开始 | 尚未实现沙箱隔离、审计收口、观测性与增强能力 |

### 分阶段开发计划（执行版）

| 阶段 | 建议分支 | 目标 | 前置依赖 | 最小交付物 | 测试门禁 | 可验证结果 |
|------|----------|------|----------|------------|----------|------------|
| 01 | `feature/01-bootstrap-runtime` | 建立最小可运行骨架 | Python 3.10+；本地虚拟环境；无外部基础设施硬依赖 | `pyproject.toml`；`app/main.py`；`app/config.py`；基础日志；`/health`；运行目录自动创建 | `tests/test_smoke.py` 通过；本地启动后 `/health` 返回 200；环境变量覆盖校验通过 | 本地能启动 FastAPI；健康检查接口返回 200；基础配置可从环境变量正确加载 |
| 02 | `feature/02-core-domain-kernel` | 落地核心领域规则 | 阶段 01 完成；Pydantic 与 pytest 已可用 | `core/models.py`；`permissions.py`；`state_machine.py`；`agents/base.py`；`agents/crown_prince.py`；覆盖核心规则的单元测试 | `tests/test_models.py`、`tests/test_permissions.py`、`tests/test_state_machine.py`、`tests/test_base_agent.py`、`tests/test_crown_prince.py` 全通过；示例旨意建模与状态迁移可验证 | 权限矩阵、状态流转、太子意图分类与旨意清洗都有单测；示例旨意可完成建模、校验与状态迁移 |
| 03 | `feature/03-ingress-routing` | 打通消息入口 | 阶段 02 完成；FastAPI 应用工厂可扩展；允许使用 fake queue adapter | `app/gateway/routes.py`；`app/gateway/handlers.py`；`app/agents/consort.py`；入口请求/响应模型；皇帝直连太子/妃子的路由选择；旨意入队适配层 | 入口层 API 集成测试通过；太子闲聊直返、妃子闲聊直返、旨意入队三条路径均有测试；不依赖真实 Redis 也可跑通 | 发送给太子的闲聊会由太子直接回复；发送给妃子的闲聊会路由到妃子；发送旨意会产出清洗后的标准请求对象或入队载荷 |
| 04 | `feature/04-cabinet-drafting` | 落地内阁票拟与批红接口 | 阶段 03 完成；存在规范化 Decree 输入；允许 mock 审批策略 | `CabinetDraft` 与相关枚举/模型；`app/agents/cabinet/`；票拟生成接口；驳回重拟接口；批红审批接口；最小规则驱动或 mock 审批实现 | 内阁单元测试通过；从 Decree 到票拟、票拟到批准/驳回的集成测试通过；至少覆盖 1 条驳回重拟路径 | 给定一条旨意可生成结构化票拟；批红通过/驳回都能触发正确状态变更 |
| 05 | `feature/05-workflow-orchestration` | 建立 LangGraph 主流程 | 阶段 04 完成；LangGraph 依赖已接入；票拟与审批接口稳定 | `app/orchestrator/graph.py`；共享流程状态模型；节点执行日志；失败与回退边；最小 happy path 与 reject path 图定义 | 图编排集成测试通过；至少覆盖 1 条正常路径和 1 条驳回/重拟路径；状态轨迹可断言 | 运行一条演示流程时可看到完整节点执行顺序、状态轨迹和最终结果 |
| 06 | `feature/06-departments-tooling` | 建立六部框架与工具治理 | 阶段 05 完成；主流程能调用执行节点；工具调用权限模型已明确 | 六部公共基类与空实现；工具注册表；权限挂载策略；最小首批工具集合（文件、检索、测试执行）；越权拒绝与审计记录 | 工具授权/拒绝测试通过；至少 1 个部门成功调用授权工具；至少 1 个越权调用被显式拒绝并留下记录 | 至少一个部门能成功调用被授权工具；未授权工具调用会被显式拒绝并记录 |
| 07 | `feature/07-task-queue-reporting` | 引入异步执行与汇报 | 阶段 05、06 完成；Redis 与 arq 本地可用 | arq worker 配置；任务管理器；奏章归档；早朝官进度播报；失败重试；取消机制 | 队列集成测试通过；至少覆盖 1 条重试路径和 1 条取消路径；本地 Redis 下 worker 可消费演示任务 | Worker 可消费任务；失败任务可重试；进度播报和归档记录可被查询 |
| 08 | `feature/08-llm-memory-integration` | 接入模型与记忆层 | 阶段 07 完成；LiteLLM、Redis、ChromaDB 配置可本地启动；允许模型调用使用 mock/stub | LiteLLM 适配层；角色模型配置；会话记忆封装；向量记忆封装；上下文注入接口；环境变量模板更新 | LLM 适配契约测试通过；记忆层集成测试通过；无真实外部模型时可用 stub 跑完整条上下文注入路径 | 不同角色能按配置调用模型；短期会话可续接；长期记忆检索能返回相关历史片段 |
| 09 | `feature/09-chainlit-e2e` | 打通可演示交互界面 | 阶段 07、08 完成；Chainlit 运行环境可本地启动 | `app/ui/chat.py`；`app/ui/callbacks.py`；流式输出；票拟展示；批红交互；端到端演示脚本 | UI smoke test 通过；关键步骤回调可验证；人工演示清单完整跑通一条真实链路 | 在界面中可完成提问、票拟展示、批红交互、执行反馈和最终汇报的完整演示 |
| 10 | `feature/10-hardening-extensions` | 做收口与增强能力 | 阶段 01 至 09 完成；已有可演示主链路；审计与监控方案已选型 | 沙箱隔离；审计日志；回归测试集；基础观测性；增强能力采用 feature flag 交付至少一个示例 | 全量回归测试通过；关键安全/权限回归通过；沙箱限制有专项验证；观测数据能覆盖主链路 | 核心回归测试通过；关键审计日志可追踪；沙箱限制与增强能力至少各有一个可运行示例 |

### 阶段 03 当前验收结果

- 已落地 `POST /api/v1/messages/ingress`，由 FastAPI 统一承接入口消息。
- 已支持皇帝直连太子闲聊、皇帝直连妃子闲聊、太子判定为 decree 后转换为 `Decree` 并写入内存队列适配器。
- 当前阶段默认使用本地规则后端与 `InMemoryDecreeQueueAdapter`，不依赖真实 Redis、arq 或外部 LLM 即可跑通最小链路。
- 权限拒绝与未实现接收方都会在 HTTP 层返回明确错误码，分别是 `403` 与 `501`。

### 阶段 03 验证方式

```bash
# 阶段03入口层与妃子 Agent 验证
.venv\Scripts\python.exe -m pytest -q tests/test_consort.py tests/test_gateway.py

# 全量回归验证
.venv\Scripts\python.exe -m pytest -q
```

当前测试覆盖的入口主路径包括：

- 太子闲聊直返
- 妃子闲聊直返
- decree 入队返回结构化载荷
- 越权通信返回 `403`
- 未实现接收方返回 `501`
- 空白输入返回 `422`

### 执行建议

1. 一个分支只完成一个阶段，不跨两个阶段混做。
2. 每个阶段合并前都要给出对应测试门禁的执行结果，不能只给“人工感觉完成”的说明。
3. 若阶段依赖外部服务，必须同时给出本地最小运行方式或 mock 方案，否则视为未达到可验收状态。

---

## 📜 License

MIT License

---

> ⚠️ **注意**：本项目仍在积极开发中，API 可能发生变化。
