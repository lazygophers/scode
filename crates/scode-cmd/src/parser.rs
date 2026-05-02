// crates/scode-cmd/src/parser.rs

// ──────────────────────────────────────────
// 解析结果
// ──────────────────────────────────────────

/// 命令解析结果
///
/// 从用户输入中提取的命令名和参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    /// 命令名（已转小写，不含 `/` 前缀）
    pub name: String,
    /// 参数字符串（命令名之后的内容，已 trim）
    pub args: String,
}

// ──────────────────────────────────────────
// 解析函数
// ──────────────────────────────────────────

/// 判断输入是否为命令格式（以 `/` 开头）
///
/// 不验证命令是否存在，只判断格式。
pub fn is_command(input: &str) -> bool {
    input.trim_start().starts_with('/')
}

/// 解析命令输入
///
/// 从以 `/` 开头的输入中提取命令名和参数。
///
/// # 解析规则
/// - 输入必须以 `/` 开头
/// - `/command arg1 arg2` → name=`"command"`, args=`"arg1 arg2"`
/// - `/command` → name=`"command"`, args=`""`
/// - `/` 或 `/ ` → 返回 `None`（无效命令）
/// - 命令名转小写存储
/// - 参数部分保留原始大小写，首尾 trim
///
/// # Returns
/// `Some(ParsedCommand)` 如果解析成功，`None` 如果格式无效。
pub fn parse_command_input(input: &str) -> Option<ParsedCommand> {
    let trimmed = input.trim();

    // 必须以 / 开头
    if !trimmed.starts_with('/') {
        return None;
    }

    // 去掉 / 前缀
    let after_slash = &trimmed[1..];

    // / 后面为空 → 无效命令
    if after_slash.is_empty() {
        return None;
    }

    // 分割命令名和参数
    let (name_part, args_part) = if let Some(space_idx) = after_slash.find(' ') {
        let name = after_slash[..space_idx].to_lowercase();
        let args = after_slash[space_idx + 1..].trim();
        (name, args)
    } else {
        // 无空格，整个是命令名
        (after_slash.to_lowercase(), "")
    };

    // 命令名不能为空（这种情况前面已处理，但再检查一次）
    if name_part.is_empty() {
        return None;
    }

    Some(ParsedCommand {
        name: name_part,
        args: args_part.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── is_command 测试 ──

    #[test]
    fn test_is_command_with_slash() {
        assert!(is_command("/help"));
        assert!(is_command("/help args"));
        assert!(is_command("/exit"));
    }

    #[test]
    fn test_is_command_with_leading_whitespace() {
        assert!(is_command("  /help"));
        assert!(is_command("\t/help"));
        assert!(is_command("\n/help"));
    }

    #[test]
    fn test_is_command_without_slash() {
        assert!(!is_command("help"));
        assert!(!is_command("command /help"));
        assert!(!is_command(""));
    }

    #[test]
    fn test_is_command_empty() {
        assert!(!is_command(""));
    }

    #[test]
    fn test_is_command_slash_only() {
        assert!(is_command("/"));
    }

    // ── parse_command_input 测试 ──

    #[test]
    fn test_parse_simple_command() {
        let result = parse_command_input("/help");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
        assert_eq!(parsed.args, "");
    }

    #[test]
    fn test_parse_command_with_args() {
        let result = parse_command_input("/help test");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
        assert_eq!(parsed.args, "test");
    }

    #[test]
    fn test_parse_command_with_multiple_args() {
        let result = parse_command_input("/config set key value");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "config");
        assert_eq!(parsed.args, "set key value");
    }

    #[test]
    fn test_parse_command_case_insensitive() {
        let result = parse_command_input("/HELP");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
    }

    #[test]
    fn test_parse_command_mixed_case() {
        let result = parse_command_input("/HeLp");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
    }

    #[test]
    fn test_parse_slash_only() {
        let result = parse_command_input("/");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_slash_with_space() {
        let result = parse_command_input("/ ");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_slash_with_multiple_spaces() {
        let result = parse_command_input("/   ");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_not_a_command() {
        let result = parse_command_input("help");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_empty_string() {
        let result = parse_command_input("");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_whitespace_only() {
        let result = parse_command_input("   ");
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_leading_whitespace() {
        let result = parse_command_input("  /help");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
    }

    #[test]
    fn test_parse_trailing_whitespace() {
        let result = parse_command_input("/help   ");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
        assert_eq!(parsed.args, "");
    }

    #[test]
    fn test_parse_args_trimmed() {
        let result = parse_command_input("/help   test  ");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "help");
        assert_eq!(parsed.args, "test");
    }

    #[test]
    fn test_parse_single_char_command() {
        let result = parse_command_input("/x");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "x");
        assert_eq!(parsed.args, "");
    }

    #[test]
    fn test_parse_command_with_numbers() {
        let result = parse_command_input("/cmd123 arg1");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "cmd123");
        assert_eq!(parsed.args, "arg1");
    }

    #[test]
    fn test_parse_command_with_hyphens() {
        let result = parse_command_input("/my-cmd arg");
        assert!(result.is_some());
        let parsed = result.unwrap();
        assert_eq!(parsed.name, "my-cmd");
        assert_eq!(parsed.args, "arg");
    }

    #[test]
    fn test_parsed_command_debug() {
        let cmd = ParsedCommand {
            name: "test".to_string(),
            args: "arg1 arg2".to_string(),
        };
        let debug_str = format!("{:?}", cmd);
        assert!(debug_str.contains("test"));
        assert!(debug_str.contains("arg1 arg2"));
    }

    #[test]
    fn test_parsed_command_clone() {
        let cmd = ParsedCommand {
            name: "test".to_string(),
            args: "args".to_string(),
        };
        let cloned = cmd.clone();
        assert_eq!(cmd.name, cloned.name);
        assert_eq!(cmd.args, cloned.args);
    }
}
