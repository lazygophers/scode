# Phase 0.1 开发 TODO

> 最后更新: 2026-05-02
> 本文件管理 PRD spec 的代码实现执行情况
> 进度详情见 [进度追踪.md](进度追踪.md)

## 状态标记

| 标记 | 含义 | 说明 |
|------|------|------|
| `[ ]` | 待开发 | 前置依赖已全部完成，可立即开发 |
| `[B]` | 阻塞中 | 前置依赖未完成，不可开发 |
| `[~]` | 进行中 | 正在开发 |
| `[x]` | 已完成 | 开发完毕，测试通过 |

**规则：只有前置依赖全部 `[x]` 的任务才可标记为 `[ ]`（待开发）。否则必须为 `[B]`（阻塞）。**

## 当前焦点

**进行中任务**: 无
**下一步**: #32 LLM 调用链端到端串联（修复 boxed 方法 + conversation_loop）, #33 Markdown Renderer 注册
**可并行任务**: #32 和 #33 可并行
**阻塞项**: #34 OpenAI Provider 被 #32 阻塞; #35/#36/#38 被 #37 权限系统阻塞
**状态**: 🔄 Phase 0.1 核心补丁 + Phase 0.2 展开中

---

## TODO 列表

### B1 — 项目脚手架

- [x] #01 项目脚手架 — [spec](specs/01-项目脚手架.md) | 依赖: 无
  - [x] 创建 workspace 根 `Cargo.toml`（11 个 crate members）
  - [x] 创建各 crate 目录及 `Cargo.toml` + `src/lib.rs`
  - [x] 创建 `build.rs`（从 `.version` 读取版本号）
  - [x] 创建 `.gitignore`、`rustfmt.toml`、`clippy.toml`
  - [x] 创建 `.github/workflows/ci.yml`
  - [x] 下载 AGPLv3 LICENSE 文件
  - [x] 验收: `cargo build --workspace` 通过

### B2 — 错误与日志

- [x] #02 错误与日志 — [spec](specs/02-错误与日志.md) | 依赖: #01
  - [x] 实现 `ScodeError` 枚举（9 个变体）
  - [x] 实现 `type Result<T>` 别名
  - [x] 实现 `init_logging()` 日志初始化
  - [x] 验收: `cargo test -p scode-core` 通过

### B3 — 配置系统

- [x] #03 配置模型 — [spec](specs/03-配置模型.md) | 依赖: #01, #02
  - [x] 定义所有配置 struct（ScodeConfig, GeneralConfig, ProviderConfig 等）
  - [x] 实现 Default、from_yaml_str、to_yaml_str
  - [ ] 验收: `cargo test -p scode-config` 通过
- [x] #04 配置加载 — [spec](specs/04-配置加载.md) | 依赖: #01, #02, #03
  - [x] 实现 ConfigLoader（分层加载）
  - [x] 实现 expand_env_vars（`${VAR}` 和 `${VAR:-default}`）
  - [x] 实现 merge_yaml_values（深度合并）
  - [x] 实现 find_project_config（向上查找）
  - [x] 验收: `cargo test -p scode-config` 通过

### B4 — i18n

- [x] #05 i18n 框架 — [spec](specs/05-i18n框架.md) | 依赖: #01, #02, #04
  - [x] 实现 I18n struct + OnceLock 全局单例
  - [x] 实现 t! 宏（无参 + 插值）
  - [x] 编写 zh-CN.yaml 和 en.yaml 翻译文件
  - [x] 实现 YAML 嵌套展平为点分键
  - [x] 验收: `cargo test -p scode-i18n` 通过

### B5 — 插件系统

- [x] #06 插件 trait — [spec](specs/06-插件trait.md) | 依赖: #01, #02, #03
  - [x] 定义 Plugin / LlmProvider / ToolProvider / Renderer trait
  - [x] 定义 PluginType, PluginMetadata, HealthStatus, StreamEvent 等类型
  - [ ] 定义 Message, ContentBlock, Role 基础消息类型
  - [ ] 验收: `cargo check -p scode-plugin` 通过
^- [x] #07 插件注册表 — [spec](specs/07-插件注册表.md) | 依赖: #01, #02, #03, #06
  - [x] 实现 PluginRegistry（注册、查找、过滤）
  - [x] 实现 object-safe wrapper trait（LlmProviderPlugin 等）
  - [x] 实现依赖拓扑排序（petgraph）
  - [x] 实现 init_all / start_all / stop_all 生命周期
  - [x] 验收: `cargo test -p scode-plugin` 通过

### B6 — 消息总线 & ToolUse

^- [x] #08 消息总线 — [spec](specs/08-消息总线.md) | 依赖: #01, #02, #07
  - [x] 定义 BusEvent 枚举（12 种事件）
  - [x] 实现 MessageBus（tokio broadcast）
  - [x] 实现 BusReceiver（lagged 恢复）
  - [x] 验收: `cargo test -p scode-core` 通过
^- [x] #09 ToolUse 协议 — [spec](specs/09-ToolUse协议.md) | 依赖: #01, #02, #07
  - [x] 定义 ParamType / ToolParameter / RichToolDefinition / RichToolResult
  - [x] 实现 to_json_schema / from_json_schema
  - [x] 实现 validate_args 参数验证
  - [x] 验收: `cargo test -p scode-plugin` 通过

### B7 — 消息模型 & Token & 重试（可并行）

^- [x] #10 消息模型 — [spec](specs/10-消息模型.md) | 依赖: #01, #02, #06, #08, #09
  - [x] 扩展 Message（添加 id/timestamp/metadata）
  - [x] 实现便捷构造方法（user/assistant/system/tool_result）
  - [x] 实现 Conversation struct
  - [x] 验收: `cargo test -p scode-plugin` 通过
^- [x] #12 token 计数 — [spec](specs/12-token计数.md) | 依赖: #01, #02, #06, #08, #09
  - [x] 定义 TokenCounter trait
  - [x] 实现 EstimateCounter（chars/4 启发式）
  - [x] 验收: `cargo test -p scode-llm` 通过（注：已移至 scode-plugin 与 #11 合并）
- [x] #14 重试机制 — [spec](specs/14-重试机制.md) | 依赖: #01, #02, #03, #08
  - [x] 实现 RetryPolicy（指数退避 + jitter）
  - [x] 实现 RetryExecutor（async + cancellation）
  - [x] 实现 is_retryable 错误判断
  - [x] 验收: `cargo test -p scode-llm` 通过

### B8 — 上下文 & 滑动窗口（可并行）

^- [x] #11 上下文组装 — [spec](specs/11-上下文组装.md) | 依赖: #01, #02, #06, #10, #12
  - [x] 实现 ContextAssembler（builder 模式）
  - [x] 实现 system prompt 合并逻辑
  - [x] 验收: `cargo test -p scode-plugin` 通过（注：实现位置调整为 scode-plugin 以避免循环依赖）
^- [x] #13 滑动窗口 — [spec](specs/13-滑动窗口.md) | 依赖: #01, #02, #03, #06, #10, #12
  - [x] 定义 ContextTruncator trait
  - [x] 实现 SlidingWindowStrategy（消息数 + token 双重裁剪）
  - [x] 实现工具调用对成对处理
  - [x] 验收: `cargo test -p scode-llm` 通过

### B9~B12 — Anthropic Provider（串行）

- [x] #15 Anthropic HTTP 客户端 — [spec](specs/15-Anthropic-HTTP客户端.md) | 依赖: #01, #02, #03, #06, #11, #13, #14
  - [x] 实现 AnthropicClient（reqwest）
  - [x] 实现 Message → Anthropic API 格式转换
  - [x] 实现错误响应解析
  - [x] 验收: `cargo test -p scode-provider-anthropic` 通过
- [x] #16 Anthropic 流式解析 — [spec](specs/16-Anthropic-流式解析.md) | 依赖: #15
  - [x] 实现 SseParser（SSE 行解析 + 状态机）
  - [x] 实现 parse_stream（Response → Stream\<StreamEvent\>）
  - [x] 实现工具参数 JSON 片段累积
  - [x] 验收: `cargo test -p scode-provider-anthropic` 通过
- [x] #17 Anthropic tool 转换 — [spec](specs/17-Anthropic-tool转换.md) | 依赖: #16
  - [x] 实现 AnthropicToolConverter
  - [x] 实现递归参数类型映射
  - [x] 验收: `cargo test -p scode-provider-anthropic` 通过
- [x] #18 Anthropic Provider 集成 — [spec](specs/18-Anthropic-Provider集成.md) | 依赖: #17
  - [x] 实现 AnthropicProvider（Plugin + LlmProvider）
  - [x] 实现 chat 完整流程（转换 → 重试 → 流式）
  - [x] 实现工厂函数和注册入口
  - [x] 验收: `cargo test -p scode-provider-anthropic` 通过

### B13 — Markdown 渲染

- [x] #19 MD 代码块高亮 — [spec](specs/19-Markdown-代码块高亮.md) | 依赖: #01, #02, #06, #18
  - [x] 实现 MarkdownRenderer（syntect 语法高亮）
  - [x] 实现 RGB → ANSI256 颜色转换
  - [x] 实现代码块边框装饰
  - [x] 验收: `cargo test -p scode-render` 通过
- [x] #20 MD 行内格式 — [spec](specs/20-Markdown-行内格式.md) | 依赖: #19
  - [x] 集成 pulldown-cmark 解析 Markdown AST
  - [x] 实现行内样式（bold/italic/code/link）
  - [x] 实现表格渲染（列对齐 + 边框）
  - [x] 验收: `cargo test -p scode-render` 通过

### B14 — TUI 布局 & Slash 注册（可并行）

- [x] #21 TUI 布局框架 — [spec](specs/21-TUI-布局框架.md) | 依赖: #01, #02, #05, #08, #20
  - [x] 实现 App struct + AppMode
  - [x] 实现三区域布局（Ratatui Layout::vertical）
  - [x] 实现 setup/restore terminal + panic hook
  - [x] 实现 async 事件循环
  - [x] 验收: `cargo test -p scode-tui` 通过
- [x] #26 Slash 命令注册 — [spec](specs/26-Slash命令注册.md) | 依赖: #01, #02, #20
  - [x] 实现 CommandRegistry / CommandDef / CommandHandler trait
  - [x] 实现命令解析器（`/cmd args` 提取）
  - [x] 验收: `cargo test -p scode-cmd` 通过

### B15 — 状态栏 & 内置命令（可并行）

- [x] #22 TUI 状态栏 — [spec](specs/22-TUI-状态栏.md) | 依赖: #21
  - [x] 实现 StatusBarState + StatusIndicator
  - [x] 实现 StatusBarWidget（ratatui Widget）
  - [x] 实现 format_token_count
  - [x] 验收: `cargo test -p scode-tui` 通过
- [x] #27 Slash 内置命令 — [spec](specs/27-Slash内置命令.md) | 依赖: #05, #08, #26
  - [x] 实现 8 个命令 handler
  - [x] 实现 register_builtin_commands
  - [x] 所有文本使用 t! 宏
  - [x] 验收: `cargo test -p scode-cmd` 通过

### B16~B18 — TUI 输入 & 消息流（串行）

- [x] #23 TUI 输入区 — [spec](specs/23-TUI-输入区.md) | 依赖: #22
  - [x] 实现 InputState（编辑 + 历史 + Unicode）
  - [x] 实现 InputWidget
  - [x] 验收: `cargo test -p scode-tui` 通过
- [x] #24 TUI 消息流渲染 — [spec](specs/24-TUI-消息流渲染.md) | 依赖: #23
  - [x] 实现 MessageFlowState + RenderedMessage
  - [x] 实现消息气泡渲染（Unicode box-drawing）
  - [x] 实现流式输出 append
  - [x] 验收: `cargo test -p scode-tui` 通过
- [x] #25 TUI 消息流滚动 — [spec](specs/25-TUI-消息流滚动.md) | 依赖: #24
  - [x] 实现 ScrollState（offset + auto_scroll）
  - [x] 实现滚动条
  - [x] 验收: `cargo test -p scode-tui` 通过

### B19 — 设置页面 & agent.md（可并行）

- [x] #28 TUI 设置页面 — [spec](specs/28-TUI-设置页面.md) | 依赖: #25, #27
  - [x] 实现 SettingsState + SettingsField
  - [x] 实现 4 个 Tab 页的字段构建
  - [x] 实现按键处理（Tab/↑↓/Enter/Esc/Ctrl+S）
  - [x] 实现保存到 config.yaml
  - [x] 验收: `cargo test -p scode-tui` 通过
- [x] #29 agent.md 加载器 — [spec](specs/29-agent-md加载器.md) | 依赖: #01, #02
  - [x] 实现 AgentMdLoader::find（向上查找）
  - [x] 实现 load / load_from
  - [x] 实现文件大小检查（>100KB warn, >1MB error）
  - [x] 验收: `cargo test -p scode-agent-md` 通过

### B20 — 主程序入口

- [x] #30 主程序入口 — [spec](specs/30-主程序入口与启动流程.md) | 依赖: #28, #29
  - [x] 实现 CLI 参数解析（clap）
  - [x] 实现 16 步启动序列
  - [x] 实现主对话循环（slash 分支 + LLM 分支）
  - [x] 实现信号处理（SIGINT/SIGTERM）
  - [x] 验收: `cargo build -p scode` 通过

### B21 — 集成测试

- [x] #31 集成测试与验收 — [spec](specs/31-集成测试与验收.md) | 依赖: #30
  - [x] 编写集成测试（wiremock mock API）
  - [x] 跨平台编译验证
  - [x] 代码质量检查（clippy + fmt）
  - [x] 验收: `cargo test --workspace` 全部通过

### B22 — Phase 0.1 修复（LLM 调用链 + Renderer 注册）

- [ ] #32 LLM 调用链端到端串联 — [spec](specs/32-LLM调用链端到端串联.md) | 依赖: #18, #07, #11, #13, #30
  - [ ] 修复 LlmProviderPlugin::chat_boxed/models_boxed 的 RPITIT 生命周期问题
  - [ ] 修复 ToolProviderPlugin::execute_boxed 的 RPITIT 生命周期问题
  - [ ] conversation_loop.rs 实现完整 LLM 调用链（context 组装 + 滑动窗口 + chat + 流式消费）
  - [ ] 实现 message_flow 更新（用户消息、命令结果、助手流式回复）
  - [ ] 实现 CommandResult::ClearScreen 分支
  - [ ] 验收: `cargo run` 启动后能与 Anthropic API 进行实际多轮对话

- [ ] #33 Markdown Renderer 注册 — [spec](specs/33-Markdown-Renderer注册.md) | 依赖: #19, #20, #30
  - [ ] MarkdownRenderer 实现 Plugin trait
  - [ ] scode-render crate 添加 register_markdown_renderer() 函数
  - [ ] startup.rs 取消注释并调用该注册函数
  - [ ] 验收: `/plugins` 命令列出 renderer-markdown

### B23~B28 — Phase 0.2 编程工具链

- [B] #34 OpenAI Provider — [spec](specs/34-OpenAI-Provider.md) | 依赖: #32
  - [ ] 新建 scode-provider-openai crate
  - [ ] 实现 OpenAI Chat Completions API + SSE + function calling
  - [ ] register_openai() 注册函数
  - [ ] 验收: 配置 OpenAI API key 后可对话

- [ ] #37 权限审批系统 — [spec](specs/37-权限审批系统.md) | 依赖: #06, #07, #08, #09
  - [ ] PermissionManager（auto/ask/deny 三级权限）
  - [ ] TUI 审批弹窗
  - [ ] BusEvent 扩展（PermissionRequest/Response）
  - [ ] 验收: 工具调用时弹出审批框

- [B] #35 文件操作工具 — [spec](specs/35-文件操作工具.md) | 依赖: #37
  - [ ] 新建 scode-tool-fs crate
  - [ ] 工具: read_file, write_file, edit_file, list_directory
  - [ ] 验收: LLM 调用 write_file 创建文件

- [B] #36 Shell 执行工具 — [spec](specs/36-Shell执行工具.md) | 依赖: #37
  - [ ] 新建 scode-tool-shell crate
  - [ ] 工具: execute_command（超时、取消、流式输出）
  - [ ] 验收: LLM 执行 `ls` 返回目录列表

- [B] #38 Git 集成 — [spec](specs/38-Git集成.md) | 依赖: #37
  - [ ] 新建 scode-tool-git crate（git2）
  - [ ] 工具: git_status, git_diff, git_commit, git_log
  - [ ] 验收: LLM 查看 git status 并创建 commit

- [ ] #39 LSP 集成基础 — [spec](specs/39-LSP集成基础.md) | 依赖: #06, #07, #09
  - [ ] 新建 scode-tool-lsp crate
  - [ ] 工具: lsp_goto_definition, lsp_find_references, lsp_diagnostics
  - [ ] 验收: 在 Rust 项目中查询符号定义返回正确位置

---

## 完成统计

| 指标 | 值 |
|------|------|
| 总任务数 | 39 |
| 已完成 `[x]` | 31 |
| 进行中 `[~]` | 0 |
| 待开发 `[ ]` | 4 (#32, #33, #37, #39) |
| 阻塞中 `[B]` | 4 (#34, #35, #36, #38) |
| 完成率 | 79% |
| 启动日期 | 2026-05-02 |
| Phase 0.1 完成日期 | 待 #32, #33 完成 |
