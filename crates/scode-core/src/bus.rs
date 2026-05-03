//! 消息总线 — 异步发布-订阅事件分发
//!
//! 基于 `tokio::sync::broadcast` 实现核心与插件、插件与插件之间的事件通信。
//! `MessageBus` 满足 `Send + Sync`，可通过 `Arc<MessageBus>` 在多线程间共享。
//!
//! # 示例
//!
//! ```rust
//! use scode_core::bus::{MessageBus, BusEvent};
//!
//! #[tokio::main]
//! async fn main() {
//!     let bus = MessageBus::with_default_capacity();
//!     let mut rx = bus.subscribe();
//!
//!     bus.publish(BusEvent::StatusUpdate {
//!         message: "hello".to_string(),
//!     });
//!
//!     if let Some(event) = rx.recv().await {
//!         println!("received: {:?}", event);
//!     }
//! }
//! ```

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;
use tracing::warn;

// ──────────────────────────────────────────
// 常量
// ──────────────────────────────────────────

/// broadcast channel 默认容量
///
/// 选择 256 的理由：
/// - 流式 token 事件频率高（每个 chunk 一个 AssistantChunk），需要足够缓冲
/// - 256 条消息 × 每条约 1KB = 最大约 256KB 内存开销，可接受
/// - 过小会导致慢订阅者频繁 lagged，过大浪费内存
pub const DEFAULT_BUS_CAPACITY: usize = 256;

// ──────────────────────────────────────────
// 事件类型
// ──────────────────────────────────────────

/// 消息总线事件类型
///
/// 所有通过消息总线传递的事件。Clone 是 broadcast channel 的要求。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BusEvent {
    // ── 对话事件 ──
    /// 用户发送消息
    UserMessage { content: String },

    /// 助手流式输出文本片段
    AssistantChunk { text: String },

    /// 助手回复完成
    AssistantDone,

    /// 助手请求调用工具
    ToolCallRequested {
        /// 本次调用的唯一 ID（由 LLM 生成）
        id: String,
        /// 工具名称
        name: String,
        /// 工具参数（JSON 格式）
        args: Value,
    },

    /// 工具调用结果返回
    ToolCallResult {
        /// 对应 ToolCallRequested 的 id
        id: String,
        /// 执行是否成功
        success: bool,
        /// 结果内容
        output: String,
    },

    // ── 系统事件 ──
    /// 当前模型已切换
    ModelChanged { model_id: String },

    /// 配置已重新加载
    ConfigReloaded,

    /// 插件健康状态变化
    PluginHealthChanged {
        /// 插件名称
        name: String,
        /// 新的健康状态描述
        status: String,
        /// 是否健康（简化表示：true=Healthy, false=Unhealthy/Degraded）
        healthy: bool,
    },

    // ── TUI 事件 ──
    /// 状态栏更新
    StatusUpdate { message: String },

    /// 重试进度通知
    RetryProgress {
        /// 当前重试次数（从 1 开始）
        attempt: u32,
        /// 最大重试次数
        max: u32,
    },

    // ── 生命周期 ──
    /// 系统关闭信号
    Shutdown,
}

// ──────────────────────────────────────────
// BusReceiver
// ──────────────────────────────────────────

/// 消息总线接收端包装
///
/// 封装 `tokio::sync::broadcast::Receiver`，提供 lagged 自动恢复能力。
/// 当接收端读取速度跟不上发送速度时，自动跳过丢失的消息并记录 warn 日志。
pub struct BusReceiver {
    inner: broadcast::Receiver<BusEvent>,
}

impl BusReceiver {
    /// 异步接收下一个事件
    ///
    /// - 正常情况返回 `Some(event)`
    /// - lagged（消息丢失）：记录 warn 日志，自动重试接收后续消息
    /// - 所有发送端已 drop：返回 `None`（总线关闭）
    pub async fn recv(&mut self) -> Option<BusEvent> {
        loop {
            match self.inner.recv().await {
                Ok(event) => return Some(event),
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    warn!(
                        skipped = count,
                        "bus receiver lagged, skipped {} message(s)", count
                    );
                    // 继续循环，尝试接收下一条
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    return None;
                }
            }
        }
    }
}

// ──────────────────────────────────────────
// MessageBus
// ──────────────────────────────────────────

/// 异步消息总线
///
/// 基于 `tokio::sync::broadcast` 的发布-订阅事件分发器。
/// 线程安全（`Send + Sync`），可通过 `Arc<MessageBus>` 在多线程间共享。
///
/// # 消息丢失策略
///
/// 当订阅者读取速度跟不上发布速度时，channel 缓冲区满后最旧的消息会被覆盖。
/// 落后的订阅者在下一次 `recv()` 时会收到 `Lagged` 错误，`BusReceiver`
/// 会自动跳过并记录 warn 日志，然后继续接收后续消息。
pub struct MessageBus {
    sender: broadcast::Sender<BusEvent>,
}

impl MessageBus {
    /// 创建指定容量的消息总线
    ///
    /// `capacity` 决定 broadcast channel 的缓冲区大小。
    /// 建议值：128-512，默认使用 `DEFAULT_BUS_CAPACITY`（256）。
    ///
    /// # Panics
    ///
    /// `capacity` 必须大于 0，否则 panic（tokio broadcast 的要求）。
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }

    /// 使用默认容量（256）创建消息总线
    pub fn with_default_capacity() -> Self {
        Self::new(DEFAULT_BUS_CAPACITY)
    }

    /// 发布事件到总线
    ///
    /// 所有活跃订阅者都会收到事件的 clone。
    /// 如果没有活跃订阅者，事件会被静默丢弃（不报错），返回 0。
    ///
    /// 返回接收到此事件的订阅者数量。
    pub fn publish(&self, event: BusEvent) -> usize {
        // broadcast::Sender::send 在无接收者时返回 Err，这是正常行为
        self.sender.send(event).unwrap_or(0)
    }

    /// 创建新的订阅者
    ///
    /// 返回的 `BusReceiver` 只会接收**订阅之后**发布的事件，
    /// 不会收到历史消息。
    pub fn subscribe(&self) -> BusReceiver {
        BusReceiver {
            inner: self.sender.subscribe(),
        }
    }

    /// 查询当前活跃订阅者数量
    ///
    /// 不包含已 drop 的 receiver。
    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }

    /// 发布 Shutdown 事件的便捷方法
    ///
    /// 等同于 `publish(BusEvent::Shutdown)`。
    pub fn shutdown(&self) -> usize {
        self.publish(BusEvent::Shutdown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 基础功能 ──

    #[tokio::test]
    async fn test_publish_and_receive() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::StatusUpdate {
            message: "hello".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::StatusUpdate { message } => {
                assert_eq!(message, "hello");
            }
            other => panic!("expected StatusUpdate, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_multiple_subscribers() {
        let bus = MessageBus::with_default_capacity();
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();

        let count = bus.publish(BusEvent::ConfigReloaded);
        assert_eq!(count, 2);

        let e1 = rx1.recv().await.unwrap();
        let e2 = rx2.recv().await.unwrap();
        assert!(matches!(e1, BusEvent::ConfigReloaded));
        assert!(matches!(e2, BusEvent::ConfigReloaded));
    }

    #[tokio::test]
    async fn test_no_subscribers_returns_zero() {
        let bus = MessageBus::with_default_capacity();
        let count = bus.publish(BusEvent::Shutdown);
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn test_subscriber_count() {
        let bus = MessageBus::with_default_capacity();
        assert_eq!(bus.subscriber_count(), 0);

        let rx1 = bus.subscribe();
        assert_eq!(bus.subscriber_count(), 1);

        let rx2 = bus.subscribe();
        assert_eq!(bus.subscriber_count(), 2);

        drop(rx1);
        assert_eq!(bus.subscriber_count(), 1);

        drop(rx2);
        assert_eq!(bus.subscriber_count(), 0);
    }

    #[tokio::test]
    async fn test_shutdown_convenience() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.shutdown();

        let event = rx.recv().await.unwrap();
        assert!(matches!(event, BusEvent::Shutdown));
    }

    // ── 事件类型覆盖 ──

    #[tokio::test]
    async fn test_user_message_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::UserMessage {
            content: "hello world".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::UserMessage { content } => {
                assert_eq!(content, "hello world");
            }
            other => panic!("expected UserMessage, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_assistant_chunk_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::AssistantChunk {
            text: "partial".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::AssistantChunk { text } => {
                assert_eq!(text, "partial");
            }
            other => panic!("expected AssistantChunk, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_tool_call_requested_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::ToolCallRequested {
            id: "call-1".to_string(),
            name: "read_file".to_string(),
            args: serde_json::json!({"path": "/tmp/test.txt"}),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ToolCallRequested { id, name, args } => {
                assert_eq!(id, "call-1");
                assert_eq!(name, "read_file");
                assert_eq!(args["path"], "/tmp/test.txt");
            }
            other => panic!("expected ToolCallRequested, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_tool_call_result_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::ToolCallResult {
            id: "call-1".to_string(),
            success: true,
            output: "file contents here".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ToolCallResult {
                id,
                success,
                output,
            } => {
                assert_eq!(id, "call-1");
                assert!(success);
                assert_eq!(output, "file contents here");
            }
            other => panic!("expected ToolCallResult, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_model_changed_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::ModelChanged {
            model_id: "claude-sonnet-4-6".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ModelChanged { model_id } => {
                assert_eq!(model_id, "claude-sonnet-4-6");
            }
            other => panic!("expected ModelChanged, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_plugin_health_changed_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::PluginHealthChanged {
            name: "provider-anthropic".to_string(),
            status: "rate limited".to_string(),
            healthy: false,
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::PluginHealthChanged {
                name,
                status,
                healthy,
            } => {
                assert_eq!(name, "provider-anthropic");
                assert_eq!(status, "rate limited");
                assert!(!healthy);
            }
            other => panic!("expected PluginHealthChanged, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_retry_progress_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::RetryProgress { attempt: 2, max: 3 });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::RetryProgress { attempt, max } => {
                assert_eq!(attempt, 2);
                assert_eq!(max, 3);
            }
            other => panic!("expected RetryProgress, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_assistant_done_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::AssistantDone);

        let event = rx.recv().await.unwrap();
        assert!(matches!(event, BusEvent::AssistantDone));
    }

    // ── 线程安全 ──

    #[tokio::test]
    async fn test_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MessageBus>();
    }

    #[tokio::test]
    async fn test_cross_task_publish_subscribe() {
        use std::sync::Arc;

        let bus = Arc::new(MessageBus::with_default_capacity());
        let mut rx = bus.subscribe();

        let bus_clone = Arc::clone(&bus);
        let publisher = tokio::spawn(async move {
            bus_clone.publish(BusEvent::StatusUpdate {
                message: "from another task".to_string(),
            });
        });

        publisher.await.unwrap();

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::StatusUpdate { message } => {
                assert_eq!(message, "from another task");
            }
            other => panic!("expected StatusUpdate, got {:?}", other),
        }
    }

    // ── lagged receiver ──

    #[tokio::test]
    async fn test_lagged_receiver_recovers() {
        // 使用极小容量触发 lagged
        let bus = MessageBus::new(2);
        let mut rx = bus.subscribe();

        // 发送 4 条消息，超过容量 2，前 2 条会被覆盖
        bus.publish(BusEvent::StatusUpdate {
            message: "msg-1".to_string(),
        });
        bus.publish(BusEvent::StatusUpdate {
            message: "msg-2".to_string(),
        });
        bus.publish(BusEvent::StatusUpdate {
            message: "msg-3".to_string(),
        });
        bus.publish(BusEvent::StatusUpdate {
            message: "msg-4".to_string(),
        });

        // rx 应该跳过 lagged 的消息，接收到后续消息
        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::StatusUpdate { message } => {
                // 应该收到 msg-3 或 msg-4（取决于 broadcast 内部实现）
                assert!(
                    message == "msg-3" || message == "msg-4",
                    "unexpected message: {}",
                    message
                );
            }
            other => panic!("expected StatusUpdate, got {:?}", other),
        }
    }

    // ── channel 关闭 ──

    #[tokio::test]
    async fn test_recv_returns_none_when_bus_dropped() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        drop(bus);

        let result = rx.recv().await;
        assert!(result.is_none());
    }

    // ── 自定义容量 ──

    #[tokio::test]
    async fn test_custom_capacity() {
        let bus = MessageBus::new(16);
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::Shutdown);
        let event = rx.recv().await.unwrap();
        assert!(matches!(event, BusEvent::Shutdown));
    }

    // ── 序列化 ──

    #[test]
    fn test_bus_event_serialize() {
        let event = BusEvent::ToolCallRequested {
            id: "call-1".to_string(),
            name: "read_file".to_string(),
            args: serde_json::json!({"path": "/tmp/test.txt"}),
        };

        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"type\":\"tool_call_requested\""));
        assert!(json.contains("\"name\":\"read_file\""));

        let deserialized: BusEvent = serde_json::from_str(&json).unwrap();
        match deserialized {
            BusEvent::ToolCallRequested { id, name, .. } => {
                assert_eq!(id, "call-1");
                assert_eq!(name, "read_file");
            }
            other => panic!("expected ToolCallRequested, got {:?}", other),
        }
    }

    #[test]
    fn test_bus_event_serialize_unit_variant() {
        let event = BusEvent::Shutdown;
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"type\":\"shutdown\""));

        let deserialized: BusEvent = serde_json::from_str(&json).unwrap();
        assert!(matches!(deserialized, BusEvent::Shutdown));
    }

    #[test]
    fn test_bus_event_serialize_config_reloaded() {
        let event = BusEvent::ConfigReloaded;
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("\"type\":\"config_reloaded\""));

        let deserialized: BusEvent = serde_json::from_str(&json).unwrap();
        assert!(matches!(deserialized, BusEvent::ConfigReloaded));
    }

    // ── 多事件顺序 ──

    #[tokio::test]
    async fn test_event_ordering() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::UserMessage {
            content: "hello".to_string(),
        });
        bus.publish(BusEvent::AssistantChunk {
            text: "hi".to_string(),
        });
        bus.publish(BusEvent::AssistantDone);

        let e1 = rx.recv().await.unwrap();
        let e2 = rx.recv().await.unwrap();
        let e3 = rx.recv().await.unwrap();

        assert!(matches!(e1, BusEvent::UserMessage { .. }));
        assert!(matches!(e2, BusEvent::AssistantChunk { .. }));
        assert!(matches!(e3, BusEvent::AssistantDone));
    }

    #[tokio::test]
    async fn test_unsubscribe_does_not_affect_others() {
        let bus = MessageBus::with_default_capacity();
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();

        // rx1 取消订阅
        drop(rx1);

        // rx2 应该仍然能接收消息
        bus.publish(BusEvent::ConfigReloaded);
        let event = rx2.recv().await.unwrap();
        assert!(matches!(event, BusEvent::ConfigReloaded));
    }

    #[tokio::test]
    async fn test_empty_tool_args() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::ToolCallRequested {
            id: "call-1".to_string(),
            name: "no_args".to_string(),
            args: serde_json::json!({}),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ToolCallRequested { id, name, args } => {
                assert_eq!(id, "call-1");
                assert_eq!(name, "no_args");
                assert_eq!(args, serde_json::json!({}));
            }
            other => panic!("expected ToolCallRequested, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_status_update_event() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        bus.publish(BusEvent::StatusUpdate {
            message: "processing...".to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::StatusUpdate { message } => {
                assert_eq!(message, "processing...");
            }
            other => panic!("expected StatusUpdate, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_shutdown_idempotent() {
        let bus = MessageBus::with_default_capacity();

        // 多次调用 shutdown 不应该 panic
        bus.shutdown();
        bus.shutdown();
        bus.shutdown();
    }

    #[tokio::test]
    async fn test_large_message_content() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        let large_content = "x".repeat(10000);
        bus.publish(BusEvent::UserMessage {
            content: large_content.clone(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::UserMessage { content } => {
                assert_eq!(content.len(), 10000);
            }
            other => panic!("expected UserMessage, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_special_characters_in_message() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        let special = "Hello\n世界\t🦀\r\n";
        bus.publish(BusEvent::UserMessage {
            content: special.to_string(),
        });

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::UserMessage { content } => {
                assert_eq!(content, special);
            }
            other => panic!("expected UserMessage, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_concurrent_publish() {
        use std::sync::Arc;
        let bus = Arc::new(MessageBus::with_default_capacity());
        let mut rx = bus.subscribe();

        // 并发发布多个消息
        let handlers: Vec<_> = (0..10)
            .map(|i| {
                let bus = Arc::clone(&bus);
                tokio::spawn(async move {
                    bus.publish(BusEvent::StatusUpdate {
                        message: format!("message-{}", i),
                    });
                })
            })
            .collect();

        // 等待所有发布完成
        for handler in handlers {
            handler.await.unwrap();
        }

        // 验证至少收到了一些消息
        let mut received = 0;
        while let Ok(Some(_)) = tokio::time::timeout(
            tokio::time::Duration::from_millis(100),
            rx.recv(),
        )
        .await
        {
            received += 1;
            if received >= 5 {
                break;
            }
        }
        assert!(received >= 5);
    }
}
