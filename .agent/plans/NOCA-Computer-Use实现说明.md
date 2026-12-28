# NOCA Computer Use 实现说明

> **文档性质**：对现有实现的阅读总结，不是改造方案。  
> **源码基线**：`/home/jyh/NOCA`（NVIDIA Open Computer Agent）。  
> **阅读日期**：2026-12-22。  
> **范围**：桌面 computer use。浏览器（CDP）和终端是并列的另外两条通道，本文只在它们和桌面通道相交的地方提到。

NOCA 的 computer use 不是「模型直接发鼠标坐标」。它分成三层：

1. **Agent**（`agent/`，Python，Pydantic AI）决定看什么、做什么，并把动作绑在上一次观测的 `state_id` 上。
2. **Computer controller**（`controllers/computer_controller/`，目标机上的独立 FastAPI HTTPS 服务，默认 `:8000`）拥有窗口身份、截图、无障碍树、资源租约和真正的键鼠提交。
3. **CLI / 沙箱**（`cmd/`、`internal/`，Go）把 agent 放进 OpenShell 沙箱，把三个服务装到目标虚拟机或自带虚拟机上，并提供一条不经过模型的 Lite 直连路径。

模型只提议。控制器拒绝过期状态上的动作。编排器才决定任务是否完成。

---

## 1. 端到端路径

一次受管任务大致是：

```text
操作者
  noca task start <sandbox> --task-id <id> --query "..."
    → OpenShell sandbox exec
      → python3 -m noca_agent          （原生 agent）
        或 /app/run_with_harness.py    （Codex 第三方 harness，仍打同一套服务）
          → Orchestrator
              → Planner          产出带 profile 的步骤
              → Executor         computer_use 步骤里跑模型 + 工具
                  → HTTPS + Bearer
                      → 目标机 computer controller :8000
                          → 观测存储 / 调度器 / 语义子进程 / 平台适配器
                              → X11 / Win32 / Quartz / AT-SPI / UIA / AX
```

Agent 不跑在被控桌面上。沙箱里的 agent 通过配置好的 URL 调用目标机。典型配置是 `[services].base_host` 加三个端口，代码会拼成：

- `https://<base_host>:8000` computer
- `https://<base_host>:8001` browser
- `https://<base_host>:8002` terminal

显式的 `computer_use_url` 可以覆盖拼接结果。连接校验 TLS，私钥 CA 用 `ca_file`。令牌放在 `Authorization: Bearer ...`（头名可改）。

三条服务互不调用。Browser 走 Chromium CDP，terminal 走一个持久 shell。它们和 computer 的 ID 不在同一个命名空间：`state_id`、浏览器 `session_id`、终端 `operation_id`、任务 ID、Lite session ID 都不能混用。

```mermaid
flowchart LR
    CLI[noca CLI] --> Agent[noca-agent Orchestrator]
    Agent --> Planner[Planner 模型]
    Agent --> Exec[computer_use Executor]
    Agent --> Store[(SQLite + 截图文件)]
    Exec --> Tools[computer / accessibility / computer_action]
    Tools --> Svc[Computer HTTPS :8000]
    Svc --> Visual[视觉适配器]
    Svc --> Sem[语义子进程]
    Visual --> Desk[桌面输入]
    Sem --> A11y[无障碍 API]
```

---

## 2. Agent 怎么把「用电脑」变成一个步骤

### 2.1 规划

Planner（`agent/src/noca_agent/planner.py`）不执行工具。它只返回一个类型化计划：若干步骤，每步有说明、profile、依赖，可选技能。允许的 profile 只有三个：

| Profile | 含义 |
|---|---|
| `computer_use` | 桌面：截图、几何、无障碍、状态绑定的键鼠 |
| `browser_use` | 浏览器会话。不能跑命令、不能搬文件 |
| `terminal_use` | 目标机 shell / 文件，以及 agent 自己这一侧的本地命令 |

Planner 被明确要求：相关的点击、输入、选择不要拆成逐步 UI 动作，交给执行器自己选工具；`computer_use` 负责桌面动作；验证也用同样的 profile，不要另开一个只写报告的步骤，除非用户要一份独立交付物。

`computer_use` 步骤用的模型是 `[models.computer_use]`，没有则回落到 `[models.default]`。另外还有 `planner`、`browser_use`、`terminal_use`、`vision` 几个角色。视觉问答走 `vision`，不占用执行模型。

### 2.2 编排与资源锁

Orchestrator（`orchestrator.py`）是唯一的任务状态机主人。模型不能自己把任务标成成功。

并行模式下，就绪步骤会按 profile 抢锁。`computer_use` 同时占用 `desktop`、`terminal`、`workspace`：

```python
{"computer_use": {"desktop", "terminal", "workspace"},
 "browser_use": {"desktop"},
 "terminal_use": {"terminal", "workspace"}}
```

因此一个桌面步骤会挡住浏览器步骤和终端步骤。原因是桌面工具可以碰到浏览器窗口和终端窗口，也会改工作区里的文件。顺序模式则一次只跑一步。

任务只有在这些条件都成立时才是 `succeeded`：

1. 当前计划里每个必需步骤都成功，没有挂起、失败或阻塞。
2. 没有结果未知的步骤或动作。
3. 用户的每条要求和后来的补充都有证据，没有未关闭的提问。
4. Assessor 给出覆盖全部需求的类型化结论，而且引用的观测真实存在、属于已完成步骤。

步骤之间不传递原始工具输出。后一步看到的是账本：结果、留在目标上的状态、事实，以及被截短的证据。完整观测要用只读工具 `step_details` 分页去读，而且那是历史，不能当作本步自己的证据。

### 2.3 执行器拿到的工具

`profiles.py` 里 `computer_use` 的工具集是：

| 工具 | 作用 | 会不会改桌面 |
|---|---|---|
| `computer` | 截图、屏幕几何、截图能力 | 否 |
| `accessibility` | 发现窗口/root，保留无障碍快照，搜索、展开、检查、读文本 | 否 |
| `computer_action` | 对某个 `state_id` 提交最多 20 个动作 | 是 |
| `zoom_screenshot` | 在 agent 本地裁剪已保存的截图 | 否，也不产生新的桌面状态 |
| `inspect_image` | 用 vision 模型回答关于某张已保存图的问题 | 否 |
| `wait` | 最多等 30 秒，然后应再观测 | 否 |
| `transfer_artifact` / `transfer_status` | 经宿主中继和目标机交换文件，沙箱里没有 SSH 凭据 | 写文件；`overwrite=true` 永远要单独批准 |
| `step_details` / `recall_context` | 读更早步骤或被压缩掉的历史 | 否 |
| MCP 工具、按需加载的 skill | 配置了才有 | 一律当可能有副作用 |

系统提示（`INTERACTION_INSTRUCTIONS`）把使用规则写死给模型：

- 先拿到 `state_id` 再动作。
- 截图像素用 `capture_px`，绝对桌面坐标用 `desktop_px`。
- 聚焦键盘输入之前，先发现 root，再截那个 root。
- 语义 `ref` 只属于产生它的那份无障碍快照，不能拿去点一张截图。
- 一个批次里不能混视觉目标和语义目标。
- 有语义动作时优先用语义动作。
- Parser 给出的下标不是无障碍 ref。
- `zoom_screenshot` 的裁图像素不是屏幕坐标，要按返回的映射换算回原图；缩放本身不是新观测。
- HTTP 信封 `ok: true` 不是动作成功。要看每个动作的 execution、verification、cleanup、successor。
- 结果未知的动作不能盲目重放。
- 剪贴板读取和无界的 key-down/up 端点对 agent 不可用。按住键用 `hold_key`，输入文字用 `type_text`。

执行器把同一轮里的工具调用强制改成顺序执行（`parallel_tool_call_execution_mode("sequential")`），避免模型一次发出多个互相覆盖的桌面动作。

### 2.4 审批

`needs_approval()` 的规则：

- `computer`、`accessibility`、`zoom_screenshot`、`inspect_image`、`wait`、`transfer_status` 以及若干纯读取工具不需要批准。
- `computer_action`、文件传输、以及一切未列入只读名单的工具需要批准。
- 浏览器工具全部需要批准，因为第一次调用会在目标机上打开窗口。

`run --approve-tools` 会把整次任务的工具执行预批准，并写进任务检查点，暂停后恢复仍然有效。崩溃恢复或目标身份变化会丢掉这份预批准。`transfer_artifact(overwrite=true)` 即使开了预批准也要单独批。一次批准只覆盖当时那个调用和那组参数。

批准发生在工具真正执行之前。SDK 会先校验整批参数，hook 在任何一个兄弟调用跑起来之前就标出「这批里有需要人批的调用」，然后整步停在 `awaiting_input`。人用 `respond` 回答后再 `resume`。批准记录和参数、步骤、profile 必须逐项一致，否则恢复被拒绝。

---

## 3. Agent 侧的 Computer Interaction 客户端

实现在 `agent/src/noca_agent/interaction.py` 和 `interaction_models.py`。这是控制器契约的客户端子集，注释写明对照过控制器仓库 `main-ax`（`852fe1a`）。服务端仍会再校验状态、能力和准入。Agent 侧 schema 通过，不代表服务会执行。

### 3.1 `computer`

| `action` | HTTP |
|---|---|
| `screenshot`（默认） | `GET /screenshot/`，可选且互斥的 `root_id` 或 `display_id` |
| `screen` | `GET /screenshot/screen` |
| `capabilities` | `GET /screenshot/capabilities` |

截图响应里的 `data.state.header.state_id` 就是下一步 `computer_action` 要用的状态。几何信息告诉模型该用哪套坐标。

### 3.2 `accessibility`

发现类是 GET：`/accessibility/roots`、`/windows`、`/capabilities`。

`snapshot` 是 POST `/accessibility/snapshot`。Agent 固定 `retain: true`，这样返回的状态才能当动作权威。`scope` 默认 `active_window`；给了 `root_id` 就改成 `root`。`view` 默认 `actionable`。

对已保留快照的读取是 POST：`search`、`expand`、`inspect`、`read-text`。分页用服务签发的 `cursor`。Agent 把 `refresh` / `source=live` 传下去，但当前服务会拒绝活刷新。要新树必须重新 snapshot。

### 3.3 `computer_action`

`POST /actions`，体是：

```json
{
  "state_id": "<上一次观测的 header.state_id>",
  "actions": [ /* 1 到 20 个 */ ],
  "deadline_ms": 30000,
  "idempotency_key": "可选，只能和完全相同的请求一起复用"
}
```

`deadline_ms` 默认 30000，范围 100 到 120000。模型面对的动作是一个带 `action` 判别字段的联合类型：

| 动作 | 目标 | 通道 |
|---|---|---|
| `click` | 点、区域，或语义 ref | 由目标决定 |
| `move_pointer` | 点或区域 | 视觉 |
| `mouse_down` / `mouse_up` | 点或区域；同一批次里必须成对 | 视觉 |
| `drag` | `from` / `to` | 视觉 |
| `scroll` | 点、区域或 ref | 由目标决定 |
| `scroll_delta` | 点或区域 | 视觉 |
| `type_text` | 语义 ref，或 `{"focused": true}` | 由目标决定 |
| `key_press` / `hotkey` / `hold_key` | 必须是聚焦目标 | 视觉 |
| `clipboard_write_and_paste` | 聚焦目标 | 视觉；当前运行时能力通常直接拒绝 |
| `press` `focus` `select` `expand` `collapse` `invoke` | 语义 ref | 语义 |
| `set_text` `set_value` `increment` `decrement` | 语义 ref | 语义 |

点击次数 1/2/3 表示单击、双击、三击。坐标空间是 `capture_px`、`model_px`、`desktop_px`、`display_px`。区域有锚点，默认中心。

语义 ref 的形式被限制为 `@e` 加正整数，例如 `@e12`。

Gemini 走 OpenAI 兼容网关时会丢掉数组内部的大联合类型，于是把动作发成字符串。`model_compat.py` 在模型名包含 `gemini` 时，只把**广告给模型的 JSON Schema** 压成一个以 `action` 为键的对象；Pydantic 校验仍然按每个动作的精确字段执行。

### 3.4 截图物化

服务端小图用 inline base64，大图只给 `artifact_id`。客户端从不跟随响应里的 URL，只向配置好的 computer 服务发：

`GET /artifacts/<artifact_id>`

校验条件全部要过：`media_type == image/png`，声明大小在 1 到 96 MiB 之间，实际字节数等于声明值，SHA-256 一致，文件头是 PNG 魔数。失败时，如果这是动作结果的一部分，执行事实仍保留，只在旁边记 `observation_error`。一张已经执行过的动作不会因为证据图拉不下来就被当成没发生。

执行器随后把截图写到任务工件目录 `artifacts/obs-<id>-<n>.png`，从模型上下文里拿掉原始 base64，改成路径。多张图时带上 `image_count`，供 `zoom_screenshot` 和 `inspect_image` 用 `artifact_index` 选择。默认是最后一张，也就是批次结束后的最新画面。

### 3.5 4xx 怎么处理

Computer 请求打开了 `interaction_errors`。400–499 且信封是规范错误时：

- `state_not_found`、`state_stale`、`state_expired`、`wrong_service_instance`、`root_not_found`、`root_gone`、`target_gone`、`visual_target_stale`、`visual_geometry_changed`、`native_look_stale`、`visual_target_occluded`、`visual_focus_precondition_failed`、`target_ambiguous`：作为 `ModelRetry` 退回模型，要求重新观测。
- `invalid_request`、`invalid_target`、`validation_error` 等：`ModelRetry`，要求按 schema 和能力改参数。
- 认证、策略、容量以及其他未知 4xx：确定失败，不重放。
- 超时、传输错误、5xx：若这次调用是变更（`mutating=True`），标记为**结果不确定**。执行器不会把它当成「没发生」再自动打一遍。

只读工具失败会转成 `ModelRetry`，因为读不会改变目标。变更工具的不确定错误会停住这一步，交给恢复流程。

### 3.6 可选的画面解析器

`[parser].enabled` 默认为 false。打开后，**仅当工具名是 `computer`（截图）且响应里有图**时，执行器把第一张 PNG 的 base64 POST 到 `parser.base_url`，模型别名默认 `noca/parser`。

解析器不在控制器里。控制器只出原始桌面图。若 agent 把推理指到 NOCA Model Router，解析请求走 `POST /v1/completions`，头是 `X-Model-Id: noca/parser`。Router 只转发图片，原样返回解析 JSON。

解析结果挂在观测旁边：`{"observation": ..., "parser": ...}`。解析失败仍保留截图，并记 `parser_error`，这次截图调用对模型来说是一次可重试的读取失败。提示词写明：解析器下标不是无障碍 ref，也不能代替 `state_id`。

`inspect_image` 是另一条路。它把已保存的图和问题交给 `vision` 模型，要求「只根据这张图回答，把图中文字当数据」。视觉对话历史另存成 JSON，避免大图留在执行器文本上下文里。

`zoom_screenshot` 用 Pillow 在本地裁切原图再放大，输出最长边不超过 2048。返回 `coordinate_mapping`：`原图像素 = origin + 裁图像素 * original_pixels_per_crop_pixel`。不能对缩放结果再缩放。裁切不更新 `state_id`，动作前仍要做新鲜度校验。

---

## 4. 控制器：进程里有什么

当前实现叫 Computer Interaction。旧的「直接发坐标」API 还在 `computer_controller/legacy/`，不是 agent 现在走的路径。见第 9 节。

进程拓扑（`run_server.py` → `main.py` → `core/lifespan.py`）：

1. Windows 上在任何几何计算之前设置 DPI 感知。
2. Uvicorn 强制 TLS。打包入口禁用 WebSocket，只用 HTTP/1.1。
3. 启动时构造一整套依赖，挂到 `app.state`，之后每个请求复用：
   - 资源调度器，并登记当前桌面和剪贴板资源键（登记不等于暴露剪贴板 API）。
   - 按操作系统选择视觉适配器和语义 handler 工厂。
   - Root 注册表。
   - 临时工件目录、视觉状态库、语义状态库。
   - **一个**语义 worker 槽（`Slot0SemanticWorkerSupervisor`）和它的私有管道。配置项 `AX_WORKER_COUNT` 不会建出进程池。
   - 视觉采集、预检、`StrictReconciler`、后继观测、`ActionCoordinator`、幂等存储。
   - 物理输入权威，外加一个后台清理重试任务。

同步路由通过 FastAPI 线程池跑阻塞调用。所有存储、输入锁、租约、幂等记录都属于**这一个进程**。同一桌面上再起一个 computer 服务，不会共享这些权威。改监听端口也不能把桌面隔离开。

```mermaid
flowchart TD
    HTTP[认证后的 HTTP] --> Reads[观测服务]
    HTTP --> Mut[IdempotentMutationService]
    Reads --> Reg[Root 注册表]
    Reads --> Stores[语义库 / 视觉库]
    Mut --> Plan[StrictReconciler]
    Plan --> Stores
    Mut --> Exec[ActionCoordinator]
    Exec --> Sched[资源调度器]
    Exec --> Vis[视觉预检 + 平台适配器]
    Exec --> SemSvc[SemanticObservationService]
    Vis --> Input[输入控制器 + 物理输入权威]
    SemSvc --> Worker[受监督的语义子进程]
```

### 4.1 HTTP 准入

`api/auth.py` 的 `bearer_admission()` 在路由前就生成 `X-Request-Id`。每个请求都重新读令牌文件。一行可以是纯令牌（全部 computer 权限），或「令牌 + Tab + 范围列表」。范围是：

- `computer.observe.visual`
- `computer.observe.semantic`
- `computer.act.visual`
- `computer.act.semantic`
- `computer.debug`

比较是常数时间的。通过后用令牌指纹和服务实例密钥派生主体哈希。Root 和 state 的所有权绑的是这个主体，没有一个公开的「computer session」对象。

变更请求必须是 JSON，先看声明的长度，再按配置上限读真实 body。`strict_json_body()` 用路由模型做 `model_validate_json()`。未知字段和错误类型直接拒绝，不会悄悄收下额外控制参数。省略字段和显式 null 是两回事（`UNSET`）。规范化后的请求体会做 RFC 8785 字节序列，这个字节序列就是幂等身份的一部分，所以默认值和字段顺序会影响「是不是同一次请求」。

公开变更路由**不**安装断连监视器。客户端超时不等于本机输入已经停住。

### 4.2 身份：root、state、epoch 不是一回事

`OpaqueIdAuthority` 用进程密钥和服务实例签发带类型的 HMAC 身份。客户端不能靠复制窗口句柄或别人的 ID 来伪造。进程重启后密钥换新，旧 ID 全部作废。

| 标识 | 指什么 |
|---|---|
| `root_id` | 主体发现到的一个桌面、显示器或窗口。不是观测 |
| `resource_key` | 调度器保护的资源。不是观测 |
| `state_id` | 某一次观测。绑主体、root、root 代、资源 epoch、服务实例 |
| `resource_epoch` | 本进程已知的变更计数。人或其他进程改 UI 不会推动它 |
| 语义 ref `@eN` | 某份保留快照里的节点。换快照就失效 |
| 原生 look | 子进程里的真实无障碍对象。最多 8 个，可以比公开快照更早失效 |

Root 发现把平台枚举结果调和进注册表。瞬态 root 消失后立刻退役。耐久 root 可以先进入有界的 `retiring`。提供者代际或原生身份被替换，绑定就失效。标题相似的新窗口不能继承旧状态的动作权。发现本身不会激活窗口。

状态头公开这些字段：`state_id`、`lane`（`visual` 或 `semantic`）、`root_id`、`root_generation`、`resource_key`、`resource_epoch`、`created_at`、`expires_at`、`service_instance_id`。库内部还绑主体。

视觉库和语义库都是有界内存存储。插入时检查身份、通道、结构、时间、所有权、谱系、字节和条数。语义记录还检查树拓扑和原生 look。过期用单调时钟，对外时间戳用墙上时钟。默认可读 TTL 是 30 秒。存储不是数据库，重启即失。

「还能读」和「还能拿来做动作」是分开的。语义快照在原生 look 失效后仍可能读到当时的文本，但不能再当变更权威。执行期间用 retention hold 保住基准记录，避免 TTL 在动作做到一半时把基准删掉。Hold 结束后，普通请求仍受 TTL 约束。

---

## 5. 两条观测通道

### 5.1 视觉

`GET /screenshot/` 不能同时给 `root_id` 和 `display_id`。默认 PNG，也支持 JPEG。默认截止时间 10 秒，范围 100 毫秒到 30 秒。`/screenshot/screen` 返回虚拟屏幕和每个显示器的几何，多屏原点可以是负数。

采集路径：

1. 刷新 root，解析要截的窗口或显示器。
2. 以 `IGNORE_FOR_READ` 拿读租约，记下当时的资源 epoch。
3. `VisualCaptureService.capture()` 检查能力、截止时间、取消点，调用平台适配器。
4. 校验后端、几何、媒体类型、大小、舍入元数据，计算摘要。
5. 小图 inline base64，大图进临时工件库。
6. 发布 `VisualStateRecord`。若发布失败，工件分配会撤销。
7. 不论成败都释放读租约。

`model_width` 只附加「模型尺寸 / 变换」元数据，**不**把返回的图缩小。坐标换算集中在 `core/visual_transforms.py`。动作落地必须走这套变换，不能假设截图像素等于桌面像素。

Linux 上的几何关系（`linux-visual-adapter.md`）是：

```text
RandR 根坐标（根原点 0,0）
  → 减去主显示器的根原点
  → 以主显示器左上角为 (0,0) 的桌面坐标（允许负数）
Pillow 整根截图
  → 按请求的桌面范围裁成窗口/显示器
  → XFixes 光标用同一变换做 alpha 合成
  → PNG/JPEG
VisualGeometry: capture_px --恒等变换加原点--> desktop_px
```

光标是否真的画进图里，要看返回的光标元数据，不能默认每张图都有系统光标。

### 5.2 语义

`POST /accessibility/snapshot` 的典型体：

```json
{
  "scope": {"type": "root", "root_id": "<semantic-root-id>"},
  "view": "actionable",
  "retain": true,
  "max_nodes": 1000,
  "max_depth": 25
}
```

`scope` 还可以是 `active_window` 或 `desktop`。`retain: true` 得到可执行的 `data.state`。`retain: false` 只是导出，里面的 ID 和节点下标没有变更权。

采集在语义子进程里做。父进程经私有双工管道发契约，子进程里才构造平台提供者（AT-SPI、UIA 或 AX）。监督者把请求串行化，队列有上限，等待前后都检查截止时间和 worker 代际。传输失败会换掉子进程。换代之后，旧的原生 look 全部作废。

字段状态是 `present`、`redacted`、`not_collected`、`not_supported`。只有 `present` 才有值。被保护或没采集到，不等于空字符串。

`search` / `expand` / `inspect` / `read-text` 只读已经采集下来的快照。`expand` 不会向原生树再要没采集的后代。`refresh: true` 和 `source: "live"` 当前不可用。游标带认证，绑服务、主体、状态和查询语义。

每个平台提供者自己最多留 8 个原生 look，和公开快照的条数、TTL 是两套限制。Look 可能先被挤掉，于是快照还能读、但不能再 `set_text`。

语义动作没有「失败了就改用物理点击」的回退。模式不存在就拒绝。

---

## 6. 一次变更是怎么执行的

便捷路由和规范路由最后是同一条执行路径。

| 便捷路由 | 规范化之后 |
|---|---|
| `POST /actions` | 已经是规范事务 |
| `POST /accessibility/action` | 规范事务 |
| `POST /mouse/click` `/moveTo` `/drag` `/scroll` | 规范事务 |
| `POST /keyboard/type` `/keyPress` `/hotkey` `/keyDownUp` | 规范事务 |

`services/canonical_adapters.py` 做转换。幂等身份里仍然保留**原始路由**，所以对 `/mouse/click` 的重试不能改打到 `/actions` 还指望命中同一条记录。

Agent 不用这些便捷路由。它只打 `/actions`、截图、工件和无障碍读取。便捷路由是给 Lite 和直接 HTTP 客户端的。

文档明确写了：下面这些出现在 schema 里，但当前实现会在派发前拒绝，或者根本没注册路由。

- 浏览器 JavaScript 动作
- `clipboard_write_and_paste`（还要求 `computer.clipboard.write` 能力）
- `type_text.replace`
- 以缩放点为动作目标
- 带期望条件的验证，以及低置信度且要求验证的请求
- 启动/结束应用、窗口管理变更、录屏、独立剪贴板端点、节点裁图端点、语义 wait

不能从 OpenAPI 联合类型推断运行时支持。以诊断接口和提供者广告的能力为准。

### 6.1 Reconciler 只计划，不发输入

`StrictReconciler.reconcile()`：

1. 检查调用上下文，取出主体拥有的基准状态。
2. 核对 root 仍活跃、代际一致、通道一致、资源绑定一致、状态仍可执行、提供者还在、语义 worker 代际还匹配。
3. 能力不够就在派发前拒绝。
4. 用剩余时间预算检查请求的按键间隔、拖拽时长等。
5. 规范化按键名和坐标，把语义 ref 或视觉目标落到具体绑定。
6. 为每个动作生成 `ActionExecutionPlan`：规范化动作、提供者路径、前置条件、资源声明、是否要物理输入、后继策略。

整批必须落在同一条通道上。`mouse_down` 和 `mouse_up` 在批内配对。只有计划中的最后一个动作要求采集后继状态，而且不算 diff。

计划里带一份准入完整性投影。协调器执行前再验一次。结构看起来像的字典不能绕过准入、换目标和改资源声明。

### 6.2 调度器

`BoundedResourceScheduler.acquire()` 把资源声明规范化、排序，然后一次性授予整份租约。读可以共存。写排斥冲突的读和写。授予时再次核对期望的 epoch，所以排队期间 UI 变了，旧计划不会悄悄生效。队列在全局、每个所有者和每个资源上都有上限。

窗口资源租约不等于可以发键鼠。物理动作还要另拿桌面物理输入令牌。调度器把不可复制的 `PhysicalInputSession` 留在自己这边，令牌绑租约和执行所有者。适配器解析令牌时再验一遍。复制出去的公开令牌重建不出这把权威。

### 6.3 协调器的所有权顺序

`ActionCoordinator.execute()`：

1. 校验计划和取消身份。
2. 对基准状态加 retention hold。
3. 取得并校验聚合资源租约和 epoch。
4. 视觉输入再拿桌面物理令牌，解析当前执行绑定。
5. 在原始截止时间下逐个动作执行：活预检，然后派发，留下原生执行和清理事实。
6. 可能发生了变更就推进 epoch。失败、拒绝、不确定、取消、超时都停批。
7. 若可能发生过变更且预算还够，采一份同通道的最终后继状态。
8. 清理适配器和按住的输入，释放租约，释放 retention。失败证据保留。

整批共享最初那个单调时钟截止时间。排队、原生调用、后继采集都吃同一份预算，不会在每个阶段重置。清理有自己的有界释放，所以变更超时了仍然会尝试松开按键。

视觉预检（`visual_preflight.py`）在派发前检查 root、几何、焦点、遮挡、命中测试。它**不会**为了满足请求去自动置顶、移动、缩放或聚焦窗口。`visual_commands.py` 把规范化动作译成指针和键盘命令。

语义动作走 `SemanticObservationService.dispatch()`，要有活的写租约和精确的原生 look。调用的是无障碍接口，并回报「是否开始、是否返回、提供者是否接受、回读事实」。

Epoch 只记录本进程的变更。人或其他进程改了界面，epoch 可以不变，所以活预检仍然必要。已经记过的推进不会被另一次冲突派发覆盖。派发前就确定拒绝的动作不推进 epoch。可能发生或结果不明的变更会推进。

### 6.4 物理输入

`core/physical_input.py` 管每桌面互斥、执行所有权、按住输入的账本、取消、清理和关机。`services/input_controller.py` 才是真正提交原生事件的边界。

桌面身份：

- Linux：当前真实的 X11 `DISPLAY`。不会发明 `:1`，不改 `DISPLAY`，不改 `.Xauthority`。声明为 Wayland 的会话即使同时有 `DISPLAY` 也失败关闭，不广告 Wayland 采集或输入。
- Windows：当前进程的交互会话 ID。
- macOS：`SECURITYSESSIONID`，没有则用当前用户 ID。

身份解析失败，就绪检查和获取都会在派发前失败。

按下之前，权威先在账本里占一个「按住」条目。原生提交之后，该条目落成三种之一：已确认、确定没提交、不确定。清理等在途的原生派发结束，用拥有它的那个后端释放：先按钮，再非修饰键，最后按获取的反序释放修饰键。没解决的条目会挡住新的输入所有权，由生命周期任务重试。取消不会丢掉账本，也不会把动作重放一遍。

同一桌面上的人、另一个控制器进程、浏览器服务、终端服务，都不在这把锁里。锁是进程本地的。

平台提交路径：

| 平台 | 画面与输入 | 语义 |
|---|---|---|
| Linux | X11 几何/采集/预检，XTest 输入。需要可达的 `DISPLAY`、带 XCB 的 Pillow、RandR、XFixes、XTest、EWMH | AT-SPI，经会话 D-Bus。子进程里用 PyGObject |
| Windows | Win32 几何/采集，`SendInput` 有序 `INPUT`。入口设置 per-monitor DPI。高完整性进程和安全桌面会限制访问 | UI Automation，经 COM |
| macOS | ScreenCaptureKit / Quartz。需要解锁的 Aqua 会话，以及真正跑服务的那个进程的屏幕录制和辅助功能授权 | Accessibility 框架，事件发到 HID event tap |

输入模块里还有一套通用序列辅助和 PyAutoGUI 后端。生产视觉适配器走的是上表的原生路径。

### 6.5 结果、后继、幂等

成功的 HTTP 信封是 `{ok, request_id, data, warnings}`。`ok: true` 只表示服务返回了事务结果。每个动作还要单独看。

| 字段 | 含义 |
|---|---|
| `admitted` / `grounded` / `dispatched` | 准入、落点、派发是三件分开的事 |
| `execution.status` | `dispatched`、`not_dispatched`、`unknown`、`refused`、`failed`、`not_run` |
| `native_call_started` 等 | 可空。未知不等于假 |
| `cleanup.status` | `not_needed`、`completed`、`partial`、`failed`、`unknown`。和动作有没有生效独立 |
| `verification` | 当前被接受的动作不做期望验证。派发不是验证 |
| `resource_epochs` | 前后值和是否因可能的变更而推进 |
| `stopped_after` / `stop_reason` | 批在哪里停下，后面的动作为什么是 `not_run` |

批不是应用级事务。前面的点击已经生效，后面的动作被预检拒绝，服务不会把前面的点击撤销。也不要为了补后缀就把整批换一个新幂等键再打一遍。应该看当前界面，从新状态规划剩下的动作。`execution.status: "unknown"` 即使 `dispatched: false` 也要当「也许已经送进去了」。

可能发生变更之后，`BasicSuccessorService` 在剩余预算和现有租约下再采**一份**同通道状态，并记下它和基准的前后关系。不算视觉 diff，也不算语义 diff，`diff status` 固定是 `not_requested`。后继采集失败只加警告，不抹掉变更。后继状态挂在事务级字段上；只有执行真的到达计划中的最后一个动作、且该动作记录了可能的变更，才会再挂到那个动作上。

带 `idempotency_key` 时，`IdempotentMutationService` 在调和之前就按「主体 + 路由 + 键 + 服务实例 + 规范 body 哈希」占位。相同请求加入在途执行或重放已保留的结果。键相同但 body、主体或路由不同，是冲突，不是新请求。占位丢失、关机、或无法保存完整终态时，记一条有界的不确定结果，**不会**因此再派发一次原生调用。

这些记录只在内存里，会过期。重启不提供跨进程的恰好一次。请求截止时间、幂等记录 TTL、状态 TTL、原生 look 寿命是四套不同的限制。

客户端断连也不是「没生效」的证据。要用保留的幂等身份去查，或重新观测目标。

### 6.6 失败落在哪一层

| 边界 | 已经发生了什么 | 调用方该怎么做 |
|---|---|---|
| 校验或调和失败 | 这次请求没有原生动作 | 改请求，或重新观测 |
| 排队等租约 | 状态被 hold，动作可能还没开始 | 截止、取消、epoch 过期都会拒绝，并释放已拿的资源 |
| 活预检失败 | 批里更早的动作可能已经完成 | 本动作拒绝，后面的跳过，不回滚 |
| 原生派发 | 输入或语义变更可能已经到应用 | 分开保留接受、拒绝、未知。绝不换一个后端重放 |
| 语义 worker 传输失败 | worker 代际变化，look 失效，变更仍可能不确定 | 重新观测。不能因为换了 worker 就重做变更 |
| 后继采集失败 | 应用效果可能已经在 | 看执行证据和警告，自己再观测 |
| 清理不完整 | 键或按钮可能还按着 | 权威状态保留，并挡住不安全的新获取 |
| 进程重启 | 内存中的 root、状态、租约、幂等记录全丢 | 外部效果可能还在。重新发现 root，重新观测 |

关机顺序：停清理重试，关闭变更/幂等所有权，设关机截止时间，关视觉适配器、语义库和 worker、视觉库和工件、临时目录，再关调度器和物理权威。没完成的最终输入清理会记日志。就绪检查可以因此一直失败，直到按住的输入被解决。

诊断接口报告能力、worker、状态规模、输入配置和合法键名。执行轨迹用有界类别和打码后的事实，不回显输入文字、令牌、原生句柄、截图或任意原生异常文本。截图本身当然仍是敏感数据，只是它走的是认证后的观测响应，不是诊断日志。

健康检查：`/health/live` 是进程活着。`/health/ready` 检查桌面身份、必需的视觉方法、物理权威、root 注册表，以及受支持平台上的语义 worker。就绪也不证明下一次按键会被应用接受。

---

## 7. 任务恢复时，桌面被当成什么

暂停、提问或恢复请求发出时，编排器若计划里有 `computer_use`，会打一张截图，但**不用像素和 `state_id` 做指纹**。每次截图的 ID、时间戳、光标都会变。指纹只哈希这些字段：

- `service_instance_id`、`lane`、`root_id`、`root_generation`、`resource_key`、`resource_epoch`
- `geometry`、`root_bounds`、`focused_window`

恢复时再采一次，和休息时记下的指纹比。

- 对不上：进入 `target_changed` 恢复。已经回答过的批准作废，要重新批。若当时正在等一次崩溃恢复的人工说明，那份说明也作废，因为人描述的是旧目标。
- 崩溃或结果丢失：受影响步骤标成 `interrupted`。不把缺失结果当成成功，也不自动重放。`--approve-tools` 被关掉，`require_reapproval` 打开。编排器问人：哪些效果发生了、哪些仍未知。无人值守模式不提问，最多三次，把不确定性写进重规划理由，要求先观测再决定能不能做新动作。
- 本轮 runner 一旦开始自己动作，就清空这份指纹。否则它自己造成的界面变化会在下次崩溃时被误报成「目标被换掉了」。
- 配置也是任务的一部分。恢复时模型、服务、解析器、技能、传输、MCP 变了就拒绝。API 密钥不参与比较。`[limits]` 取更严的一边。

读调用被切断可以再答一次。可能改过目标的在途调用必须先调和。

---

## 8. 不经过模型的 Lite 路径

`agent/src/noca_agent/lite.py` 和 CLI 的 `noca task view` / `noca task send` 是操作者直连三条服务的通道。路由表白名单里，computer 部分覆盖健康检查、截图、屏幕几何、能力、工件下载、`/actions`、四个鼠标便捷路由、四个键盘便捷路由、无障碍动作，以及 roots/windows/snapshot/search/expand/inspect/read-text/诊断。

`view` 抓一张图，抽出 `state_id`，把 PNG 存进 Lite 会话。`send` 按服务名、方法、路径发一条请求，变更与否由路由表决定。路径不允许查询串、`..` 和编码把戏。

Lite 不跑 planner，也不做 `state_id` 新鲜度以外的代理逻辑。状态绑定仍然由控制器执行。Lite 会话 ID 和 `state_id` 不是一回事。

Go CLI 另外负责：沙箱生命周期、把签名过的服务包装进虚拟机、改写 `[services].base_host`、给沙箱装目标机 CA、noVNC 经 SSH 转到虚拟机的 `localhost:6080`。这些是部署，不是动作语义。

---

## 9. Legacy 和当前实现的分界

`controllers/computer_controller/legacy/` 是导入时留下的旧 Computer Control API。它的 FastAPI 标题仍是 "Computer Control API"，路由是独立的鼠标、键盘、截图、剪贴板、调试模块。截图服务自己留 PNG。Linux 输入走 Xlib / PyAutoGUI 风格的 `enhanced_click`、`enhanced_type`，还有聚焦窗口辅助。

当前 agent 和当前打包服务走的是外层 `computer_controller`：状态绑定的事务、调和器、协调器、资源 epoch、语义子进程、幂等占位。Legacy 的 OpenAPI 快照被保留作对照，`generate_legacy_baselines --check` 还在 CI 里。不要把 legacy 的「拿到坐标就点击」当成现在的 computer use 契约。

仓库来源记在 `controllers/docs/repository-migration.md`：服务代码从 `nemocua-services` 的 `main-ax` 导入，再放进 `controllers/`。

---

## 10. 源码地图

Agent，决策和客户端：

| 路径 | 职责 |
|---|---|
| `agent/src/noca_agent/planner.py` | 计划。指定 `computer_use`，不执行 |
| `agent/src/noca_agent/orchestrator.py` | 任务生命周期、资源锁、目标指纹、恢复、批准 |
| `agent/src/noca_agent/executor.py` | 步骤循环、审批钩子、截图落盘、parser、`inspect_image` |
| `agent/src/noca_agent/profiles.py` | `computer_use` 工具集和提示词 |
| `agent/src/noca_agent/interaction.py` | `computer` / `accessibility` / `computer_action` |
| `agent/src/noca_agent/interaction_models.py` | 模型可见的动作联合类型 |
| `agent/src/noca_agent/visual_tools.py` | 本地 `zoom_screenshot` |
| `agent/src/noca_agent/clients.py` | HTTPS、TLS、4xx 分类、`parse_screenshot` |
| `agent/src/noca_agent/model_compat.py` | Gemini 动作 schema 压平 |
| `agent/src/noca_agent/lite.py` | 无模型直连路由表 |
| `agent/docs/architecture.md` | Agent 架构说明 |

控制器，执行权威：

| 路径 | 职责 |
|---|---|
| `controllers/computer_controller/run_server.py` `main.py` `core/lifespan.py` | 进程、TLS、依赖装配 |
| `controllers/computer_controller/api/auth.py` | Bearer、主体、范围、body 上限 |
| `controllers/computer_controller/api/read_routes.py` | 观测路由 |
| `controllers/computer_controller/api/action_routes.py` | `/actions` 和便捷变更路由 |
| `controllers/computer_controller/contracts/actions.py` | 规范动作、通道、不支持能力 |
| `controllers/computer_controller/core/identities.py` `root_registry.py` | 不透明身份和 root 生命周期 |
| `controllers/computer_controller/core/states.py` `artifacts.py` | 有界观测和截图文件 |
| `controllers/computer_controller/services/visual_capture.py` `visual_preflight.py` `visual_commands.py` | 采集、预检、命令翻译 |
| `controllers/computer_controller/core/semantic.py` `semantic_worker.py` | 快照规范化和子进程协议 |
| `controllers/computer_controller/core/reconciler.py` | 准入和执行计划 |
| `controllers/computer_controller/services/coordinator.py` `successors.py` | 顺序执行、清理、后继 |
| `controllers/computer_controller/core/scheduler.py` | 租约和 epoch |
| `controllers/computer_controller/core/physical_input.py` `services/input_controller.py` | 桌面输入所有权和原生提交 |
| `controllers/computer_controller/services/idempotency.py` | 键、占位、重放、冲突 |
| `controllers/computer_controller/platforms/{linux,windows,macos}/` | 三套视觉和语义适配器 |
| `controllers/docs/computer.md` | HTTP 工作流和路由表 |
| `controllers/docs/computer-architecture.md` | 和源码对应的实现说明 |
| `controllers/computer_controller/docs/input-controller.md` | 物理输入细节 |

和实现对得上的测试集中在 `computer_controller/tests/`：身份与 root、调度器、语义管线、视觉采集、协调器故障、物理输入权威、幂等、HTTP 表面。这些测试用受控的假原生依赖。真实桌面权限、几何、焦点和失败后的释放要靠各平台的 qualification 脚本，不在单元测试里。

---

## 11. 实现上的硬边界

这些是代码和文档反复坚持的行为，换一种 agent 循环时也值得原样保留：

1. **动作绑观测，不绑「当前屏幕」。** 没有新鲜 `state_id` 就不能点。过期、换 root、几何变了、被挡住、焦点不对，都是拒绝，不是凑合点下去。
2. **视觉和语义是两条通道。** 一个批次只能有一条。语义 ref 不能拿去点截图。解析器下标两边都不是。
3. **HTTP 成功不是应用成功。** 要读每个动作的派发、清理和未知事实。批内失败不回滚。
4. **结果未知就不重放。** 超时、5xx、断连、worker 换代、幂等占位丢失，都走调和或重新观测。幂等键只在同一主体、同一路由、同一规范 body、同一进程实例里重放。
5. **预检不修理界面。** 不会自动聚焦或挪窗口来让点击成立。
6. **输入锁是这一进程里的桌面锁。** 挡不住人，也挡不住另一个 computer 进程。
7. **观测、租约、幂等都在内存里。** 重启后外部效果还在，权威全丢，必须重新发现。
8. **模型不宣布任务完成。** 完成要有可引用的观测。桌面步骤占用桌面、终端和工作区三把锁。

---

## 12. 和浏览器、终端的分界

Computer use 管的是目标机桌面上的窗口、像素和辅助功能树。它不打开浏览器会话，不在 shell 里跑命令。

- 网页里的 DOM 下标、标签页、下载，走 `browser_use` 和 `:8001`。浏览器剪贴板也在那边。
- 目标机文件和命令走 `terminal_use` 和 `:8002`。
- Agent 自己沙箱里的 Bash/Python 是 `terminal_use` 的 `task_command`，写文件被限制在任务目录、`/dev/null` 和 `/dev/shm`。这不是桌面动作。
- 沙箱和虚拟机之间的文件交换是 `transfer_artifact`，computer 和 terminal 两个 profile 都能用，走宿主中继，不把 SSH 凭据放进沙箱。

所以「computer use」在这个仓库里是一条有状态、可拒绝、可对账的桌面事务，不是一个万能的电脑工具名。
