use crate::flatten::flatten_yaml;
use scode_core::error::ScodeError;
use scode_core::Result;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

/// 编译时嵌入的默认中文翻译
const ZH_CN_YAML: &str = include_str!("../i18n/zh-CN.yaml");
/// 编译时嵌入的默认英文翻译
const EN_YAML: &str = include_str!("../i18n/en.yaml");

/// 翻译数据：locale → (展平后的点分键 → 翻译文本)
type Translations = HashMap<String, HashMap<String, String>>;

/// 国际化核心结构
pub struct I18n {
    /// 当前激活的 locale
    current_locale: String,
    /// 所有已加载的翻译数据
    translations: Translations,
}

/// 全局单例
static GLOBAL_I18N: OnceLock<RwLock<I18n>> = OnceLock::new();

impl I18n {
    /// 从 YAML 字符串加载翻译，解析并展平为点分键。
    fn load_from_yaml(yaml_str: &str) -> Result<HashMap<String, String>> {
        let value: serde_yaml::Value =
            serde_yaml::from_str(yaml_str).map_err(|e| ScodeError::ConfigError {
                message: format!("failed to parse i18n YAML: {}", e),
                source: Some(Box::new(e)),
            })?;
        Ok(flatten_yaml(&value))
    }

    /// 获取用户 i18n 目录路径: `~/.scode/i18n/`
    fn user_i18n_dir() -> Option<PathBuf> {
        let proj_dirs = directories::BaseDirs::new()?;
        let dir = proj_dirs.home_dir().join(".scode").join("i18n");
        Some(dir)
    }

    /// 从 `~/.scode/i18n/` 加载用户自定义翻译。
    /// 返回 None 表示文件不存在（不视为错误）。
    fn load_user_translations(locale: &str) -> Result<Option<HashMap<String, String>>> {
        let dir = match Self::user_i18n_dir() {
            Some(d) => d,
            None => return Ok(None),
        };

        let file_path = dir.join(format!("{}.yaml", locale));
        if !file_path.exists() {
            return Ok(None);
        }

        let content = std::fs::read_to_string(&file_path).map_err(|e| ScodeError::ConfigError {
            message: format!("failed to read i18n file {}: {}", file_path.display(), e),
            source: Some(Box::new(e)),
        })?;

        let translations = Self::load_from_yaml(&content)?;
        Ok(Some(translations))
    }

    /// 初始化全局 I18n 实例。
    ///
    /// 1. 加载编译时嵌入的 zh-CN.yaml 和 en.yaml
    /// 2. 尝试加载 ~/.scode/i18n/ 下的用户自定义翻译（覆盖默认）
    /// 3. 设置 current_locale
    ///
    /// 重复调用返回 Ok(())。
    pub fn init(locale: &str) -> Result<()> {
        // 加载默认翻译
        let mut zh_cn = Self::load_from_yaml(ZH_CN_YAML)?;
        let mut en = Self::load_from_yaml(EN_YAML)?;

        // 加载用户自定义翻译并合并（用户值覆盖默认值）
        if let Some(user_zh) = Self::load_user_translations("zh-CN")? {
            for (k, v) in user_zh {
                zh_cn.insert(k, v);
            }
        }
        if let Some(user_en) = Self::load_user_translations("en")? {
            for (k, v) in user_en {
                en.insert(k, v);
            }
        }

        // 尝试加载用户请求的 locale（如果不是 zh-CN 或 en）
        let mut translations = Translations::new();
        translations.insert("zh-CN".to_string(), zh_cn);
        translations.insert("en".to_string(), en);

        if locale != "zh-CN" && locale != "en" {
            if let Some(user_custom) = Self::load_user_translations(locale)? {
                translations.insert(locale.to_string(), user_custom);
            }
        }

        let locale_str = locale.to_string();

        let _ = GLOBAL_I18N.set(RwLock::new(I18n {
            current_locale: locale_str,
            translations,
        }));

        Ok(())
    }

    /// 获取全局实例的读锁，如未初始化则 panic。
    fn global() -> &'static RwLock<I18n> {
        GLOBAL_I18N
            .get()
            .expect("I18n not initialized. Call I18n::init() first.")
    }

    /// 切换当前 locale。
    ///
    /// 如果目标 locale 的翻译数据不存在，尝试从用户目录加载；
    /// 如果仍然不存在，返回错误。
    pub fn set_locale(locale: &str) -> Result<()> {
        let i18n = Self::global();
        let mut guard = i18n.write().map_err(|e| ScodeError::ConfigError {
            message: format!("i18n lock poisoned: {}", e),
            source: None,
        })?;

        if !guard.translations.contains_key(locale) {
            if let Some(user_data) = Self::load_user_translations(locale)? {
                guard.translations.insert(locale.to_string(), user_data);
            } else {
                return Err(ScodeError::ConfigError {
                    message: format!("locale not available: {}", locale),
                    source: None,
                });
            }
        }

        guard.current_locale = locale.to_string();
        Ok(())
    }

    /// 获取当前 locale。
    pub fn current_locale() -> String {
        let i18n = Self::global();
        let guard = i18n.read().expect("i18n lock poisoned");
        guard.current_locale.clone()
    }

    /// 查找翻译键对应的文本。
    ///
    /// 回退链: current_locale → "en" → 键名本身。
    pub fn get(key: &str) -> String {
        let i18n = Self::global();
        let guard = i18n.read().expect("i18n lock poisoned");

        if let Some(locale_map) = guard.translations.get(&guard.current_locale) {
            if let Some(value) = locale_map.get(key) {
                return value.clone();
            }
        }

        if guard.current_locale != "en" {
            if let Some(en_map) = guard.translations.get("en") {
                if let Some(value) = en_map.get(key) {
                    return value.clone();
                }
            }
        }

        key.to_string()
    }

    /// 带插值的翻译查找。
    ///
    /// 在 `get(key)` 的结果上，将 `{name}` 替换为 args 中对应的值。
    /// 未匹配的占位符保留原样。
    pub fn get_with(key: &str, args: &[(&str, &str)]) -> String {
        let mut text = Self::get(key);
        for (name, value) in args {
            let placeholder = format!("{{{}}}", name);
            text = text.replace(&placeholder, value);
        }
        text
    }

    /// 获取所有已加载的 locale 列表。
    pub fn available_locales() -> Vec<String> {
        let i18n = Self::global();
        let guard = i18n.read().expect("i18n lock poisoned");
        let mut locales: Vec<String> = guard.translations.keys().cloned().collect();
        locales.sort();
        locales
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_from_yaml() {
        let yaml = r#"
app:
  name: "test"
  version: "v{version}"
"#;
        let flat = I18n::load_from_yaml(yaml).unwrap();
        assert_eq!(flat.get("app.name").unwrap(), "test");
        assert_eq!(flat.get("app.version").unwrap(), "v{version}");
    }

    #[test]
    fn test_load_from_invalid_yaml() {
        let yaml = "{{invalid yaml";
        let result = I18n::load_from_yaml(yaml);
        assert!(result.is_err());
    }

    #[test]
    fn test_interpolation_logic() {
        let template = "已切换到模型: {model}";
        let args: &[(&str, &str)] = &[("model", "gpt-4")];
        let mut text = template.to_string();
        for (name, value) in args {
            let placeholder = format!("{{{}}}", name);
            text = text.replace(&placeholder, value);
        }
        assert_eq!(text, "已切换到模型: gpt-4");
    }

    #[test]
    fn test_interpolation_missing_arg_preserved() {
        let template = "重试中 ({attempt}/{max})";
        let args: &[(&str, &str)] = &[("attempt", "3")];
        let mut text = template.to_string();
        for (name, value) in args {
            let placeholder = format!("{{{}}}", name);
            text = text.replace(&placeholder, value);
        }
        assert_eq!(text, "重试中 (3/{max})");
    }

    #[test]
    fn test_global_init_and_get() {
        // 初始化或切换到中文 locale
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");

        assert_eq!(I18n::get("app.name"), "scode");
        assert_eq!(I18n::get("tui.status_bar.model"), "模型");
        assert_eq!(
            I18n::get("tui.input.placeholder"),
            "输入消息... (Enter 发送)"
        );
        assert_eq!(I18n::get("nonexistent.key"), "nonexistent.key");

        assert_eq!(
            I18n::get_with("app.version", &[("version", "0.1.0")]),
            "版本 0.1.0"
        );
        assert_eq!(
            I18n::get_with("cmd.model.switched", &[("model", "gpt-4")]),
            "已切换到模型: gpt-4"
        );

        assert_eq!(
            I18n::get_with("tui.status_bar.retrying", &[("attempt", "2"), ("max", "5")]),
            "重试中 (2/5)"
        );
    }

    #[test]
    fn test_current_locale() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        assert_eq!(I18n::current_locale(), "zh-CN");
    }

    #[test]
    fn test_available_locales() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        let locales = I18n::available_locales();
        assert!(locales.contains(&"zh-CN".to_string()));
        assert!(locales.contains(&"en".to_string()));
    }

    #[test]
    fn test_set_locale_to_en() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        let result = I18n::set_locale("en");
        assert!(result.is_ok());
        assert_eq!(I18n::get("tui.status_bar.model"), "Model");
        assert_eq!(
            I18n::get("tui.input.placeholder"),
            "Type a message... (Enter to send)"
        );

        let _ = I18n::set_locale("zh-CN");
    }

    #[test]
    fn test_set_locale_unavailable() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        let result = I18n::set_locale("fr-FR");
        assert!(result.is_err());
    }

    #[test]
    fn test_t_macro() {
        use crate::t;
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");

        let text = t!("app.name");
        assert_eq!(text, "scode");

        let text = t!("app.version", "version" => "0.1.0");
        assert_eq!(text, "版本 0.1.0");

        let text = t!(
            "tui.status_bar.retrying",
            "attempt" => "1",
            "max" => "3",
        );
        assert_eq!(text, "重试中 (1/3)");
    }

    #[test]
    fn test_fallback_to_en() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("en");
        assert_eq!(I18n::get("nonexistent.key"), "nonexistent.key");
        let _ = I18n::set_locale("zh-CN");
    }

    #[test]
    fn test_get_with_empty_args() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        assert_eq!(I18n::get_with("app.name", &[]), "scode");
    }

    #[test]
    fn test_get_with_no_placeholders() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        // 即使没有占位符，get_with 也应该正常工作
        assert_eq!(I18n::get_with("app.name", &[("key", "value")]), "scode");
    }

    #[test]
    fn test_multiple_set_locale_calls() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        assert_eq!(I18n::current_locale(), "zh-CN");

        let _ = I18n::set_locale("en");
        assert_eq!(I18n::current_locale(), "en");

        let _ = I18n::set_locale("zh-CN");
        assert_eq!(I18n::current_locale(), "zh-CN");
    }

    #[test]
    fn test_get_returns_key_for_unknown_locale() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        // 切换到一个不存在的 locale 后再切换回来
        let _ = I18n::set_locale("fr-FR");
        let _ = I18n::set_locale("zh-CN");
        assert_eq!(I18n::get("app.name"), "scode");
    }

    #[test]
    fn test_empty_interpolation() {
        let _ = I18n::init("zh-CN");
        let _ = I18n::set_locale("zh-CN");
        // 空字符串插值
        assert_eq!(I18n::get_with("app.name", &[("", "")]), "scode");
    }
}
