# 🤖 MyAssistant - 内阁制多智能体通用助手

> 基于 FastAPI + LangGraph + Chainlit 的本地多智能体通用助手平台
> 以明代内阁制为原型，构建票拟批红、高效决策的 Multi-Agent 系统

## 📋 项目简介

这是一个**完全使用 Python 构建的本地多智能体通用助手**。你只需像皇帝一样提出需求（"旨意"），内阁自动完成需求分析、方案规划与审查，六部按职责执行研发、自动化、文档、统计、审计、治理与协同等任务。代码开发只是其中一个执行场景，而不再是唯一目标：

- 👑 **内阁制架构**：皇帝（用户）→ 太子（分拣）→ 内阁（票拟+自审+分派）→ 六部（直接执行）
- 📜 **票拟批红制**：内阁提出完整方案（票拟），皇帝一步审批（批红），决策链最短
- 🌐 **通用任务覆盖**：支持代码、文档、知识问答、流程执行、分析汇总与治理协同
- 🔒 **严格权限矩阵**：白名单通信，越权消息直接拒绝
- 🔄 **简化状态流转**：8 个状态替代原 10 个状态，取消三省间的反复退回环节
- 🧩 **独立沙箱隔离**：每个 Agent 拥有独立 Workspace、Skills、LLM 模型配置
- 🧹 **旨意数据清洗**：自动剥离文件路径、元数据、无效前缀，提取纯净需求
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
├── 👸 妃子（Consort）       ── 娱乐 Agent：闲聊、趣味问答
├── 🤴 太子（Crown Prince）  ── 消息分拣：闲聊→妃子，旨意→内阁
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

    subgraph "消息分拣"
        CP["🤴 太子 Crown Prince"]
        CON["👸 妃子 Consort"]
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
    EMP --> CP
    CP -->|闲聊| CON
    CON -->|回复| EMP
    CP -->|旨意| ARQ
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
| **职责** | 意图分类 + 旨意数据清洗 |
| **下游** | 妃子（闲聊）、arq 任务队列（旨意） |
| **模型** | 轻量快速模型 |

### 3. 妃子（Consort）— 娱乐 Agent

| 属性 | 说明 |
|------|------|
| **职责** | 闲聊、趣味问答 |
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
| **太子** | ✅ | — | ✅ | ❌ | ❌ | ❌ | ✅ |
| **妃子** | ✅ | ❌ | — | ❌ | ❌ | ❌ | ❌ |
| **内阁** | ✅ | ❌ | ❌ | — | ✅ | ✅ | ❌ |
| **六部** | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ | ❌ |
| **早朝官** | ✅ | ❌ | ❌ | ❌ | ❌ | — | ❌ |

**关键变化**（对比三省六部制）：
- ❌ 删除：中书↔门下、门下↔尚书、尚书↔六部 的三层通信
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

太子在将用户消息转为旨意时，自动执行数据清洗：

```python
# app/core/sanitizer.py

class DecreeSanitizer:
    """旨意数据清洗器 — 提取纯净需求"""

    # 需要剥离的模式
    FILE_PATH_PATTERN = r'[A-Za-z]:\\[^\s]+|/(?:home|usr|tmp|var)[^\s]+'
    METADATA_PATTERN  = r'\[.*?\]|<[^>]+>'
    INVALID_PREFIX    = r'^(?:请帮我|我想要|能不能|帮我|麻烦|可以|你能)\s*'

    async def sanitize(self, raw_message: str) -> SanitizedDecree:
        """
        输入: "请帮我把 C:\\Users\\code\\main.py 里的登录模块重构一下 [urgent]"
        输出:
            title: "登录模块重构"
            note:  "重构现有登录模块"
            extracted_paths: ["C:\\Users\\code\\main.py"]
            extracted_metadata: {"priority": "urgent"}
        """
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
# 启动 FastAPI Gateway (WebSocket + HTTP API)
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
│   ├── gateway/                     # WebSocket 网关层
│   │   ├── __init__.py
│   │   ├── routes.py                # WebSocket 路由定义
│   │   └── handlers.py              # 消息处理逻辑
│   │
│   ├── core/                        # 核心机制
│   │   ├── __init__.py
│   │   ├── permissions.py           # 权限矩阵定义与校验
│   │   ├── state_machine.py         # 奏章状态流转与校验
│   │   ├── sanitizer.py             # 旨意数据清洗
│   │   └── models.py                # Decree/SubTask/StateChange 等数据模型
│   │
│   ├── agents/                      # 朝廷各角色 Agent
│   │   ├── __init__.py
│   │   ├── base.py                  # Agent 基类
│   │   ├── crown_prince.py          # 🤴 太子 — 消息分拣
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

### 合理性检查

当前仓库仍处于“文档先行 + 目录骨架”阶段，README 中的大部分模块还未实际落地。原计划方向是对的，但要想真正可执行，建议做 4 个调整：

1. 先补“工程启动与最小可运行骨架”，否则后续所有分支都缺少落点。
2. 把“六部框架 / 工具集 / 编排器 / 任务队列”拆开，避免单个分支过大、无法验收。
3. 先打通“太子 -> 内阁 -> 皇帝批红 -> 六部”的最小业务闭环，再接入 LLM、记忆和 UI。
4. 把“增强功能”单独放到最后，避免高不确定性需求阻塞主线。

### 分支命名约定

建议统一使用：`feature/序号-能力名`

### 分阶段开发计划

| 阶段 | 建议分支 | 目标 | 完成定义 | 可验证结果 |
|------|----------|------|----------|------------|
| 01 | `feature/01-bootstrap-runtime` | 建立最小可运行骨架 | 补齐 `pyproject.toml`、`app/main.py`、`app/config.py`、基础日志、健康检查与必要目录，项目可以本地启动 | 本地能启动 FastAPI；健康检查接口返回 200；基础配置可从环境变量正确加载 |
| 02 | `feature/02-core-domain-kernel` | 落地核心领域规则 | 实现 `core/models.py`、`permissions.py`、`state_machine.py`、`sanitizer.py`、`agents/base.py`，并补基础单元测试 | 权限矩阵、状态流转、旨意清洗都有单测；示例旨意可完成建模、校验与状态迁移 |
| 03 | `feature/03-ingress-routing` | 打通消息入口 | 实现太子/妃子、FastAPI 路由与消息处理，能完成“闲聊分流”和“旨意入队前清洗” | 发送闲聊消息会路由到妃子；发送旨意会产出清洗后的标准请求对象或入队载荷 |
| 04 | `feature/04-cabinet-drafting` | 落地内阁票拟与批红接口 | 实现 `CabinetDraft`、内阁首辅 Agent、票拟/驳回/重拟接口，先允许规则驱动或 mock 审批 | 给定一条旨意可生成结构化票拟；批红通过/驳回都能触发正确状态变更 |
| 05 | `feature/05-workflow-orchestration` | 建立 LangGraph 主流程 | 把“接旨 -> 票拟 -> 批红 -> 执行 -> 汇报”串成可运行状态图，并能追踪状态流转 | 运行一条演示流程时可看到完整节点执行顺序、状态轨迹和最终结果 |
| 06 | `feature/06-departments-tooling` | 建立六部框架与工具治理 | 落地六部基类/空实现、工具注册表、权限挂载策略，以及首批文件/搜索/命令/测试工具 | 至少一个部门能成功调用被授权工具；未授权工具调用会被显式拒绝并记录 |
| 07 | `feature/07-task-queue-reporting` | 引入异步执行与汇报 | 接入 arq、任务管理器、奏章归档、早朝官进度播报、失败重试与取消机制 | Worker 可消费任务；失败任务可重试；进度播报和归档记录可被查询 |
| 08 | `feature/08-llm-memory-integration` | 接入模型与记忆层 | 集成 LiteLLM、角色模型配置、Redis 会话记忆、ChromaDB 长期记忆，并完成上下文注入 | 不同角色能按配置调用模型；短期会话可续接；长期记忆检索能返回相关历史片段 |
| 09 | `feature/09-chainlit-e2e` | 打通可演示交互界面 | 接入 Chainlit、步骤回调、流式输出与批红交互，形成一条端到端可演示链路 | 在界面中可完成提问、票拟展示、批红交互、执行反馈和最终汇报的完整演示 |
| 10 | `feature/10-hardening-extensions` | 做收口与增强能力 | 增加沙箱隔离、审计/回归校验、观测性，并逐步引入多模态与太子历练等增强功能 | 核心回归测试通过；关键审计日志可追踪；沙箱限制与增强能力至少各有一个可运行示例 |

### 执行建议

1. 一个分支只完成一个阶段，不跨两个阶段混做。
2. 每个阶段合并前都要能给出可验证结果，例如“服务可启动”“状态图可跑通”“UI 可演示”。

---

## 📜 License

MIT License

---

> ⚠️ **注意**：本项目仍在积极开发中，API 可能发生变化。