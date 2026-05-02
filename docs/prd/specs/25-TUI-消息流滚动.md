# 25-TUI-消息流滚动

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 21-TUI布局框架, 24-TUI-消息流渲染]
- 产出:
  - `crates/scode-tui/src/scroll.rs`（新建）
  - `crates/scode-tui/src/lib.rs`（修改，导出 scroll 模块）
- 预计代码行数: ~350
- 验收命令: `cargo test -p scode-tui`

## 目标
实现消息流区域的滚动逻辑和滚动条 Widget。提供 `ScrollState` 管理滚动偏移和自动滚动行为，配合 ratatui 的 `Scrollbar` Widget 显示滚动位置指示器。

## 约束
- MUST: `auto_scroll` 为 true 时，新消息到达自动滚到底部
- MUST: 用户手动上滚时 `auto_scroll` 自动设为 false
- MUST: 用户滚到底部时 `auto_scroll` 自动恢复为 true
- MUST: 流式输出期间保持 `auto_scroll` 行为（若为 true 则持续跟随）
- MUST: `offset` 不允许超出边界（0 <= offset <= max_offset）
- MUST: 使用 `ratatui::widgets::Scrollbar` 绘制右侧滚动条
- MUST: 所有 struct derive `Debug`
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-tui/src/scroll.rs`, `crates/scode-tui/src/lib.rs`

## 前置知识

24-TUI-消息流渲染 产出了 `MessageFlowState`：

```rust
impl MessageFlowState {
    pub fn total_lines(&self) -> usize;
    pub fn is_streaming(&self) -> bool;
}
```

21-TUI布局框架 产出了 ratatui 依赖和三区域布局。消息流区域的高度在运行时由 `Layout::vertical` 计算得出。

ratatui 提供了 `Scrollbar` Widget 和 `ScrollbarState`：

```rust
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-tui/src/scroll.rs` | 新建 | `ScrollState`、`ScrollbarWidget` |
| `crates/scode-tui/src/lib.rs` | 修改 | 添加 `pub mod scroll;` |

## 数据结构

```rust
// crates/scode-tui/src/scroll.rs

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget},
};

// ──────────────────────────────────────────
// 滚动状态
// ──────────────────────────────────────────

/// 消息流滚动状态
///
/// 管理滚动偏移、可视区域高度和自动滚动行为。
/// 与 `MessageFlowWidget` 配合使用：`offset` 传给 Widget 决定渲染起始行。
#[derive(Debug, Clone)]
pub struct ScrollState {
    /// 滚动偏移（从顶部开始的行号，0-based）
    offset: usize,
    /// 内容总行数
    total_lines: usize,
    /// 可视区域高度（行数）
    viewport_height: usize,
    /// 是否自动滚到底部
    auto_scroll: bool,
}

impl ScrollState {
    /// 创建默认滚动状态
    ///
    /// auto_scroll 默认为 true。
    pub fn new() -> Self {
        Self {
            offset: 0,
            total_lines: 0,
            viewport_height: 0,
            auto_scroll: true,
        }
    }

    /// 向上滚动指定行数
    ///
    /// 如果已在顶部，不做任何操作。
    /// 手动上滚会禁用 auto_scroll。
    pub fn scroll_up(&mut self, lines: usize) {
        if lines == 0 {
            return;
        }
        self.offset = self.offset.saturating_sub(lines);
        self.auto_scroll = false;
    }

    /// 向下滚动指定行数
    ///
    /// 不允许超过最大偏移。
    /// 如果滚到底部，自动恢复 auto_scroll。
    pub fn scroll_down(&mut self, lines: usize) {
        if lines == 0 {
            return;
        }
        let max = self.max_offset();
        self.offset = (self.offset + lines).min(max);
        if self.is_at_bottom() {
            self.auto_scroll = true;
        }
    }

    /// 向上翻一页
    ///
    /// 滚动量 = viewport_height（至少 1 行）。
    pub fn page_up(&mut self) {
        let page = self.viewport_height.max(1);
        self.scroll_up(page);
    }

    /// 向下翻一页
    ///
    /// 滚动量 = viewport_height（至少 1 行）。
    pub fn page_down(&mut self) {
        let page = self.viewport_height.max(1);
        self.scroll_down(page);
    }

    /// 滚到底部
    ///
    /// 同时恢复 auto_scroll。
    pub fn scroll_to_bottom(&mut self) {
        self.offset = self.max_offset();
        self.auto_scroll = true;
    }

    /// 滚到顶部
    ///
    /// 禁用 auto_scroll。
    pub fn scroll_to_top(&mut self) {
        self.offset = 0;
        if self.total_lines > self.viewport_height {
            self.auto_scroll = false;
        }
    }

    /// 更新内容总行数
    ///
    /// 当消息列表变化（添加/删除消息、流式追加）时调用。
    /// 如果 auto_scroll 为 true，自动滚到底部。
    pub fn update_total_lines(&mut self, total: usize) {
        self.total_lines = total;
        if self.auto_scroll {
            self.offset = self.max_offset();
        } else {
            // 确保 offset 不超出新边界
            let max = self.max_offset();
            if self.offset > max {
                self.offset = max;
            }
        }
    }

    /// 更新可视区域高度
    ///
    /// 当终端窗口大小变化时调用。
    /// 如果 auto_scroll 为 true，重新计算 offset 滚到底部。
    pub fn update_viewport(&mut self, height: usize) {
        self.viewport_height = height;
        if self.auto_scroll {
            self.offset = self.max_offset();
        } else {
            let max = self.max_offset();
            if self.offset > max {
                self.offset = max;
            }
        }
    }

    /// 判断是否已在底部
    ///
    /// 当 total_lines <= viewport_height 时也视为在底部。
    pub fn is_at_bottom(&self) -> bool {
        self.offset >= self.max_offset()
    }

    /// 返回当前可见行范围
    ///
    /// 返回 `offset..min(offset + viewport_height, total_lines)`
    pub fn visible_range(&self) -> std::ops::Range<usize> {
        let start = self.offset;
        let end = (self.offset + self.viewport_height).min(self.total_lines);
        start..end
    }

    /// 获取当前滚动偏移
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// 获取总行数
    pub fn total_lines(&self) -> usize {
        self.total_lines
    }

    /// 获取可视区域高度
    pub fn viewport_height(&self) -> usize {
        self.viewport_height
    }

    /// 是否开启自动滚动
    pub fn auto_scroll(&self) -> bool {
        self.auto_scroll
    }

    /// 手动设置自动滚动
    pub fn set_auto_scroll(&mut self, enabled: bool) {
        self.auto_scroll = enabled;
        if enabled {
            self.offset = self.max_offset();
        }
    }

    /// 计算最大偏移量
    ///
    /// 如果内容不足一屏，最大偏移为 0。
    fn max_offset(&self) -> usize {
        self.total_lines.saturating_sub(self.viewport_height)
    }
}

impl Default for ScrollState {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// 滚动条 Widget
// ──────────────────────────────────────────

/// 消息流右侧滚动条
///
/// 基于 ratatui 的 `Scrollbar` Widget，从 `ScrollState` 读取位置信息。
/// 仅当内容超过一屏时显示。
#[derive(Debug)]
pub struct ScrollbarWidget<'a> {
    /// 滚动状态引用
    state: &'a ScrollState,
}

impl<'a> ScrollbarWidget<'a> {
    /// 创建滚动条 Widget
    pub fn new(state: &'a ScrollState) -> Self {
        Self { state }
    }

    /// 渲染滚动条到指定区域
    ///
    /// 内部使用 ratatui 的 `Scrollbar` StatefulWidget。
    /// 当内容不足一屏时不绘制。
    pub fn render(self, area: Rect, buf: &mut Buffer) {
        // 内容不足一屏不显示滚动条
        if self.state.total_lines <= self.state.viewport_height {
            return;
        }

        let mut scrollbar_state = ScrollbarState::new(self.state.max_offset())
            .position(self.state.offset);

        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"));

        scrollbar.render(area, buf, &mut scrollbar_state);
    }
}
```

## 函数签名

```rust
// crates/scode-tui/src/scroll.rs

impl ScrollState {
    pub fn new() -> Self;
    pub fn scroll_up(&mut self, lines: usize);
    pub fn scroll_down(&mut self, lines: usize);
    pub fn page_up(&mut self);
    pub fn page_down(&mut self);
    pub fn scroll_to_bottom(&mut self);
    pub fn scroll_to_top(&mut self);
    pub fn update_total_lines(&mut self, total: usize);
    pub fn update_viewport(&mut self, height: usize);
    pub fn is_at_bottom(&self) -> bool;
    pub fn visible_range(&self) -> std::ops::Range<usize>;
    pub fn offset(&self) -> usize;
    pub fn total_lines(&self) -> usize;
    pub fn viewport_height(&self) -> usize;
    pub fn auto_scroll(&self) -> bool;
    pub fn set_auto_scroll(&mut self, enabled: bool);
    fn max_offset(&self) -> usize;
}

impl<'a> ScrollbarWidget<'a> {
    pub fn new(state: &'a ScrollState) -> Self;
    pub fn render(self, area: Rect, buf: &mut Buffer);
}
```

## 实现步骤

### 步骤 1: 创建 scroll.rs

- 文件: `crates/scode-tui/src/scroll.rs`
- 内容: 完整代码见上方「数据结构」节。

### 步骤 2: 修改 lib.rs 导出模块

- 文件: `crates/scode-tui/src/lib.rs`
- 操作: 追加一行

```rust
pub mod scroll;
```

## 测试用例

```rust
#[cfg(test)]
mod tests {
    use super::*;

    // ── 构造辅助 ──

    fn make_state(total: usize, viewport: usize) -> ScrollState {
        let mut s = ScrollState::new();
        s.update_viewport(viewport);
        s.update_total_lines(total);
        s
    }

    // ── 基础状态 ──

    #[test]
    fn test_new_state() {
        let s = ScrollState::new();
        assert_eq!(s.offset(), 0);
        assert_eq!(s.total_lines(), 0);
        assert_eq!(s.viewport_height(), 0);
        assert!(s.auto_scroll());
        assert!(s.is_at_bottom());
    }

    #[test]
    fn test_default_state() {
        let s = ScrollState::default();
        assert_eq!(s.offset(), 0);
        assert!(s.auto_scroll());
    }

    // ── scroll_up ──

    #[test]
    fn test_scroll_up_basic() {
        // total=20, viewport=10, auto_scroll→offset 自动到 10
        let mut s = make_state(20, 10);
        assert_eq!(s.offset(), 10); // auto_scroll 到底

        s.scroll_up(3);
        assert_eq!(s.offset(), 7);
        assert!(!s.auto_scroll()); // 手动上滚禁用 auto_scroll
    }

    #[test]
    fn test_scroll_up_at_top() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        s.scroll_up(5);
        assert_eq!(s.offset(), 0); // 不会变负
    }

    #[test]
    fn test_scroll_up_zero() {
        let mut s = make_state(20, 10);
        let before = s.offset();
        s.scroll_up(0);
        assert_eq!(s.offset(), before); // 不变
    }

    #[test]
    fn test_scroll_up_more_than_offset() {
        let mut s = make_state(20, 10);
        s.offset = 3;
        s.scroll_up(10);
        assert_eq!(s.offset(), 0); // saturating_sub
    }

    // ── scroll_down ──

    #[test]
    fn test_scroll_down_basic() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        s.scroll_down(3);
        assert_eq!(s.offset(), 3);
    }

    #[test]
    fn test_scroll_down_to_bottom_restores_auto_scroll() {
        let mut s = make_state(20, 10);
        s.scroll_to_top(); // auto_scroll = false
        assert!(!s.auto_scroll());

        s.scroll_down(10); // max_offset = 10
        assert_eq!(s.offset(), 10);
        assert!(s.auto_scroll()); // 恢复
    }

    #[test]
    fn test_scroll_down_capped_at_max() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        s.scroll_down(100);
        assert_eq!(s.offset(), 10); // max_offset = 20 - 10 = 10
    }

    #[test]
    fn test_scroll_down_zero() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        s.scroll_down(0);
        assert_eq!(s.offset(), 0);
    }

    // ── page_up / page_down ──

    #[test]
    fn test_page_up() {
        let mut s = make_state(30, 10);
        // auto_scroll → offset = 20
        s.page_up();
        assert_eq!(s.offset(), 10);
        assert!(!s.auto_scroll());
    }

    #[test]
    fn test_page_down() {
        let mut s = make_state(30, 10);
        s.scroll_to_top();
        s.page_down();
        assert_eq!(s.offset(), 10);
    }

    #[test]
    fn test_page_up_with_zero_viewport() {
        let mut s = make_state(10, 0);
        s.offset = 5;
        s.page_up(); // viewport=0, max(0,1)=1
        assert_eq!(s.offset(), 4);
    }

    // ── scroll_to_top / scroll_to_bottom ──

    #[test]
    fn test_scroll_to_top() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        assert_eq!(s.offset(), 0);
        assert!(!s.auto_scroll());
    }

    #[test]
    fn test_scroll_to_top_content_fits_viewport() {
        let mut s = make_state(5, 10);
        s.scroll_to_top();
        assert_eq!(s.offset(), 0);
        assert!(s.auto_scroll()); // 内容不足一屏，不禁用 auto_scroll
    }

    #[test]
    fn test_scroll_to_bottom() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        s.scroll_to_bottom();
        assert_eq!(s.offset(), 10);
        assert!(s.auto_scroll());
    }

    // ── update_total_lines ──

    #[test]
    fn test_update_total_lines_with_auto_scroll() {
        let mut s = make_state(20, 10);
        assert!(s.auto_scroll());
        assert_eq!(s.offset(), 10);

        // 新消息到达，total 增加
        s.update_total_lines(25);
        assert_eq!(s.offset(), 15); // 自动滚到新底部
    }

    #[test]
    fn test_update_total_lines_without_auto_scroll() {
        let mut s = make_state(20, 10);
        s.scroll_up(5); // offset=5, auto_scroll=false
        assert_eq!(s.offset(), 5);

        s.update_total_lines(25);
        assert_eq!(s.offset(), 5); // 保持原位
    }

    #[test]
    fn test_update_total_lines_shrink_clamps_offset() {
        let mut s = make_state(20, 10);
        s.scroll_up(2); // offset=8
        s.update_total_lines(12); // max_offset = 2
        assert_eq!(s.offset(), 2); // clamped
    }

    // ── update_viewport ──

    #[test]
    fn test_update_viewport_with_auto_scroll() {
        let mut s = make_state(20, 10);
        assert_eq!(s.offset(), 10);

        s.update_viewport(15);
        assert_eq!(s.offset(), 5); // max_offset = 20 - 15 = 5
    }

    #[test]
    fn test_update_viewport_without_auto_scroll() {
        let mut s = make_state(20, 10);
        s.scroll_up(5); // offset=5
        s.update_viewport(15); // max_offset = 5
        assert_eq!(s.offset(), 5); // 保持（恰好合法）
    }

    #[test]
    fn test_update_viewport_clamps_offset() {
        let mut s = make_state(20, 10);
        s.scroll_up(2); // offset=8
        s.update_viewport(15); // max_offset = 5
        assert_eq!(s.offset(), 5); // clamped
    }

    // ── is_at_bottom ──

    #[test]
    fn test_is_at_bottom_when_at_bottom() {
        let s = make_state(20, 10);
        assert!(s.is_at_bottom());
    }

    #[test]
    fn test_is_at_bottom_when_not_at_bottom() {
        let mut s = make_state(20, 10);
        s.scroll_up(1);
        assert!(!s.is_at_bottom());
    }

    #[test]
    fn test_is_at_bottom_content_fits_viewport() {
        let s = make_state(5, 10);
        assert!(s.is_at_bottom()); // max_offset = 0
    }

    // ── visible_range ──

    #[test]
    fn test_visible_range_at_top() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        assert_eq!(s.visible_range(), 0..10);
    }

    #[test]
    fn test_visible_range_at_bottom() {
        let s = make_state(20, 10);
        assert_eq!(s.visible_range(), 10..20);
    }

    #[test]
    fn test_visible_range_content_less_than_viewport() {
        let s = make_state(5, 10);
        assert_eq!(s.visible_range(), 0..5);
    }

    #[test]
    fn test_visible_range_empty() {
        let s = ScrollState::new();
        assert_eq!(s.visible_range(), 0..0);
    }

    // ── set_auto_scroll ──

    #[test]
    fn test_set_auto_scroll_true_scrolls_to_bottom() {
        let mut s = make_state(20, 10);
        s.scroll_to_top();
        assert_eq!(s.offset(), 0);

        s.set_auto_scroll(true);
        assert_eq!(s.offset(), 10); // 立即滚到底
        assert!(s.auto_scroll());
    }

    #[test]
    fn test_set_auto_scroll_false() {
        let mut s = make_state(20, 10);
        s.set_auto_scroll(false);
        assert!(!s.auto_scroll());
    }

    // ── max_offset ──

    #[test]
    fn test_max_offset_normal() {
        let s = make_state(20, 10);
        assert_eq!(s.max_offset(), 10);
    }

    #[test]
    fn test_max_offset_content_less_than_viewport() {
        let s = make_state(5, 10);
        assert_eq!(s.max_offset(), 0);
    }

    #[test]
    fn test_max_offset_zero_total() {
        let s = make_state(0, 10);
        assert_eq!(s.max_offset(), 0);
    }

    // ── 自动滚动行为 ──

    #[test]
    fn test_auto_scroll_on_new_messages() {
        let mut s = make_state(20, 10);
        assert!(s.auto_scroll());
        assert_eq!(s.offset(), 10);

        // 模拟新消息
        s.update_total_lines(22);
        assert_eq!(s.offset(), 12); // 跟随到底
    }

    #[test]
    fn test_manual_scroll_then_new_message_stays_put() {
        let mut s = make_state(20, 10);
        s.scroll_up(5); // offset=5, auto_scroll=false

        s.update_total_lines(22);
        assert_eq!(s.offset(), 5); // 不跟随
        assert!(!s.auto_scroll());
    }

    #[test]
    fn test_streaming_with_auto_scroll() {
        let mut s = make_state(20, 10);
        assert!(s.auto_scroll());

        // 模拟流式输出逐步追加
        s.update_total_lines(21);
        assert_eq!(s.offset(), 11);
        s.update_total_lines(22);
        assert_eq!(s.offset(), 12);
        s.update_total_lines(23);
        assert_eq!(s.offset(), 13);
    }

    // ── ScrollbarWidget ──

    #[test]
    fn test_scrollbar_widget_no_render_when_fits() {
        let s = make_state(5, 10);
        let widget = ScrollbarWidget::new(&s);
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 10));
        widget.render(Rect::new(0, 0, 1, 10), &mut buf);
        // 不 panic，内容不足一屏时不绘制
    }

    #[test]
    fn test_scrollbar_widget_renders_when_overflow() {
        let s = make_state(20, 10);
        let widget = ScrollbarWidget::new(&s);
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 10));
        widget.render(Rect::new(0, 0, 1, 10), &mut buf);
        // 不 panic，应正常绘制滚动条
    }
}
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-tui

# 2. 所有测试通过
cargo test -p scode-tui
# test result: ok. 35 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-tui -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-tui 的 crate 中应能编写:
#   use scode_tui::scroll::{ScrollState, ScrollbarWidget};
#   let mut scroll = ScrollState::new();
#   scroll.update_viewport(20);
#   scroll.update_total_lines(100);
#   scroll.scroll_down(5);
```

## 边界与异常

| 场景 | 预期行为 |
|------|---------|
| total_lines = 0 | offset = 0, max_offset = 0, visible_range = 0..0, is_at_bottom = true |
| viewport_height = 0 | max_offset = total_lines, visible_range = offset..offset, page_up/down 滚动 1 行 |
| total_lines < viewport_height | offset = 0, max_offset = 0, 滚动条不显示, is_at_bottom = true |
| scroll_up(0) / scroll_down(0) | 无操作，offset 不变 |
| scroll_up 超过当前 offset | saturating_sub 到 0 |
| scroll_down 超过 max_offset | 截断到 max_offset |
| 终端窗口大小变化 | update_viewport 重新计算，auto_scroll 时滚到底，否则 clamp offset |
| 内容减少（如 clear） | update_total_lines(0) 将 offset 归零 |
| 快速连续 scroll_up + scroll_down | 每次调用独立计算，结果正确 |
