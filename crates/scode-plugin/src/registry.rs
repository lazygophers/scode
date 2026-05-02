//! 插件注册表和生命周期管理
//!
//! 提供 `PluginRegistry` 用于统一管理插件的注册、查找、依赖排序和生命周期。
//! 使用 enum dispatch（`PluginInstance`）解决 async trait 的 object safety 问题。

use std::collections::HashMap;
use std::pin::Pin;

use futures_core::Stream;
use petgraph::algo::toposort;
use petgraph::graph::DiGraph;
use tracing::{debug, error, info, warn};

use scode_config::ScodeConfig;
use scode_core::Result;

use crate::traits::{LlmProvider, Plugin, Renderer, ToolProvider};
use crate::types::{
    ChatOptions, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType, RenderedLine,
    StreamEvent, ToolDefinition, ToolResult,
};

// ──────────────────────────────────────────
// 类型别名：简化复杂 boxed future 类型
// ──────────────────────────────────────────

/// LLM chat 返回的流类型
type LlmStream = Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>;

/// chat_boxed 返回的 Future 类型
type ChatBoxedFuture = Pin<
    Box<
        dyn std::future::Future<Output = Result<LlmStream>> + Send + 'static,
    >,
>;

/// models_boxed 返回的 Future 类型
type ModelsBoxedFuture = Pin<
    Box<dyn std::future::Future<Output = Result<Vec<ModelInfo>>> + Send + 'static>,
>;

/// execute_boxed 返回的 Future 类型
type ExecuteBoxedFuture = Pin<
    Box<dyn std::future::Future<Output = Result<ToolResult>> + Send + 'static>,
>;

// ──────────────────────────────────────────
// 插件状态机
// ──────────────────────────────────────────

/// 插件生命周期状态
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginState {
    /// 已注册，尚未初始化
    Registered,
    /// 已初始化，尚未启动
    Initialized,
    /// 运行中
    Running,
    /// 已停止
    Stopped,
    /// 错误状态（init/start/stop 失败）
    Failed,
}

impl std::fmt::Display for PluginState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PluginState::Registered => write!(f, "Registered"),
            PluginState::Initialized => write!(f, "Initialized"),
            PluginState::Running => write!(f, "Running"),
            PluginState::Stopped => write!(f, "Stopped"),
            PluginState::Failed => write!(f, "Failed"),
        }
    }
}

// ──────────────────────────────────────────
// Object-safe trait wrappers
// ──────────────────────────────────────────

/// Object-safe 版本的 LlmProvider。
///
/// 原始 `LlmProvider` trait 因 RPITIT 不满足 object safety，
/// 此 trait 使用 `Pin<Box<dyn Future>>` 替代 `impl Future`。
///
/// 注意：由于 Rust 生命周期规则，这些方法需要 'static 返回。
/// 实现时必须克隆必要的数据到 async 块中。
pub trait LlmProviderPlugin: Plugin {
    /// 发送聊天请求（boxed future 版本）
    fn chat_boxed(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<
                        std::pin::Pin<
                            Box<
                                dyn futures_core::Stream<Item = Result<StreamEvent>>
                                    + Send
                                    + 'static,
                            >,
                        >,
                    >,
                > + Send
                + 'static,
        >,
    >;

    /// 查询支持的模型列表（boxed future 版本）
    fn models_boxed(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<ModelInfo>>> + Send + 'static>>;

    /// 估算文本的 token 数量
    fn count_tokens(&self, text: &str) -> Result<usize>;
}

/// 为所有 `LlmProvider` 实现者自动实现 `LlmProviderPlugin`。
///
/// TODO: 由于 RPITIT 生命周期的复杂性，当前实现返回 NotImplemented。
/// 后续需要通过 Arc/clone 或重新设计 trait 来正确实现。
impl<T: LlmProvider> LlmProviderPlugin for T {
    fn chat_boxed(
        &self,
        _messages: &[Message],
        _options: &ChatOptions,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<
                        std::pin::Pin<
                            Box<
                                dyn futures_core::Stream<Item = Result<StreamEvent>>
                                    + Send
                                    + 'static,
                            >,
                        >,
                    >,
                > + Send
                + 'static,
        >,
    > {
        Box::pin(async {
            Err(scode_core::ScodeError::PluginError {
                plugin: "LlmProviderPlugin".to_string(),
                message: "chat_boxed requires Arc<Self> pattern (TODO)".to_string(),
                source: None,
            })
        })
    }

    fn models_boxed(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<ModelInfo>>> + Send + 'static>>
    {
        Box::pin(async {
            Err(scode_core::ScodeError::PluginError {
                plugin: "LlmProviderPlugin".to_string(),
                message: "models_boxed requires Arc<Self> pattern (TODO)".to_string(),
                source: None,
            })
        })
    }

    fn count_tokens(&self, text: &str) -> Result<usize> {
        LlmProvider::count_tokens(self, text)
    }
}

/// Object-safe 版本的 ToolProvider。
///
/// 注意：由于 Rust 生命周期规则，execute_boxed 需要 'static 返回。
/// 实现时必须克隆必要的数据到 async 块中。
pub trait ToolProviderPlugin: Plugin {
    /// 列出所有工具定义
    fn tools(&self) -> Vec<ToolDefinition>;

    /// 执行工具（boxed future 版本）
    fn execute_boxed(
        &self,
        tool_name: &str,
        params: serde_json::Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<ToolResult>> + Send + 'static>>;
}

/// 为所有 `ToolProvider` 实现者自动实现 `ToolProviderPlugin`。
///
/// TODO: 由于 RPITIT 生命周期的复杂性，当前 execute_boxed 返回 NotImplemented。
impl<T: ToolProvider> ToolProviderPlugin for T {
    fn tools(&self) -> Vec<ToolDefinition> {
        ToolProvider::tools(self)
    }

    fn execute_boxed(
        &self,
        _tool_name: &str,
        _params: serde_json::Value,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<ToolResult>> + Send + 'static>>
    {
        Box::pin(async {
            Err(scode_core::ScodeError::PluginError {
                plugin: "ToolProviderPlugin".to_string(),
                message: "execute_boxed requires Arc<Self> pattern (TODO)".to_string(),
                source: None,
            })
        })
    }
}

/// Object-safe 版本的 Renderer。
pub trait RendererPlugin: Plugin {
    /// 渲染内容为带样式的行
    fn render(&self, content: &str) -> Vec<RenderedLine>;

    /// 返回支持的格式列表
    fn supported_formats(&self) -> Vec<String>;
}

/// 为所有 `Renderer` 实现者自动实现 `RendererPlugin`。
impl<T: Renderer> RendererPlugin for T {
    fn render(&self, content: &str) -> Vec<RenderedLine> {
        Renderer::render(self, content)
    }

    fn supported_formats(&self) -> Vec<String> {
        Renderer::supported_formats(self)
    }
}

// ──────────────────────────────────────────
// 类型擦除插件实例
// ──────────────────────────────────────────

/// 使用 enum dispatch 存储不同 trait 的插件实例。
pub enum PluginInstance {
    /// 纯 Plugin（Knowledge、Extension 等无额外 trait 的插件）
    Base(Box<dyn Plugin>),
    /// LLM 服务提供者
    Llm(Box<dyn LlmProviderPlugin>),
    /// 工具提供者
    Tool(Box<dyn ToolProviderPlugin>),
    /// 渲染器
    Render(Box<dyn RendererPlugin>),
}

impl PluginInstance {
    /// 获取内部 Plugin trait 的不可变引用
    pub fn as_plugin(&self) -> &dyn Plugin {
        match self {
            PluginInstance::Base(p) => p.as_ref(),
            PluginInstance::Llm(p) => p.as_ref(),
            PluginInstance::Tool(p) => p.as_ref(),
            PluginInstance::Render(p) => p.as_ref(),
        }
    }

    /// 获取内部 Plugin trait 的可变引用
    pub fn as_plugin_mut(&mut self) -> &mut dyn Plugin {
        match self {
            PluginInstance::Base(p) => p.as_mut(),
            PluginInstance::Llm(p) => p.as_mut(),
            PluginInstance::Tool(p) => p.as_mut(),
            PluginInstance::Render(p) => p.as_mut(),
        }
    }
}

// ──────────────────────────────────────────
// PluginEntry
// ──────────────────────────────────────────

/// 注册表中的单个插件条目
pub struct PluginEntry {
    /// 插件元数据（注册时从 Plugin::metadata() 克隆）
    pub metadata: PluginMetadata,
    /// 当前生命周期状态
    pub state: PluginState,
    /// 插件实例
    pub instance: PluginInstance,
}

// ──────────────────────────────────────────
// PluginRegistry
// ──────────────────────────────────────────

/// 插件注册表
///
/// 统一管理所有插件的注册、查找、生命周期和健康检查。
pub struct PluginRegistry {
    /// 以插件名为 key 的插件条目表
    entries: HashMap<String, PluginEntry>,
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginRegistry {
    /// 创建空的注册表
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// 注册一个插件实例
    ///
    /// 从 `instance` 中读取 metadata，以 `metadata.name` 为 key 存入。
    /// 初始状态为 `PluginState::Registered`。
    pub fn register(&mut self, instance: PluginInstance) -> Result<()> {
        let metadata = instance.as_plugin().metadata().clone();
        let name = metadata.name.clone();

        if self.entries.contains_key(&name) {
            return Err(scode_core::ScodeError::PluginError {
                plugin: name.clone(),
                message: format!("plugin '{}' is already registered", name),
                source: None,
            });
        }

        debug!(plugin = %name, "registering plugin");

        self.entries.insert(
            name,
            PluginEntry {
                metadata,
                state: PluginState::Registered,
                instance,
            },
        );

        Ok(())
    }

    /// 按名称查找插件条目
    pub fn get(&self, name: &str) -> Option<&PluginEntry> {
        self.entries.get(name)
    }

    /// 按名称查找插件条目（可变引用）
    pub fn get_mut(&mut self, name: &str) -> Option<&mut PluginEntry> {
        self.entries.get_mut(name)
    }

    /// 按类型查找所有匹配的插件名称
    pub fn find_by_type(&self, plugin_type: &PluginType) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.metadata.plugin_type == *plugin_type)
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// 返回所有已注册的插件名称
    pub fn names(&self) -> Vec<&str> {
        self.entries.keys().map(|s| s.as_str()).collect()
    }

    /// 返回已注册插件数量
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 按配置过滤插件
    ///
    /// 规则:
    /// - `disabled` 优先: 在 disabled 列表中的插件一律移除
    /// - `enabled` 为空: 保留所有未被 disabled 的插件
    /// - `enabled` 非空: 只保留 enabled 列表中且不在 disabled 中的插件
    pub fn apply_filter(&mut self, config: &ScodeConfig) {
        let plugin_config = &config.plugins;

        let names_to_remove: Vec<String> = self
            .entries
            .keys()
            .filter(|name| {
                // disabled 黑名单优先
                if plugin_config.disabled.contains(name) {
                    return true;
                }
                // enabled 非空时，不在白名单中的也移除
                if !plugin_config.enabled.is_empty() && !plugin_config.enabled.contains(name) {
                    return true;
                }
                false
            })
            .cloned()
            .collect();

        for name in &names_to_remove {
            info!(plugin = %name, "filtered out by configuration");
            self.entries.remove(name);
        }
    }

    /// 初始化所有已注册插件（按依赖拓扑排序）
    pub fn init_all(&mut self, config: &ScodeConfig) -> Result<()> {
        let order = self.topological_sort()?;
        let mut failed: Vec<String> = Vec::new();

        for name in &order {
            let entry = match self.entries.get_mut(name) {
                Some(e) => e,
                None => continue,
            };

            if entry.state != PluginState::Registered {
                debug!(
                    plugin = %name,
                    state = %entry.state,
                    "skipping init: not in Registered state"
                );
                continue;
            }

            debug!(plugin = %name, "initializing plugin");

            match entry.instance.as_plugin_mut().init(config) {
                Ok(()) => {
                    entry.state = PluginState::Initialized;
                    info!(plugin = %name, "plugin initialized");
                }
                Err(e) => {
                    error!(plugin = %name, error = %e, "plugin init failed");
                    entry.state = PluginState::Failed;
                    failed.push(name.clone());
                }
            }
        }

        if failed.is_empty() {
            Ok(())
        } else {
            Err(scode_core::ScodeError::PluginError {
                plugin: "registry".to_string(),
                message: format!(
                    "failed to initialize {} plugin(s): {}",
                    failed.len(),
                    failed.join(", ")
                ),
                source: None,
            })
        }
    }

    /// 启动所有已初始化插件（按依赖拓扑排序）
    pub fn start_all(&mut self) -> Result<()> {
        let order = self.topological_sort()?;
        let mut failed: Vec<String> = Vec::new();

        for name in &order {
            let entry = match self.entries.get_mut(name) {
                Some(e) => e,
                None => continue,
            };

            if entry.state != PluginState::Initialized {
                debug!(
                    plugin = %name,
                    state = %entry.state,
                    "skipping start: not in Initialized state"
                );
                continue;
            }

            debug!(plugin = %name, "starting plugin");

            match entry.instance.as_plugin_mut().start() {
                Ok(()) => {
                    entry.state = PluginState::Running;
                    info!(plugin = %name, "plugin started");
                }
                Err(e) => {
                    error!(plugin = %name, error = %e, "plugin start failed");
                    entry.state = PluginState::Failed;
                    failed.push(name.clone());
                }
            }
        }

        if failed.is_empty() {
            Ok(())
        } else {
            Err(scode_core::ScodeError::PluginError {
                plugin: "registry".to_string(),
                message: format!(
                    "failed to start {} plugin(s): {}",
                    failed.len(),
                    failed.join(", ")
                ),
                source: None,
            })
        }
    }

    /// 停止所有运行中插件（按依赖逆序）
    pub fn stop_all(&mut self) -> Result<()> {
        let order = self.topological_sort()?;
        let mut failed: Vec<String> = Vec::new();

        // 逆序停止：被依赖的插件最后停止
        for name in order.iter().rev() {
            let entry = match self.entries.get_mut(name) {
                Some(e) => e,
                None => continue,
            };

            if entry.state != PluginState::Running {
                debug!(
                    plugin = %name,
                    state = %entry.state,
                    "skipping stop: not in Running state"
                );
                continue;
            }

            debug!(plugin = %name, "stopping plugin");

            match entry.instance.as_plugin_mut().stop() {
                Ok(()) => {
                    entry.state = PluginState::Stopped;
                    info!(plugin = %name, "plugin stopped");
                }
                Err(e) => {
                    error!(plugin = %name, error = %e, "plugin stop failed");
                    entry.state = PluginState::Failed;
                    failed.push(name.clone());
                }
            }
        }

        if failed.is_empty() {
            Ok(())
        } else {
            Err(scode_core::ScodeError::PluginError {
                plugin: "registry".to_string(),
                message: format!(
                    "failed to stop {} plugin(s): {}",
                    failed.len(),
                    failed.join(", ")
                ),
                source: None,
            })
        }
    }

    /// 查询所有插件的健康状态
    ///
    /// 返回 `(插件名, HealthStatus)` 列表。
    /// 只查询状态为 `Running` 的插件。
    pub fn health_check(&self) -> Vec<(&str, HealthStatus)> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.state == PluginState::Running)
            .map(|(name, entry)| {
                let status = entry.instance.as_plugin().health();
                (name.as_str(), status)
            })
            .collect()
    }

    /// 获取指定名称的 LlmProviderPlugin 引用
    ///
    /// 仅当该插件是 `PluginInstance::Llm` 变体且状态为 `Running` 时返回 Some。
    pub fn get_llm_provider(&self, name: &str) -> Option<&dyn LlmProviderPlugin> {
        let entry = self.entries.get(name)?;
        if entry.state != PluginState::Running {
            return None;
        }
        match &entry.instance {
            PluginInstance::Llm(p) => Some(p.as_ref()),
            _ => None,
        }
    }

    /// 获取所有 ToolProviderPlugin 引用
    ///
    /// 返回所有 `PluginInstance::Tool` 变体且状态为 `Running` 的工具提供者。
    pub fn get_tool_providers(&self) -> Vec<&dyn ToolProviderPlugin> {
        self.entries
            .values()
            .filter(|entry| entry.state == PluginState::Running)
            .filter_map(|entry| match &entry.instance {
                PluginInstance::Tool(p) => Some(p.as_ref()),
                _ => None,
            })
            .collect()
    }

    /// 获取指定格式对应的 RendererPlugin 引用
    ///
    /// 遍历所有 `PluginInstance::Render` 变体且状态为 `Running` 的渲染器，
    /// 返回第一个 `supported_formats()` 包含 `format` 的渲染器。
    pub fn get_renderer(&self, format: &str) -> Option<&dyn RendererPlugin> {
        self.entries
            .values()
            .filter(|entry| entry.state == PluginState::Running)
            .find_map(|entry| match &entry.instance {
                PluginInstance::Render(p) => {
                    if p.supported_formats().iter().any(|f| f == format) {
                        Some(p.as_ref())
                    } else {
                        None
                    }
                }
                _ => None,
            })
    }

    /// 计算依赖拓扑排序
    ///
    /// 使用 petgraph 构建有向图:
    /// - 每个已注册插件为一个节点
    /// - 如果 A 依赖 B，则添加边 B -> A（B 应先于 A 初始化）
    ///
    /// 返回拓扑排序后的插件名列表（依赖在前，依赖者在后）。
    fn topological_sort(&self) -> Result<Vec<String>> {
        let mut graph = DiGraph::<&str, ()>::new();
        let mut node_map: HashMap<&str, petgraph::graph::NodeIndex> = HashMap::new();

        // 添加所有已注册插件为节点
        for name in self.entries.keys() {
            let idx = graph.add_node(name.as_str());
            node_map.insert(name.as_str(), idx);
        }

        // 添加依赖边
        for (name, entry) in &self.entries {
            let dependent_idx = node_map[name.as_str()];
            for dep_name in &entry.metadata.dependencies {
                match node_map.get(dep_name.as_str()) {
                    Some(&dep_idx) => {
                        // dep_name -> name（依赖先初始化）
                        graph.add_edge(dep_idx, dependent_idx, ());
                    }
                    None => {
                        warn!(
                            plugin = %name,
                            dependency = %dep_name,
                            "dependency not found in registry, ignoring"
                        );
                    }
                }
            }
        }

        // 拓扑排序
        match toposort(&graph, None) {
            Ok(sorted) => {
                let names: Vec<String> = sorted
                    .into_iter()
                    .map(|idx| graph[idx].to_string())
                    .collect();
                Ok(names)
            }
            Err(err) => {
                // 检测循环依赖
                // Cycle 包含一个节点索引，表示循环中的某个节点
                let node_id = err.node_id();
                let node_name = graph[node_id].to_string();

                Err(scode_core::ScodeError::PluginError {
                    plugin: "registry".to_string(),
                    message: format!(
                        "circular dependency detected involving plugin: {}",
                        node_name
                    ),
                    source: None,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::{GeneralConfig, PluginConfig};
    use std::cell::RefCell;

    // ──────────────────────────────────────────
    // Mock Plugin 实现
    // ──────────────────────────────────────────

    #[derive(Debug, Clone)]
    struct MockPluginConfig {
        name: String,
        plugin_type: PluginType,
        dependencies: Vec<String>,
        init_fail: bool,
        start_fail: bool,
        stop_fail: bool,
    }

    struct MockPlugin {
        config: MockPluginConfig,
        metadata: PluginMetadata,
    }

    impl MockPlugin {
        fn new(name: &str) -> Self {
            Self::with_config(MockPluginConfig {
                name: name.to_string(),
                plugin_type: PluginType::Extension,
                dependencies: Vec::new(),
                init_fail: false,
                start_fail: false,
                stop_fail: false,
            })
        }

        fn with_config(config: MockPluginConfig) -> Self {
            let plugin_type = config.plugin_type.clone();
            let metadata = PluginMetadata {
                name: config.name.clone(),
                version: "0.1.0".to_string(),
                plugin_type,
                description: "Mock plugin".to_string(),
                author: "Test".to_string(),
                dependencies: config.dependencies.clone(),
            };

            Self { config, metadata }
        }

        fn with_type(mut self, plugin_type: PluginType) -> Self {
            self.config.plugin_type = plugin_type.clone();
            self.metadata.plugin_type = plugin_type;
            self
        }

        fn with_deps(mut self, deps: Vec<&str>) -> Self {
            self.config.dependencies = deps.iter().map(|s| s.to_string()).collect();
            self.metadata.dependencies = self.config.dependencies.clone();
            self
        }

        fn with_init_fail(mut self) -> Self {
            self.config.init_fail = true;
            self
        }

        fn with_start_fail(mut self) -> Self {
            self.config.start_fail = true;
            self
        }

        fn with_stop_fail(mut self) -> Self {
            self.config.stop_fail = true;
            self
        }
    }

    impl Plugin for MockPlugin {
        fn metadata(&self) -> &PluginMetadata {
            &self.metadata
        }

        fn init(&mut self, _config: &ScodeConfig) -> Result<()> {
            if self.config.init_fail {
                return Err(scode_core::ScodeError::PluginError {
                    plugin: self.metadata.name.clone(),
                    message: "init failed".to_string(),
                    source: None,
                });
            }
            Ok(())
        }

        fn start(&mut self) -> Result<()> {
            if self.config.start_fail {
                return Err(scode_core::ScodeError::PluginError {
                    plugin: self.metadata.name.clone(),
                    message: "start failed".to_string(),
                    source: None,
                });
            }
            Ok(())
        }

        fn stop(&mut self) -> Result<()> {
            if self.config.stop_fail {
                return Err(scode_core::ScodeError::PluginError {
                    plugin: self.metadata.name.clone(),
                    message: "stop failed".to_string(),
                    source: None,
                });
            }
            Ok(())
        }

        fn health(&self) -> HealthStatus {
            HealthStatus::Healthy
        }
    }

    // ──────────────────────────────────────────
    // 测试辅助函数
    // ──────────────────────────────────────────

    fn default_config() -> ScodeConfig {
        use scode_config::RetryConfig;
        use std::collections::HashMap;

        ScodeConfig {
            general: GeneralConfig::default(),
            providers: HashMap::new(),
            context: Default::default(),
            retry: RetryConfig::default(),
            plugins: PluginConfig {
                enabled: vec![],
                disabled: vec![],
                plugin_dir: None,
            },
            keybindings: Default::default(),
        }
    }

    fn config_with_enabled(enabled: Vec<&str>) -> ScodeConfig {
        let mut config = default_config();
        config.plugins.enabled = enabled.iter().map(|s| s.to_string()).collect();
        config
    }

    fn config_with_disabled(disabled: Vec<&str>) -> ScodeConfig {
        let mut config = default_config();
        config.plugins.disabled = disabled.iter().map(|s| s.to_string()).collect();
        config
    }

    // ──────────────────────────────────────────
    // 注册测试
    // ──────────────────────────────────────────

    #[test]
    fn test_register_plugin() {
        let mut registry = PluginRegistry::new();
        let plugin = MockPlugin::new("test-plugin");
        registry
            .register(PluginInstance::Base(Box::new(plugin)))
            .unwrap();

        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());

        let entry = registry.get("test-plugin").unwrap();
        assert_eq!(entry.metadata.name, "test-plugin");
        assert_eq!(entry.state, PluginState::Registered);
    }

    #[test]
    fn test_register_duplicate_fails() {
        let mut registry = PluginRegistry::new();
        let p1 = MockPlugin::new("dup");
        let p2 = MockPlugin::new("dup");

        registry
            .register(PluginInstance::Base(Box::new(p1)))
            .unwrap();
        let result = registry.register(PluginInstance::Base(Box::new(p2)));

        assert!(result.is_err());
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn test_register_multiple_plugins() {
        let mut registry = PluginRegistry::new();
        for i in 0..5 {
            let plugin = MockPlugin::new(&format!("plugin-{}", i));
            registry
                .register(PluginInstance::Base(Box::new(plugin)))
                .unwrap();
        }

        assert_eq!(registry.len(), 5);
        let names = registry.names();
        assert_eq!(names.len(), 5);
    }

    // ──────────────────────────────────────────
    // 查找测试
    // ──────────────────────────────────────────

    #[test]
    fn test_get_nonexistent() {
        let registry = PluginRegistry::new();
        assert!(registry.get("nope").is_none());
    }

    #[test]
    fn test_find_by_type() {
        let mut registry = PluginRegistry::new();

        let ext1 = MockPlugin::new("ext-1").with_type(PluginType::Extension);
        let ext2 = MockPlugin::new("ext-2").with_type(PluginType::Extension);
        let tool1 = MockPlugin::new("tool-1").with_type(PluginType::Tool);

        registry
            .register(PluginInstance::Base(Box::new(ext1)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(ext2)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(tool1)))
            .unwrap();

        let extensions = registry.find_by_type(&PluginType::Extension);
        assert_eq!(extensions.len(), 2);

        let tools = registry.find_by_type(&PluginType::Tool);
        assert_eq!(tools.len(), 1);

        let renderers = registry.find_by_type(&PluginType::Renderer);
        assert!(renderers.is_empty());
    }

    // ──────────────────────────────────────────
    // 过滤测试
    // ──────────────────────────────────────────

    #[test]
    fn test_filter_disabled() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("c"))))
            .unwrap();

        let config = config_with_disabled(vec!["b"]);
        registry.apply_filter(&config);

        assert_eq!(registry.len(), 2);
        assert!(registry.get("a").is_some());
        assert!(registry.get("b").is_none());
        assert!(registry.get("c").is_some());
    }

    #[test]
    fn test_filter_enabled_whitelist() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("c"))))
            .unwrap();

        let config = config_with_enabled(vec!["a", "c"]);
        registry.apply_filter(&config);

        assert_eq!(registry.len(), 2);
        assert!(registry.get("a").is_some());
        assert!(registry.get("b").is_none());
        assert!(registry.get("c").is_some());
    }

    #[test]
    fn test_filter_disabled_overrides_enabled() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();

        let mut config = default_config();
        config.plugins.enabled = vec!["a".to_string(), "b".to_string()];
        config.plugins.disabled = vec!["b".to_string()];
        registry.apply_filter(&config);

        assert_eq!(registry.len(), 1);
        assert!(registry.get("a").is_some());
        assert!(registry.get("b").is_none());
    }

    #[test]
    fn test_filter_empty_config_keeps_all() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();

        let config = default_config();
        registry.apply_filter(&config);

        assert_eq!(registry.len(), 2);
    }

    // ──────────────────────────────────────────
    // 生命周期测试
    // ──────────────────────────────────────────

    #[test]
    fn test_init_all_success() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();

        assert_eq!(registry.get("a").unwrap().state, PluginState::Initialized);
        assert_eq!(registry.get("b").unwrap().state, PluginState::Initialized);
    }

    #[test]
    fn test_init_all_partial_failure() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("ok"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(
                MockPlugin::new("fail").with_init_fail(),
            )))
            .unwrap();

        let config = default_config();
        let result = registry.init_all(&config);

        // 聚合错误
        assert!(result.is_err());
        // ok 插件仍然成功初始化
        assert_eq!(registry.get("ok").unwrap().state, PluginState::Initialized);
        // fail 插件标记为 Failed
        assert_eq!(registry.get("fail").unwrap().state, PluginState::Failed);
    }

    #[test]
    fn test_start_all_success() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();
        registry.start_all().unwrap();

        assert_eq!(registry.get("a").unwrap().state, PluginState::Running);
    }

    #[test]
    fn test_start_skips_non_initialized() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        // 不调用 init_all，直接 start
        registry.start_all().unwrap();

        // 保持 Registered 状态
        assert_eq!(registry.get("a").unwrap().state, PluginState::Registered);
    }

    #[test]
    fn test_stop_all_success() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();
        registry.start_all().unwrap();
        registry.stop_all().unwrap();

        assert_eq!(registry.get("a").unwrap().state, PluginState::Stopped);
    }

    #[test]
    fn test_full_lifecycle() {
        let mut registry = PluginRegistry::new();

        let a = MockPlugin::new("a");
        let b = MockPlugin::new("b").with_deps(vec!["a"]);

        registry
            .register(PluginInstance::Base(Box::new(a)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(b)))
            .unwrap();

        let config = default_config();

        // init
        registry.init_all(&config).unwrap();
        assert_eq!(registry.get("a").unwrap().state, PluginState::Initialized);
        assert_eq!(registry.get("b").unwrap().state, PluginState::Initialized);

        // start
        registry.start_all().unwrap();
        assert_eq!(registry.get("a").unwrap().state, PluginState::Running);
        assert_eq!(registry.get("b").unwrap().state, PluginState::Running);

        // health check
        let healths = registry.health_check();
        assert_eq!(healths.len(), 2);
        for (_, status) in &healths {
            assert_eq!(*status, HealthStatus::Healthy);
        }

        // stop
        registry.stop_all().unwrap();
        assert_eq!(registry.get("a").unwrap().state, PluginState::Stopped);
        assert_eq!(registry.get("b").unwrap().state, PluginState::Stopped);
    }

    #[test]
    fn test_stop_partial_failure() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("ok"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(
                MockPlugin::new("fail").with_stop_fail(),
            )))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();
        registry.start_all().unwrap();

        let result = registry.stop_all();
        assert!(result.is_err());

        // ok 插件仍然成功停止
        assert_eq!(registry.get("ok").unwrap().state, PluginState::Stopped);
        // fail 插件标记为 Failed
        assert_eq!(registry.get("fail").unwrap().state, PluginState::Failed);
    }

    // ──────────────────────────────────────────
    // 依赖拓扑排序测试
    // ──────────────────────────────────────────

    #[test]
    fn test_topological_sort_no_deps() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();

        let order = registry.topological_sort().unwrap();
        assert_eq!(order.len(), 2);
    }

    #[test]
    fn test_topological_sort_with_deps() {
        let mut registry = PluginRegistry::new();

        // c depends on b, b depends on a
        let a = MockPlugin::new("a");
        let b = MockPlugin::new("b").with_deps(vec!["a"]);
        let c = MockPlugin::new("c").with_deps(vec!["b"]);

        registry
            .register(PluginInstance::Base(Box::new(a)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(b)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(c)))
            .unwrap();

        let order = registry.topological_sort().unwrap();

        // a must come before b, b must come before c
        let pos_a = order.iter().position(|n| n == "a").unwrap();
        let pos_b = order.iter().position(|n| n == "b").unwrap();
        let pos_c = order.iter().position(|n| n == "c").unwrap();

        assert!(pos_a < pos_b);
        assert!(pos_b < pos_c);
    }

    #[test]
    fn test_topological_sort_circular_dependency() {
        let mut registry = PluginRegistry::new();

        let a = MockPlugin::new("a").with_deps(vec!["b"]);
        let b = MockPlugin::new("b").with_deps(vec!["a"]);

        registry
            .register(PluginInstance::Base(Box::new(a)))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(b)))
            .unwrap();

        let result = registry.topological_sort();
        assert!(result.is_err());
    }

    #[test]
    fn test_topological_sort_missing_dep_ignored() {
        let mut registry = PluginRegistry::new();

        let a = MockPlugin::new("a").with_deps(vec!["nonexistent"]);
        registry
            .register(PluginInstance::Base(Box::new(a)))
            .unwrap();

        // 不应报错，仅 warn
        let order = registry.topological_sort().unwrap();
        assert_eq!(order.len(), 1);
        assert_eq!(order[0], "a");
    }

    // ──────────────────────────────────────────
    // 健康检查测试
    // ──────────────────────────────────────────

    #[test]
    fn test_health_check_only_running() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("b"))))
            .unwrap();

        // 只初始化 a
        let config = default_config();
        registry.init_all(&config).unwrap();

        // a 是 Initialized，b 也是 Initialized，都不是 Running
        let healths = registry.health_check();
        assert!(healths.is_empty());

        // 启动
        registry.start_all().unwrap();
        let healths = registry.health_check();
        assert_eq!(healths.len(), 2);
    }

    // ──────────────────────────────────────────
    // LLM/Tool/Renderer 查询测试
    // ──────────────────────────────────────────

    #[test]
    fn test_get_llm_provider_not_running() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        // 未启动，应返回 None
        assert!(registry.get_llm_provider("a").is_none());
    }

    #[test]
    fn test_get_llm_provider_wrong_type() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();
        registry.start_all().unwrap();

        // a 是 Base 类型，不是 Llm
        assert!(registry.get_llm_provider("a").is_none());
    }

    #[test]
    fn test_get_tool_providers_empty() {
        let mut registry = PluginRegistry::new();
        registry
            .register(PluginInstance::Base(Box::new(MockPlugin::new("a"))))
            .unwrap();

        let config = default_config();
        registry.init_all(&config).unwrap();
        registry.start_all().unwrap();

        let providers = registry.get_tool_providers();
        assert!(providers.is_empty());
    }

    #[test]
    fn test_get_renderer_not_found() {
        let registry = PluginRegistry::new();
        assert!(registry.get_renderer("markdown").is_none());
    }

    // ──────────────────────────────────────────
    // Default trait 测试
    // ──────────────────────────────────────────

    #[test]
    fn test_default() {
        let registry = PluginRegistry::default();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
    }

    // ──────────────────────────────────────────
    // PluginState Display 测试
    // ──────────────────────────────────────────

    #[test]
    fn test_plugin_state_display() {
        assert_eq!(format!("{}", PluginState::Registered), "Registered");
        assert_eq!(format!("{}", PluginState::Initialized), "Initialized");
        assert_eq!(format!("{}", PluginState::Running), "Running");
        assert_eq!(format!("{}", PluginState::Stopped), "Stopped");
        assert_eq!(format!("{}", PluginState::Failed), "Failed");
    }
}
