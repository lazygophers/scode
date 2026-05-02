# 17-Anthropic-tool转换

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait, 09-ToolUse协议]
- 产出:
  - `crates/scode-provider-anthropic/Cargo.toml`（修改，添加 scode-plugin 依赖）
  - `crates/scode-provider-anthropic/src/tool_convert.rs`（新建）
  - `crates/scode-provider-anthropic/src/lib.rs`（修改，导出 tool_convert 模块）
- 预计代码行数: ~350
- 验收命令: `cargo test -p scode-provider-anthropic --lib tool_convert`

## 目标
实现 scode 统一工具定义（`ToolDefinition` / `RichToolDefinition`）与 Anthropic API tools 格式之间的双向转换。输出严格匹配 Anthropic 官方 API 文档的 `tools` 字段格式。

## 约束
- MUST: `to_anthropic_tool` 输出与 Anthropic 官方文档完全一致（name, description, input_schema 三字段结构）
- MUST: `input_schema` 的 `required` 数组从 `ToolParameter.required == true` 的参数名收集
- MUST: 嵌套 `Object` / `Array` 类型递归转换，深度无限制
- MUST: `ParamType` 六种变体全部映射（String→"string", Number→"number", Integer→"integer", Boolean→"boolean", Array→递归, Object→递归）
- MUST: `enum_values` 存在时输出 `"enum"` 字段
- MUST: `default` 存在时输出 `"default"` 字段
- MUST: `AnthropicToolConverter` 为无状态 struct，所有方法为关联函数
- MUST NOT: 不引入本 spec 未列出的外部依赖
- MUST NOT: 不修改 `scode-plugin` 中已有的类型定义
- 只修改以下文件: `crates/scode-provider-anthropic/Cargo.toml`, `crates/scode-provider-anthropic/src/tool_convert.rs`, `crates/scode-provider-anthropic/src/lib.rs`

## 前置知识

06-插件trait 产出了基础 `ToolDefinition`（位于 `crates/scode-plugin/src/types.rs`）：

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}
```

09-ToolUse协议 产出了增强类型（位于 `crates/scode-plugin/src/tool_schema.rs`）：

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamType {
    String,
    Number,
    Integer,
    Boolean,
    Array { items: Box<ParamType> },
    Object { properties: Vec<ToolParameter> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolParameter {
    pub name: String,
    pub description: String,
    pub param_type: ParamType,
    pub required: bool,
    pub default: Option<Value>,
    pub enum_values: Option<Vec<Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RichToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters: Vec<ToolParameter>,
}
```

Anthropic API tools 格式（官方文档）：

```json
{
  "name": "get_weather",
  "description": "Get current weather",
  "input_schema": {
    "type": "object",
    "properties": {
      "location": {
        "type": "string",
        "description": "City name"
      }
    },
    "required": ["location"]
  }
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-provider-anthropic/Cargo.toml` | 修改 | 添加 `scode-plugin` 依赖 |
| `crates/scode-provider-anthropic/src/tool_convert.rs` | 新建 | `AnthropicToolConverter` 实现 |
| `crates/scode-provider-anthropic/src/lib.rs` | 修改 | 添加 `pub mod tool_convert;` |

## 数据结构

```rust
// crates/scode-provider-anthropic/src/tool_convert.rs

/// Anthropic API tools 格式转换器
///
/// 无状态结构体，所有方法为关联函数。
/// 将 scode 内部的工具定义转换为 Anthropic API 所需的 JSON 格式。
pub struct AnthropicToolConverter;
```

无额外数据结构，转换直接输出 `serde_json::Value`。

## 函数签名

```rust
// crates/scode-provider-anthropic/src/tool_convert.rs

use serde_json::Value;
use scode_plugin::types::ToolDefinition;
use scode_plugin::tool_schema::{RichToolDefinition, ToolParameter, ParamType};

impl AnthropicToolConverter {
    /// 批量转换基础 ToolDefinition 为 Anthropic tools JSON 数组
    pub fn to_anthropic_tools(tools: &[ToolDefinition]) -> Vec<Value>;

    /// 单个基础 ToolDefinition 转换
    ///
    /// ToolDefinition.input_schema 已是 JSON Schema Value，
    /// 直接包装为 { name, description, input_schema } 结构。
    pub fn to_anthropic_tool(tool: &ToolDefinition) -> Value;

    /// 批量转换 RichToolDefinition 为 Anthropic tools JSON 数组
    pub fn rich_to_anthropic_tools(tools: &[RichToolDefinition]) -> Vec<Value>;

    /// 单个 RichToolDefinition 转换
    ///
    /// 将结构化的 parameters 转换为 Anthropic 要求的 input_schema。
    pub fn rich_to_anthropic_tool(tool: &RichToolDefinition) -> Value;

    /// 将 Vec<ToolParameter> 转换为 Anthropic input_schema
    ///
    /// 输出: { "type": "object", "properties": {...}, "required": [...] }
    fn parameters_to_input_schema(params: &[ToolParameter]) -> Value;

    /// 将单个 ToolParameter 转换为 JSON Schema property value
    fn param_to_schema(param: &ToolParameter) -> Value;

    /// 将 ParamType 转换为 JSON Schema 类型描述
    fn param_type_to_schema(param_type: &ParamType) -> Value;
}
```

## 实现步骤

### 步骤 1: 修改 Cargo.toml 添加依赖

`crates/scode-provider-anthropic/Cargo.toml` 添加：

```toml
[dependencies]
scode-plugin = { path = "../scode-plugin" }
serde_json = { workspace = true }
```

### 步骤 2: 修改 lib.rs 导出模块

`crates/scode-provider-anthropic/src/lib.rs` 添加：

```rust
pub mod tool_convert;
```

### 步骤 3: 实现 tool_convert.rs

`crates/scode-provider-anthropic/src/tool_convert.rs`：

```rust
//! Anthropic API tools 格式转换器
//!
//! 将 scode 内部的 `ToolDefinition` / `RichToolDefinition` 转换为
//! Anthropic API 所需的 tools JSON 格式。

use serde_json::{json, Value};

use scode_plugin::tool_schema::{ParamType, RichToolDefinition, ToolParameter};
use scode_plugin::types::ToolDefinition;

/// Anthropic API tools 格式转换器
///
/// 无状态结构体，所有方法为关联函数。
pub struct AnthropicToolConverter;

impl AnthropicToolConverter {
    /// 批量转换基础 ToolDefinition 为 Anthropic tools JSON 数组
    pub fn to_anthropic_tools(tools: &[ToolDefinition]) -> Vec<Value> {
        tools.iter().map(Self::to_anthropic_tool).collect()
    }

    /// 单个基础 ToolDefinition 转换
    ///
    /// `ToolDefinition.input_schema` 已是 JSON Schema Value，
    /// 直接包装为 Anthropic 要求的 `{ name, description, input_schema }` 结构。
    pub fn to_anthropic_tool(tool: &ToolDefinition) -> Value {
        json!({
            "name": tool.name,
            "description": tool.description,
            "input_schema": tool.input_schema
        })
    }

    /// 批量转换 RichToolDefinition 为 Anthropic tools JSON 数组
    pub fn rich_to_anthropic_tools(tools: &[RichToolDefinition]) -> Vec<Value> {
        tools.iter().map(Self::rich_to_anthropic_tool).collect()
    }

    /// 单个 RichToolDefinition 转换
    ///
    /// 将结构化的 `parameters` 转换为 Anthropic 要求的 `input_schema`。
    pub fn rich_to_anthropic_tool(tool: &RichToolDefinition) -> Value {
        json!({
            "name": tool.name,
            "description": tool.description,
            "input_schema": Self::parameters_to_input_schema(&tool.parameters)
        })
    }

    /// 将 `Vec<ToolParameter>` 转换为 Anthropic `input_schema`
    ///
    /// 输出格式:
    /// ```json
    /// {
    ///   "type": "object",
    ///   "properties": { ... },
    ///   "required": ["param1", "param2"]
    /// }
    /// ```
    fn parameters_to_input_schema(params: &[ToolParameter]) -> Value {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();

        for param in params {
            properties.insert(param.name.clone(), Self::param_to_schema(param));
            if param.required {
                required.push(Value::String(param.name.clone()));
            }
        }

        let mut schema = serde_json::Map::new();
        schema.insert("type".to_string(), Value::String("object".to_string()));
        schema.insert("properties".to_string(), Value::Object(properties));

        if !required.is_empty() {
            schema.insert("required".to_string(), Value::Array(required));
        }

        Value::Object(schema)
    }

    /// 将单个 `ToolParameter` 转换为 JSON Schema property value
    ///
    /// 包含 type、description，以及可选的 enum、default 字段。
    fn param_to_schema(param: &ToolParameter) -> Value {
        let mut schema = match Self::param_type_to_schema(&param.param_type) {
            Value::Object(map) => map,
            // param_type_to_schema 始终返回 Object，此分支不应到达
            other => {
                let mut map = serde_json::Map::new();
                map.insert("type".to_string(), other);
                map
            }
        };

        // 添加 description
        schema.insert(
            "description".to_string(),
            Value::String(param.description.clone()),
        );

        // 添加 enum 约束（如果存在）
        if let Some(ref enum_values) = param.enum_values {
            schema.insert("enum".to_string(), Value::Array(enum_values.clone()));
        }

        // 添加 default 值（如果存在）
        if let Some(ref default) = param.default {
            schema.insert("default".to_string(), default.clone());
        }

        Value::Object(schema)
    }

    /// 将 `ParamType` 转换为 JSON Schema 类型描述
    ///
    /// 返回值始终为 `Value::Object`，至少包含 `"type"` 字段。
    fn param_type_to_schema(param_type: &ParamType) -> Value {
        match param_type {
            ParamType::String => json!({ "type": "string" }),
            ParamType::Number => json!({ "type": "number" }),
            ParamType::Integer => json!({ "type": "integer" }),
            ParamType::Boolean => json!({ "type": "boolean" }),
            ParamType::Array { items } => {
                json!({
                    "type": "array",
                    "items": Self::param_type_to_schema(items)
                })
            }
            ParamType::Object { properties } => {
                Self::parameters_to_input_schema(properties)
            }
        }
    }
}
```

## 测试用例

```rust
// crates/scode-provider-anthropic/src/tool_convert.rs

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // ── 基础 ToolDefinition 转换 ──────────────────────

    #[test]
    fn test_to_anthropic_tool_basic() {
        let tool = ToolDefinition {
            name: "get_weather".to_string(),
            description: "Get current weather".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "location": {
                        "type": "string",
                        "description": "City name"
                    }
                },
                "required": ["location"]
            }),
        };

        let result = AnthropicToolConverter::to_anthropic_tool(&tool);

        assert_eq!(result["name"], "get_weather");
        assert_eq!(result["description"], "Get current weather");
        assert_eq!(result["input_schema"]["type"], "object");
        assert_eq!(
            result["input_schema"]["properties"]["location"]["type"],
            "string"
        );
        assert_eq!(
            result["input_schema"]["required"],
            json!(["location"])
        );
    }

    #[test]
    fn test_to_anthropic_tools_batch() {
        let tools = vec![
            ToolDefinition {
                name: "tool_a".to_string(),
                description: "Tool A".to_string(),
                input_schema: json!({"type": "object", "properties": {}}),
            },
            ToolDefinition {
                name: "tool_b".to_string(),
                description: "Tool B".to_string(),
                input_schema: json!({"type": "object", "properties": {}}),
            },
        ];

        let result = AnthropicToolConverter::to_anthropic_tools(&tools);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0]["name"], "tool_a");
        assert_eq!(result[1]["name"], "tool_b");
    }

    #[test]
    fn test_to_anthropic_tools_empty() {
        let tools: Vec<ToolDefinition> = vec![];
        let result = AnthropicToolConverter::to_anthropic_tools(&tools);
        assert!(result.is_empty());
    }

    // ── RichToolDefinition 转换 ───────────────────────

    #[test]
    fn test_rich_to_anthropic_tool_simple() {
        let tool = RichToolDefinition {
            name: "get_weather".to_string(),
            description: "Get current weather".to_string(),
            parameters: vec![ToolParameter {
                name: "location".to_string(),
                description: "City name".to_string(),
                param_type: ParamType::String,
                required: true,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);

        assert_eq!(result["name"], "get_weather");
        assert_eq!(result["description"], "Get current weather");
        assert_eq!(result["input_schema"]["type"], "object");
        assert_eq!(
            result["input_schema"]["properties"]["location"]["type"],
            "string"
        );
        assert_eq!(
            result["input_schema"]["properties"]["location"]["description"],
            "City name"
        );
        assert_eq!(
            result["input_schema"]["required"],
            json!(["location"])
        );
    }

    #[test]
    fn test_rich_to_anthropic_tool_all_param_types() {
        let tool = RichToolDefinition {
            name: "multi_type".to_string(),
            description: "Test all param types".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "text".to_string(),
                    description: "A string".to_string(),
                    param_type: ParamType::String,
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "count".to_string(),
                    description: "An integer".to_string(),
                    param_type: ParamType::Integer,
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "score".to_string(),
                    description: "A number".to_string(),
                    param_type: ParamType::Number,
                    required: false,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "verbose".to_string(),
                    description: "A boolean".to_string(),
                    param_type: ParamType::Boolean,
                    required: false,
                    default: Some(json!(false)),
                    enum_values: None,
                },
            ],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let props = &result["input_schema"]["properties"];

        assert_eq!(props["text"]["type"], "string");
        assert_eq!(props["count"]["type"], "integer");
        assert_eq!(props["score"]["type"], "number");
        assert_eq!(props["verbose"]["type"], "boolean");
        assert_eq!(props["verbose"]["default"], json!(false));

        // required 只包含 text 和 count
        let required = result["input_schema"]["required"]
            .as_array()
            .unwrap();
        assert_eq!(required.len(), 2);
        assert!(required.contains(&json!("text")));
        assert!(required.contains(&json!("count")));
    }

    #[test]
    fn test_rich_to_anthropic_tool_no_required() {
        let tool = RichToolDefinition {
            name: "optional_only".to_string(),
            description: "All optional".to_string(),
            parameters: vec![ToolParameter {
                name: "hint".to_string(),
                description: "Optional hint".to_string(),
                param_type: ParamType::String,
                required: false,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);

        // required 数组不应出现（为空时省略）
        assert!(result["input_schema"].get("required").is_none());
    }

    #[test]
    fn test_rich_to_anthropic_tool_with_enum() {
        let tool = RichToolDefinition {
            name: "set_format".to_string(),
            description: "Set output format".to_string(),
            parameters: vec![ToolParameter {
                name: "format".to_string(),
                description: "Output format".to_string(),
                param_type: ParamType::String,
                required: true,
                default: Some(json!("json")),
                enum_values: Some(vec![
                    json!("json"),
                    json!("yaml"),
                    json!("toml"),
                ]),
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let format_prop = &result["input_schema"]["properties"]["format"];

        assert_eq!(format_prop["type"], "string");
        assert_eq!(
            format_prop["enum"],
            json!(["json", "yaml", "toml"])
        );
        assert_eq!(format_prop["default"], json!("json"));
    }

    #[test]
    fn test_rich_to_anthropic_tool_array_type() {
        let tool = RichToolDefinition {
            name: "process_tags".to_string(),
            description: "Process tags".to_string(),
            parameters: vec![ToolParameter {
                name: "tags".to_string(),
                description: "List of tags".to_string(),
                param_type: ParamType::Array {
                    items: Box::new(ParamType::String),
                },
                required: true,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let tags_prop = &result["input_schema"]["properties"]["tags"];

        assert_eq!(tags_prop["type"], "array");
        assert_eq!(tags_prop["items"]["type"], "string");
    }

    #[test]
    fn test_rich_to_anthropic_tool_nested_object() {
        let tool = RichToolDefinition {
            name: "create_user".to_string(),
            description: "Create a user".to_string(),
            parameters: vec![
                ToolParameter {
                    name: "name".to_string(),
                    description: "User name".to_string(),
                    param_type: ParamType::String,
                    required: true,
                    default: None,
                    enum_values: None,
                },
                ToolParameter {
                    name: "address".to_string(),
                    description: "User address".to_string(),
                    param_type: ParamType::Object {
                        properties: vec![
                            ToolParameter {
                                name: "street".to_string(),
                                description: "Street name".to_string(),
                                param_type: ParamType::String,
                                required: true,
                                default: None,
                                enum_values: None,
                            },
                            ToolParameter {
                                name: "city".to_string(),
                                description: "City name".to_string(),
                                param_type: ParamType::String,
                                required: true,
                                default: None,
                                enum_values: None,
                            },
                            ToolParameter {
                                name: "zip".to_string(),
                                description: "ZIP code".to_string(),
                                param_type: ParamType::String,
                                required: false,
                                default: None,
                                enum_values: None,
                            },
                        ],
                    },
                    required: true,
                    default: None,
                    enum_values: None,
                },
            ],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let address = &result["input_schema"]["properties"]["address"];

        // 嵌套 Object 应展开为 { type: "object", properties: {...}, required: [...] }
        assert_eq!(address["type"], "object");
        assert_eq!(address["properties"]["street"]["type"], "string");
        assert_eq!(address["properties"]["city"]["type"], "string");
        assert_eq!(address["properties"]["zip"]["type"], "string");

        // 嵌套对象的 required
        let nested_required = address["required"].as_array().unwrap();
        assert_eq!(nested_required.len(), 2);
        assert!(nested_required.contains(&json!("street")));
        assert!(nested_required.contains(&json!("city")));
    }

    #[test]
    fn test_rich_to_anthropic_tool_deeply_nested() {
        // Array<Object> 嵌套
        let tool = RichToolDefinition {
            name: "batch_op".to_string(),
            description: "Batch operation".to_string(),
            parameters: vec![ToolParameter {
                name: "items".to_string(),
                description: "List of items".to_string(),
                param_type: ParamType::Array {
                    items: Box::new(ParamType::Object {
                        properties: vec![
                            ToolParameter {
                                name: "id".to_string(),
                                description: "Item ID".to_string(),
                                param_type: ParamType::Integer,
                                required: true,
                                default: None,
                                enum_values: None,
                            },
                            ToolParameter {
                                name: "labels".to_string(),
                                description: "Item labels".to_string(),
                                param_type: ParamType::Array {
                                    items: Box::new(ParamType::String),
                                },
                                required: false,
                                default: None,
                                enum_values: None,
                            },
                        ],
                    }),
                },
                required: true,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let items = &result["input_schema"]["properties"]["items"];

        assert_eq!(items["type"], "array");
        assert_eq!(items["items"]["type"], "object");
        assert_eq!(items["items"]["properties"]["id"]["type"], "integer");
        assert_eq!(items["items"]["properties"]["labels"]["type"], "array");
        assert_eq!(
            items["items"]["properties"]["labels"]["items"]["type"],
            "string"
        );
    }

    #[test]
    fn test_rich_to_anthropic_tool_empty_parameters() {
        let tool = RichToolDefinition {
            name: "no_args".to_string(),
            description: "No arguments".to_string(),
            parameters: vec![],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);

        assert_eq!(result["input_schema"]["type"], "object");
        assert!(
            result["input_schema"]["properties"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        assert!(result["input_schema"].get("required").is_none());
    }

    #[test]
    fn test_rich_to_anthropic_tools_batch() {
        let tools = vec![
            RichToolDefinition {
                name: "tool_a".to_string(),
                description: "A".to_string(),
                parameters: vec![],
            },
            RichToolDefinition {
                name: "tool_b".to_string(),
                description: "B".to_string(),
                parameters: vec![],
            },
        ];

        let result = AnthropicToolConverter::rich_to_anthropic_tools(&tools);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0]["name"], "tool_a");
        assert_eq!(result[1]["name"], "tool_b");
    }

    // ── 输出格式严格验证 ─────────────────────────────

    #[test]
    fn test_output_matches_anthropic_docs_exactly() {
        // 验证输出与 Anthropic 官方文档示例完全一致
        let tool = RichToolDefinition {
            name: "get_weather".to_string(),
            description: "Get current weather".to_string(),
            parameters: vec![ToolParameter {
                name: "location".to_string(),
                description: "City name".to_string(),
                param_type: ParamType::String,
                required: true,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);

        let expected = json!({
            "name": "get_weather",
            "description": "Get current weather",
            "input_schema": {
                "type": "object",
                "properties": {
                    "location": {
                        "type": "string",
                        "description": "City name"
                    }
                },
                "required": ["location"]
            }
        });

        assert_eq!(result, expected);
    }

    #[test]
    fn test_nested_object_has_description_on_outer() {
        // 嵌套 Object 参数本身应带 description（作为 property value 的一部分）
        let tool = RichToolDefinition {
            name: "test".to_string(),
            description: "Test".to_string(),
            parameters: vec![ToolParameter {
                name: "config".to_string(),
                description: "Configuration object".to_string(),
                param_type: ParamType::Object {
                    properties: vec![ToolParameter {
                        name: "key".to_string(),
                        description: "Config key".to_string(),
                        param_type: ParamType::String,
                        required: true,
                        default: None,
                        enum_values: None,
                    }],
                },
                required: true,
                default: None,
                enum_values: None,
            }],
        };

        let result = AnthropicToolConverter::rich_to_anthropic_tool(&tool);
        let config = &result["input_schema"]["properties"]["config"];

        assert_eq!(config["type"], "object");
        assert_eq!(config["description"], "Configuration object");
        assert_eq!(config["properties"]["key"]["type"], "string");
    }
}
```

## 验收标准
1. `cargo test -p scode-provider-anthropic --lib tool_convert` 全部通过
2. `to_anthropic_tool` 对基础 `ToolDefinition` 原样包装（name + description + input_schema）
3. `rich_to_anthropic_tool` 输出格式与 Anthropic 官方文档示例完全一致
4. `required` 数组仅包含 `required == true` 的参数名；全部可选时省略 `required` 字段
5. 嵌套 `Object` 递归展开为 `{ "type": "object", "properties": {...}, "required": [...] }`
6. 嵌套 `Array` 递归展开为 `{ "type": "array", "items": {...} }`
7. `enum_values` 和 `default` 存在时正确输出对应字段
8. 空参数列表输出 `{ "type": "object", "properties": {} }`（无 required）

## 边界与异常
| 场景 | 处理方式 |
|------|----------|
| 空工具列表 | 返回空 `Vec<Value>` |
| 空参数列表 | 输出 `{ "type": "object", "properties": {} }`，不含 required |
| 所有参数均为可选 | 不输出 `required` 字段 |
| 深度嵌套 Object（>3 层） | 递归处理，无深度限制 |
| Array<Array<Object>> | 递归处理，items 内嵌 items |
| ToolDefinition.input_schema 非 object | 原样透传，不做校验（信任上游） |
| 参数名含特殊字符 | 原样透传，Anthropic API 侧校验 |
