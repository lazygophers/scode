// crates/scode-config/src/env.rs

use scode_core::{Result, ScodeError};

/// 替换字符串中的 `${VAR}` 和 `${VAR:-default}` 为环境变量值。
///
/// 规则：
/// - `${VAR}` — 读取环境变量 VAR，不存在则返回 ConfigError
/// - `${VAR:-default}` — 读取环境变量 VAR，不存在则使用 "default"
/// - 非 `${...}` 包裹的文本原样保留
/// - 支持一个字符串中出现多个 `${...}`
pub fn expand_env_vars(input: &str) -> Result<String> {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '$' && chars.peek() == Some(&'{') {
            // 消费 '{'
            chars.next();

            // 读取直到 '}'
            let mut expr = String::new();
            let mut found_closing = false;
            for c in chars.by_ref() {
                if c == '}' {
                    found_closing = true;
                    break;
                }
                expr.push(c);
            }

            if !found_closing {
                // 未闭合的 ${，原样输出
                result.push_str("${");
                result.push_str(&expr);
                continue;
            }

            // 空表达式，原样返回 ${}
            if expr.is_empty() {
                result.push_str("${}");
                continue;
            }

            // 解析 VAR 和可选的 :-default
            let value = if let Some(sep_pos) = expr.find(":-") {
                let var_name = &expr[..sep_pos];
                let default_val = &expr[sep_pos + 2..];
                match std::env::var(var_name) {
                    Ok(val) => val,
                    Err(_) => default_val.to_string(),
                }
            } else {
                let var_name = &expr;
                std::env::var(var_name).map_err(|_| ScodeError::ConfigError {
                    message: format!(
                        "environment variable '{}' is not set (used in config value)",
                        var_name
                    ),
                    source: None,
                })?
            };

            result.push_str(&value);
        } else {
            result.push(ch);
        }
    }

    Ok(result)
}

/// 对 serde_yaml::Value 树中所有字符串值执行环境变量替换。
/// 非字符串值不处理。
pub fn expand_env_vars_in_value(value: &mut serde_yaml::Value) -> Result<()> {
    match value {
        serde_yaml::Value::String(s) => {
            if s.contains("${") {
                *s = expand_env_vars(s)?;
            }
        }
        serde_yaml::Value::Mapping(map) => {
            // 需要收集 keys 避免借用冲突
            let keys: Vec<serde_yaml::Value> = map.keys().cloned().collect();
            for key in keys {
                if let Some(v) = map.get_mut(&key) {
                    expand_env_vars_in_value(v)?;
                }
            }
        }
        serde_yaml::Value::Sequence(seq) => {
            for item in seq.iter_mut() {
                expand_env_vars_in_value(item)?;
            }
        }
        _ => {} // Null, Bool, Number, Tagged — 不处理
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_no_vars() {
        assert_eq!(expand_env_vars("hello world").unwrap(), "hello world");
    }

    #[test]
    fn test_expand_single_var() {
        std::env::set_var("TEST_VAR", "value123");
        assert_eq!(expand_env_vars("${TEST_VAR}").unwrap(), "value123");
        std::env::remove_var("TEST_VAR");
    }

    #[test]
    fn test_expand_var_with_default() {
        std::env::remove_var("NONEXISTENT_VAR");
        assert_eq!(
            expand_env_vars("${NONEXISTENT_VAR:-default_value}").unwrap(),
            "default_value"
        );
    }

    #[test]
    fn test_expand_var_with_default_set() {
        std::env::set_var("EXISTING_VAR", "actual_value");
        assert_eq!(
            expand_env_vars("${EXISTING_VAR:-default_value}").unwrap(),
            "actual_value"
        );
        std::env::remove_var("EXISTING_VAR");
    }

    #[test]
    fn test_expand_multiple_vars() {
        std::env::set_var("VAR1", "hello");
        std::env::set_var("VAR2", "world");
        assert_eq!(expand_env_vars("${VAR1} ${VAR2}").unwrap(), "hello world");
        std::env::remove_var("VAR1");
        std::env::remove_var("VAR2");
    }

    #[test]
    fn test_expand_missing_var_error() {
        std::env::remove_var("UNDEFINED_VAR");
        let result = expand_env_vars("${UNDEFINED_VAR}");
        assert!(result.is_err());
        let err = result.unwrap_err();
        let err_msg = format!("{:?}", err);
        assert!(err_msg.contains("UNDEFINED_VAR"));
        assert!(err_msg.contains("not set"));
    }

    #[test]
    fn test_expand_unclosed_brace() {
        assert_eq!(expand_env_vars("${UNCLOSED").unwrap(), "${UNCLOSED");
    }

    #[test]
    fn test_expand_empty_expr() {
        assert_eq!(expand_env_vars("${}").unwrap(), "${}");
    }

    #[test]
    fn test_expand_in_value_string() {
        let mut value = serde_yaml::Value::String("api_key: ${API_KEY:-fallback}".to_string());
        expand_env_vars_in_value(&mut value).unwrap();
        assert_eq!(value, "api_key: fallback");
    }

    #[test]
    fn test_expand_in_value_mapping() {
        // 确保环境变量未设置，避免并发测试干扰
        std::env::remove_var("VAR1");
        std::env::remove_var("VAR2");

        let mut value: serde_yaml::Value = serde_yaml::from_str(
            r#"
key1: "${VAR1:-default1}"
key2: "plain value"
key3: "${VAR2:-default2}"
"#,
        )
        .unwrap();
        expand_env_vars_in_value(&mut value).unwrap();
        let map = value.as_mapping().unwrap();
        assert_eq!(
            map.get(serde_yaml::Value::String("key1".to_string()))
                .unwrap(),
            &serde_yaml::Value::String("default1".to_string())
        );
        assert_eq!(
            map.get(serde_yaml::Value::String("key2".to_string()))
                .unwrap(),
            &serde_yaml::Value::String("plain value".to_string())
        );
        assert_eq!(
            map.get(serde_yaml::Value::String("key3".to_string()))
                .unwrap(),
            &serde_yaml::Value::String("default2".to_string())
        );
    }

    #[test]
    fn test_expand_in_value_sequence() {
        // 确保环境变量未设置，避免并发测试干扰
        std::env::remove_var("VAR1");
        std::env::remove_var("VAR2");

        let mut value: serde_yaml::Value = serde_yaml::from_str(
            r#"
- "${VAR1:-default1}"
- "plain"
- "${VAR2:-default2}"
"#,
        )
        .unwrap();
        expand_env_vars_in_value(&mut value).unwrap();
        let seq = value.as_sequence().unwrap();
        assert_eq!(seq[0], serde_yaml::Value::String("default1".to_string()));
        assert_eq!(seq[1], serde_yaml::Value::String("plain".to_string()));
        assert_eq!(seq[2], serde_yaml::Value::String("default2".to_string()));
    }

    #[test]
    fn test_expand_nested_mapping() {
        let mut value: serde_yaml::Value = serde_yaml::from_str(
            r#"
outer:
  inner: "${NESTED_VAR:-nested_default}"
"#,
        )
        .unwrap();
        expand_env_vars_in_value(&mut value).unwrap();
        let outer = value
            .as_mapping()
            .unwrap()
            .get(serde_yaml::Value::String("outer".to_string()))
            .unwrap()
            .as_mapping()
            .unwrap();
        assert_eq!(
            outer
                .get(serde_yaml::Value::String("inner".to_string()))
                .unwrap(),
            &serde_yaml::Value::String("nested_default".to_string())
        );
    }

    #[test]
    fn test_expand_non_string_value_unchanged() {
        let mut value = serde_yaml::Value::Number(42.into());
        expand_env_vars_in_value(&mut value).unwrap();
        assert_eq!(value, serde_yaml::Value::Number(42.into()));
    }
}
