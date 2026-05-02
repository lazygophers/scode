# 28-TUI 设置页面

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型, 04-配置加载, 05-i18n框架, 21-TUI布局框架]
- 产出:
  - `crates/scode-tui/src/settings.rs`（新建）
  - `crates/scode-tui/src/lib.rs`（修改，添加 `pub mod settings;`）
  - `crates/scode-tui/src/app.rs`（修改，`App` 添加 `settings_state` 字段）
  - `crates/scode-tui/src/layout.rs`（修改，`AppMode::Settings` 时渲染设置页面）
  - `crates/scode-tui/src/event.rs`（修改，`AppMode::Settings` 时派发设置页按键）
  - `crates/scode-config/src/lib.rs`（修改，添加 `pub fn save_to_file`）
- 预计代码行数: ~700
- 验收命令: `cargo test -p scode-tui`

## 目标
实现 `/config` 命令触发的交互式设置页面。用户在 TUI 内浏览四个 Tab（常规、模型、插件、快捷键），通过方向键/回车编辑配置项，保存后写入 `~/.scode/config.yaml`。

## 约束
- MUST: `SettingsState` 和 `SettingsField` 实现 `Debug, Clone`
- MUST: 进入设置页面时深拷贝 `ScodeConfig` 作为 `draft_config`，编辑仅修改 draft
- MUST: `Ctrl+S` 保存 `draft_config` 为 YAML 并写入 `~/.scode/config.yaml`
- MUST: `Esc` 退出设置页面时丢弃未保存修改，恢复 `AppMode::Normal`
- MUST: API Key 等敏感字段以 `*` 掩码显示，编辑时明文
- MUST: Tab/Shift+Tab 切换 Tab 页，循环切换
- MUST: 所有用户面文本使用 `scode_i18n::t!` 宏
- MUST: 保存失败时不退出设置页面，在底部显示错误信息
- MUST: 快捷键 Tab 为只读展示（v0.1 不支持编辑）
- MUST NOT: 不修改 `ScodeConfig` 的 struct 定义（属于 spec 03）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-tui/src/settings.rs`, `crates/scode-tui/src/lib.rs`, `crates/scode-tui/src/app.rs`, `crates/scode-tui/src/layout.rs`, `crates/scode-tui/src/event.rs`, `crates/scode-config/src/lib.rs`

## 前置知识

03-配置模型 产出了完整的配置结构体：

```rust
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ScodeConfig {
    pub general: GeneralConfig,
    pub providers: HashMap<String, ProviderConfig>,
    pub context: ContextConfig,
    pub retry: RetryConfig,
    pub plugins: PluginConfig,
    pub keybindings: KeybindingsConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GeneralConfig {
    pub default_model: String,
    pub theme: Theme,
    pub language: String,
    pub log_level: LogLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Theme { Dark, Light }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LogLevel { Trace, Debug, Info, Warn, Error }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub api_key: String,
    pub base_url: Option<String>,
    pub models: Vec<String>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PluginConfig {
    pub enabled: Vec<String>,
    pub disabled: Vec<String>,
    pub plugin_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeybindingsConfig {
    pub send: String,
    pub cancel: String,
    pub exit: String,
    pub scroll_up: String,
    pub scroll_down: String,
    pub new_line: String,
    pub help: String,
}
```

04-配置加载 产出了 `ConfigLoader`（加载逻辑），本 spec 需要新增 `save_to_file` 函数：

```rust
pub struct ConfigLoader { /* ... */ }

impl ConfigLoader {
    pub fn new() -> Self;
    pub fn load(&self) -> Result<ScodeConfig>;
}

pub fn find_project_config(start_dir: &Path) -> Option<PathBuf>;
```

21-TUI布局框架 产出了 `App`、`AppMode` 和 TUI 骨架：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Normal,
    Settings,
    Help,
}

pub struct App {
    pub mode: AppMode,
    pub running: bool,
}

impl App {
    pub fn new() -> Self;
    pub fn quit(&mut self);
    pub fn switch_mode(&mut self, mode: AppMode);
}
```

05-i18n框架 产出了 `t!` 宏：

```rust
// 用法: t!("settings.tab.general") -> "常规"
macro_rules! t {
    ($key:expr) => { scode_i18n::I18n::get($key) };
    ($key:expr, $($k:expr => $v:expr),+) => {
        scode_i18n::I18n::get_with($key, &[$(($k, $v)),+])
    };
}
```

## 文件清单

| 文件 | 操作 | 说明 |
|------|------|------|
| `crates/scode-tui/src/settings.rs` | 新建 | `SettingsState`、`SettingsField`、渲染与按键逻辑 |
| `crates/scode-tui/src/lib.rs` | 修改 | 添加 `pub mod settings;` |
| `crates/scode-tui/src/app.rs` | 修改 | `App` 添加 `settings_state: Option<SettingsState>` |
| `crates/scode-tui/src/layout.rs` | 修改 | `AppMode::Settings` 分支调用 `render_settings` |
| `crates/scode-tui/src/event.rs` | 修改 | `AppMode::Settings` 分支调用 `handle_settings_key` |
| `crates/scode-config/src/lib.rs` | 修改 | 添加 `pub fn save_to_file` 函数 |

## 数据结构

```rust
// crates/scode-tui/src/settings.rs

use scode_config::model::ScodeConfig;

/// 设置页面的完整状态
#[derive(Debug, Clone)]
pub struct SettingsState {
    /// 当前激活的 Tab 页索引（0-3）
    pub active_tab: usize,
    /// Tab 页标签列表
    pub tabs: Vec<String>,
    /// 当前 Tab 页的字段列表
    pub fields: Vec<SettingsField>,
    /// 当前选中字段索引
    pub selected_field: usize,
    /// 是否正在编辑某字段
    pub editing: bool,
    /// 编辑中的配置副本（保存时写入文件）
    pub draft_config: ScodeConfig,
    /// 进入设置页面时的原始配置（Esc 时恢复）
    pub original_config: ScodeConfig,
    /// 底部状态消息（保存成功/失败提示）
    pub status_message: Option<String>,
}

/// 设置页面中的单个字段
#[derive(Debug, Clone)]
pub enum SettingsField {
    /// 文本输入框
    Text {
        label: String,
        value: String,
        /// 是否以 * 掩码显示（如 API Key）
        masked: bool,
    },
    /// 下拉选择框
    Select {
        label: String,
        options: Vec<String>,
        selected: usize,
    },
    /// 开关切换
    Toggle {
        label: String,
        value: bool,
    },
    /// 只读展示
    ReadOnly {
        label: String,
        value: String,
    },
}
```

## 函数签名

### settings.rs

```rust
impl SettingsState {
    /// 从当前配置创建设置页面状态。
    /// 深拷贝 config 作为 draft_config 和 original_config。
    /// 默认激活第 0 个 Tab（常规），并调用 build_fields 填充字段。
    pub fn new(config: &ScodeConfig) -> Self;

    /// 根据 active_tab 和 draft_config 重新构建 fields 列表。
    /// Tab 0（常规）: default_model(Select), theme(Select), language(Select), log_level(Select)
    /// Tab 1（模型）: 遍历 providers，每个 provider 生成 api_key(Text/masked), base_url(Text), models(ReadOnly)
    /// Tab 2（插件）: 遍历 enabled+disabled 列表，每项生成 Toggle
    /// Tab 3（快捷键）: 遍历 keybindings 各字段，每项生成 ReadOnly
    pub fn build_fields(&mut self);

    /// 切换到指定 Tab 页。重置 selected_field=0, editing=false，重建 fields。
    pub fn switch_tab(&mut self, tab_index: usize);

    /// 切换到下一个 Tab 页（循环）。
    pub fn next_tab(&mut self);

    /// 切换到上一个 Tab 页（循环）。
    pub fn prev_tab(&mut self);

    /// 选中上一个字段。
    pub fn select_prev(&mut self);

    /// 选中下一个字段。
    pub fn select_next(&mut self);

    /// 进入编辑模式。仅对 Text/Select/Toggle 字段有效，ReadOnly 忽略。
    pub fn start_editing(&mut self);

    /// 退出编辑模式。
    pub fn stop_editing(&mut self);

    /// 将当前字段的编辑结果写回 draft_config。
    /// 根据字段类型和 active_tab 确定要修改 draft_config 的哪个字段。
    pub fn apply_field_to_draft(&mut self);

    /// 对 Select 字段切换到下一个选项（循环）。
    pub fn toggle_select(&mut self);

    /// 对 Toggle 字段翻转值。
    pub fn toggle_bool(&mut self);

    /// 对 Text 字段追加一个字符。
    pub fn text_push(&mut self, ch: char);

    /// 对 Text 字段删除末尾字符。
    pub fn text_pop(&mut self);

    /// draft_config 是否与 original_config 不同。
    pub fn has_changes(&self) -> bool;
}

/// 处理设置页面的按键事件。
///
/// 按键映射:
/// - Tab: next_tab
/// - Shift+Tab (BackTab): prev_tab
/// - Up: select_prev
/// - Down: select_next
/// - Enter: 非编辑态 -> start_editing + toggle_select/toggle_bool；编辑态 -> apply + stop
/// - Esc: 编辑态 -> stop_editing（丢弃当前字段修改）；非编辑态 -> 退出设置页面
/// - Ctrl+S: apply + save + 退出设置页面
/// - Char(ch): 编辑态 Text 字段 -> text_push(ch)
/// - Backspace: 编辑态 Text 字段 -> text_pop
///
/// 返回 true 表示应退出设置页面（切回 Normal 模式）。
pub fn handle_settings_key(
    state: &mut SettingsState,
    key: crossterm::event::KeyEvent,
) -> SettingsAction;

/// 设置页面按键处理的返回动作
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    /// 继续停留在设置页面
    Continue,
    /// 保存并退出设置页面
    SaveAndExit,
    /// 不保存，退出设置页面
    CancelAndExit,
}

/// 渲染设置页面到终端帧。
///
/// 布局:
/// ┌─────────── scode 设置 ───────────┐
/// │                                   │
/// │  [常规]  [模型]  [插件]  [快捷键]  │  <- Tab 切换
/// │                                   │
/// │  字段1: [值     ]                 │
/// │  字段2: [值     ]                 │
/// │  ...                              │
/// │                                   │
/// │    [保存(Ctrl+S)]  [取消(Esc)]    │
/// │  状态消息                         │
/// └───────────────────────────────────┘
pub fn render_settings(
    frame: &mut ratatui::Frame,
    area: ratatui::layout::Rect,
    state: &SettingsState,
);
```

### save_to_file（scode-config/src/lib.rs 新增）

```rust
/// 将 ScodeConfig 序列化为 YAML 并写入指定文件。
/// 父目录不存在时自动创建。
/// 写入失败时返回 ScodeError::ConfigError。
pub fn save_to_file(config: &ScodeConfig, path: &Path) -> Result<()>;
```

## 实现步骤

### 步骤 1: 在 scode-config 中添加 save_to_file 函数

- 文件: `crates/scode-config/src/lib.rs`
- 在模块末尾添加:

```rust
use std::path::Path;
use std::fs;
use scode_core::{Result, ScodeError};
use crate::model::ScodeConfig;

/// 将 ScodeConfig 序列化为 YAML 并写入指定文件。
/// 父目录不存在时自动创建。
pub fn save_to_file(config: &ScodeConfig, path: &Path) -> Result<()> {
    // 确保父目录存在
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ScodeError::IoError {
            message: format!("failed to create config directory: {}", e),
            path: Some(parent.to_path_buf()),
            source: Some(e),
        })?;
    }

    // 序列化为 YAML
    let yaml = serde_yaml::to_string(config).map_err(|e| ScodeError::ConfigError {
        message: format!("failed to serialize config to YAML: {}", e),
        source: Some(Box::new(e)),
    })?;

    // 写入文件
    fs::write(path, yaml.as_bytes()).map_err(|e| ScodeError::IoError {
        message: format!("failed to write config file: {}", e),
        path: Some(path.to_path_buf()),
        source: Some(e),
    })?;

    Ok(())
}
```

- 预期结果: `cargo check -p scode-config` 通过

### 步骤 2: 创建 settings.rs — 数据结构与构造

- 文件: `crates/scode-tui/src/settings.rs`（新建）
- 内容:

```rust
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Tabs};
use ratatui::Frame;
use scode_config::model::{
    KeybindingsConfig, LogLevel, PluginConfig, ProviderConfig, ScodeConfig, Theme,
};
use scode_i18n::t;

/// 设置页面的完整状态
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub active_tab: usize,
    pub tabs: Vec<String>,
    pub fields: Vec<SettingsField>,
    pub selected_field: usize,
    pub editing: bool,
    pub draft_config: ScodeConfig,
    pub original_config: ScodeConfig,
    pub status_message: Option<String>,
}

/// 设置页面中的单个字段
#[derive(Debug, Clone)]
pub enum SettingsField {
    Text {
        label: String,
        value: String,
        masked: bool,
    },
    Select {
        label: String,
        options: Vec<String>,
        selected: usize,
    },
    Toggle {
        label: String,
        value: bool,
    },
    ReadOnly {
        label: String,
        value: String,
    },
}

/// 按键处理返回的动作
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    Continue,
    SaveAndExit,
    CancelAndExit,
}

impl SettingsState {
    /// 从当前配置创建设置页面状态
    pub fn new(config: &ScodeConfig) -> Self {
        let tabs = vec![
            t!("settings.tab.general"),
            t!("settings.tab.models"),
            t!("settings.tab.plugins"),
            t!("settings.tab.keybindings"),
        ];
        let mut state = Self {
            active_tab: 0,
            tabs,
            fields: Vec::new(),
            selected_field: 0,
            editing: false,
            draft_config: config.clone(),
            original_config: config.clone(),
            status_message: None,
        };
        state.build_fields();
        state
    }

    /// 根据 active_tab 和 draft_config 重新构建 fields
    pub fn build_fields(&mut self) {
        self.fields = match self.active_tab {
            0 => self.build_general_fields(),
            1 => self.build_model_fields(),
            2 => self.build_plugin_fields(),
            3 => self.build_keybinding_fields(),
            _ => Vec::new(),
        };
    }

    fn build_general_fields(&self) -> Vec<SettingsField> {
        let cfg = &self.draft_config.general;

        // 收集所有 provider 的 models 列表作为 default_model 的候选
        let mut all_models: Vec<String> = self
            .draft_config
            .providers
            .values()
            .flat_map(|p| p.models.iter().cloned())
            .collect();
        all_models.sort();
        all_models.dedup();
        let model_idx = all_models
            .iter()
            .position(|m| m == &cfg.default_model)
            .unwrap_or(0);

        let theme_options = vec!["dark".to_string(), "light".to_string()];
        let theme_idx = match cfg.theme {
            Theme::Dark => 0,
            Theme::Light => 1,
        };

        let lang_options = vec!["zh-CN".to_string(), "en".to_string()];
        let lang_idx = lang_options
            .iter()
            .position(|l| l == &cfg.language)
            .unwrap_or(0);

        let log_options = vec![
            "trace".to_string(),
            "debug".to_string(),
            "info".to_string(),
            "warn".to_string(),
            "error".to_string(),
        ];
        let log_idx = match cfg.log_level {
            LogLevel::Trace => 0,
            LogLevel::Debug => 1,
            LogLevel::Info => 2,
            LogLevel::Warn => 3,
            LogLevel::Error => 4,
        };

        vec![
            SettingsField::Select {
                label: t!("settings.field.default_model"),
                options: all_models,
                selected: model_idx,
            },
            SettingsField::Select {
                label: t!("settings.field.theme"),
                options: theme_options,
                selected: theme_idx,
            },
            SettingsField::Select {
                label: t!("settings.field.language"),
                options: lang_options,
                selected: lang_idx,
            },
            SettingsField::Select {
                label: t!("settings.field.log_level"),
                options: log_options,
                selected: log_idx,
            },
        ]
    }

    fn build_model_fields(&self) -> Vec<SettingsField> {
        let mut fields = Vec::new();
        // 按 key 排序保证稳定顺序
        let mut provider_names: Vec<&String> = self.draft_config.providers.keys().collect();
        provider_names.sort();

        for name in provider_names {
            let provider = &self.draft_config.providers[name];

            fields.push(SettingsField::Text {
                label: format!("{} - API Key", name),
                value: provider.api_key.clone(),
                masked: true,
            });
            fields.push(SettingsField::Text {
                label: format!("{} - Base URL", name),
                value: provider.base_url.clone().unwrap_or_default(),
                masked: false,
            });
            fields.push(SettingsField::ReadOnly {
                label: format!("{} - Models", name),
                value: provider.models.join(", "),
            });
        }
        fields
    }

    fn build_plugin_fields(&self) -> Vec<SettingsField> {
        let mut fields = Vec::new();
        let plugins = &self.draft_config.plugins;

        for name in &plugins.enabled {
            fields.push(SettingsField::Toggle {
                label: name.clone(),
                value: true,
            });
        }
        for name in &plugins.disabled {
            fields.push(SettingsField::Toggle {
                label: name.clone(),
                value: false,
            });
        }
        fields
    }

    fn build_keybinding_fields(&self) -> Vec<SettingsField> {
        let kb = &self.draft_config.keybindings;
        vec![
            SettingsField::ReadOnly {
                label: t!("settings.field.key_send"),
                value: kb.send.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_cancel"),
                value: kb.cancel.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_exit"),
                value: kb.exit.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_scroll_up"),
                value: kb.scroll_up.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_scroll_down"),
                value: kb.scroll_down.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_new_line"),
                value: kb.new_line.clone(),
            },
            SettingsField::ReadOnly {
                label: t!("settings.field.key_help"),
                value: kb.help.clone(),
            },
        ]
    }

    pub fn switch_tab(&mut self, tab_index: usize) {
        if tab_index < self.tabs.len() {
            self.active_tab = tab_index;
            self.selected_field = 0;
            self.editing = false;
            self.build_fields();
        }
    }

    pub fn next_tab(&mut self) {
        let next = (self.active_tab + 1) % self.tabs.len();
        self.switch_tab(next);
    }

    pub fn prev_tab(&mut self) {
        let prev = if self.active_tab == 0 {
            self.tabs.len() - 1
        } else {
            self.active_tab - 1
        };
        self.switch_tab(prev);
    }

    pub fn select_prev(&mut self) {
        if !self.fields.is_empty() && self.selected_field > 0 {
            self.selected_field -= 1;
        }
    }

    pub fn select_next(&mut self) {
        if !self.fields.is_empty() && self.selected_field < self.fields.len() - 1 {
            self.selected_field += 1;
        }
    }

    pub fn start_editing(&mut self) {
        if self.fields.is_empty() {
            return;
        }
        match &self.fields[self.selected_field] {
            SettingsField::ReadOnly { .. } => {}
            _ => {
                self.editing = true;
            }
        }
    }

    pub fn stop_editing(&mut self) {
        self.editing = false;
    }

    pub fn toggle_select(&mut self) {
        if let Some(SettingsField::Select {
            options, selected, ..
        }) = self.fields.get_mut(self.selected_field)
        {
            if !options.is_empty() {
                *selected = (*selected + 1) % options.len();
            }
        }
    }

    pub fn toggle_bool(&mut self) {
        if let Some(SettingsField::Toggle { value, .. }) =
            self.fields.get_mut(self.selected_field)
        {
            *value = !*value;
        }
    }

    pub fn text_push(&mut self, ch: char) {
        if let Some(SettingsField::Text { value, .. }) =
            self.fields.get_mut(self.selected_field)
        {
            value.push(ch);
        }
    }

    pub fn text_pop(&mut self) {
        if let Some(SettingsField::Text { value, .. }) =
            self.fields.get_mut(self.selected_field)
        {
            value.pop();
        }
    }

    /// 将当前所有字段的值写回 draft_config
    pub fn apply_field_to_draft(&mut self) {
        match self.active_tab {
            0 => self.apply_general_fields(),
            1 => self.apply_model_fields(),
            2 => self.apply_plugin_fields(),
            3 => {} // 快捷键只读，不需要 apply
            _ => {}
        }
    }

    fn apply_general_fields(&mut self) {
        for (i, field) in self.fields.iter().enumerate() {
            match (i, field) {
                (0, SettingsField::Select { options, selected, .. }) => {
                    if let Some(model) = options.get(*selected) {
                        self.draft_config.general.default_model = model.clone();
                    }
                }
                (1, SettingsField::Select { selected, .. }) => {
                    self.draft_config.general.theme = match selected {
                        0 => Theme::Dark,
                        _ => Theme::Light,
                    };
                }
                (2, SettingsField::Select { options, selected, .. }) => {
                    if let Some(lang) = options.get(*selected) {
                        self.draft_config.general.language = lang.clone();
                    }
                }
                (3, SettingsField::Select { selected, .. }) => {
                    self.draft_config.general.log_level = match selected {
                        0 => LogLevel::Trace,
                        1 => LogLevel::Debug,
                        2 => LogLevel::Info,
                        3 => LogLevel::Warn,
                        _ => LogLevel::Error,
                    };
                }
                _ => {}
            }
        }
    }

    fn apply_model_fields(&mut self) {
        let mut provider_names: Vec<String> = self.draft_config.providers.keys().cloned().collect();
        provider_names.sort();

        let mut field_idx = 0;
        for name in &provider_names {
            if let Some(provider) = self.draft_config.providers.get_mut(name) {
                // api_key
                if let Some(SettingsField::Text { value, .. }) = self.fields.get(field_idx) {
                    provider.api_key = value.clone();
                }
                field_idx += 1;

                // base_url
                if let Some(SettingsField::Text { value, .. }) = self.fields.get(field_idx) {
                    provider.base_url = if value.is_empty() {
                        None
                    } else {
                        Some(value.clone())
                    };
                }
                field_idx += 1;

                // models (ReadOnly, skip)
                field_idx += 1;
            }
        }
    }

    fn apply_plugin_fields(&mut self) {
        let mut enabled = Vec::new();
        let mut disabled = Vec::new();

        for field in &self.fields {
            if let SettingsField::Toggle { label, value } = field {
                if *value {
                    enabled.push(label.clone());
                } else {
                    disabled.push(label.clone());
                }
            }
        }

        self.draft_config.plugins.enabled = enabled;
        self.draft_config.plugins.disabled = disabled;
    }

    pub fn has_changes(&self) -> bool {
        self.draft_config != self.original_config
    }
}

/// 处理设置页面的按键事件
pub fn handle_settings_key(
    state: &mut SettingsState,
    key: KeyEvent,
) -> SettingsAction {
    // Ctrl+S: 保存并退出
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
        state.apply_field_to_draft();
        return SettingsAction::SaveAndExit;
    }

    if state.editing {
        match key.code {
            KeyCode::Esc => {
                // 退出编辑，丢弃当前字段的修改（重新 build_fields 恢复）
                state.stop_editing();
                state.build_fields();
            }
            KeyCode::Enter => {
                match &state.fields[state.selected_field] {
                    SettingsField::Select { .. } => {
                        state.toggle_select();
                    }
                    SettingsField::Toggle { .. } => {
                        state.toggle_bool();
                    }
                    SettingsField::Text { .. } => {
                        // 文本字段回车 = 确认编辑
                        state.apply_field_to_draft();
                        state.stop_editing();
                    }
                    SettingsField::ReadOnly { .. } => {}
                }
            }
            KeyCode::Char(ch) => {
                state.text_push(ch);
            }
            KeyCode::Backspace => {
                state.text_pop();
            }
            _ => {}
        }
    } else {
        match key.code {
            KeyCode::Esc => {
                return SettingsAction::CancelAndExit;
            }
            KeyCode::Tab => {
                if key.modifiers.contains(KeyModifiers::SHIFT) {
                    state.prev_tab();
                } else {
                    state.next_tab();
                }
            }
            KeyCode::BackTab => {
                state.prev_tab();
            }
            KeyCode::Up => {
                state.select_prev();
            }
            KeyCode::Down => {
                state.select_next();
            }
            KeyCode::Enter => {
                match &state.fields.get(state.selected_field) {
                    Some(SettingsField::Select { .. }) => {
                        state.start_editing();
                        state.toggle_select();
                    }
                    Some(SettingsField::Toggle { .. }) => {
                        state.toggle_bool();
                        state.apply_field_to_draft();
                    }
                    Some(SettingsField::Text { .. }) => {
                        state.start_editing();
                    }
                    Some(SettingsField::ReadOnly { .. }) | None => {}
                }
            }
            _ => {}
        }
    }

    SettingsAction::Continue
}

/// 渲染设置页面
pub fn render_settings(
    frame: &mut Frame,
    area: Rect,
    state: &SettingsState,
) {
    // 外边框
    let block = Block::default()
        .title(format!(" {} ", t!("settings.title")))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // 垂直布局: Tab 栏 + 字段区域 + 底部按钮/状态
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Tab 栏
            Constraint::Min(1),   // 字段区域
            Constraint::Length(2), // 底部
        ])
        .split(inner);

    // ── Tab 栏 ──
    let tab_titles: Vec<Line> = state
        .tabs
        .iter()
        .map(|t| Line::from(t.as_str()))
        .collect();
    let tabs_widget = Tabs::new(tab_titles)
        .select(state.active_tab)
        .style(Style::default().fg(Color::White))
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .divider(Span::raw(" | "));
    frame.render_widget(tabs_widget, chunks[0]);

    // ── 字段列表 ──
    let items: Vec<ListItem> = state
        .fields
        .iter()
        .enumerate()
        .map(|(i, field)| {
            let is_selected = i == state.selected_field;
            let is_editing = is_selected && state.editing;

            let line = match field {
                SettingsField::Text { label, value, masked } => {
                    let display_value = if *masked && !is_editing {
                        if value.is_empty() {
                            String::new()
                        } else {
                            "*".repeat(value.len().min(20))
                        }
                    } else {
                        value.clone()
                    };
                    let cursor = if is_editing { "_" } else { "" };
                    format!("  {:<20} [{}{}]", label, display_value, cursor)
                }
                SettingsField::Select { label, options, selected } => {
                    let val = options.get(*selected).map(|s| s.as_str()).unwrap_or("");
                    let marker = if is_editing { " ^" } else { " v" };
                    format!("  {:<20} [{}{}]", label, val, marker)
                }
                SettingsField::Toggle { label, value } => {
                    let icon = if *value { "[x]" } else { "[ ]" };
                    format!("  {:<20} {}", label, icon)
                }
                SettingsField::ReadOnly { label, value } => {
                    format!("  {:<20} {}", label, value)
                }
            };

            let style = if is_selected {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };

            ListItem::new(Line::from(line)).style(style)
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, chunks[1]);

    // ── 底部: 按钮提示 + 状态消息 ──
    let footer_text = match &state.status_message {
        Some(msg) => msg.clone(),
        None => format!(
            "  [{}(Ctrl+S)]  [{}(Esc)]",
            t!("settings.button.save"),
            t!("settings.button.cancel"),
        ),
    };
    let footer = Paragraph::new(footer_text)
        .style(Style::default().fg(Color::DarkGray));
    frame.render_widget(footer, chunks[2]);
}
```

- 预期结果: 文件创建成功

### 步骤 3: 修改 lib.rs 导出 settings 模块

- 文件: `crates/scode-tui/src/lib.rs`
- 修改: 添加一行

```rust
pub mod settings;
```

- 预期结果: `cargo check -p scode-tui` 可发现 settings 模块

### 步骤 4: 修改 App 添加 settings_state 字段

- 文件: `crates/scode-tui/src/app.rs`
- 修改: `App` 结构体添加字段

```rust
use crate::settings::SettingsState;

pub struct App {
    pub mode: AppMode,
    pub running: bool,
    /// 设置页面状态，仅在 AppMode::Settings 时 Some
    pub settings_state: Option<SettingsState>,
}

impl App {
    pub fn new() -> Self {
        Self {
            mode: AppMode::default(),
            running: true,
            settings_state: None,
        }
    }

    /// 进入设置页面，从给定 config 创建 SettingsState
    pub fn enter_settings(&mut self, config: &ScodeConfig) {
        self.settings_state = Some(SettingsState::new(config));
        self.mode = AppMode::Settings;
    }

    /// 退出设置页面
    pub fn exit_settings(&mut self) {
        self.settings_state = None;
        self.mode = AppMode::Normal;
    }

    // ... 保留原有的 quit, switch_mode 方法
}
```

- 预期结果: `App` 包含 `settings_state` 字段

### 步骤 5: 修改 layout.rs 渲染设置页面

- 文件: `crates/scode-tui/src/layout.rs`
- 修改: 在 `ui` 函数的 `AppMode::Settings` 分支中调用 `render_settings`

```rust
use crate::settings::render_settings;

pub fn ui(frame: &mut Frame, app: &App) {
    match app.mode {
        AppMode::Normal => {
            // ... 原有的三区域布局渲染
        }
        AppMode::Settings => {
            // 设置页面占满整个终端区域
            if let Some(ref state) = app.settings_state {
                render_settings(frame, frame.area(), state);
            }
        }
        AppMode::Help => {
            // ... 原有的帮助页面渲染
        }
    }
}
```

- 预期结果: `AppMode::Settings` 时渲染设置页面

### 步骤 6: 修改 event.rs 处理设置页按键

- 文件: `crates/scode-tui/src/event.rs`
- 修改: 在 `handle_key` 函数的 `AppMode::Settings` 分支中调用 `handle_settings_key`

```rust
use crate::settings::{handle_settings_key, SettingsAction};
use scode_config::save_to_file;

fn handle_key(app: &mut App, key: KeyEvent) {
    match app.mode {
        AppMode::Normal => {
            // ... 原有的 Normal 模式按键处理
        }
        AppMode::Settings => {
            if let Some(ref mut state) = app.settings_state {
                match handle_settings_key(state, key) {
                    SettingsAction::Continue => {}
                    SettingsAction::SaveAndExit => {
                        // 克隆 draft_config 用于保存
                        let config = state.draft_config.clone();
                        let config_path = dirs::home_dir()
                            .unwrap_or_default()
                            .join(".scode")
                            .join("config.yaml");
                        match save_to_file(&config, &config_path) {
                            Ok(()) => {
                                app.exit_settings();
                            }
                            Err(e) => {
                                if let Some(ref mut s) = app.settings_state {
                                    s.status_message =
                                        Some(format!("{}: {}", t!("settings.error.save_failed"), e));
                                }
                            }
                        }
                    }
                    SettingsAction::CancelAndExit => {
                        app.exit_settings();
                    }
                }
            }
        }
        AppMode::Help => {
            // ... 原有的 Help 模式按键处理
        }
    }
}
```

- 预期结果: 设置页面按键事件正确派发

## 测试用例

### 测试 1: SettingsState 创建
```rust
#[test]
fn test_settings_state_new() {
    let config = ScodeConfig::default();
    let state = SettingsState::new(&config);
    assert_eq!(state.active_tab, 0);
    assert_eq!(state.tabs.len(), 4);
    assert!(!state.fields.is_empty());
    assert_eq!(state.selected_field, 0);
    assert!(!state.editing);
    assert_eq!(state.draft_config, state.original_config);
}
```

### 测试 2: Tab 切换
```rust
#[test]
fn test_tab_switching() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    assert_eq!(state.active_tab, 0);
    state.next_tab();
    assert_eq!(state.active_tab, 1);
    state.next_tab();
    assert_eq!(state.active_tab, 2);
    state.next_tab();
    assert_eq!(state.active_tab, 3);
    state.next_tab();
    assert_eq!(state.active_tab, 0); // 循环

    state.prev_tab();
    assert_eq!(state.active_tab, 3); // 循环回最后
}
```

### 测试 3: 字段导航
```rust
#[test]
fn test_field_navigation() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    assert_eq!(state.selected_field, 0);
    state.select_next();
    assert_eq!(state.selected_field, 1);
    state.select_prev();
    assert_eq!(state.selected_field, 0);

    // 不能超出边界
    state.select_prev();
    assert_eq!(state.selected_field, 0);
}
```

### 测试 4: Select 字段切换
```rust
#[test]
fn test_toggle_select() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    // 第二个字段是 theme Select
    state.selected_field = 1;
    if let SettingsField::Select { selected, .. } = &state.fields[1] {
        let initial = *selected;
        state.toggle_select();
        if let SettingsField::Select { selected: new, options, .. } = &state.fields[1] {
            assert_eq!(*new, (initial + 1) % options.len());
        }
    }
}
```

### 测试 5: Text 字段编辑
```rust
#[test]
fn test_text_editing() {
    let mut config = ScodeConfig::default();
    config.providers.insert("anthropic".to_string(), ProviderConfig {
        api_key: "sk-test".to_string(),
        base_url: None,
        models: vec!["claude-sonnet".to_string()],
        max_tokens: None,
    });
    let mut state = SettingsState::new(&config);

    // 切换到模型 Tab
    state.switch_tab(1);
    // 第一个字段是 api_key
    assert_eq!(state.selected_field, 0);
    state.start_editing();
    assert!(state.editing);

    state.text_push('!');
    if let SettingsField::Text { value, .. } = &state.fields[0] {
        assert!(value.ends_with('!'));
    }

    state.text_pop();
    if let SettingsField::Text { value, .. } = &state.fields[0] {
        assert!(!value.ends_with('!'));
    }
}
```

### 测试 6: Toggle 字段
```rust
#[test]
fn test_toggle_bool() {
    let mut config = ScodeConfig::default();
    config.plugins.enabled = vec!["plugin-a".to_string()];
    config.plugins.disabled = vec!["plugin-b".to_string()];
    let mut state = SettingsState::new(&config);

    state.switch_tab(2);
    // plugin-a 应该是 enabled (true)
    if let SettingsField::Toggle { value, .. } = &state.fields[0] {
        assert!(*value);
    }
    state.toggle_bool();
    if let SettingsField::Toggle { value, .. } = &state.fields[0] {
        assert!(!*value);
    }
}
```

### 测试 7: 快捷键 Tab 只读
```rust
#[test]
fn test_keybinding_fields_readonly() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    state.switch_tab(3);
    for field in &state.fields {
        assert!(matches!(field, SettingsField::ReadOnly { .. }));
    }

    // ReadOnly 字段不能进入编辑
    state.start_editing();
    assert!(!state.editing);
}
```

### 测试 8: apply_field_to_draft 写回配置
```rust
#[test]
fn test_apply_general_fields() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    // 修改 theme select
    state.selected_field = 1;
    state.toggle_select(); // dark -> light 或 light -> dark
    state.apply_field_to_draft();

    assert_ne!(state.draft_config.general.theme, config.general.theme);
}
```

### 测试 9: has_changes 检测
```rust
#[test]
fn test_has_changes() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    assert!(!state.has_changes());

    state.draft_config.general.language = "en".to_string();
    assert!(state.has_changes());
}
```

### 测试 10: handle_settings_key Esc 退出
```rust
#[test]
fn test_handle_key_esc_exits() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    let key = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
    let action = handle_settings_key(&mut state, key);
    assert_eq!(action, SettingsAction::CancelAndExit);
}
```

### 测试 11: handle_settings_key Ctrl+S 保存退出
```rust
#[test]
fn test_handle_key_ctrl_s_saves() {
    let config = ScodeConfig::default();
    let mut state = SettingsState::new(&config);

    let key = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
    let action = handle_settings_key(&mut state, key);
    assert_eq!(action, SettingsAction::SaveAndExit);
}
```

### 测试 12: save_to_file 序列化写入
```rust
#[test]
fn test_save_to_file() {
    let config = ScodeConfig::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");

    save_to_file(&config, &path).unwrap();

    assert!(path.exists());
    let content = std::fs::read_to_string(&path).unwrap();
    // YAML 应包含 general 节
    assert!(content.contains("general"));
}
```

### 测试 13: save_to_file 自动创建父目录
```rust
#[test]
fn test_save_to_file_creates_parent() {
    let config = ScodeConfig::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("dir").join("config.yaml");

    save_to_file(&config, &path).unwrap();
    assert!(path.exists());
}
```

### 测试 14: 掩码显示
```rust
#[test]
fn test_masked_field_display() {
    let field = SettingsField::Text {
        label: "API Key".to_string(),
        value: "sk-ant-secret-key-123".to_string(),
        masked: true,
    };
    // 验证字段结构
    if let SettingsField::Text { masked, value, .. } = &field {
        assert!(*masked);
        assert!(!value.is_empty());
        // 掩码逻辑在 render_settings 中，此处验证字段标记正确
    }
}
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-tui
cargo check -p scode-config

# 2. 所有测试通过
cargo test -p scode-tui
# test result: ok. 14 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-tui -- -D warnings
cargo clippy -p scode-config -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-tui 的 crate 中应能编写:
#   use scode_tui::settings::{SettingsState, SettingsField, SettingsAction};
#   use scode_tui::settings::{handle_settings_key, render_settings};
#   use scode_config::save_to_file;
#   let state = SettingsState::new(&ScodeConfig::default());

# 5. 翻译键验证
# zh-CN.yaml 和 en.yaml 均包含 settings.* 开头的翻译键:
#   settings.title
#   settings.tab.general / models / plugins / keybindings
#   settings.field.default_model / theme / language / log_level
#   settings.field.key_send / key_cancel / key_exit / key_scroll_up / key_scroll_down / key_new_line / key_help
#   settings.button.save / cancel
#   settings.error.save_failed
```

## 边界与异常

| 场景 | 处理 |
|------|------|
| providers 为空 | 模型 Tab 显示空列表，无可编辑字段 |
| enabled + disabled 插件列表均为空 | 插件 Tab 显示空列表 |
| 终端窗口过小 | ratatui 自动裁剪，不 panic |
| config.yaml 所在目录无写入权限 | `save_to_file` 返回 `IoError`，设置页面显示错误消息，不退出 |
| YAML 序列化失败（理论上不会） | `save_to_file` 返回 `ConfigError`，设置页面显示错误消息 |
| draft_config 与 original_config 相同时保存 | 正常写入，不做特殊处理 |
| API Key 为空字符串 | 掩码模式下显示为空，不显示星号 |
| 快捷键 Tab 按 Enter | 无反应（ReadOnly 字段不进入编辑） |
| 编辑中按 Esc | 退出编辑模式但不退出设置页面，字段恢复为编辑前值 |
