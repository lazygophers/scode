// crates/scode/src/main.rs

mod cli;
mod conversation_loop;
mod startup;

use clap::Parser;
use tracing::info;

use cli::Cli;
use scode_tui::terminal::{restore_terminal, setup_terminal};
use startup::bootstrap;

#[tokio::main]
async fn main() {
    // ── 解析 CLI 参数
    let cli = Cli::parse();

    // ── 启动序列（步骤 1-13）
    let mut state = bootstrap(&cli);

    // ── 注册信号处理
    let cancel_token = state.cancel_token.clone();
    let signal_handler = tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install CTRL+C handler");
        info!("Received CTRL+C, shutting down");
        cancel_token.cancel();
    });

    // ── 设置终端
    let mut terminal = setup_terminal().expect("Failed to initialize terminal");

    // ── 主事件循环（在 run_app 中）
    let result = scode_tui::event::run_app(&mut terminal, &mut state.app).await;

    // ── 清理资源
    restore_terminal(&mut terminal).expect("Failed to restore terminal");

    // 停止所有插件
    let _ = state.registry.stop_all();

    // 等待信号处理任务结束
    signal_handler.abort();

    // ── 处理退出
    match result {
        Ok(_) => {}
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }
}
