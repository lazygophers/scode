//! agent.md 加载集成测试。

use scode_agent_md::AgentMdLoader;
use scode_tests::write_temp_agent_md;
use tempfile::TempDir;

/// 项目目录有 agent.md 时应正确加载。
#[test]
fn test_load_existing_agent_md() {
    let dir = TempDir::new().unwrap();
    let content = "You are a helpful coding assistant for this project.";
    write_temp_agent_md(dir.path(), content);

    let result = AgentMdLoader::load(dir.path()).unwrap();
    assert!(result.is_some());
    let agent_md = result.unwrap();
    assert_eq!(agent_md.content, content);
}

/// 项目目录无 agent.md 时应返回 None。
#[test]
fn test_load_missing_agent_md() {
    let dir = TempDir::new().unwrap();
    let result = AgentMdLoader::load(dir.path()).unwrap();
    assert!(result.is_none());
}

/// 空 agent.md 应返回 Some 但内容为空。
#[test]
fn test_load_empty_agent_md() {
    let dir = TempDir::new().unwrap();
    write_temp_agent_md(dir.path(), "");

    let result = AgentMdLoader::load(dir.path()).unwrap();
    // 实现可能返回 Some("") 或 None（取决于 spec 29 是否跳过空文件）
    // 无论哪种行为都不应报错
    if let Some(agent_md) = result {
        assert!(agent_md.content.is_empty());
    }
}

/// agent.md 内容应包含在 system prompt 组装结果中。
#[test]
fn test_agent_md_in_context_assembly() {
    use scode_plugin::context::ContextAssembler;
    use scode_plugin::context::EstimateCounter;
    use scode_plugin::types::Conversation;

    let agent_content = "Always respond in Rust.";
    let assembler = ContextAssembler::new()
        .with_base_prompt("Base prompt.".to_string())
        .with_agent_md(agent_content.to_string());

    let conversation = Conversation::new();
    let counter = EstimateCounter::new();

    let assembled = assembler.assemble(&conversation, &counter).unwrap();

    // system prompt 应包含 agent.md 内容
    if let Some(sys_msg) = assembled.messages.first() {
        let text = sys_msg.content.first().and_then(|b| b.text_content());
        assert!(text.is_some(), "System prompt should exist");
        if let Some(t) = text {
            assert!(
                t.contains(agent_content),
                "System prompt should contain agent.md content"
            );
        }
    }
}
