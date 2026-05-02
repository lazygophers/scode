//! 异步重试机制 — 指数退避 + jitter + 取消支持
//!
//! 基于 `RetryConfig` 对异步操作进行自动重试，
//! 通过 `MessageBus` 发布重试进度，支持 `CancellationToken` 取消。
//!
//! # 示例
//!
//! ```rust,no_run
//! use scode_config::model::RetryConfig;
//! use scode_llm::retry::{RetryPolicy, RetryExecutor};
//!
//! # async fn example() -> scode_core::error::Result<()> {
//! let policy = RetryPolicy::new(RetryConfig::default());
//! let executor = RetryExecutor::new(policy);
//!
//! let result = executor.execute(|| async {
//!     // 可能失败的异步操作
//!     Ok::<_, scode_core::error::ScodeError>("success".to_string())
//! }).await?;
//! # Ok(())
//! # }
//! ```

use std::future::Future;
use std::time::Duration;

use rand::Rng;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use scode_config::model::RetryConfig;
use scode_core::bus::{BusEvent, MessageBus};
use scode_core::error::{Result, ScodeError};

// ──────────────────────────────────────────
// ScodeError 可重试判断
// ──────────────────────────────────────────

/// 为 ScodeError 添加可重试判断的扩展 trait
pub trait RetryableError {
    /// 判断错误是否可重试
    ///
    /// 可重试条件:
    /// - `NetworkError`: 始终可重试（网络抖动、超时等瞬态故障）
    /// - `ProviderError`: message 包含 "timeout"、"429"、"rate limit"、
    ///   "500"、"502"、"503"、"504" 时可重试
    ///
    /// 不可重试条件:
    /// - `ProviderError`: message 包含 "401"、"403"、"400"、"model not found" 时不可重试
    /// - 其他所有变体（ConfigError、PluginError、ParseError、ContextError、
    ///   I18nError、TuiError、IoError）均不可重试
    fn is_retryable(&self) -> bool;
}

impl RetryableError for ScodeError {
    fn is_retryable(&self) -> bool {
        match self {
            // 网络错误始终可重试
            ScodeError::NetworkError { .. } => true,

            // Provider 错误按 message 内容判断
            ScodeError::ProviderError { message, .. } => {
                let msg = message.to_lowercase();

                // 不可重试的状态码和错误类型
                let non_retryable = [
                    "401",
                    "403",
                    "400",
                    "unauthorized",
                    "forbidden",
                    "model not found",
                    "invalid",
                ];
                if non_retryable.iter().any(|pat| msg.contains(pat)) {
                    return false;
                }

                // 可重试的状态码和错误类型
                let retryable = [
                    "timeout",
                    "timed out",
                    "429",
                    "rate limit",
                    "500",
                    "502",
                    "503",
                    "504",
                    "internal server error",
                    "bad gateway",
                    "service unavailable",
                    "gateway timeout",
                    "connection",
                    "reset",
                ];
                retryable.iter().any(|pat| msg.contains(pat))
            }

            // 其他错误类型不可重试
            ScodeError::ConfigError { .. }
            | ScodeError::PluginError { .. }
            | ScodeError::IoError { .. }
            | ScodeError::ParseError { .. }
            | ScodeError::ContextError { .. }
            | ScodeError::I18nError { .. }
            | ScodeError::TuiError { .. } => false,
        }
    }
}

// ──────────────────────────────────────────
// RetryPolicy
// ──────────────────────────────────────────

/// 重试策略
///
/// 根据 `RetryConfig` 计算退避延迟，并判断是否应继续重试。
pub struct RetryPolicy {
    config: RetryConfig,
}

impl RetryPolicy {
    /// 创建重试策略
    pub fn new(config: RetryConfig) -> Self {
        Self { config }
    }

    /// 计算第 attempt 次重试的延迟时间（含 ±10% jitter）
    ///
    /// `attempt` 从 1 开始计数。
    ///
    /// 公式:
    /// ```text
    /// base_delay = min(initial_delay_ms * backoff_multiplier^(attempt-1), max_delay_ms)
    /// jitter_factor = 1.0 + rand(-0.1, 0.1)
    /// delay = base_delay * jitter_factor
    /// ```
    pub fn delay_for_attempt(&self, attempt: u32) -> Duration {
        let base_ms = self.config.initial_delay_ms as f64
            * self
                .config
                .backoff_multiplier
                .powi(attempt.saturating_sub(1) as i32);
        let capped_ms = base_ms.min(self.config.max_delay_ms as f64);

        // ±10% jitter
        let mut rng = rand::rng();
        let jitter_factor: f64 = 1.0 + rng.random_range(-0.1..0.1);
        let final_ms = (capped_ms * jitter_factor).max(0.0);

        Duration::from_millis(final_ms as u64)
    }

    /// 判断是否应该继续重试
    ///
    /// 条件: `attempt < max_attempts` 且 `error.is_retryable()`
    pub fn should_retry(&self, attempt: u32, error: &ScodeError) -> bool {
        attempt < self.config.max_attempts && error.is_retryable()
    }
}

// ──────────────────────────────────────────
// RetryExecutor
// ──────────────────────────────────────────

/// 重试执行器
///
/// 组合 `RetryPolicy` 和可选的 `MessageBus`，
/// 对异步闭包进行自动重试。
///
/// 每次重试前通过 `MessageBus` 发布 `BusEvent::RetryProgress`，
/// 支持 `CancellationToken` 在 delay 期间即时取消。
pub struct RetryExecutor {
    policy: RetryPolicy,
    bus: Option<MessageBus>,
}

impl RetryExecutor {
    /// 创建重试执行器（无 MessageBus）
    pub fn new(policy: RetryPolicy) -> Self {
        Self { policy, bus: None }
    }

    /// 附加 MessageBus（builder 模式）
    pub fn with_bus(mut self, bus: MessageBus) -> Self {
        self.bus = Some(bus);
        self
    }

    /// 发布重试进度事件
    fn publish_progress(&self, attempt: u32, max: u32) {
        if let Some(ref bus) = self.bus {
            bus.publish(BusEvent::RetryProgress { attempt, max });
        }
    }

    /// 执行异步闭包，自动重试
    ///
    /// 闭包在每次重试时重新调用。
    /// 成功立即返回；全部重试耗尽后返回最后一次错误。
    /// 遇到不可重试错误时立即返回，不再重试。
    pub async fn execute<F, Fut, T>(&self, operation: F) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let max = self.policy.config.max_attempts;
        let mut last_error: Option<ScodeError> = None;

        for attempt in 1..=max {
            match operation().await {
                Ok(value) => return Ok(value),
                Err(err) => {
                    // 不可重试错误立即返回
                    if !self.policy.should_retry(attempt, &err) {
                        warn!(
                            attempt = attempt,
                            max = max,
                            error = %err,
                            "non-retryable error, giving up"
                        );
                        return Err(err);
                    }

                    // 最后一次也失败，不再等待
                    if attempt == max {
                        warn!(
                            attempt = attempt,
                            max = max,
                            error = %err,
                            "all retry attempts exhausted"
                        );
                        return Err(err);
                    }

                    // 发布重试进度
                    self.publish_progress(attempt, max);

                    let delay = self.policy.delay_for_attempt(attempt);
                    info!(
                        attempt = attempt,
                        max = max,
                        delay_ms = delay.as_millis() as u64,
                        error = %err,
                        "retrying after delay"
                    );
                    last_error = Some(err);

                    sleep(delay).await;
                }
            }
        }

        // 理论上不可达，但为安全起见处理
        Err(last_error.unwrap_or_else(|| ScodeError::network("retry loop exited unexpectedly")))
    }

    /// 带取消 token 的重试执行
    ///
    /// 取消时立即返回 `ScodeError::NetworkError { message: "operation cancelled" }`。
    /// 取消信号在 delay 等待期间即时生效。
    pub async fn execute_cancellable<F, Fut, T>(
        &self,
        operation: F,
        cancel: CancellationToken,
    ) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        let max = self.policy.config.max_attempts;

        for attempt in 1..=max {
            // 检查是否已取消
            if cancel.is_cancelled() {
                return Err(ScodeError::network("operation cancelled"));
            }

            match operation().await {
                Ok(value) => return Ok(value),
                Err(err) => {
                    // 不可重试错误立即返回
                    if !self.policy.should_retry(attempt, &err) {
                        warn!(
                            attempt = attempt,
                            max = max,
                            error = %err,
                            "non-retryable error, giving up"
                        );
                        return Err(err);
                    }

                    // 最后一次也失败，不再等待
                    if attempt == max {
                        warn!(
                            attempt = attempt,
                            max = max,
                            error = %err,
                            "all retry attempts exhausted"
                        );
                        return Err(err);
                    }

                    // 发布重试进度
                    self.publish_progress(attempt, max);

                    let delay = self.policy.delay_for_attempt(attempt);
                    info!(
                        attempt = attempt,
                        max = max,
                        delay_ms = delay.as_millis() as u64,
                        error = %err,
                        "retrying after delay"
                    );

                    // delay 期间可被取消
                    tokio::select! {
                        _ = sleep(delay) => {}
                        _ = cancel.cancelled() => {
                            info!("retry cancelled during delay");
                            return Err(ScodeError::network("operation cancelled"));
                        }
                    }
                }
            }
        }

        Err(ScodeError::network("retry loop exited unexpectedly"))
    }
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// 构造一个「失败 N 次后成功」的闭包工厂
    ///
    /// 返回的闭包实现 Fn，内部通过 AtomicU32 计数。
    /// 前 `fail_count` 次调用返回指定错误，之后返回 `Ok(success_value)`。
    fn make_flaky_operation(
        fail_count: u32,
        error: ScodeError,
        success_value: &'static str,
    ) -> impl Fn() -> std::pin::Pin<Box<dyn Future<Output = Result<&'static str>> + Send>> + Send + Sync
    {
        let call_count = Arc::new(AtomicU32::new(0));

        move || {
            let count = Arc::clone(&call_count);
            let err_msg = format!("{}", error);
            Box::pin(async move {
                let n = count.fetch_add(1, Ordering::SeqCst);
                if n < fail_count {
                    // 重建一个同类型的错误（因为 ScodeError 不 Clone）
                    Err(ScodeError::network(err_msg.clone()))
                } else {
                    Ok(success_value)
                }
            })
        }
    }

    /// 构造一个永远失败的闭包
    fn make_always_fail(
        error_factory: impl Fn() -> ScodeError + Send + Sync + 'static,
    ) -> impl Fn() -> std::pin::Pin<Box<dyn Future<Output = Result<&'static str>> + Send>> + Send + Sync
    {
        move || {
            let err = error_factory();
            Box::pin(async move { Err(err) })
        }
    }

    /// 测试用的短延迟配置
    fn short_config(max_attempts: u32) -> RetryConfig {
        RetryConfig {
            max_attempts,
            initial_delay_ms: 10, // 10ms，测试用
            max_delay_ms: 100,    // 100ms 上限
            backoff_multiplier: 2.0,
        }
    }

    // ── 测试: 成功无重试 ──

    #[tokio::test]
    async fn test_success_no_retry() {
        let policy = RetryPolicy::new(short_config(3));
        let executor = RetryExecutor::new(policy);

        let result = executor
            .execute(|| async { Ok::<_, ScodeError>("ok") })
            .await;

        assert_eq!(result.unwrap(), "ok");
    }

    // ── 测试: 失败后成功 ──

    #[tokio::test]
    async fn test_fail_then_succeed() {
        let policy = RetryPolicy::new(short_config(5));
        let executor = RetryExecutor::new(policy);

        let op = make_flaky_operation(2, ScodeError::network("connection reset"), "recovered");

        let result = executor.execute(op).await;
        assert_eq!(result.unwrap(), "recovered");
    }

    // ── 测试: 全部失败 ──

    #[tokio::test]
    async fn test_all_attempts_exhausted() {
        let policy = RetryPolicy::new(short_config(3));
        let executor = RetryExecutor::new(policy);

        let op = make_always_fail(|| ScodeError::network("server down"));

        let result = executor.execute(op).await;
        assert!(result.is_err());

        let err = result.unwrap_err();
        assert!(err.is_retryable());
    }

    // ── 测试: 不可重试错误立即返回 ──

    #[tokio::test]
    async fn test_non_retryable_returns_immediately() {
        let policy = RetryPolicy::new(short_config(5));
        let executor = RetryExecutor::new(policy);

        let call_count = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&call_count);

        let op = move || {
            let c = Arc::clone(&count);
            Box::pin(async move {
                c.fetch_add(1, Ordering::SeqCst);
                Err::<&str, _>(ScodeError::ProviderError {
                    provider: "test".to_string(),
                    message: "401 unauthorized".to_string(),
                    source: None,
                })
            }) as std::pin::Pin<Box<dyn Future<Output = Result<&str>> + Send>>
        };

        let result = executor.execute(op).await;
        assert!(result.is_err());

        // 只调用了 1 次，没有重试
        assert_eq!(call_count.load(Ordering::SeqCst), 1);
    }

    // ── 测试: 取消中断 ──

    #[tokio::test]
    async fn test_cancellation_interrupts_retry() {
        let policy = RetryPolicy::new(RetryConfig {
            max_attempts: 10,
            initial_delay_ms: 500, // 较长延迟，确保有时间取消
            max_delay_ms: 5000,
            backoff_multiplier: 2.0,
        });
        let executor = RetryExecutor::new(policy);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        // 在 50ms 后发送取消信号
        tokio::spawn(async move {
            sleep(Duration::from_millis(50)).await;
            cancel_clone.cancel();
        });

        let op = make_always_fail(|| ScodeError::network("timeout"));

        let start = std::time::Instant::now();
        let result = executor.execute_cancellable(op, cancel).await;
        let elapsed = start.elapsed();

        assert!(result.is_err());
        let err_msg = format!("{}", result.unwrap_err());
        assert!(
            err_msg.contains("cancelled"),
            "expected cancelled error, got: {}",
            err_msg
        );

        // 应该很快返回（远小于 500ms 的第一次重试延迟上限）
        assert!(
            elapsed < Duration::from_millis(400),
            "cancellation took too long: {:?}",
            elapsed
        );
    }

    // ── 测试: 退避时间验证 ──

    #[tokio::test]
    async fn test_backoff_delay_calculation() {
        let config = RetryConfig {
            max_attempts: 10,
            initial_delay_ms: 1000,
            max_delay_ms: 60_000,
            backoff_multiplier: 2.0,
        };
        let policy = RetryPolicy::new(config);

        // attempt 1: base = 1000 * 2^0 = 1000ms，jitter ±10% => [900, 1100]
        let d1 = policy.delay_for_attempt(1);
        assert!(
            d1.as_millis() >= 900 && d1.as_millis() <= 1100,
            "attempt 1 delay out of range: {:?}",
            d1
        );

        // attempt 2: base = 1000 * 2^1 = 2000ms，jitter ±10% => [1800, 2200]
        let d2 = policy.delay_for_attempt(2);
        assert!(
            d2.as_millis() >= 1800 && d2.as_millis() <= 2200,
            "attempt 2 delay out of range: {:?}",
            d2
        );

        // attempt 3: base = 1000 * 2^2 = 4000ms，jitter ±10% => [3600, 4400]
        let d3 = policy.delay_for_attempt(3);
        assert!(
            d3.as_millis() >= 3600 && d3.as_millis() <= 4400,
            "attempt 3 delay out of range: {:?}",
            d3
        );

        // attempt 7: base = 1000 * 2^6 = 64000 > max_delay(60000)
        // capped to 60000，jitter ±10% => [54000, 66000]
        let d7 = policy.delay_for_attempt(7);
        assert!(
            d7.as_millis() >= 54000 && d7.as_millis() <= 66000,
            "attempt 7 delay should be capped: {:?}",
            d7
        );
    }

    // ── 测试: should_retry 边界条件 ──

    #[tokio::test]
    async fn test_should_retry_boundary() {
        let policy = RetryPolicy::new(short_config(3));

        let retryable = ScodeError::network("timeout");
        let non_retryable = ScodeError::config("bad config");

        // attempt < max_attempts 且可重试 => true
        assert!(policy.should_retry(1, &retryable));
        assert!(policy.should_retry(2, &retryable));

        // attempt == max_attempts => false（已用尽）
        assert!(!policy.should_retry(3, &retryable));

        // 不可重试错误始终 false
        assert!(!policy.should_retry(1, &non_retryable));
    }

    // ── 测试: is_retryable 覆盖各种错误类型 ──

    #[tokio::test]
    async fn test_is_retryable_variants() {
        // 可重试
        assert!(ScodeError::network("connection reset").is_retryable());
        assert!(ScodeError::network("timeout").is_retryable());
        assert!(ScodeError::ProviderError {
            provider: "openai".to_string(),
            message: "429 rate limit exceeded".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(ScodeError::ProviderError {
            provider: "anthropic".to_string(),
            message: "503 service unavailable".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(ScodeError::ProviderError {
            provider: "anthropic".to_string(),
            message: "500 internal server error".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(ScodeError::ProviderError {
            provider: "openai".to_string(),
            message: "request timeout".to_string(),
            source: None,
        }
        .is_retryable());

        // 不可重试
        assert!(!ScodeError::ProviderError {
            provider: "openai".to_string(),
            message: "401 unauthorized".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(!ScodeError::ProviderError {
            provider: "openai".to_string(),
            message: "400 bad request".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(!ScodeError::ProviderError {
            provider: "openai".to_string(),
            message: "model not found: gpt-5".to_string(),
            source: None,
        }
        .is_retryable());
        assert!(!ScodeError::config("missing field").is_retryable());
        assert!(!ScodeError::parse("json", "unexpected token").is_retryable());
        assert!(!ScodeError::context("token overflow").is_retryable());
        assert!(!ScodeError::i18n("missing key").is_retryable());
        assert!(!ScodeError::tui("render failed").is_retryable());
    }

    // ── 测试: MessageBus 收到 RetryProgress ──

    #[tokio::test]
    async fn test_retry_publishes_progress() {
        let bus = MessageBus::with_default_capacity();
        let mut rx = bus.subscribe();

        let policy = RetryPolicy::new(short_config(3));
        let executor = RetryExecutor::new(policy).with_bus(bus);

        let op = make_flaky_operation(2, ScodeError::network("timeout"), "done");

        let result = executor.execute(op).await;
        assert_eq!(result.unwrap(), "done");

        // 应该收到 2 次 RetryProgress（attempt 1 和 attempt 2 失败后各发一次）
        let mut progress_events = Vec::new();
        // 使用 timeout 防止无限等待，最多等待 100ms 收集事件
        let timeout_duration = Duration::from_millis(100);
        let start = std::time::Instant::now();

        while start.elapsed() < timeout_duration {
            match tokio::time::timeout(Duration::from_millis(10), rx.recv()).await {
                Ok(Some(event)) => {
                    if let BusEvent::RetryProgress { attempt, max } = event {
                        progress_events.push((attempt, max));
                    }
                }
                _ => break,
            }
        }

        assert_eq!(progress_events.len(), 2);
        assert_eq!(progress_events[0], (1, 3));
        assert_eq!(progress_events[1], (2, 3));
    }
}
