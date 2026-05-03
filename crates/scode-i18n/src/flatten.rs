use serde_yaml::Value;
use std::collections::HashMap;

/// 将嵌套的 YAML Value 展平为点分键的 HashMap。
///
/// 示例:
/// ```yaml
/// tui:
///   input:
///     placeholder: "hello"
/// ```
/// 展平为: `{"tui.input.placeholder" => "hello"}`
pub fn flatten_yaml(value: &Value) -> HashMap<String, String> {
    let mut result = HashMap::new();
    flatten_recursive(value, "", &mut result);
    result
}

fn flatten_recursive(value: &Value, prefix: &str, result: &mut HashMap<String, String>) {
    match value {
        Value::Mapping(map) => {
            for (k, v) in map {
                let key_str = match k {
                    Value::String(s) => s.clone(),
                    other => format!("{:?}", other),
                };
                let full_key = if prefix.is_empty() {
                    key_str
                } else {
                    format!("{}.{}", prefix, key_str)
                };
                flatten_recursive(v, &full_key, result);
            }
        }
        Value::String(s) => {
            result.insert(prefix.to_string(), s.clone());
        }
        Value::Number(n) => {
            result.insert(prefix.to_string(), n.to_string());
        }
        Value::Bool(b) => {
            result.insert(prefix.to_string(), b.to_string());
        }
        Value::Null => {
            result.insert(prefix.to_string(), String::new());
        }
        Value::Sequence(seq) => {
            result.insert(prefix.to_string(), format!("{:?}", seq));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flatten_nested_yaml() {
        let yaml_str = r#"
tui:
  input:
    placeholder: "hello world"
  status_bar:
    model: "Model"
app:
  name: "scode"
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(flat.get("tui.input.placeholder").unwrap(), "hello world");
        assert_eq!(flat.get("tui.status_bar.model").unwrap(), "Model");
        assert_eq!(flat.get("app.name").unwrap(), "scode");
    }

    #[test]
    fn test_flatten_single_level() {
        let yaml_str = r#"
greeting: "hello"
count: 42
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(flat.get("greeting").unwrap(), "hello");
        assert_eq!(flat.get("count").unwrap(), "42");
    }

    #[test]
    fn test_flatten_empty() {
        let value = Value::Mapping(serde_yaml::Mapping::new());
        let flat = flatten_yaml(&value);
        assert!(flat.is_empty());
    }

    #[test]
    fn test_flatten_with_booleans() {
        let yaml_str = r#"
enabled: true
disabled: false
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(flat.get("enabled").unwrap(), "true");
        assert_eq!(flat.get("disabled").unwrap(), "false");
    }

    #[test]
    fn test_flatten_with_null() {
        let yaml_str = r#"
empty: null
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(flat.get("empty").unwrap(), "");
    }

    #[test]
    fn test_flatten_with_sequence() {
        let yaml_str = r#"
items:
  - apple
  - banana
  - cherry
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        // 序列被转换为 debug 格式
        assert!(flat.contains_key("items"));
    }

    #[test]
    fn test_flatten_deeply_nested() {
        let yaml_str = r#"
level1:
  level2:
    level3:
      level4:
        value: "deep"
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(
            flat.get("level1.level2.level3.level4.value").unwrap(),
            "deep"
        );
    }

    #[test]
    fn test_flatten_with_non_string_keys() {
        let yaml_str = r#"
123: "numeric key"
true: "boolean key"
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        // 非字符串键会被转换为它们的 debug 表示
        assert!(flat.len() >= 2);
    }

    #[test]
    fn test_flatten_mixed_types() {
        let yaml_str = r#"
string_value: "text"
number_value: 42
float_value: 3.14
bool_value: true
null_value: null
"#;
        let value: Value = serde_yaml::from_str(yaml_str).unwrap();
        let flat = flatten_yaml(&value);

        assert_eq!(flat.get("string_value").unwrap(), "text");
        assert_eq!(flat.get("number_value").unwrap(), "42");
        assert!(flat.contains_key("float_value"));
        assert_eq!(flat.get("bool_value").unwrap(), "true");
        assert_eq!(flat.get("null_value").unwrap(), "");
    }
}
