// crates/scode-config/src/merge.rs

use serde_yaml::Value;

/// 将 `override_val` 深度合并到 `base` 上，返回合并后的值。
///
/// 合并策略：
/// - 两个都是 Mapping：递归合并每个 key，override 中的 key 覆盖 base
/// - 其他情况（标量、数组、类型不同）：override_val 完全覆盖 base
pub fn merge_yaml_values(base: &Value, override_val: &Value) -> Value {
    match (base, override_val) {
        (Value::Mapping(base_map), Value::Mapping(override_map)) => {
            let mut merged = base_map.clone();
            for (key, override_v) in override_map {
                let merged_v = if let Some(base_v) = base_map.get(key) {
                    merge_yaml_values(base_v, override_v)
                } else {
                    override_v.clone()
                };
                merged.insert(key.clone(), merged_v);
            }
            Value::Mapping(merged)
        }
        // 标量、数组、类型不同：完全覆盖
        (_, override_val) => override_val.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_yaml::Mapping;

    #[test]
    fn test_merge_scalar_override() {
        let base: Value = serde_yaml::from_str("key: value1").unwrap();
        let override_val: Value = serde_yaml::from_str("key: value2").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged["key"], Value::String("value2".to_string()));
    }

    #[test]
    fn test_merge_mapping_deep() {
        let base: Value = serde_yaml::from_str(
            r#"
outer:
  inner1: value1
  inner2: value2
"#,
        )
        .unwrap();
        let override_val: Value = serde_yaml::from_str(
            r#"
outer:
  inner2: overridden
  inner3: value3
"#,
        )
        .unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        let outer = merged["outer"].as_mapping().unwrap();
        assert_eq!(
            outer.get(Value::String("inner1".to_string())).unwrap(),
            &Value::String("value1".to_string())
        );
        assert_eq!(
            outer.get(Value::String("inner2".to_string())).unwrap(),
            &Value::String("overridden".to_string())
        );
        assert_eq!(
            outer.get(Value::String("inner3".to_string())).unwrap(),
            &Value::String("value3".to_string())
        );
    }

    #[test]
    fn test_merge_array_complete_override() {
        let base: Value = serde_yaml::from_str("items: [a, b, c]").unwrap();
        let override_val: Value = serde_yaml::from_str("items: [d, e]").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged["items"].as_sequence().unwrap().len(), 2);
        assert_eq!(merged["items"][0], Value::String("d".to_string()));
    }

    #[test]
    fn test_merge_type_change_override() {
        let base: Value = serde_yaml::from_str("key: [1, 2, 3]").unwrap();
        let override_val: Value = serde_yaml::from_str("key: string_value").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged["key"], Value::String("string_value".to_string()));
    }

    #[test]
    fn test_merge_new_keys_added() {
        let base: Value = serde_yaml::from_str("key1: value1").unwrap();
        let override_val: Value = serde_yaml::from_str(
            r#"
key1: value1
key2: value2
key3: value3
"#,
        )
        .unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(
            merged.get(Value::String("key2".to_string())).unwrap(),
            &Value::String("value2".to_string())
        );
        assert_eq!(
            merged.get(Value::String("key3".to_string())).unwrap(),
            &Value::String("value3".to_string())
        );
    }

    #[test]
    fn test_merge_empty_base() {
        let base = Value::Mapping(Mapping::new());
        let override_val: Value = serde_yaml::from_str(
            r#"
key1: value1
key2: value2
"#,
        )
        .unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged, override_val);
    }

    #[test]
    fn test_merge_empty_override() {
        let base: Value = serde_yaml::from_str(
            r#"
key1: value1
key2: value2
"#,
        )
        .unwrap();
        let override_val = Value::Mapping(Mapping::new());
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged, base);
    }

    #[test]
    fn test_merge_null_override() {
        let base: Value = serde_yaml::from_str("key: value1").unwrap();
        let override_val: Value = serde_yaml::from_str("key: null").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert!(merged["key"].is_null());
    }

    #[test]
    fn test_merge_number_override() {
        let base: Value = serde_yaml::from_str("count: 10").unwrap();
        let override_val: Value = serde_yaml::from_str("count: 20").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged["count"], Value::Number(20.into()));
    }

    #[test]
    fn test_merge_bool_override() {
        let base: Value = serde_yaml::from_str("enabled: false").unwrap();
        let override_val: Value = serde_yaml::from_str("enabled: true").unwrap();
        let merged = merge_yaml_values(&base, &override_val);
        assert_eq!(merged["enabled"], Value::Bool(true));
    }
}
