# 36-Shell执行工具

## 元信息
- 依赖: [06-插件trait, 07-插件注册表, 08-消息总线, 09-ToolUse协议, 37-权限审批系统]
- 产出:
  - `crates/scode-tool-shell/Cargo.toml`（新建）
  - `crates/scode-tool-shell/src/lib.rs`（新建）
  - `crates/scode-tool-shell/src/provider.rs`（新建）
  - `crates/scode-tool-shell/src/executor.rs`（新建）
  - `crates/scode/src/startup.rs`（修改，注册 shell 工具）
  - `Cargo.toml`（修改，添加 workspace member）
- 预计代码行数: ~450
- 验收命令: `cargo test -p scode-tool-shell`

## 目标

实现 Shell 命令执行 `ToolProvider` 插件，使 AI 助手能够在用户项目中执行 shell 命令（如 `cargo test`、`git status` 等）。命令执行经过权限审批、黑名单过滤、超时控制和输出限制，支持流式输出和用户取消。

## 约束

- MUST: 实现 `Plugin` trait 的全部 5 个方法（metadata, init, start, stop, health）
- MUST: 实现 `ToolProvider` trait 的全部 2 个方法（tools, execute）
- MUST: 通过 `PermissionManager` 检查（`execute_command` 默认 `Ask` 级别）
- MUST: 命令黑名单检查（来自 `SecurityConfig.shell_blacklist`）
- MUST: 超时控制——默认 30s，来自 `SecurityConfig.shell_timeout_seconds` 或参数 `timeout_seconds` 覆盖
- MUST: 使用 `tokio::process::Command` 异步执行
- MUST: 支持 `CancellationToken`（用户 Ctrl+C 时终止子进程）
- MUST: stdout/stderr 各上限 1MB（超出截断并附加 `[truncated]` 标记）
- MUST: 工作目录限制在项目根目录及子目录
- MUST: 流式输出——通过 `BusEvent` 发送 stdout/stderr 增量数据
- MUST: 提供 `create_shell_tool_provider()` 工厂函数和 `register_shell_tools()` 注册函数
- MUST: `ShellToolProvider` 满足 `Send + Sync`
- MUST NOT: 继承 scode 进程的敏感环境变量（`ANTHROPIC_API_KEY`、`OPENAI_API_KEY` 等）
- MUST NOT: 修改 `scode-plugin` 中已有的 trait 定义
- MUST NOT: 引入本 spec 未列出的外部依赖
- 只修改以下文件: 见产出列表

## 前置知识

06-插件trait 产出了核心 trait（位于 `crates/scode-plugin/src/traits.rs`）：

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

07-插件注册表 产出了注册机制：

```rust
pub enum PluginInstance {
    Base(Box<dyn Plugin>),
    Llm(Box<dyn LlmProviderPlugin>),
    Tool(Box<dyn ToolProviderPlugin>),
    Render(Box<dyn RendererPlugin>),
}

pub trait ToolProviderPlugin: Plugin {
    fn tools(&self) -> Vec<ToolDefinition>;
    fn execute_boxed(
        &self,
        tool_name: &str,
        params: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<ToolResult>> + Send + '_>>;
}
```

08-消息总线 产出了 `MessageBus` 和 `BusEvent`：

```rust
pub struct MessageBus { /* broadcast channel */ }

impl MessageBus {
    pub fn with_default_capacity() -> Self;
    pub fn publish(&self, event: BusEvent);
    pub fn subscribe(&self) -> BusReceiver;
}

pub enum BusEvent {
    // ... 现有事件
    // 需要新增:
    // ShellOutput { stream: ShellStream, data: String }
    // ShellComplete { exit_code: Option<i32> }
}
```

09-ToolUse协议 产出了工具定义类型（`crates/scode-plugin/src/tool_schema.rs`）：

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

37-权限审批系统 产出了权限管理（`crates/scode-plugin/src/permission.rs`）：

```rust
pub struct PermissionManager {
    global_permissions: PermissionConfig,
    project_permissions: Option<PermissionConfig>,
    security: SecurityConfig,
}

impl PermissionManager {
    pub fn check(&self, tool_name: &str) -> PermissionLevel;
    pub fn is_command_blacklisted(&self, command: &str) -> bool;
}

pub struct SecurityConfig {
    pub max_tool_calls_per_turn: u32,
    pub file_read_max_bytes: u64,
    pub file_write_max_bytes: u64,
    pub shell_timeout_seconds: u32,
    pub shell_blacklist: Vec<String>,
    pub protected_paths: Vec<String>,
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.members]` 添加 `crates/scode-tool-shell` |
| `crates/scode-tool-shell/Cargo.toml` | 新建 | crate 配置及依赖 |
| `crates/scode-tool-shell/src/lib.rs` | 新建 | 模块导出和注册入口 |
| `crates/scode-tool-shell/src/executor.rs` | 新建 | 命令执行引擎 |
| `crates/scode-tool-shell/src/provider.rs` | 新建 | `ShellToolProvider` 实现 |
| `crates/scode/src/startup.rs` | 修改 | 注册 shell 工具 |

## 工具定义

### execute_command

```json
{
  "name": "execute_command",
  "description": "在 shell 中执行命令。返回 stdout、stderr 和退出码。命令在项目根目录或指定子目录中执行。",
  "input_schema": {
    "type": "object",
    "properties": {
      "command": {
        "type": "string",
        "description": "要执行的 shell 命令（通过 sh -c 执行）"
      },
      "cwd": {
        "type": "string",
        "description": "工作目录（相对于项目根，省略则使用项目根目录）"
      },
      "timeout_seconds": {
        "type": "number",
        "description": "超时秒数（省略则使用默认值 30s）"
      }
    },
    "required": ["command"]
  }
}
```

## 数据结构

### ShellToolProvider

```rust
// crates/scode-tool-shell/src/provider.rs

use std::path::PathBuf;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use scode_config::ScodeConfig;
use scode_core::{Result, ScodeError};
use scode_core::bus::MessageBus;
use scode_plugin::permission::PermissionManager;
use scode_plugin::traits::{Plugin, ToolProvider};
use scode_plugin::types::{
    HealthStatus, PluginMetadata, PluginType, ToolDefinition, ToolResult,
};

/// Shell 命令执行工具提供者
pub struct ShellToolProvider {
    metadata: PluginMetadata,
    /// 项目根目录
    project_root: Option<PathBuf>,
    /// 权限管理器
    permission_manager: Option<Arc<PermissionManager>>,
    /// 消息总线（用于流式输出）
    bus: Option<Arc<MessageBus>>,
    /// 取消令牌
    cancel_token: Option<CancellationToken>,
    /// 安全配置
    default_timeout_seconds: u32,
    shell_blacklist: Vec<String>,
    /// 需要从子进程环境中移除的敏感环境变量
    sensitive_env_vars: Vec<String>,
    /// 运行状态
    initialized: bool,
}
```

### 命令执行结果

```rust
// crates/scode-tool-shell/src/executor.rs

/// 命令执行结果
#[derive(Debug)]
pub struct CommandOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}
```

### BusEvent 扩展

```rust
// crates/scode-core/src/bus.rs（需要新增事件）

/// Shell 输出流类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellStream {
    Stdout,
    Stderr,
}

pub enum BusEvent {
    // 现有事件...

    /// Shell 命令输出增量
    ShellOutput {
        stream: ShellStream,
        data: String,
    },
    /// Shell 命令执行完成
    ShellComplete {
        exit_code: Option<i32>,
    },
}
```

### 敏感环境变量列表

```rust
// crates/scode-tool-shell/src/executor.rs

/// 默认从子进程环境中移除的敏感变量
const SENSITIVE_ENV_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GOOGLE_API_KEY",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GITHUB_TOKEN",
    "SCODE_API_KEY",
];
```

## 函数签名

```rust
// crates/scode-tool-shell/src/executor.rs

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use scode_core::Result;
use scode_core::bus::MessageBus;

/// 异步执行 shell 命令
///
/// 流程:
/// 1. 构建 tokio::process::Command
///    - shell: `sh -c <command>`（Unix）/ `cmd /C <command>`（Windows）
///    - 设置 cwd
///    - 移除敏感环境变量
///    - stdout/stderr 设为 piped
/// 2. spawn 子进程
/// 3. 启动两个异步任务分别读取 stdout/stderr
///    - 每读取一段数据通过 MessageBus 发送 ShellOutput 事件
///    - 累计超过 1MB 时截断
/// 4. tokio::select! 等待:
///    - 子进程完成 → 收集结果
///    - 超时 → kill 子进程，返回超时错误
///    - CancellationToken → kill 子进程，返回取消错误
/// 5. 通过 MessageBus 发送 ShellComplete 事件
/// 6. 返回 CommandOutput
pub async fn execute_command(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    bus: Option<&Arc<MessageBus>>,
    cancel_token: Option<&CancellationToken>,
    sensitive_vars: &[String],
) -> Result<CommandOutput>;

/// 检查命令是否在黑名单中
///
/// 匹配规则:
/// - 提取命令的第一个 token（管道/分号前的第一个词）
/// - 与黑名单中的模式进行匹配
/// - 黑名单模式支持: 精确名称（"rm"）、前缀匹配（"sudo *"）
/// - 也检查管道和分号后的子命令
pub fn is_blacklisted(command: &str, blacklist: &[String]) -> bool;

/// 验证工作目录安全性
///
/// 1. 如果是相对路径，拼接 project_root
/// 2. canonicalize 解析 symlink
/// 3. 检查是否在 project_root 下
pub fn validate_cwd(
    cwd: Option<&str>,
    project_root: &Path,
) -> Result<PathBuf>;
```

```rust
// crates/scode-tool-shell/src/provider.rs

impl Plugin for ShellToolProvider {
    fn metadata(&self) -> &PluginMetadata;

    /// 从 ScodeConfig 读取安全配置
    ///
    /// 1. 获取 SecurityConfig 中的 shell_timeout_seconds、shell_blacklist
    /// 2. 确定 project_root
    /// 3. 构建敏感环境变量列表（默认列表 + 配置扩展）
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;

    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}

impl ToolProvider for ShellToolProvider {
    /// 返回 1 个工具定义: execute_command
    fn tools(&self) -> Vec<ToolDefinition>;

    /// 执行命令
    ///
    /// 流程:
    /// 1. PermissionManager.check("execute_command")
    /// 2. 解析 JSON 参数（command, cwd, timeout_seconds）
    /// 3. is_blacklisted(command, blacklist) → 被拦截则返回错误
    /// 4. validate_cwd(cwd, project_root)
    /// 5. execute_command(...)
    /// 6. 组装 ToolResult（包含 stdout, stderr, exit_code）
    async fn execute(
        &self,
        tool_name: &str,
        params: serde_json::Value,
    ) -> Result<ToolResult>;
}

/// 创建未初始化的 ShellToolProvider 实例
pub fn create_shell_tool_provider() -> ShellToolProvider;

/// 创建 ShellToolProvider 并注册到 PluginRegistry
pub fn register_shell_tools(registry: &mut PluginRegistry, config: &ScodeConfig) -> Result<()>;
```

## 实现步骤

### 步骤 1: 创建 Cargo.toml

`crates/scode-tool-shell/Cargo.toml`：

```toml
[package]
name = "scode-tool-shell"
version = "0.1.0"
edition = "2021"

[dependencies]
scode-core = { path = "../scode-core" }
scode-config = { path = "../scode-config" }
scode-plugin = { path = "../scode-plugin" }

serde = { workspace = true }
serde_json = { workspace = true }
tokio = { workspace = true, features = ["process", "rt", "time", "io-util"] }
tokio-util = { workspace = true }
tracing = { workspace = true }

[dev-dependencies]
tokio = { workspace = true, features = ["rt-multi-thread", "macros"] }
```

### 步骤 2: 创建 lib.rs

```rust
//! Shell 命令执行工具 ToolProvider for scode
//!
//! 提供 execute_command 工具，支持命令黑名单、超时控制、
//! 流式输出和用户取消。

pub mod executor;
pub mod provider;

pub use provider::{ShellToolProvider, create_shell_tool_provider, register_shell_tools};
```

### 步骤 3: 实现 executor.rs

核心执行逻辑：

```rust
pub async fn execute_command(
    command: &str,
    cwd: &Path,
    timeout: Duration,
    bus: Option<&Arc<MessageBus>>,
    cancel_token: Option<&CancellationToken>,
    sensitive_vars: &[String],
) -> Result<CommandOutput> {
    let mut cmd = tokio::process::Command::new("sh");
    cmd.arg("-c").arg(command);
    cmd.current_dir(cwd);
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    // 移除敏感环境变量
    for var in sensitive_vars {
        cmd.env_remove(var);
    }
    for var in SENSITIVE_ENV_VARS {
        cmd.env_remove(var);
    }

    let mut child = cmd.spawn().map_err(|e| ScodeError::IoError {
        message: format!("Failed to spawn command: {}", e),
        path: None,
        source: Some(e),
    })?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    // 异步读取 stdout/stderr，通过 bus 发送增量
    // 使用 tokio::select! 处理超时和取消
    // ...
}
```

**黑名单检查**：

```rust
pub fn is_blacklisted(command: &str, blacklist: &[String]) -> bool {
    // 分割命令（按 ; | && || 分割为子命令）
    // 对每个子命令提取第一个 token
    // 与黑名单匹配
    // 示例黑名单: ["rm -rf /", "sudo", "chmod 777"]
}
```

### 步骤 4: 实现 provider.rs

组装 Plugin + ToolProvider。

### 步骤 5: 修改 startup.rs

```rust
// crates/scode/src/startup.rs

// 注册 shell 执行工具（始终注册）
register_shell_tools(&mut registry, config)?;
```

## 测试策略

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // ── 命令执行 ──

    #[tokio::test]
    async fn test_execute_echo() {
        let dir = std::env::temp_dir();
        let result = execute_command(
            "echo hello",
            &dir,
            Duration::from_secs(5),
            None,
            None,
            &[],
        ).await.unwrap();
        assert_eq!(result.exit_code, Some(0));
        assert!(result.stdout.contains("hello"));
        assert!(!result.timed_out);
    }

    #[tokio::test]
    async fn test_execute_with_stderr() {
        let dir = std::env::temp_dir();
        let result = execute_command(
            "echo error >&2",
            &dir,
            Duration::from_secs(5),
            None,
            None,
            &[],
        ).await.unwrap();
        assert!(result.stderr.contains("error"));
    }

    #[tokio::test]
    async fn test_execute_nonzero_exit() {
        let dir = std::env::temp_dir();
        let result = execute_command(
            "exit 42",
            &dir,
            Duration::from_secs(5),
            None,
            None,
            &[],
        ).await.unwrap();
        assert_eq!(result.exit_code, Some(42));
    }

    #[tokio::test]
    async fn test_execute_timeout() {
        let dir = std::env::temp_dir();
        let result = execute_command(
            "sleep 60",
            &dir,
            Duration::from_secs(1),
            None,
            None,
            &[],
        ).await.unwrap();
        assert!(result.timed_out);
    }

    #[tokio::test]
    async fn test_execute_cancellation() {
        let dir = std::env::temp_dir();
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        let handle = tokio::spawn(async move {
            execute_command(
                "sleep 60",
                &dir,
                Duration::from_secs(30),
                None,
                Some(&cancel_clone),
                &[],
            ).await
        });

        // 稍等后取消
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();

        let result = handle.await.unwrap();
        assert!(result.is_err() || result.unwrap().timed_out);
    }

    #[tokio::test]
    async fn test_sensitive_env_stripped() {
        let dir = std::env::temp_dir();
        // 设置一个敏感变量
        std::env::set_var("ANTHROPIC_API_KEY", "test-secret");
        let result = execute_command(
            "echo $ANTHROPIC_API_KEY",
            &dir,
            Duration::from_secs(5),
            None,
            None,
            &[],
        ).await.unwrap();
        // stdout 不应包含 secret
        assert!(!result.stdout.contains("test-secret"));
        std::env::remove_var("ANTHROPIC_API_KEY");
    }

    #[tokio::test]
    async fn test_output_truncation() {
        let dir = std::env::temp_dir();
        // 生成超过 1MB 的输出
        let result = execute_command(
            "yes | head -c 2000000",
            &dir,
            Duration::from_secs(10),
            None,
            None,
            &[],
        ).await.unwrap();
        assert!(result.stdout.len() <= 1_048_576 + 20);  // 1MB + [truncated] 标记
        assert!(result.stdout_truncated);
    }

    // ── 黑名单 ──

    #[test]
    fn test_blacklist_exact_match() {
        let blacklist = vec!["rm".to_string(), "sudo".to_string()];
        assert!(is_blacklisted("rm -rf /", &blacklist));
        assert!(is_blacklisted("sudo apt install", &blacklist));
        assert!(!is_blacklisted("cargo test", &blacklist));
    }

    #[test]
    fn test_blacklist_pipe_check() {
        let blacklist = vec!["rm".to_string()];
        assert!(is_blacklisted("cat file | rm -rf /", &blacklist));
        assert!(is_blacklisted("echo hello && rm -rf /", &blacklist));
    }

    #[test]
    fn test_blacklist_empty() {
        assert!(!is_blacklisted("anything", &[]));
    }

    // ── 工作目录验证 ──

    #[test]
    fn test_validate_cwd_relative() {
        let root = std::env::temp_dir();
        let cwd = validate_cwd(Some("subdir"), &root);
        // subdir 不存在时应该报错或使用 root
    }

    #[test]
    fn test_validate_cwd_escape() {
        let root = std::env::temp_dir();
        let result = validate_cwd(Some("../../etc"), &root);
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_cwd_none_uses_root() {
        let root = std::env::temp_dir();
        let cwd = validate_cwd(None, &root).unwrap();
        assert_eq!(cwd, root.canonicalize().unwrap());
    }

    // ── Provider ──

    #[test]
    fn test_tools_returns_one() {
        let provider = create_shell_tool_provider();
        // 未 init 时 tools() 仍可返回定义
        let tools = provider.tools();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "execute_command");
    }

    #[test]
    fn test_register_shell_tools() {
        let mut registry = PluginRegistry::new();
        let config = ScodeConfig::default();
        assert!(register_shell_tools(&mut registry, &config).is_ok());
    }

    #[tokio::test]
    async fn test_execute_unknown_tool() {
        let mut provider = create_shell_tool_provider();
        let config = ScodeConfig::default();
        provider.init(&config).unwrap();
        provider.start().unwrap();
        let result = provider.execute("unknown_tool", serde_json::json!({})).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_execute_blacklisted_command() {
        let mut provider = create_shell_tool_provider();
        // 配置包含 rm 黑名单
        let config = config_with_blacklist(vec!["rm".to_string()]);
        provider.init(&config).unwrap();
        provider.start().unwrap();
        let result = provider.execute(
            "execute_command",
            serde_json::json!({"command": "rm -rf /"}),
        ).await;
        assert!(result.is_err() || !result.unwrap().success);
    }
}
```

## 验收标准

1. `cargo build -p scode-tool-shell` 编译成功
2. `cargo test -p scode-tool-shell` 全部通过
3. `create_shell_tool_provider()` 返回有效的未初始化实例
4. `tools()` 返回 1 个工具定义（execute_command）
5. `execute_command` 正确执行命令并返回 stdout、stderr、exit_code
6. 命令超时时子进程被 kill，返回超时标记
7. `CancellationToken` 取消时子进程被 kill
8. stdout/stderr 超过 1MB 时正确截断
9. 敏感环境变量（`ANTHROPIC_API_KEY` 等）不传递给子进程
10. 黑名单命令被拦截（包括管道/链式命令中的子命令）
11. 工作目录逃逸被拦截
12. 流式输出通过 `MessageBus` 发送 `ShellOutput` 事件
13. `register_shell_tools()` 成功注册到 `PluginRegistry`

## 边界与异常

| 场景 | 处理方式 |
|------|----------|
| 命令为空字符串 | 返回 `PluginError`，提示命令不能为空 |
| 命令在黑名单中 | 返回 `ToolResult { success: false }`，提示命令被禁止 |
| 管道/链式命令中包含黑名单命令 | 同上，拦截整条命令 |
| cwd 不存在 | 返回 `IoError`，提示工作目录不存在 |
| cwd 逃逸项目根目录 | 返回 `IoError`，提示路径逃逸 |
| 命令执行超时（默认 30s） | kill 子进程，返回 `ToolResult { success: false }`，timed_out 标记 |
| timeout_seconds 参数 ≤ 0 | 使用默认超时值 |
| timeout_seconds 超过 300s | 截断为 300s（硬上限） |
| 用户 Ctrl+C（CancellationToken） | kill 子进程，返回取消错误 |
| stdout 超过 1MB | 截断为 1MB，附加 `\n[truncated: output exceeded 1MB]` |
| stderr 超过 1MB | 同上 |
| 命令不存在（如 `nonexistent_cmd`） | sh -c 返回 exit_code 127，正常收集 stderr |
| 子进程被信号终止（如 SIGKILL） | exit_code 为 None，正常返回 |
| PermissionManager 返回 Deny | 返回 `ToolResult { success: false, output: "Permission denied" }` |
| PermissionManager 返回 Ask，用户拒绝 | 返回 `ToolResult { success: false, output: "User denied permission" }` |
| 工具名称不匹配 | `execute` 返回 `PluginError`，提示未知工具 |
| JSON 参数缺少 command 字段 | 返回 `PluginError`，提示参数不完整 |
| 敏感环境变量（ANTHROPIC_API_KEY 等） | 子进程环境中被移除 |
| 命令包含环境变量引用（$HOME 等） | 正常传递给 sh 解释，非敏感变量保留 |
| 并发执行多个命令 | 各自独立运行，无互斥（由调用链串行保证顺序） |
| spawn 失败（资源不足等） | 返回 `IoError`，透传系统错误 |
| Windows 平台 | 使用 `cmd /C` 替代 `sh -c`（条件编译 `#[cfg(windows)]`） |
