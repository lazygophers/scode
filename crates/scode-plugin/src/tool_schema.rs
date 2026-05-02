//! ToolUse 统一协议 — 结构化工具参数 schema
//!
//! 定义 scode 内部工具描述格式（基于 JSON Schema draft-07）。
//! 各 LLM Provider 插件负责将此格式转换为各自 API 所需格式。
//!
//! # 核心类型
//!
//! - [`RichToolDefinition`][]: 结构化工具定义，可生成 JSON Schema
//! - [`RichToolResult`][]: 多内容块工具结果
//! - [`ToolParameter`][]: 单个参数描述
//! - [`ParamType`][]: 参数类型枚举
//!
//! [`RichToolDefinition`]: RichToolDefinition
//! [`RichToolResult`]: RichToolResult
//! [`ToolParameter`]: ToolParameter
//! [`ParamType`]: ParamType
//!
//! # 示例
//!
//! ```rust
//! use scode_plugin::tool_schema::{RichToolDefinition, ToolParameter, ParamType};
//!
//! let def = RichToolDefinition {
//!     name: "read_file".to_string(),
//!     description: "Read file contents".to_string(),
//!     parameters: vec![
//!         ToolParameter {
//!             name: "path".to_string(),
//!             description: "File path to read".to_string(),
//!             param_type: ParamType::String,
//!             required: true,
//!             default: None,
//!             enum_values: None,
//!         },
//!     ],
//! };
//!
//! let schema = def.to_json_schema();
//! assert_eq!(schema["type"], "object");
//! assert_eq!(schema["required"], serde_json::json!(["path"]));
//! ```

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::types::ToolDefinition;
use scode_core::{Result, ScodeError};

// ──────────────────────────────────────────
// 参数类型系统
// ──────────────────────────────────────────

/// 工具参数的 JSON Schema 类型
///
/// 基于 JSON Schema draft-07 的类型子集，覆盖工具调用中常见的参数类型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamType {
    /// 字符串类型
    String,
    /// 浮点数类型
    Number,
    /// 整数类型
    Integer,
    /// 布尔类型
    Boolean,
    /// 数组类型，含元素类型
    Array {
        /// 数组元素的类型
        items: Box<ParamType>,
    },
    /// 对象类型，含属性列表
    Object {
        /// 对象的属性定义
        properties: Vec<ToolParameter>,
    },
}

impl ParamType {
    /// 将参数类型转换为 JSON Schema 类型对象
    ///
    /// 递归处理 Array 和 Object 类型。
    fn to_json_schema(&self) -> Value {
        match self {
            ParamType::String => json!({"type": "string"}),
            ParamType::Number => json!({"type": "number"}),
            ParamType::Integer => json!({"type": "integer"}),
            ParamType::Boolean => json!({"type": "boolean"}),
            ParamType::Array { items } => {
                json!({
                    "type": "array",
                    "items": items.to_json_schema()
                })
            }
            ParamType::Object { properties } => {
                let mut props = serde_json::Map::new();
                let mut required = Vec::new();

                for param in properties {
                    let mut prop_schema = param.param_type.to_json_schema();
                    if let Value::Object(ref mut obj) = prop_schema {
                        obj.insert(
                            "description".to_string(),
                            Value::String(param.description.clone()),
                        );
                        if let Some(ref default) = param.default {
                            obj.insert("default".to_string(), default.clone());
                        }
                        if let Some(ref enum_vals) = param.enum_values {
                            obj.insert("enum".to_string(), Value::Array(enum_vals.clone()));
                        }
                    }
                    props.insert(param.name.clone(), prop_schema);
                    if param.required {
                        required.push(Value::String(param.name.clone()));
                    }
                }

                let mut schema = json!({
                    "type": "object",
                    "properties": props
                });

                if !required.is_empty() {
                    schema["required"] = Value::Array(required);
                }

                schema
            }
        }
    }

    /// 从 JSON Schema type 字符串解析为 ParamType
    ///
    /// 支持 "string", "number", "integer", "boolean", "array", "object"。
    fn from_json_schema(schema: &Value) -> Result<Self> {
        let type_str = schema["type"]
            .as_str()
            .ok_or_else(|| ScodeError::parse("json_schema", "missing or invalid 'type' field"))?;

        match type_str {
            "string" => Ok(ParamType::String),
            "number" => Ok(ParamType::Number),
            "integer" => Ok(ParamType::Integer),
            "boolean" => Ok(ParamType::Boolean),
            "array" => {
                let items_schema = &schema["items"];
                if items_schema.is_null() {
                    // 无 items 定义时默认为 string 数组
                    Ok(ParamType::Array {
                        items: Box::new(ParamType::String),
                    })
                } else {
                    let items = ParamType::from_json_schema(items_schema)?;
                    Ok(ParamType::Array {
                        items: Box::new(items),
                    })
                }
            }
            "object" => {
                let properties = parse_properties_from_schema(schema)?;
                Ok(ParamType::Object { properties })
            }
            unknown => Err(ScodeError::parse(
                "json_schema",
                format!("unsupported type: '{}'", unknown),
            )),
        }
    }
}

/// 从 JSON Schema 的 properties 字段解析参数列表
fn parse_properties_from_schema(schema: &Value) -> Result<Vec<ToolParameter>> {
    let mut parameters = Vec::new();

    let properties = match schema.get("properties") {
        Some(Value::Object(props)) => props,
        Some(_) => {
            return Err(ScodeError::parse(
                "json_schema",
                "'properties' must be an object",
            ));
        }
        None => return Ok(parameters),
    };

    let required_list: Vec<&str> = schema
        .get("required")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();

    for (name, prop_schema) in properties {
        let param_type = ParamType::from_json_schema(prop_schema)?;

        let description = prop_schema
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let default = prop_schema.get("default").cloned();

        let enum_values = prop_schema.get("enum").and_then(|v| v.as_array()).cloned();

        let required = required_list.contains(&name.as_str());

        parameters.push(ToolParameter {
            name: name.clone(),
            description,
            param_type,
            required,
            default,
            enum_values,
        });
    }

    Ok(parameters)
}

// ──────────────────────────────────────────
// ToolParameter
// ──────────────────────────────────────────

/// 工具参数定义
///
/// 描述单个工具参数的名称、类型、约束等信息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolParameter {
    /// 参数名称（JSON key）
    pub name: String,
    /// 参数描述（供 LLM 理解用途）
    pub description: String,
    /// 参数类型
    pub param_type: ParamType,
    /// 是否必须
    pub required: bool,
    /// 默认值（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// 枚举值约束（可选，限制参数取值范围）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enum_values: Option<Vec<Value>>,
}

// ──────────────────────────────────────────
// RichToolDefinition
// ──────────────────────────────────────────

/// 增强版工具定义（结构化参数 schema）
///
/// 与 spec 06 的 `ToolDefinition`（`input_schema: Value`）不同，
/// 此版本使用结构化的 `Vec<ToolParameter>` 描述参数。
/// 通过 `to_json_schema()` 可生成标准 JSON Schema。
/// 通过 `to_basic()` 可降级为 spec 06 的 `ToolDefinition`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RichToolDefinition {
    /// 工具名称（唯一标识）
    pub name: String,
    /// 工具描述（供 LLM 理解用途）
    pub description: String,
    /// 参数列表
    pub parameters: Vec<ToolParameter>,
}

impl RichToolDefinition {
    /// 转换为标准 JSON Schema（draft-07 格式）
    ///
    /// 输出顶层为 `{"type": "object", "properties": {...}, "required": [...]}`。
    /// 无参数时输出 `{"type": "object", "properties": {}}`。
    pub fn to_json_schema(&self) -> Value {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();

        for param in &self.parameters {
            let mut prop_schema = param.param_type.to_json_schema();

            if let Value::Object(ref mut obj) = prop_schema {
                obj.insert(
                    "description".to_string(),
                    Value::String(param.description.clone()),
                );
                if let Some(ref default) = param.default {
                    obj.insert("default".to_string(), default.clone());
                }
                if let Some(ref enum_vals) = param.enum_values {
                    obj.insert("enum".to_string(), Value::Array(enum_vals.clone()));
                }
            }

            properties.insert(param.name.clone(), prop_schema);

            if param.required {
                required.push(Value::String(param.name.clone()));
            }
        }

        let mut schema = json!({
            "type": "object",
            "properties": properties
        });

        if !required.is_empty() {
            schema["required"] = Value::Array(required);
        }

        schema
    }

    /// 从 JSON Schema 解析为 RichToolDefinition
    ///
    /// 支持标准 JSON Schema draft-07 格式。
    /// `name` 和 `description` 需外部提供（JSON Schema 中通常不含工具名称）。
    pub fn from_json_schema(name: &str, description: &str, schema: &Value) -> Result<Self> {
        let parameters = parse_properties_from_schema(schema)?;

        Ok(Self {
            name: name.to_string(),
            description: description.to_string(),
            parameters,
        })
    }

    /// 降级为 spec 06 的基础 ToolDefinition
    ///
    /// 将结构化参数转换为 JSON Schema Value，填入 `input_schema` 字段。
    pub fn to_basic(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name.clone(),
            description: self.description.clone(),
            input_schema: self.to_json_schema(),
        }
    }
}

// ──────────────────────────────────────────
// ToolResultContent
// ──────────────────────────────────────────

/// 工具结果内容块
///
/// 支持多模态结果返回。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolResultContent {
    /// 纯文本结果
    Text { text: String },
    /// 结构化 JSON 结果
    Json { data: Value },
    /// 图片结果（Base64 编码）
    Image {
        /// Base64 编码的图片数据
        base64: String,
        /// MIME 类型，如 "image/png", "image/jpeg"
        media_type: String,
    },
}

// ──────────────────────────────────────────
// RichToolResult
// ──────────────────────────────────────────

/// 增强版工具执行结果
///
/// 支持多内容块、结构化错误标识。
/// 与 spec 06 的 `ToolResult` 不同，此版本支持多模态内容和 call_id 追踪。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RichToolResult {
    /// 对应 ToolCallRequested 的 call_id
    pub call_id: String,
    /// 结果内容（可包含多个内容块）
    pub content: Vec<ToolResultContent>,
    /// 是否为错误结果
    pub is_error: bool,
}

impl RichToolResult {
    /// 创建纯文本成功结果
    pub fn text(call_id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            call_id: call_id.into(),
            content: vec![ToolResultContent::Text { text: text.into() }],
            is_error: false,
        }
    }

    /// 创建 JSON 成功结果
    pub fn json(call_id: impl Into<String>, data: Value) -> Self {
        Self {
            call_id: call_id.into(),
            content: vec![ToolResultContent::Json { data }],
            is_error: false,
        }
    }

    /// 创建错误结果
    pub fn error(call_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            call_id: call_id.into(),
            content: vec![ToolResultContent::Text {
                text: message.into(),
            }],
            is_error: true,
        }
    }
}

// ──────────────────────────────────────────
// 参数验证
// ──────────────────────────────────────────

/// 验证工具调用参数是否符合工具定义的 schema
///
/// 检查项：
/// 1. `args` 必须是 JSON Object
/// 2. 所有 `required: true` 的参数必须存在
/// 3. 每个已提供参数值的类型与定义匹配
/// 4. 如果有 `enum_values` 约束，值必须在其中
///
/// 不检查的项（v0.1 简化）：
/// - 未定义的额外参数（允许传入，不报错）
/// - 嵌套 Object 内部的 required 校验（仅校验顶层）
pub fn validate_args(def: &RichToolDefinition, args: &Value) -> Result<()> {
    let obj = args
        .as_object()
        .ok_or_else(|| ScodeError::plugin(&def.name, "tool arguments must be a JSON object"))?;

    // 检查 required 参数是否存在
    for param in &def.parameters {
        if param.required && !obj.contains_key(&param.name) {
            return Err(ScodeError::plugin(
                &def.name,
                format!("missing required parameter: '{}'", param.name),
            ));
        }
    }

    // 检查每个已提供参数的类型
    for param in &def.parameters {
        if let Some(value) = obj.get(&param.name) {
            validate_type(&def.name, &param.name, &param.param_type, value)?;

            // 检查 enum 约束
            if let Some(ref enum_values) = param.enum_values {
                if !enum_values.contains(value) {
                    return Err(ScodeError::plugin(
                        &def.name,
                        format!(
                            "parameter '{}' value {:?} not in allowed values: {:?}",
                            param.name, value, enum_values
                        ),
                    ));
                }
            }
        }
    }

    Ok(())
}

/// 验证单个值是否匹配指定的参数类型
fn validate_type(
    tool_name: &str,
    param_name: &str,
    param_type: &ParamType,
    value: &Value,
) -> Result<()> {
    let type_matches = match param_type {
        ParamType::String => value.is_string(),
        ParamType::Number => value.is_number(),
        ParamType::Integer => value.is_i64() || value.is_u64(),
        ParamType::Boolean => value.is_boolean(),
        ParamType::Array { items } => {
            if let Some(arr) = value.as_array() {
                for (i, item) in arr.iter().enumerate() {
                    validate_type(tool_name, &format!("{}[{}]", param_name, i), items, item)?;
                }
                true
            } else {
                false
            }
        }
        ParamType::Object { .. } => value.is_object(),
    };

    if !type_matches {
        let expected = match param_type {
            ParamType::String => "string",
            ParamType::Number => "number",
            ParamType::Integer => "integer",
            ParamType::Boolean => "boolean",
            ParamType::Array { .. } => "array",
            ParamType::Object { .. } => "object",
        };
        return Err(ScodeError::plugin(
            tool_name,
            format!(
                "parameter '{}' expected type '{}', got {:?}",
                param_name, expected, value
            ),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ──────────────────────────────────────
    // 辅助函数
    // ──────────────────────────────────────

    /// 构造一个用于测试的 read_file 工具定义
    fn make_read_file_def() -> RichToolDefinition {
        RichToolDefinition {
            name: "read_file".to_string(),
            description: "Read the contents of a file".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "path".to_string(),
                    description: "Absolute file path".to_string(),
                    param_type: ParamType::String,
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "encoding".to_string(),
                    description: "File encoding".to_string(),
                    param_type: ParamType::String,
                    required: false,
                    default: Some(json!("utf-8")),
                    enum_values: Some(vec![json!("utf-8"), json!("ascii"), json!("latin-1")]),
                },
                ToolParameter {
                    name: "line_count".to_string(),
                    description: "Max lines to read".to_string(),
                    param_type: ParamType::Integer,
                    required: false,
                    default: None,
                    enum_values: None,
                },
            ],
        }
    }

    /// 构造一个含嵌套类型的工具定义
    fn make_search_def() -> RichToolDefinition {
        RichToolDefinition {
            name: "search".to_string(),
            description: "Search files by pattern".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "patterns".to_string(),
                    description: "Search patterns".to_string(),
                    param_type: ParamType::Array {
                        items: Box::new(ParamType::String),
                    },
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "case_sensitive".to_string(),
                    description: "Case sensitive search".to_string(),
                    param_type: ParamType::Boolean,
                    required: false,
                    default: Some(json!(false)),
                    enum_values: None,
                },
            ],
        }
    }

    // ──────────────────────────────────────
    // to_json_schema 测试
    // ──────────────────────────────────────

    #[test]
    fn test_to_json_schema_basic() {
        let def = make_read_file_def();
        let schema = def.to_json_schema();

        assert_eq!(schema["type"], "object");

        // properties 存在
        let props = schema["properties"].as_object().unwrap();
        assert!(props.contains_key("path"));
        assert!(props.contains_key("encoding"));
        assert!(props.contains_key("line_count"));

        // path 是 string 类型
        assert_eq!(props["path"]["type"], "string");
        assert_eq!(props["path"]["description"], "Absolute file path");

        // encoding 有 default 和 enum
        assert_eq!(props["encoding"]["type"], "string");
        assert_eq!(props["encoding"]["default"], "utf-8");
        assert_eq!(
            props["encoding"]["enum"],
            json!(["utf-8", "ascii", "latin-1"])
        );

        // line_count 是 integer
        assert_eq!(props["line_count"]["type"], "integer");

        // required 只包含 path
        let required = schema["required"].as_array().unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0], "path");
    }

    #[test]
    fn test_to_json_schema_array_type() {
        let def = make_search_def();
        let schema = def.to_json_schema();

        let props = schema["properties"].as_object().unwrap();
        assert_eq!(props["patterns"]["type"], "array");
        assert_eq!(props["patterns"]["items"]["type"], "string");
    }

    #[test]
    fn test_to_json_schema_no_params() {
        let def = RichToolDefinition {
            name: "get_time".to_string(),
            description: "Get current time".to_string(),
            parameters: vec![],
        };
        let schema = def.to_json_schema();

        assert_eq!(schema["type"], "object");
        assert_eq!(schema["properties"], json!({}));
        // required 不应存在
        assert!(schema.get("required").is_none());
    }

    #[test]
    fn test_to_json_schema_nested_object() {
        let def = RichToolDefinition {
            name: "create_file".to_string(),
            description: "Create a file with metadata".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "path".to_string(),
                    description: "File path".to_string(),
                    param_type: ParamType::String,
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "metadata".to_string(),
                    description: "File metadata".to_string(),
                    param_type: ParamType::Object {
                        properties: vec![
                            ToolParameter {
                                name: "author".to_string(),
                                description: "File author".to_string(),
                                param_type: ParamType::String,
                                required: true,
                                default: None,
                                enum_values: None,
                            },
                            ToolParameter {
                                name: "tags".to_string(),
                                description: "Tags".to_string(),
                                param_type: ParamType::Array {
                                    items: Box::new(ParamType::String),
                                },
                                required: false,
                                default: None,
                                enum_values: None,
                            },
                        ],
                    },
                    required: false,
                    default: None,
                    enum_values: None,
                },
            ],
        };

        let schema = def.to_json_schema();
        let metadata_schema = &schema["properties"]["metadata"];
        assert_eq!(metadata_schema["type"], "object");

        let nested_props = metadata_schema["properties"].as_object().unwrap();
        assert_eq!(nested_props["author"]["type"], "string");
        assert_eq!(nested_props["tags"]["type"], "array");
        assert_eq!(nested_props["tags"]["items"]["type"], "string");
    }

    // ──────────────────────────────────────
    // from_json_schema 测试
    // ──────────────────────────────────────

    #[test]
    fn test_from_json_schema_basic() {
        let schema = json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "File path"
                },
                "verbose": {
                    "type": "boolean",
                    "description": "Verbose output"
                }
            },
            "required": ["path"]
        });

        let def = RichToolDefinition::from_json_schema("test", "A test tool", &schema).unwrap();
        assert_eq!(def.name, "test");
        assert_eq!(def.description, "A test tool");
        assert_eq!(def.parameters.len(), 2);

        // 找到 path 参数
        let path_param = def.parameters.iter().find(|p| p.name == "path").unwrap();
        assert_eq!(path_param.param_type, ParamType::String);
        assert!(path_param.required);
        assert_eq!(path_param.description, "File path");

        // 找到 verbose 参数
        let verbose_param = def.parameters.iter().find(|p| p.name == "verbose").unwrap();
        assert_eq!(verbose_param.param_type, ParamType::Boolean);
        assert!(!verbose_param.required);
    }

    #[test]
    fn test_from_json_schema_with_enum_and_default() {
        let schema = json!({
            "type": "object",
            "properties": {
                "format": {
                    "type": "string",
                    "description": "Output format",
                    "default": "json",
                    "enum": ["json", "yaml", "toml"]
                }
            }
        });

        let def = RichToolDefinition::from_json_schema("fmt", "Format tool", &schema).unwrap();
        let param = &def.parameters[0];
        assert_eq!(param.default, Some(json!("json")));
        assert_eq!(
            param.enum_values,
            Some(vec![json!("json"), json!("yaml"), json!("toml")])
        );
    }

    #[test]
    fn test_from_json_schema_invalid_type() {
        let schema = json!({
            "type": "object",
            "properties": {
                "data": {
                    "type": "unknown_type"
                }
            }
        });

        let result = RichToolDefinition::from_json_schema("test", "test", &schema);
        assert!(result.is_err());
    }

    // ──────────────────────────────────────
    // roundtrip 测试
    // ──────────────────────────────────────

    #[test]
    fn test_json_schema_roundtrip() {
        let original = make_read_file_def();
        let schema = original.to_json_schema();
        let restored =
            RichToolDefinition::from_json_schema(&original.name, &original.description, &schema)
                .unwrap();

        assert_eq!(restored.name, original.name);
        assert_eq!(restored.description, original.description);
        assert_eq!(restored.parameters.len(), original.parameters.len());

        // 验证每个参数
        for orig_param in &original.parameters {
            let restored_param = restored
                .parameters
                .iter()
                .find(|p| p.name == orig_param.name)
                .unwrap_or_else(|| {
                    panic!("missing parameter: {}", orig_param.name);
                });

            assert_eq!(restored_param.param_type, orig_param.param_type);
            assert_eq!(restored_param.required, orig_param.required);
            assert_eq!(restored_param.description, orig_param.description);
            assert_eq!(restored_param.default, orig_param.default);
            assert_eq!(restored_param.enum_values, orig_param.enum_values);
        }
    }

    // ──────────────────────────────────────
    // to_basic 测试
    // ──────────────────────────────────────

    #[test]
    fn test_to_basic() {
        let rich = make_read_file_def();
        let basic = rich.to_basic();

        assert_eq!(basic.name, "read_file");
        assert_eq!(basic.description, "Read the contents of a file");
        assert_eq!(basic.input_schema["type"], "object");
        assert!(basic.input_schema["properties"]["path"]["type"]
            .as_str()
            .is_some());
    }

    // ──────────────────────────────────────
    // validate_args 测试
    // ──────────────────────────────────────

    #[test]
    fn test_validate_args_valid() {
        let def = make_read_file_def();
        let args = json!({"path": "/tmp/test.txt"});
        assert!(validate_args(&def, &args).is_ok());
    }

    #[test]
    fn test_validate_args_valid_with_optional() {
        let def = make_read_file_def();
        let args = json!({
            "path": "/tmp/test.txt",
            "encoding": "utf-8",
            "line_count": 100
        });
        assert!(validate_args(&def, &args).is_ok());
    }

    #[test]
    fn test_validate_args_missing_required() {
        let def = make_read_file_def();
        let args = json!({"encoding": "utf-8"});
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("missing required parameter"));
        assert!(msg.contains("path"));
    }

    #[test]
    fn test_validate_args_wrong_type() {
        let def = make_read_file_def();
        let args = json!({"path": 12345});
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("expected type 'string'"));
    }

    #[test]
    fn test_validate_args_wrong_integer_type() {
        let def = make_read_file_def();
        let args = json!({"path": "/tmp/test.txt", "line_count": "not a number"});
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("expected type 'integer'"));
    }

    #[test]
    fn test_validate_args_enum_violation() {
        let def = make_read_file_def();
        let args = json!({"path": "/tmp/test.txt", "encoding": "gbk"});
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("not in allowed values"));
    }

    #[test]
    fn test_validate_args_not_object() {
        let def = make_read_file_def();
        let args = json!("just a string");
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("must be a JSON object"));
    }

    #[test]
    fn test_validate_args_extra_params_allowed() {
        let def = make_read_file_def();
        let args = json!({"path": "/tmp/test.txt", "unknown_param": "value"});
        // 额外参数不报错（v0.1 策略）
        assert!(validate_args(&def, &args).is_ok());
    }

    #[test]
    fn test_validate_args_array_type() {
        let def = make_search_def();
        let args = json!({"patterns": ["*.rs", "*.toml"]});
        assert!(validate_args(&def, &args).is_ok());
    }

    #[test]
    fn test_validate_args_array_wrong_item_type() {
        let def = make_search_def();
        let args = json!({"patterns": [123, 456]});
        let err = validate_args(&def, &args).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("expected type 'string'"));
        assert!(msg.contains("patterns[0]"));
    }

    #[test]
    fn test_validate_args_no_params_required() {
        let def = RichToolDefinition {
            name: "get_time".to_string(),
            description: "Get current time".to_string(),
            parameters: vec![],
        };
        let args = json!({});
        assert!(validate_args(&def, &args).is_ok());
    }

    // ──────────────────────────────────────
    // RichToolResult 测试
    // ──────────────────────────────────────

    #[test]
    fn test_rich_tool_result_text() {
        let result = RichToolResult::text("call-1", "hello world");
        assert_eq!(result.call_id, "call-1");
        assert!(!result.is_error);
        assert_eq!(result.content.len(), 1);
        match &result.content[0] {
            ToolResultContent::Text { text } => assert_eq!(text, "hello world"),
            other => panic!("expected Text, got {:?}", other),
        }
    }

    #[test]
    fn test_rich_tool_result_json() {
        let data = json!({"count": 42});
        let result = RichToolResult::json("call-2", data.clone());
        assert_eq!(result.call_id, "call-2");
        assert!(!result.is_error);
        match &result.content[0] {
            ToolResultContent::Json { data: d } => assert_eq!(*d, data),
            other => panic!("expected Json, got {:?}", other),
        }
    }

    #[test]
    fn test_rich_tool_result_error() {
        let result = RichToolResult::error("call-3", "file not found");
        assert_eq!(result.call_id, "call-3");
        assert!(result.is_error);
        match &result.content[0] {
            ToolResultContent::Text { text } => assert_eq!(text, "file not found"),
            other => panic!("expected Text, got {:?}", other),
        }
    }

    // ──────────────────────────────────────
    // ToolResultContent 序列化测试
    // ──────────────────────────────────────

    #[test]
    fn test_tool_result_content_serialize_text() {
        let content = ToolResultContent::Text {
            text: "hello".to_string(),
        };
        let json = serde_json::to_string(&content).unwrap();
        assert!(json.contains("\"type\":\"text\""));
        assert!(json.contains("\"text\":\"hello\""));

        let deserialized: ToolResultContent = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, content);
    }

    #[test]
    fn test_tool_result_content_serialize_json() {
        let content = ToolResultContent::Json {
            data: json!({"key": "value"}),
        };
        let json_str = serde_json::to_string(&content).unwrap();
        assert!(json_str.contains("\"type\":\"json\""));

        let deserialized: ToolResultContent = serde_json::from_str(&json_str).unwrap();
        assert_eq!(deserialized, content);
    }

    #[test]
    fn test_tool_result_content_serialize_image() {
        let content = ToolResultContent::Image {
            base64: "aGVsbG8=".to_string(),
            media_type: "image/png".to_string(),
        };
        let json = serde_json::to_string(&content).unwrap();
        assert!(json.contains("\"type\":\"image\""));
        assert!(json.contains("\"media_type\":\"image/png\""));

        let deserialized: ToolResultContent = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, content);
    }

    // ──────────────────────────────────────
    // RichToolResult 序列化测试
    // ──────────────────────────────────────

    #[test]
    fn test_rich_tool_result_serialize_roundtrip() {
        let result = RichToolResult {
            call_id: "call-99".to_string(),
            content: vec![
                ToolResultContent::Text {
                    text: "summary".to_string(),
                },
                ToolResultContent::Json {
                    data: json!({"lines": 42}),
                },
            ],
            is_error: false,
        };

        let json = serde_json::to_string(&result).unwrap();
        let deserialized: RichToolResult = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, result);
    }

    // ──────────────────────────────────────
    // ParamType 序列化测试
    // ──────────────────────────────────────

    #[test]
    fn test_param_type_serialize_roundtrip() {
        let types = vec![
            ParamType::String,
            ParamType::Number,
            ParamType::Integer,
            ParamType::Boolean,
            ParamType::Array {
                items: Box::new(ParamType::String),
            },
            ParamType::Object {
                properties: vec![ToolParameter {
                    name: "x".to_string(),
                    description: "x val".to_string(),
                    param_type: ParamType::Integer,
                    required: true,
                    default: None,
                    enum_values: None,
                }],
            },
        ];

        for pt in types {
            let json = serde_json::to_string(&pt).unwrap();
            let deserialized: ParamType = serde_json::from_str(&json).unwrap();
            assert_eq!(deserialized, pt, "roundtrip failed for {:?}", pt);
        }
    }

    // ──────────────────────────────────────
    // RichToolDefinition 序列化测试
    // ──────────────────────────────────────

    #[test]
    fn test_rich_tool_definition_serialize_roundtrip() {
        let def = make_read_file_def();
        let json = serde_json::to_string(&def).unwrap();
        let deserialized: RichToolDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, def);
    }
}
