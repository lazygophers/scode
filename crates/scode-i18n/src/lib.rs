//! scode-i18n: 国际化

pub mod flatten;
pub mod i18n;

pub use i18n::I18n;

/// 翻译宏，提供便捷的全局翻译访问。
///
/// # 用法
///
/// 无参数（直接查找键）:
/// ```ignore
/// let text = t!("tui.input.placeholder");
/// ```
///
/// 带插值参数:
/// ```ignore
/// let text = t!("app.version", "version" => "0.1.0");
/// let text = t!("tui.status_bar.retrying", "attempt" => "3", "max" => "5");
/// ```
#[macro_export]
macro_rules! t {
    ($key:expr) => {
        $crate::I18n::get($key)
    };
    ($key:expr, $($name:expr => $value:expr),+ $(,)?) => {
        $crate::I18n::get_with($key, &[$(($name, $value)),+])
    };
}
