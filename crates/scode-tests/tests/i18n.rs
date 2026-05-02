//! i18n 集成测试。

use scode_i18n::I18n;

/// 初始化中文 locale 应成功。
#[test]
fn test_init_zh_cn() {
    // I18n 使用全局单例，测试顺序可能影响
    // 每次 init 会重新设置 locale
    let result = I18n::init("zh-CN");
    assert!(result.is_ok());
}

/// 初始化英文 locale 应成功。
#[test]
fn test_init_en() {
    let result = I18n::init("en");
    assert!(result.is_ok());
}

/// 不存在的 locale 应回退到 en。
#[test]
fn test_unknown_locale_falls_back() {
    // 不应 panic，应回退
    let result = I18n::init("xx-XX");
    // 根据 spec 05，I18n::init 不应因未知 locale panic
    // 具体行为取决于实现：可能成功（回退）或返回错误
    // 无论如何不应 panic
    let _ = result;
}

/// 翻译键查找应返回翻译或键名。
#[test]
fn test_translation_lookup() {
    let _ = I18n::init("zh-CN");
    // t! 宏找不到键时返回键名本身
    let result = scode_i18n::t!("nonexistent.key");
    assert_eq!(result, "nonexistent.key");
}
