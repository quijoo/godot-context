# gdcontext：面向 Agent 的块级文件阅读工具

> 设计规范 v0.5

## 1. 目标与定位

gdcontext 是一个面向 Agent 的通用 CLI 文件阅读工具。它以具有阅读价值的**扁平结构块**为基本单位，使 Agent 能够按需获取完整的语义上下文，而不必全文读取或机械地按固定行数探索。

工具只负责**结构枚举、结构定位和原始内容读取**，不负责文件发现、文本搜索、符号解析、引用分析、代码编辑或 AI 摘要。

第一版支持 GDScript（`.gd`）、Godot 场景（`.tscn`）和资源（`.tres`），同时保留对普通文本文件的范围读取能力。

## 2. 核心命令

| 命令 | 输入 | 输出 | 职责 |
|---|---|---|---|
| `gdcontext outline` | 文件列表 | 文本 / JSONL (`Block`) | 枚举文件结构 |
| `gdcontext locate` | Range[] / `rg --json` | 文本 / JSONL (`LocatedBlock`) | 将文件位置映射为所属块 |
| `gdcontext read` | Range[] / JSONL / 文件列表 | 原始文本 span（不提供 `--json`） | 批量读取原始文件内容 |

### 2.1 gdcontext outline

枚举一个或多个文件中具有阅读价值的结构块，输出名称、类型、签名以及原始物理行号范围，不输出完整块正文。

```bash
gdcontext outline enemy.gd enemy.tscn
fd -e gd -e tscn -0 | gdcontext outline
```

非 JSON 默认输出示例：

```text
=== enemy.gd ===
  1-3     class_name Enemy extends CharacterBody2D
  5-8     @export var health: int
  10-25   func _ready()
  27-56   func attack(target: Node) -> bool
  58-85   func receive_hit(data: HitData)
  87-115  class AttackState

=== enemy.tscn ===
  1-2     [gd_scene] format=3
  4       [ext_resource] 1_abc (Script) -> res://enemy.gd
  5       [ext_resource] 2_xyz (PackedScene) -> res://weapon.tscn
  7-15    [sub_resource] RectangleShape2D (id="Rect_1")
  17-25   Enemy (CharacterBody2D) script=res://enemy.gd
  27-33   ├── Collision (CollisionShape2D)
  35-40   └── Pivot (Node2D)
  42-49       └── Weapon (instance=res://weapon.tscn)
  51-53           └── Mesh (override)
  55      [connection] Hitbox.body_entered -> ._on_hitbox_body_entered
  57      [editable] Pivot/Weapon
```

- 只消费显式文件路径，不实现文件发现、目录遍历、Glob 匹配、类型过滤或忽略规则。
- 所有命令的非 JSON 文本输出统一采用 `=== <header> ===` 头部；`.tscn` 物理行号保持左列对齐，节点逻辑层级在签名列以树形符号（`├── ` / `└── ` / `│   `）展示，与资源区段明确区分；`--json` 输出一律为扁平 `Block` JSONL。

### 2.2 gdcontext locate

将外部工具提供的文件位置或行号范围映射到具有阅读意义的结构块。默认接受 `file:line`、`file:line:col`、`file:start-end` 文本位置、JSONL 记录以及 ripgrep `--json` 流（均自动识别；无位置参数时自动读取管道 stdin）。

```bash
gdcontext locate combat.gd:45 projectile.gd:81 enemy.tscn:45
rg --json 'receive_hit' | gdcontext locate
```

非 JSON 默认输出示例：

```text
=== combat.gd ===
  36-52   func resolve_hit()  [matches: 40, 45, 48]

=== projectile.gd ===
  72-95   func on_collision()  [matches: 81]

=== enemy.tscn ===
          Enemy
          └── Pivot
  42-49       └── Weapon (instance=res://weapon.tscn)  [matches: 45]
```

定位与输出规则：

- 所有块在物理行号上扁平且互不重叠，单个位置唯一映射为所属块；若未落入任何结构块，则退化为原始行范围（`kind: "text"`）。
- 若输入范围跨越多个块，按文件顺序返回覆盖的所有相关块；未被结构覆盖的部分保留为普通行范围。
- 多个匹配落入同一块时，只输出一次该块，并按升序去重保留全部匹配行号（多行匹配记为 `start-end`）。
- 默认文本输出保持极简，仅保留行尾 `[matches: ...]`，不输出命中行正文预览，也不输出代码嵌套面包屑。
- `.tscn` 在非 JSON 输出下以稀疏树形展示命中节点的场景路径；**未命中的祖先节点只输出节点名，不输出行号、签名与 `[matches: ...]`**。
- `--json` 输出无论输入文件格式如何，均严格输出统一扁平的 `LocatedBlock` JSONL，不包含未命中祖先。
- 无法识别所属块、格式不支持或解析失败时，退化为原始输入范围，不丢失位置。
- 不执行搜索，不判断匹配是否构成真实符号引用，不读取块的完整正文。

### 2.3 gdcontext read

面向**多范围批量读取**与 **JSONL 管道消费**，作为阅读链路终点，仅输出文本（不提供 `--json`），不需要解析器。

```bash
gdcontext read enemy.gd:58-85 enemy.tscn:20-32
gdcontext read --max-bytes 16384 --max-total 32768 enemy.gd:1-200
```

- **Span 级原文输出**：不在正文每行前附加行号，仅在输出头部标注 `<file>:<range> (<N> lines)`，正文保持原始代码、空行与缩进，不改写、不总结、不截断。
- **字节预算折叠**：支持可选参数 `--max-bytes <N>`（单块字节上限）与 `--max-total <N>`（累计 stdout 字节硬上限）。超出预算时折叠为单行 `[folded]` 标记，方便 Agent 在后续轮次按需分段读取。

输出示例：

```text
=== combat.gd:36-41 (6 lines) ===
func resolve_hit(data: HitData) -> void:
	if invincible:
		return

	health -= data.damage
	receive_hit(data)

[folded] enemy.tscn:120-850 (731 lines, 24500 bytes, max_bytes=16384)
```

## 3. 统一数据协议

所有行号从 1 开始，范围包含首尾行。单行位置在 JSON 中表示为 `start_line == end_line`，在文本模式中简写为 `<line>`（多行写作 `<start>-<end>`）。文件路径相对于命令工作目录解释。

核心数据结构（逻辑模型）：

```text
Range        { file, start_line, end_line }
Block        { range, kind, name?, signature }
Match        { start_line, end_line }
LocatedBlock { block, matches[] }
```

- 协议层不携带 `depth`、`parent` 或文件版本哈希，所有块均为扁平、自包含的物理范围记录。
- `outline --json` 与 `locate --json` 采用 JSON Lines（JSONL），每行一个独立记录，与具体文件格式无关。
- `gdcontext read` 从管道 stdin 自动接受标准 `Range` 记录，并能自动从 `Block` 或 `LocatedBlock` 记录提取对应 `range`，也兼容纯文本范围列表。

JSONL 示例：

```jsonl
{"range":{"file":"combat.gd","start_line":36,"end_line":52},"kind":"function","name":"resolve_hit","signature":"func resolve_hit()"}
{"block":{"range":{"file":"enemy.tscn","start_line":42,"end_line":49},"kind":"node","name":"Weapon","signature":"Weapon (instance=res://weapon.tscn)"},"matches":[{"start_line":45,"end_line":45}]}
```

## 4. 与外部工具组合

| 工具 | 职责 |
|---|---|
| fd | 发现文件 |
| ripgrep | 搜索文本并产生匹配位置 |
| gdcontext | 枚举结构、定位所属块、批量读取内容 |

典型工作流：

```bash
# 文件发现 → 结构枚举
fd -e gd -e tscn -0 | gdcontext outline

# 文本搜索 → 结构定位 → 受控批量读取
rg --json 'receive_hit' |
  gdcontext locate --json |
  gdcontext read --max-bytes 16384 --max-total 32768

# 手动批量读取
gdcontext read combat.gd:36-52 projectile.gd:72-95
```

解析 `rg --json` 时正确处理多行匹配（基于字节偏移映射为精确 `start_line..end_line`）以及非 UTF-8 路径（显式报错而非静默转换）。

## 5. 文件解析器与签名规范

```text
CLI
 ├── outline ─┐
 ├── locate  ─┴─ Block Parser
 │               ├── GDScript (.gd)
 │               ├── TSCN / TRES (.tscn, .tres)
 │               └── Text fallback
 └── read ─────── Raw File Reader
```

| 格式 | 封闭 `kind` 集合 | 单文件签名规范 |
|---|---|---|
| GDScript | `class_decl`, `signal`, `const`, `enum`, `var`, `function`, `inner_class` | 单行规范签名；连续文件头（`@tool`/`class_name`/`extends`）合并为 `class_decl`；紧邻上方的 `##` 文档注释与 `@...` 注解归入对应块；内部类为独立整体块 |
| TSCN | `gd_scene`, `ext_resource`, `sub_resource`, `node`, `connection`, `editable` | 单文件内局部映射 `[ext_resource]` 的 `id -> path`；`[node]` 展示类型 / `instance=<path>` / `override` 及 `script=<path>`；`[connection]` 展示信号布线 |
| TRES | `gd_resource`, `ext_resource`, `sub_resource`, `resource` | 同 TSCN，展示资源类型、`script_class`、局部映射路径与关键标识 |
| Text fallback | `text` | `outline` 输出全文件块 `text (<N> lines)`；`locate` 退化为 `text` |

解析边界约定：

- GDScript 不构造包裹全文件的顶层类块，内部类直接作为一个整体块。
- 所有签名增强严格限定在**单文件已有文本**内完成，不做跨文件解析或类型推断。
- 场景树逻辑层级仅用于 `.tscn` 的非 JSON 文本呈现，绝不将不连续子树伪装为单个 `Range`。

## 6. 通用执行约定

- **批量输入：** 所有命令接受多目标；无位置参数且处于管道时自动读取 stdin，并自动识别 NUL 与换行分隔。
- **并行执行：** 按文件并行处理；同一次调用中重复使用已解析的文件结构，输出顺序保持确定。
- **去重与保序：** `locate` 合并相同所属块的匹配并保留全部命中行号；`read` 严格按请求顺序逐条读取，不隐式扩展或合并范围。
- **字节预算折叠：** `read` 超出 `--max-bytes` 或 `--max-total` 时输出 `[folded]` 标记，属于正常行为（退出码仍为 `0`）。
- **终端高亮与 Agent 静默：** 自动根据终端环境着色（仅在 TTY 或设置 `CLICOLOR_FORCE` 且未设置 `NO_COLOR`、`TERM != dumb` 时启用）；在 Agent/管道调用及 `--json` 模式下绝不输出 ANSI 转义码；在交互式终端中按类别高亮文件头（青色）、行号（黄色）、匹配位置（绿色）、`[folded]` 标记（洋红）与树形符号（暗灰），原文正文不着色。
- **完整性：** 所有文本行均可直接读取，包括注释、空行及语法错误行。
- **容错与退出码：** 批量任务中的单个文件失败不阻断其他任务；诊断输出到 `stderr`（`gdcontext: <file>[:<range>]: <msg>`）。退出码：`0` 成功、`1` 部分或全部目标失败、`2` 参数或输入协议错误。
- **无状态优先：** 零外部后台服务、零持久索引、零 LSP；解析缓存限于单次进程。

## 7. 设计原则

**生产输入由外部工具负责，gdcontext 只消费输入并完成结构化阅读。**

文件是代码的物理存储单位，扁平块是 Agent 的阅读单位，`Range` 是工具之间的公共协议。
