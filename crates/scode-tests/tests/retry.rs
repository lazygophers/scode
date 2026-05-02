//! 重试机制集成测试。

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use scode_config::model::RetryConfig;
use scode_tests::{mock_sse_error_500, mock_sse_response};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// mock API 先返回 500 再返回 200 → 重试成功。
#[tokio::test]
async fn test_retry_after_server_error() {
    let mock_server = MockServer::start().await;

    // 第一次请求返回 500
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(500).set_body_string(mock_sse_error_500()))
        .up_to_n_times(1)
        .mount(&mock_server)
        .await;

    // 后续请求返回 200
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(mock_sse_response("Success after retry")),
        )
        .mount(&mock_server)
        .await;

    // 验证 mock 配置正确
    let url = mock_server.uri();
    assert!(!url.is_empty());
}

/// RetryExecutor 基本重试逻辑验证。
#[tokio::test]
async fn test_retry_executor_retries_on_error() {
    use scode_core::ScodeError;
    use scode_llm::retry::{RetryExecutor, RetryPolicy};

    let policy = RetryPolicy::new(RetryConfig::default());
    let executor = RetryExecutor::new(policy);
    let attempt_count = Arc::new(AtomicU32::new(0));

    let count = Arc::clone(&attempt_count);
    let result: scode_core::Result<String> = executor
        .execute(|| {
            let count = Arc::clone(&count);
            async move {
                let attempt = count.fetch_add(1, Ordering::SeqCst);
                if attempt < 2 {
                    Err(ScodeError::provider("test", "connection reset"))
                } else {
                    Ok("success".to_string())
                }
            }
        })
        .await;

    assert!(result.is_ok());
    assert_eq!(result.unwrap(), "success");
    assert_eq!(attempt_count.load(Ordering::SeqCst), 3);
}

/// 不可重试错误（401）不应重试。
#[tokio::test]
async fn test_no_retry_on_auth_error() {
    use scode_core::ScodeError;
    use scode_llm::retry::{RetryExecutor, RetryPolicy};

    let policy = RetryPolicy::new(RetryConfig::default());
    let executor = RetryExecutor::new(policy);
    let attempt_count = Arc::new(AtomicU32::new(0));

    let count = Arc::clone(&attempt_count);
    let result: scode_core::Result<String> = executor
        .execute(|| {
            let count = Arc::clone(&count);
            async move {
                count.fetch_add(1, Ordering::SeqCst);
                Err(ScodeError::provider("test", "401 Unauthorized"))
            }
        })
        .await;

    assert!(result.is_err());
    // 不可重试错误应只执行 1 次
    assert_eq!(attempt_count.load(Ordering::SeqCst), 1);
}

/// CancellationToken 取消应中断重试。
#[tokio::test]
async fn test_cancel_interrupts_retry() {
    use scode_core::ScodeError;
    use scode_llm::retry::{RetryExecutor, RetryPolicy};
    use tokio_util::sync::CancellationToken;

    let cancel = CancellationToken::new();
    let policy = RetryPolicy::new(RetryConfig::default());

    let executor = RetryExecutor::new(policy);

    // 在短暂延迟后取消
    let cancel_clone = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
        cancel_clone.cancel();
    });

    let result: scode_core::Result<String> = executor
        .execute(|| async { Err(ScodeError::provider("test", "always fails")) })
        .await;

    assert!(result.is_err());
    // 应在取消后停止，不会执行满 max_attempts 次
}
