# x-skill

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

私有优先的本地 AI Agent Skill 管理器（Rust 原生单二进制，零外部遥测，支持离线与企业内网私有 Git，内置中英文双语）。

## 核心特性

- **私有优先、零外联遥测**：默认不连接任何第三方服务；直接复用系统 `git` CLI，天然兼容企业内网自建 GitLab/Gitea/SSH/代理/CA 证书与本地目录。
- **统一主存储 + 精准分发**：基于 Canonical Store (`.agents/skills`) + 目标路径分发模型，项目级生成可移植相对软链，全局级精准落盘到各 Agent 独立目录（支持 `--copy` 回退）。
- **完整生命周期闭环**：`add` / `list` / `remove` / `check` / `update` / `install` / `init` / `config`，项目级与全局级 Lock 文件结构统一、互不污染。
- **可扩展的 Agent 配置**：内置 41 种主流 AI 编程代理（Claude Code、Cursor、Codex、Gemini CLI、Antigravity、Windsurf、Cline、OpenCode 等），并支持在 `~/.x-skill/config.json` 中自定义企业内部 Agent 路径。
- **开箱即用的中英文双语**：自动遵循系统语言环境，不拦截 `--help` / `--json` / CI 脚本，随时可通过 `x-skill config` 或 `X_SKILL_LANG` 切换。

## 安装

### Homebrew Tap

```bash
brew tap beaverslab/tap
brew install x-skill
```

### 从源码构建

```bash
git clone https://github.com/BeaversLab/x-skill.git
cd x-skill
cargo build --release
```

编译产物位于 `target/release/x-skill`。

## 快速开始

```bash
# 从本地目录安装到指定 Agent
x-skill add ./my-skills -a claude-code cursor

# 从私有 Git / GitLab / GitHub 仓库安装
x-skill add git@git.corp.internal:team/skills.git -a claude-code
x-skill add owner/repo@my-skill -a cursor
x-skill add https://gitlab.com/org/repo/-/tree/main/skills/my-skill

# 仅列出源中的可用技能
x-skill add owner/repo --list

# 全局安装
x-skill add ./my-skills -g -a claude-code cursor

# 查看已安装技能（含来源、目标 Agent 与健康状态）
x-skill list
x-skill list -g
x-skill list --json

# 检查更新并更新（基于 git ls-remote，支持任意私有 Git）
x-skill check
x-skill update
x-skill update my-skill -g

# 按项目 ./skills-lock.json 一键还原团队技能
x-skill install

# 交互式或指定卸载（支持按单个 Agent 卸载）
x-skill remove
x-skill remove my-skill
x-skill remove my-skill -a claude-code

# 创建新的 SKILL.md 模板
x-skill init my-skill

# 查看或修改配置（语言、默认模式、私有/公网 Hub 地址与 Token）
x-skill config
x-skill config --lang zh
x-skill config --hub-url https://hub.internal.corp
x-skill config --hub-token <pat>
x-skill config --show

# 在已配置的 Skill Hub 中搜索、安装与发布托管技能包
x-skill find "代码审查" --risk safe,low
x-skill add hub:code-review -a claude-code cursor
x-skill publish ./my-skill --admin-key $X_SKILL_ADMIN_KEY
```

## 配置文件与 Lock 文件

| 文件 | 路径 | 说明 |
|------|------|------|
| 用户配置 | `~/.x-skill/config.json` | 语言、默认安装方式、默认 Agent、自定义 Agent、`hub_url`（私有 Skill Hub 预留） |
| 项目 Lock | `./skills-lock.json` | 记录项目级已安装技能（来源、commit、内容 SHA-256、目标 Agent、模式），可提交 Git 团队共享 |
| 全局 Lock | `~/.x-skill/lock.json` | 记录用户全局级已安装技能，与项目 Lock 隔离 |

### 自定义企业内部 Agent 示例（`~/.x-skill/config.json`）

```json
{
  "language": "zh",
  "default_mode": "symlink",
  "default_agents": ["claude-code", "cursor"],
  "custom_agents": [
    {
      "id": "corp-agent",
      "display_name": "Corp AI",
      "project_dir": ".corp-ai/skills",
      "global_dir": "~/.corp-ai/skills",
      "detect_paths": ["~/.corp-ai"]
    }
  ]
}
```

## 环境变量

| 变量 | 说明 |
|------|------|
| `X_SKILL_LANG` | 强制指定界面语言（`zh` / `en`） |
| `X_SKILL_HOME` | 自定义配置与全局 Lock 存储目录（默认 `~/.x-skill`） |
| `X_SKILL_HUB_URL` | 覆盖 Skill Hub 地址（优先级高于 `config.json`） |
| `X_SKILL_HUB_TOKEN` | 覆盖 Skill Hub Bearer Token / PAT |
| `X_SKILL_ADMIN_KEY` | `x-skill publish` 使用的 Hub 管理员密钥 |
| `GITHUB_TOKEN` / `GH_TOKEN` | 访问私有 GitHub HTTPS 仓库时注入认证 Token |
| `INSTALL_INTERNAL_SKILLS` | 设为 `1` 或 `true` 以包含 `metadata.internal: true` 的技能 |
| `CODEX_HOME` | 自定义 Codex 配置目录 |
| `CLAUDE_CONFIG_DIR` | 自定义 Claude Code 配置目录 |

## 开发

```bash
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

## 许可证

[MIT](./LICENSE)
