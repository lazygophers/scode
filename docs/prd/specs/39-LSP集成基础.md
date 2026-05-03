# 39-LSP集成基础

## 元信息
- 依赖: [06-插件trait, 07-插件注册表, 09-ToolUse协议]
- 产出:
  - `crates/scode-tool-lsp/Cargo.toml`（新建）
  - `crates/scode-tool-lsp/src/lib.rs`（新建）
  - `crates/scode-tool-lsp/src/provider.rs`（新建）
  - `crates/scode-tool-lsp/src/client.rs`（新建）
  - `crates/scode-tool-lsp/src/process.rs`（新建）
  - `crates/scode/src/startup.rs`（修改，注册 LSP 工具）
  - `Cargo.toml`（修改，添加 workspace member）
- 预计代码行数: ~700
- 验收命令: `cargo test -p scode-tool-lsp`

## 目标

实现 LSP 客户端 ToolProvider 插件，提供代码导航工具。AI 助手可通过 ToolUse 协议调用 goto_definition、find_references、diagnostics 等操作，底层通过 stdio transport 连接外部 language server 子进程完成语义分析。

## 约束

- MUST: 实现 Plugin + ToolProvider trait
- MUST: 作为 LSP 客户端连接到外部 language server 子进程
- MUST: 通过 stdio transport（stdin/stdout）与 language server 通信
- MUST: 实现 LSP initialize/initialized 握手
- MUST: 实现 textDocument/definition, textDocument/references, textDocument/diagnostic 请求
- MUST: 自动检测项目语言并启动对应 language server:
  - Rust → rust-analyzer
  - TypeScript/JavaScript → typescript-language-server
  - Python → pyright
- MUST: language server 作为子进程管理（Plugin::start() 启动, Plugin::stop() 终止）
- MUST: 启动失败时 graceful degradation（warn 日志，工具返回 "LSP unavailable" 错误）
- MUST: 进程退出时通过 Plugin::stop() 清理所有子进程
- MUST: 支持多 language server 并行（一个项目可能有 Rust + TypeScript）
- MUST NOT: 实现 LSP server 端功能
- MUST NOT: 实现 textDocument/completion（不用于代码补全场景）
- MUST NOT: 依赖权限系统（所有 LSP 操作是只读的，默认 auto）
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

## 技术选型

- **LSP JSON-RPC**: 使用 `lsp-types` crate 提供标准 LSP 类型定义，JSON-RPC 消息帧手动实现（Content-Length 头 + JSON body）
- **子进程管理**: `tokio::process::Command` 启动 language server，通过 `ChildStdin` / `ChildStdout` 通信
- **消息帧格式**: `Content-Length: <N>\r\n\r\n<JSON body>`（LSP 标准 base protocol）

## 工具定义

### lsp_goto_definition

跳转到符号定义位置。

```json
{
  "name": "lsp_goto_definition",
  "description": "Go to the definition of a symbol at the given position. Returns the file path, line, and column of the definition",
  "input_schema": {
    "type": "object",
    "properties": {
      "file_path": {
        "type": "string",
        "description": "Absolute or project-relative file path"
      },
      "line": {
        "type": "number",
        "description": "Line number (0-indexed)"
      },
      "column": {
        "type": "number",
        "description": "Column number (0-indexed, UTF-16 offset)"
      }
    },
    "required": ["file_path", "line", "column"]
  }
}
```

默认权限: `auto`（只读操作）

### lsp_find_references

查找符号的所有引用位置。

```json
{
  "name": "lsp_find_references",
  "description": "Find all references to a symbol at the given position. Returns a list of locations",
  "input_schema": {
    "type": "object",
    "properties": {
      "file_path": {
        "type": "string",
        "description": "Absolute or project-relative file path"
      },
      "line": {
        "type": "number",
        "description": "Line number (0-indexed)"
      },
      "column": {
        "type": "number",
        "description": "Column number (0-indexed, UTF-16 offset)"
      }
    },
    "required": ["file_path", "line", "column"]
  }
}
```

默认权限: `auto`（只读操作）

### lsp_diagnostics

获取文件的诊断信息（错误、警告等）。

```json
{
  "name": "lsp_diagnostics",
  "description": "Get diagnostics (errors, warnings, info) for a file or the entire project",
  "input_schema": {
    "type": "object",
    "properties": {
      "file_path": {
        "type": "string",
        "description": "File path to get diagnostics for. If omitted, returns project-wide diagnostics"
      }
    },
    "required": []
  }
}
```

默认权限: `auto`（只读操作）

## 数据结构

### LanguageServerConfig

```rust
#[derive(Debug, Clone)]
pub struct LanguageServerConfig {
    /// 语言标识符（如 "rust", "typescript"）
    pub language_id: String,
    /// language server 可执行文件名
    pub command: String,
    /// 命令行参数
    pub args: Vec<String>,
    /// 文件扩展名匹配（如 [".rs"]）
    pub file_extensions: Vec<String>,
}

/// 预置 language server 配置
pub fn default_configs() -> Vec<LanguageServerConfig> {
    vec![
        LanguageServerConfig {
            language_id: "rust".to_string(),
            command: "rust-analyzer".to_string(),
            args: vec![],
            file_extensions: vec![".rs".to_string()],
        },
        LanguageServerConfig {
            language_id: "typescript".to_string(),
            command: "typescript-language-server".to_string(),
            args: vec!["--stdio".to_string()],
            file_extensions: vec![
                ".ts".to_string(), ".tsx".to_string(),
                ".js".to_string(), ".jsx".to_string(),
            ],
        },
        LanguageServerConfig {
            language_id: "python".to_string(),
            command: "pyright-langserver".to_string(),
            args: vec!["--stdio".to_string()],
            file_extensions: vec![".py".to_string()],
        },
    ]
}
```

### LspProcess

```rust
/// 管理单个 language server 子进程
pub struct LspProcess {
    /// 子进程 handle
    child: tokio::process::Child,
    /// 写入 stdin 的 sender
    stdin_tx: tokio::sync::mpsc::Sender<Vec<u8>>,
    /// 从 stdout 读取的消息接收端
    stdout_rx: tokio::sync::mpsc::Receiver<JsonRpcMessage>,
    /// 进程是否存活
    alive: Arc<AtomicBool>,
}

impl LspProcess {
    /// 启动 language server 子进程
    pub async fn spawn(config: &LanguageServerConfig) -> Result<Self>;

    /// 发送原始 JSON-RPC 消息（带 Content-Length 头）
    pub async fn send(&self, message: &JsonRpcMessage) -> Result<()>;

    /// 接收下一条 JSON-RPC 消息
    pub async fn recv(&mut self) -> Result<JsonRpcMessage>;

    /// 终止子进程
    pub async fn kill(&mut self) -> Result<()>;
}
```

### LspClient

```rust
/// LSP 客户端，封装 JSON-RPC 请求/响应匹配
pub struct LspClient {
    /// 底层进程
    process: LspProcess,
    /// JSON-RPC request id 计数器
    next_id: AtomicI64,
    /// 等待响应的 pending requests: id → oneshot sender
    pending: Arc<Mutex<HashMap<i64, oneshot::Sender<JsonRpcResponse>>>>,
    /// 服务器能力（initialize 握手后填充）
    capabilities: Option<lsp_types::ServerCapabilities>,
    /// 语言配置
    config: LanguageServerConfig,
    /// 是否已初始化
    initialized: bool,
}

impl LspClient {
    /// 创建客户端并执行 initialize/initialized 握手
    pub async fn start(
        config: LanguageServerConfig,
        root_uri: Url,
    ) -> Result<Self>;

    /// 发送 JSON-RPC request 并等待 response
    pub async fn request<R: lsp_types::request::Request>(
        &self,
        params: R::Params,
    ) -> Result<R::Result>;

    /// 发送 JSON-RPC notification（无需响应）
    pub async fn notify<N: lsp_types::notification::Notification>(
        &self,
        params: N::Params,
    ) -> Result<()>;

    /// 关闭客户端（发送 shutdown + exit）
    pub async fn shutdown(&mut self) -> Result<()>;
}
```

### JsonRpcMessage

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcMessage {
    Request {
        jsonrpc: String,
        id: i64,
        method: String,
        params: Option<serde_json::Value>,
    },
    Response(JsonRpcResponse),
    Notification {
        jsonrpc: String,
        method: String,
        params: Option<serde_json::Value>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<serde_json::Value>,
}
```

### LspToolProvider

```rust
pub struct LspToolProvider {
    metadata: PluginMetadata,
    /// 项目根目录
    root_path: Option<PathBuf>,
    /// 活跃的 LSP 客户端（language_id → client）
    clients: Arc<RwLock<HashMap<String, LspClient>>>,
    /// 已检测到的语言
    detected_languages: Vec<LanguageServerConfig>,
}
```

### Plugin 实现

```rust
impl Plugin for LspToolProvider {
    fn metadata(&self) -> &PluginMetadata { &self.metadata }

    fn init(&mut self, _config: &ScodeConfig) -> Result<()> {
        let cwd = std::env::current_dir()?;
        self.root_path = Some(cwd.clone());

        // 扫描项目文件，检测使用的语言
        self.detected_languages = detect_languages(&cwd);
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        // 对每个检测到的语言，尝试启动 language server
        let root = self.root_path.clone().unwrap();
        let root_uri = Url::from_file_path(&root).unwrap();

        for config in &self.detected_languages {
            match LspClient::start(config.clone(), root_uri.clone()).await {
                Ok(client) => {
                    self.clients.write().unwrap()
                        .insert(config.language_id.clone(), client);
                    tracing::info!("Started {} for {}", config.command, config.language_id);
                }
                Err(e) => {
                    // Graceful degradation: warn 但不终止
                    tracing::warn!(
                        "Failed to start {} for {}: {}",
                        config.command, config.language_id, e
                    );
                }
            }
        }
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        // 关闭所有 language server
        let mut clients = self.clients.write().unwrap();
        for (lang, client) in clients.drain() {
            if let Err(e) = client.shutdown().await {
                tracing::warn!("Failed to shutdown {} LSP: {}", lang, e);
            }
        }
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        let clients = self.clients.read().unwrap();
        if clients.is_empty() && !self.detected_languages.is_empty() {
            HealthStatus::Degraded("No LSP servers running".to_string())
        } else {
            HealthStatus::Healthy
        }
    }
}
```

### ToolProvider 实现要点

```rust
impl ToolProvider for LspToolProvider {
    fn tools(&self) -> Vec<ToolDefinition> {
        vec![
            // lsp_goto_definition, lsp_find_references, lsp_diagnostics
            // 见上方工具定义 JSON
        ]
    }

    async fn execute(&self, tool_name: &str, params: Value) -> Result<ToolResult> {
        match tool_name {
            "lsp_goto_definition" => self.exec_goto_definition(params).await,
            "lsp_find_references" => self.exec_find_references(params).await,
            "lsp_diagnostics" => self.exec_diagnostics(params).await,
            _ => Err(ScodeError::ToolError {
                tool: "lsp".to_string(),
                message: format!("Unknown tool: {}", tool_name),
            }),
        }
    }
}
```

### 语言检测逻辑

```rust
/// 扫描项目根目录，检测使用的编程语言
fn detect_languages(root: &Path) -> Vec<LanguageServerConfig> {
    let configs = default_configs();
    let mut detected = vec![];

    for config in configs {
        // 检查标志性文件
        let has_files = match config.language_id.as_str() {
            "rust" => root.join("Cargo.toml").exists(),
            "typescript" => {
                root.join("tsconfig.json").exists()
                    || root.join("package.json").exists()
            }
            "python" => {
                root.join("pyproject.toml").exists()
                    || root.join("setup.py").exists()
                    || root.join("requirements.txt").exists()
            }
            _ => false,
        };

        if has_files {
            // 检查 language server 是否在 PATH 中
            if which::which(&config.command).is_ok() {
                detected.push(config);
            } else {
                tracing::info!(
                    "{} project detected but {} not found in PATH",
                    config.language_id, config.command
                );
            }
        }
    }

    detected
}
```

## LSP 通信协议

### 消息帧编解码

```
发送:
  Content-Length: 52\r\n
  \r\n
  {"jsonrpc":"2.0","id":1,"method":"initialize",...}

接收:
  Content-Length: 128\r\n
  \r\n
  {"jsonrpc":"2.0","id":1,"result":{"capabilities":{...}}}
```

编码: 将 JSON body 序列化 → 计算字节长度 → 拼接 `Content-Length: <len>\r\n\r\n` 头 → 写入 stdin。

解码: 从 stdout 逐行读取直到遇到空行 → 解析 `Content-Length` 值 → 读取对应字节数 → 反序列化 JSON。

### Initialize 握手流程

```
Client                          Server
  │                               │
  ├── initialize request ────────►│
  │   (capabilities, rootUri)     │
  │                               │
  │◄── initialize response ───────┤
  │   (serverCapabilities)        │
  │                               │
  ├── initialized notification ──►│
  │   (空 params)                 │
  │                               │
  │   ... 正常请求/响应 ...       │
  │                               │
  ├── shutdown request ──────────►│
  │◄── shutdown response ─────────┤
  ├── exit notification ─────────►│
  │                               ✕
```

### 后台消息分发

LspProcess 启动一个后台 tokio task 持续从 stdout 读取消息:

- **Response**（有 id）: 从 pending map 中取出对应的 oneshot sender，发送响应
- **Notification**（无 id）: 处理服务器推送（如 `textDocument/publishDiagnostics`），缓存诊断信息
- **Request**（服务器发起）: 如 `window/workDoneProgress/create`，返回空 response

## 执行流程

```
AI 请求调用 lsp_goto_definition
│
├─ 解析参数: file_path, line, column
├─ 根据 file_path 扩展名确定 language_id
├─ 从 clients map 获取对应 LspClient
│   └─ 不存在 → 返回 "LSP unavailable for <language>"
├─ 构造 textDocument/definition 请求
│   ├─ textDocument: { uri: file_uri }
│   └─ position: { line, character: column }
├─ client.request::<GotoDefinition>(params)
│   ├─ 序列化 JSON-RPC request
│   ├─ 编码 Content-Length 帧
│   ├─ 写入 language server stdin
│   ├─ 等待 pending response（timeout 10s）
│   └─ 反序列化 GotoDefinitionResponse
├─ 转换 Location → 可读格式
└─ 返回 ToolResult {
       success: true,
       output: "Definition found: src/main.rs:42:5"
   }
```

## 验收标准

1. `cargo test -p scode-tool-lsp` 全部通过
2. 在 Rust 项目中 lsp_goto_definition 返回正确的定义位置
3. lsp_find_references 返回引用位置列表
4. lsp_diagnostics 返回诊断信息（error/warning/info 分类）
5. language server 不可用时返回友好错误（而非 panic）
6. Plugin::stop() 正确终止所有 language server 子进程
7. 多 language server 可并行运行
8. JSON-RPC 消息帧编解码正确（Content-Length 头）
9. initialize/initialized 握手成功完成

## 边界与异常

| 场景 | 处理 | 预期 |
|------|------|------|
| language server 未安装 | `which::which()` 失败，跳过 | warn 日志，工具返回 `"rust-analyzer not found in PATH"` |
| 大型项目初始索引中 | 服务器返回部分结果或空结果 | 返回 `"LSP server is initializing, please try again later"` |
| 符号不存在 | 服务器返回空 Location 列表 | ToolResult `{ success: true, output: "No definition found" }` |
| 请求超时（10s） | tokio::time::timeout 包装 | ToolResult `{ success: false, output: "LSP request timed out" }` |
| language server crash | 检测进程退出，尝试重启一次 | 重启成功则继续；再次失败标记为不可用 |
| 文件不存在 | 构造 URI 失败或服务器返回错误 | ToolResult `{ success: false, output: "File not found: <path>" }` |
| 非项目文件 | 服务器可能返回空结果 | ToolResult `{ success: true, output: "No results" }` |
| 服务器返回 JSON-RPC error | 解析 error.message | ToolResult `{ success: false, output: "<error message>" }` |
| 同时请求多个操作 | JSON-RPC id 区分，pending map 并发安全 | 各请求独立返回 |
| Plugin::stop() 期间服务器无响应 | shutdown 超时 5s → kill 进程 | 确保子进程被清理 |

## 实现备注

- `lsp-types` crate 提供完整的 LSP 类型定义（Request/Response/Notification trait），无需手动定义
- JSON-RPC 消息帧编解码需手动实现（`lsp-types` 不含传输层）
- 后台消息读取 task 使用 `tokio::select!` 处理进程退出和消息接收
- language server 的 stderr 输出重定向到 tracing::debug，便于调试
- `which` crate 用于检测可执行文件是否在 PATH 中
- 测试中使用 mock language server（简单的 JSON-RPC echo 进程）验证通信协议
- Phase 0.3+ 可扩展 textDocument/hover、textDocument/codeAction 等工具
