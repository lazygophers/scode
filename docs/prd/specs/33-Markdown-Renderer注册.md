# 33-Markdown-Renderer注册

## 元信息
- 依赖: [06-插件trait, 07-插件注册表, 19-Markdown-代码块高亮, 20-Markdown-行内格式, 30-主程序入口与启动流程]
- 产出:
  - `crates/scode-render/src/lib.rs`（修改，添加注册函数）
  - `crates/scode/src/startup.rs`（修改，调用注册函数）
- 预计代码行数: ~30
- 验收命令: `cargo build -p scode && cargo test -p scode-render`

## 目标

将已实现的 `MarkdownRenderer`（spec 19-20）注册为 `PluginRegistry` 中的 Renderer 插件，使 TUI 消息流渲染能通过插件系统调用 Markdown 渲染能力。

## 约束

- MUST: `scode-render` crate 提供 `pub fn register_markdown_renderer(registry: &mut PluginRegistry) -> Result<()>`
- MUST: `MarkdownRenderer` 实现 `Plugin` trait（metadata, init, start, stop, health）
- MUST: `startup.rs` 步骤 7 在 provider 注册后调��� `register_markdown_renderer()`
- MUST: `/plugins` 命令列出 `renderer-markdown`
- MUST NOT: ���改 `MarkdownRenderer` 的渲染逻辑
- 只修改以��文件: `crates/scode-render/src/lib.rs`, `crates/scode-render/src/markdown.rs`（如需添加 Plugin impl）, `crates/scode/src/startup.rs`

## 实现

### 1. MarkdownRenderer 实现 Plugin trait

```rust
// crates/scode-render/src/markdown.rs

impl Plugin for MarkdownRenderer {
    fn metadata(&self) -> &PluginMetadata {
        &self.metadata
    }

    fn init(&mut self, _config: &ScodeConfig) -> Result<()> {
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}
```

### 2. 注册函数

```rust
// crates/scode-render/src/lib.rs

pub fn register_markdown_renderer(registry: &mut PluginRegistry) -> Result<()> {
    let renderer = MarkdownRenderer::new();
    registry.register_renderer("renderer-markdown", Box::new(renderer))
}
```

### 3. startup.rs 调用

```rust
// crates/scode/src/startup.rs 步骤 7

// renderer-markdown
if let Err(e) = scode_render::register_markdown_renderer(&mut registry) {
    warn!("Failed to register Markdown renderer: {e}");
}
```

## 验收标准

1. `cargo build -p scode` 编译成功
2. `cargo test -p scode-render` 全部通过
3. `cargo run` 启动后 `/plugins` 列出 `renderer-markdown`
4. 对话中代码块有语法高亮渲染（需 spec #32 LLM 调用链完成后验证）

## 边界与异常

| 场景 | 处理 | 预期 |
|------|------|------|
| 注册失败 | warn 日志，继续启动 | 渲染降级为纯文本 |
| syntect 加载主题失败 | 使用内置默认主题 | 基础语法高亮仍可用 |
