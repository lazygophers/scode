# 38-Git集成

## 元信息
- 依赖: [06-插件trait, 07-插件注册表, 09-ToolUse协议, 37-权限审批系统]
- 产出:
  - `crates/scode-tool-git/Cargo.toml`（新建）
  - `crates/scode-tool-git/src/lib.rs`（新建）
  - `crates/scode-tool-git/src/provider.rs`（新建）
  - `crates/scode-tool-git/src/tools.rs`（新建）
  - `crates/scode/src/startup.rs`（修改，注册 git 工具）
  - `Cargo.toml`（修改，添加 workspace member）
- 预计代码行数: ~550
- 验收命令: `cargo test -p scode-tool-git`

## 目标

实现 Git 操作 ToolProvider 插件，使用 git2 crate（libgit2 绑定）提供常用只读/低风险 Git 操作工具。AI 助手可通过 ToolUse 协议调用这些工具来查看代码变更状态、差异内容和提交历史，以及创建 commit。

## 约束

- MUST: 实现 Plugin + ToolProvider trait
- MUST: 使用 git2 crate（不调用 git 命令行）
- MUST: git_status/git_diff/git_log 默认权限 auto
- MUST: git_commit 默认权限 ask
- MUST: 自动检测项目根目录的 .git 仓库
- MUST: 非 git 仓库中调用时返回友好错误
- MUST NOT: 实现 push/pull/rebase/merge（危险操作，Phase 0.3+）
- MUST NOT: 实现 branch 操作（Phase 0.3+）
- 只修改以下文件: 见产出列表

## 前置知识

06-插件trait 定义了 Plugin 和 ToolProvider（`crates/scode-plugin/src/traits.rs`）:

```rust
pub trait Plugin: Send + Sync {
    fn metadata(&self) -> &PluginMetadata;
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}

pub trait ToolProvider: Plugin {
    fn tools(&self) -> Vec<ToolDefinition>;
    fn execute(
        &self,
        tool_name: &str,
        params: serde_json::Value,
    ) -> impl std::future::Future<Output = Result<ToolResult>> + Send;
}
```

09-ToolUse协议 定义了工具类型（`crates/scode-plugin/src/types.rs`）:

```rust
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

pub struct ToolResult {
    pub success: bool,
    pub output: String,
    pub data: Option<serde_json::Value>,
}
```

37-权限审批系统 定义了权限级别:

```rust
pub enum PermissionLevel {
    Auto,  // git_status, git_diff, git_log
    Ask,   // git_commit
    Deny,
}
```

## 工具定义

### git_status

查看工作区文件修改状态，按分类（modified/staged/untracked）输出。

```json
{
  "name": "git_status",
  "description": "Show the working tree status, listing modified, staged, and untracked files",
  "input_schema": {
    "type": "object",
    "properties": {},
    "required": []
  }
}
```

默认权限: `auto`

### git_diff

查看文件差异，支持指定单个文件或查看暂存区差异。

```json
{
  "name": "git_diff",
  "description": "Show changes between working tree and index, or between index and HEAD (staged). Returns unified diff format",
  "input_schema": {
    "type": "object",
    "properties": {
      "path": {
        "type": "string",
        "description": "File path to diff. If omitted, show all changes"
      },
      "staged": {
        "type": "boolean",
        "description": "If true, show staged changes (index vs HEAD). Default: false"
      }
    },
    "required": []
  }
}
```

默认权限: `auto`

### git_commit

创建 commit，仅提交暂存区中的文件。

```json
{
  "name": "git_commit",
  "description": "Create a commit with the staged files. Requires a commit message",
  "input_schema": {
    "type": "object",
    "properties": {
      "message": {
        "type": "string",
        "description": "Commit message"
      }
    },
    "required": ["message"]
  }
}
```

默认权限: `ask`（通过权限审批系统弹窗确认）

### git_log

查看最近的 commit 日志。

```json
{
  "name": "git_log",
  "description": "Show recent commit history with hash, author, date, and message",
  "input_schema": {
    "type": "object",
    "properties": {
      "count": {
        "type": "number",
        "description": "Number of commits to show. Default: 10"
      }
    },
    "required": []
  }
}
```

默认权限: `auto`

## 数据结构

### GitToolProvider

```rust
pub struct GitToolProvider {
    metadata: PluginMetadata,
    /// 项目根目录（.git 所在目录）
    repo_path: Option<PathBuf>,
}

impl GitToolProvider {
    pub fn new() -> Self {
        Self {
            metadata: PluginMetadata {
                name: "git".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                plugin_type: PluginType::Tool,
                description: "Git integration tools".to_string(),
                author: "scode".to_string(),
                dependencies: vec![],
            },
            repo_path: None,
        }
    }

    /// 打开 git2::Repository，失败时返回友好错误
    fn open_repo(&self) -> Result<git2::Repository> {
        let path = self.repo_path.as_ref()
            .ok_or_else(|| ScodeError::ToolError {
                tool: "git".to_string(),
                message: "Not a git repository".to_string(),
            })?;
        git2::Repository::open(path).map_err(|e| ScodeError::ToolError {
            tool: "git".to_string(),
            message: format!("Failed to open repository: {}", e),
        })
    }
}
```

### GitStatusEntry

```rust
#[derive(Debug, Clone, Serialize)]
pub struct GitStatusEntry {
    pub path: String,
    pub status: GitFileStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GitFileStatus {
    Modified,
    Staged,
    Untracked,
}
```

### Plugin 实现

```rust
impl Plugin for GitToolProvider {
    fn metadata(&self) -> &PluginMetadata { &self.metadata }

    fn init(&mut self, _config: &ScodeConfig) -> Result<()> {
        // 从当前工作目录向上查找 .git
        let cwd = std::env::current_dir()?;
        match git2::Repository::discover(&cwd) {
            Ok(repo) => {
                self.repo_path = repo.workdir().map(|p| p.to_path_buf());
                Ok(())
            }
            Err(_) => {
                // 非 git 仓库不是致命错误，工具调用时返回友好错误
                tracing::warn!("No git repository found in {}", cwd.display());
                Ok(())
            }
        }
    }

    fn start(&mut self) -> Result<()> { Ok(()) }
    fn stop(&mut self) -> Result<()> { Ok(()) }
    fn health(&self) -> HealthStatus {
        if self.repo_path.is_some() {
            HealthStatus::Healthy
        } else {
            HealthStatus::Degraded("No git repository".to_string())
        }
    }
}
```

### ToolProvider 实现要点

```rust
impl ToolProvider for GitToolProvider {
    fn tools(&self) -> Vec<ToolDefinition> {
        vec![
            // git_status, git_diff, git_commit, git_log
            // 见上方工具定义 JSON
        ]
    }

    async fn execute(&self, tool_name: &str, params: Value) -> Result<ToolResult> {
        match tool_name {
            "git_status" => self.exec_status().await,
            "git_diff" => self.exec_diff(params).await,
            "git_commit" => self.exec_commit(params).await,
            "git_log" => self.exec_log(params).await,
            _ => Err(ScodeError::ToolError {
                tool: "git".to_string(),
                message: format!("Unknown tool: {}", tool_name),
            }),
        }
    }
}
```

### 工具实现要点

**git_status**: 使用 `git2::Repository::statuses()` 配合 `StatusOptions` 获取文件状态，分类为 modified（INDEX_MODIFIED | WT_MODIFIED）、staged（INDEX_NEW | INDEX_MODIFIED）、untracked（WT_NEW）。

**git_diff**: 使用 `git2::Repository::diff_index_to_workdir()`（unstaged）或 `diff_tree_to_index()`（staged），通过 `Diff::print()` 输出 unified diff 格式。二进制文件检测使用 `DiffDelta::flags().contains(DiffFlags::BINARY)`。大文件 diff 超过 1MB 时截断并附加 `"... (truncated, diff exceeds 1MB)"` 提示。

**git_commit**: 使用 `git2::Repository::index()` 获取暂存区，检查是否为空（`index.is_empty()` 或与 HEAD tree 无差异），为空时返回 "Nothing to commit"。使用 `repo.signature()` 获取提交者信息，调用 `repo.commit()` 创建 commit。

**git_log**: 使用 `git2::Repository::revwalk()` 从 HEAD 开始遍历，取前 N 条 commit，输出 hash（前 8 位）、author、date（ISO 8601）、message（首行）。

## 默认权限配置

```toml
[permissions]
git_status = "auto"
git_diff = "auto"
git_log = "auto"
git_commit = "ask"
```

## 执行流程

```
AI 请求调用 git_status
│
├─ PermissionManager.check("git_status") → Auto
├─ GitToolProvider.execute("git_status", {})
├─ open_repo() → Ok(repo)
├─ repo.statuses(Some(&mut opts))
├─ 分类整理状态列表
└─ 返回 ToolResult { success: true, output: "Modified:\n  src/main.rs\n..." }
```

```
AI 请求调用 git_commit
│
├─ PermissionManager.check("git_commit") → Ask
├─ TUI 弹出审批弹窗:
│   "工具: git_commit"
│   "参数: message = \"fix: resolve crash on startup\""
│   [y] 允许  [n] 拒绝  [a] 始终允许
├─ 用户按 y
├─ GitToolProvider.execute("git_commit", { "message": "fix: ..." })
├─ open_repo() → Ok(repo)
├─ 检查暂存区非空
├─ repo.commit(...)
└─ 返回 ToolResult { success: true, output: "Created commit abc1234" }
```

## 验收标准

1. `cargo test -p scode-tool-git` 全部通过
2. git_status 返回正确的文件分类（modified/staged/untracked 三类）
3. git_diff 返回 unified diff 格式
4. git_commit 成功创建 commit（暂存区有文件时）
5. git_log 返回正确的 commit 历史（hash/author/date/message）
6. 非 git 目录返回 "Not a git repository" 错误
7. 空暂存区 commit 返回 "Nothing to commit" 错误
8. 二进制文件 diff 显示 "Binary file changed"
9. 大文件 diff（>1MB）截断并提示

## 边界与异常

| 场景 | 处理 | 预期 |
|------|------|------|
| 非 git 仓库 | `open_repo()` 返回错误 | ToolResult `{ success: false, output: "Not a git repository" }` |
| 空暂存区 commit | 检查 index 与 HEAD tree 差异 | ToolResult `{ success: false, output: "Nothing to commit" }` |
| 二进制文件 diff | 检测 `DiffFlags::BINARY` | 输出 `"Binary file changed: <path>"` |
| 大文件 diff（>1MB） | 累计输出字节计数 | 截断 + 附加 `"... (truncated, diff exceeds 1MB)"` |
| 权限不足（文件系统） | git2 错误转为 ScodeError | ToolResult `{ success: false, output: "Permission denied: ..." }` |
| 损坏的 .git 目录 | git2::Repository::open 失败 | ToolResult `{ success: false, output: "Failed to open repository: ..." }` |
| git_log 空仓库（无 commit） | revwalk 无结果 | ToolResult `{ success: true, output: "No commits found" }` |
| git_diff path 不存在 | diff 结果为空 | ToolResult `{ success: true, output: "" }`（空 diff） |
| git_log count=0 或负数 | clamp 到 1..=100 | 返回 1 条或最多 100 条 |
| git_commit message 为空字符串 | 参数校验 | ToolResult `{ success: false, output: "Commit message cannot be empty" }` |

## 实现备注

- git2 crate 是 libgit2 的 Rust 绑定，不需要系统安装 git
- git2::Repository::discover() 会从给定路径向上查找 .git 目录
- git_commit 使用 repo.signature() 从 git config 获取 user.name/user.email
- 所有 git2 操作是同步的，在 async execute() 中使用 `tokio::task::spawn_blocking` 包装
- Phase 0.3+ 可扩展 git_add、git_branch、git_checkout 等工具
