---
name: next
description: 执行下一个 PRD spec 的代码开发。无参数时自动从 todo.md 找到下一个待开发任务；有参数时开发指定编号的 spec。触发词：next、下一个、继续开发。
argument-hint: [spec编号(可选)]
arguments: [spec_id]
allowed-tools: Bash(cargo *) Bash(git *) Bash(make *) Bash(wc *) Bash(find *) Bash(grep *) Bash(source *) Bash(rustup *) Read Write Edit Grep
---

# 开发下一个 Spec

## 第〇步：环境预检与确定目标

### 0.1 Rust 环境

```!
echo "=== Rust 环境 ==="
export PATH="$HOME/.cargo/bin:$PATH"
if command -v cargo &>/dev/null; then
  echo "cargo: $(cargo --version)"
  echo "rustc: $(rustc --version)"
else
  echo "ERROR: cargo 不可用。请先安装 Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
fi
```

如果 cargo 不可用，**停止并提示用户安装 Rust**。
后续所有 cargo 命令前统一加 `export PATH="$HOME/.cargo/bin:$PATH" &&`。

### 0.2 确定目标 spec

```!
echo "=== 当前进度 ==="
export DONE=$(grep -cE '^\- \[x\] #' docs/prd/todo.md 2>/dev/null || echo "0")
export TOTAL=$(grep -cE '^\- \[.\] #[0-9]' docs/prd/todo.md 2>/dev/null || echo "0")
echo "完成: $DONE / $TOTAL"

if [ -z "$spec_id" ]; then
  echo "=== 下一个待开发任务 ==="
  grep -E '^\- \[ \] #' docs/prd/todo.md | head -5
  echo "=== 当前进行中 ==="
  grep -E '^\- \[~\] #' docs/prd/todo.md | head -3
else
  echo "=== 指定 spec: #$spec_id ==="
  find docs/prd/specs -name "${spec_id}-*" -type f
  grep -E "^\- \[.\] #${spec_id} " docs/prd/todo.md
fi
```

**确定目标**：
- `$spec_id` 为空 → 取第一个 `[ ]` 项。如果有 `[~]`（进行中）项，优先继续该任务而不是开新的
- `$spec_id` 有值 → 使用该编号
- 无 `[ ]` 也无 `[~]` → 报告状态并停止

将编号记为 `SPEC_ID`。

## 第一步：读取 spec 并检查依赖

1. 定位 spec：`find docs/prd/specs -name "${SPEC_ID}-*"`，完整阅读
2. 检查 todo.md 中该任务行的 `| 依赖: #xx, #yy`
3. 逐个确认前置依赖为 `[x]`
4. **未完成的依赖 → 停止并报告**，列出阻塞项
5. 确认该任务为 `[ ]` 或 `[~]`（允许继续进行中的任务）

## 第二步：更新 TODO 为进行中

如果任务当前是 `[ ]`（非已在 `[~]`），编辑 `docs/prd/todo.md`：
- `- [ ] #XX` → `- [~] #XX`
- 顶部「当前焦点」→ 本 spec 名称和编号
- 「完成统计」→ 调整计数

## 第三步：审查 spec 与已有代码的适配性

**目的**：确保 spec 引用的依赖 API 与实际代码一致，在写代码前修正偏差。

1. 读取 spec「前置知识」和「数据结构」中引用的所有外部类型/函数
2. 用 `grep` 在已实现的 crate 源码中验证这些签名是否存在且一致
3. **有偏差时**：
   - 以已实现代码为准
   - 更新当前 spec 的引用（简洁修改，不重写整个 spec）
   - 如果偏差影响后续 spec，同步更新后续 spec 的「前置知识」
4. **无偏差时**：直接进入下一步，不做多余的文档变更

## 第四步：执行开发

严格按 spec「实现步骤」逐步执行：
1. 按顺序创建/修改文件，代码与 spec（或第三步调整后的）签名一致
2. 每完成一个文件立即编译检查：
   ```
   export PATH="$HOME/.cargo/bin:$PATH" && cargo check -p {crate}
   ```
3. 编译错误立即修复，不积累
4. 不添加 spec 未要求的功能
5. 不修改 spec「约束」节禁止修改的文件

## 第五步：编写测试

1. 按 spec「测试用例」节编写所有测试
2. 运行：
   ```
   export PATH="$HOME/.cargo/bin:$PATH" && cargo test -p {crate}
   ```
3. 全部通过。失败则修复代码（不改测试预期，除非 spec 有明显笔误）

## 第六步：验收检查

```
export PATH="$HOME/.cargo/bin:$PATH" && cargo check -p {crate} && cargo test -p {crate} && cargo clippy -p {crate} -- -D warnings
```
任一失败 → 回到第四步修复。

## 第七步：回归测试

```
export PATH="$HOME/.cargo/bin:$PATH" && cargo test --workspace && cargo clippy --workspace -- -D warnings
```
失败则修复兼容性问题。

> 注意：Stop Hook 会运行 `make verify` 做最终验收，这里是开发过程中的早期检测。

## 第八步：更新 TODO 与文档

### 8.1 更新 todo.md

编辑 `docs/prd/todo.md`：
- `- [~] #XX` → `- [x] #XX`
- 该任务下所有子项 → `[x]`
- **解锁后续任务**：扫描所有 `[B]` 任务，其 `依赖:` 中的所有编号都已 `[x]` 时，改为 `[ ]`
- 「当前焦点」→ 下一个 `[ ]` 任务
- 「完成统计」→ 重新统计（统计方法：`grep -c` 各状态）

### 8.2 更新 spec（如有差异）

- 在 spec 末尾添加/更新「实现备注」节，记录与原始 spec 的差异
- 确认第三步中的文档修改与最终实现一致

## 第九步：输出完成报告

**必须**输出以下格式：

```
════════════════════════════════════════════════════
  ✅ Spec #{SPEC_ID} [{名称}] 开发完成
════════════════════════════════════════════════════

📄 文档变更:
  - {路径}: {变更描述}
  (无变更则写「spec 与实现一致，无需调整」)

📦 产出文件:
  新建:
    - {路径} ({行数} 行)
  修改:
    - {路径} ({描述})

🧪 测试结果:
  ┌─────────────────────────────────────────┐
  │ cargo test -p {crate}      {N} passed   │
  │ cargo clippy -p {crate}    0 warnings   │
  │ cargo test --workspace     all passed   │
  └─────────────────────────────────────────┘

📊 整体进度:
  完成: {done}/31 ({percent}%)
  ████████░░░░░░░░░░░░░░░░░░░░░░ {percent}%

  本次解锁:
    - [ ] #{id} {名称}
    ...
  (无解锁则写「无新任务解锁」)

🔜 下一步建议:
  1. 下一个可执行: #{next_id} {名称}
     批次: B{n} | crate: {name} | 简述: {desc}
  2. 可并行: #{id} {名称} (如有)
  3. 运行 `/next` 自动继续

⚠️  注意事项: (如有)
  - {技术风险、偏差、待确认项}
  (无则写「无」)
════════════════════════════════════════════════════
```

### 报告要求

1. **产出文件**：分新建/修改，附行数或变更描述
2. **测试结果**：实际 passed 数量和 warning 数量
3. **整体进度**：从 todo.md 用 `grep -c` 实时统计，绘制 30 格进度条
4. **本次解锁**：列出从 `[B]` → `[ ]` 的任务
5. **下一步建议**：
   - 明确指出下一个 `[ ]` 任务（编号、名称、批次、crate、简述）
   - 多个 `[ ]` 可并行时全部列出
   - 全部 `[B]` 时说明阻塞原因
6. **注意事项**：开发中发现的问题、与 spec 偏差、对后续影响
