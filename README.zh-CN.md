<div align="center">

<img src="./assets/Logo.svg" width="112" height="112" alt="gdcontext logo" />

# gdcontext

**无状态的 Godot 块级上下文读取 CLI 与 Agent Skill。**

[![Version](https://img.shields.io/badge/version-0.6.0-478CBF?style=flat-square)](Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-2024-DEA584?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Godot](https://img.shields.io/badge/Godot-.gd%20%7C%20.tscn%20%7C%20.tres-478CBF?style=flat-square&logo=godotengine&logoColor=white)](https://godotengine.org/)
[![Dependencies](https://img.shields.io/badge/deps-0-2EA043?style=flat-square)](Cargo.toml)
[![License](https://img.shields.io/badge/license-MITNC--1.0-orange?style=flat-square)](LICENSE)

[English](README.md) | 简体中文

</div>

将 `.gd`、`.tscn`、`.tres` 及纯文本解析为**扁平语义块**，支持 `res://` 路径解析、`rg --json` / `jq` 管道组合与字节预算折叠。

**场景树与脚本语义大纲（`outline`）**

![gdcontext outline 示例](./assets/demo_outline.png)

**搜索 → 定位 → 过滤 → 按字节上限折叠读取（`rg --json` + `locate` + `read`）**

![gdcontext 搜索与折叠读取示例](./assets/demo_search.png)

## 安装

将预编译二进制文件与 Agent Skill 安装到 `<project>/.agents/skills/gdcontext` 目录：

```bash
# Linux / macOS
curl -fsSL https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.sh \
  | bash -s -- /path/to/godot-project
```

```powershell
# Windows (PowerShell)
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/quijoo/godot-context/main/scripts/install-skill.ps1))) C:\path\to\godot-project
```

> 可选参数：`--version <tag>`、`--agent-dir <dir>`、`--from-source`。  
> 

## 命令

| 命令 | 输入 | 用途 |
| :--- | :--- | :--- |
| `outline` | 路径或 stdin（换行 / NUL 分隔） | 输出签名、行号范围、`.tscn` 节点树、内部类及 `ExtResource` 路径 |
| `locate` | `file:line[:col]`、`file:start-end`、JSONL、`rg --json` | 将匹配位置或堆栈跟踪映射到所属语义块并附带预览（自动去重） |
| `read` | `file[:range]` 或管道传入的 JSONL | 按精确范围批量读取，支持按字节上限折叠（`--block-bytes`、`--total-bytes`） |

```bash
# 查看目录大纲
fd -e gd -e tscn -e tres -0 . src/ | gdcontext outline

# 从 ripgrep 结果或 Godot 堆栈跟踪定位语义块
gdcontext locate res://scripts/combat.gd:45:12 res://scripts/enemy.gd:88

# 搜索 -> 过滤 -> 受限字节读取
rg --json 'Health' src/ |
  gdcontext locate --json |
  jq -c 'select(.block.kind == "function" or .block.kind == "node")' |
  gdcontext read --block-bytes 4096 --total-bytes 8192
```

完整参数与 JSONL 结构请参阅 [CLI Reference](skill/references/cli-reference.md)。

## 基准测试

在 Antigravity 中执行 30 项多跳 Godot 代码排查任务（5 轮会话 × 6 项任务，零提示，全部 30/30 通过）——**无 Skill** vs **使用 `gdcontext` Skill**：

| 模型 | 总 Token 数 | 对话轮数 | 耗时 |
| :--- | :---: | :---: | :---: |
| **Gemini Neon (Medium)** | 561.3k → **437.2k** (**-22%**) | 29 → **22** (**-24%**) | 267s → **232s** (**-13%**) |
| **Gemini Helium (Medium)** | 776.7k → **467.0k** (**-40%**) | 42 → **25** (**-40%**) | 235s → **161s** (**-31%**) |

## 开发

```bash
make test   # cargo test
make check  # cargo clippy --all-targets
make skill  # 将 skill 打包到 dist/gdcontext
```

## 许可证

[MIT + NO CLAUDE License (MITNC-1.0)](LICENSE)
