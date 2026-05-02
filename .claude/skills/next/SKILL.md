---
name: next
description: 执行下一个 PRD spec 的代码开发。无参数时自动从 todo.md 找到下一个待开发任务；有参数时开发指定编号的 spec。触发词：next、下一个、继续开发。
argument-hint: [spec编号(可选)]
arguments: [spec_id]
allowed-tools: Bash(cargo *) Bash(git *) Read Write Edit Grep
---

# 开发下一个 Spec

## 第〇步：确定目标 spec

```!
if [ -z "$spec_id" ]; then
  echo "=== 无参数，从 todo.md 查找下一个待开发任务 ==="
  grep -n '^\- \[ \] #' docs/prd/todo.md | head -5
else
  echo "=== 指定 spec: #$spec_id ==="
  find docs/prd/specs -name "${spec_id}-*" -type f
fi
```

**如果 `$spec_id` 为空**：从上面的 shell 输出中取第一个 `- [ ] #XX`（待开发，非 `[B]` 阻塞）的编号作为本次目标。如果没有 `[ ]` 项，说明所有可执行任务都已完成或被阻塞，报告当前状态并停止。
**如果 `$spec_id` 有值**：直接使用该编号。

将确定的编号记为 `SPEC_ID`，后续步骤统一引用。

## 第一步：读取 spec 并检查依赖

1. 用 `find docs/prd/specs -name "${SPEC_ID}-*"` 定位 spec 文件，完整阅读
2. 读取 spec「元信息 → 依赖」字段，以及 `docs/prd/todo.md` 中该任务行的 `| 依赖: #xx, #yy` 标注
3. 逐个检查 todo.md 中每个前置依赖的状态：
   - 前置依赖为 `[x]`（已完成）→ 通过
   - 前置依赖为 `[ ]` / `[~]` / `[B]` → **该依赖未完成**
4. **有任何未完成的依赖 → 停止并报告**：
   ```
   ❌ Spec #XX 无法开发，以下前置依赖未完成:
     - #YY {名称}: 当前状态 [B]
     - #ZZ {名称}: 当前状态 [ ]
   
   请先完成以上依赖，或运行 /next 自动选择可执行任务。
   ```
5. 确认 todo.md 中该任务当前标记为 `[ ]`（待开发），如果是 `[B]`（阻塞）说明依赖未满足，同样停止

## 第二步：更新 TODO 为进行中

编辑 `docs/prd/todo.md`：
- `- [ ] #XX` → `- [~] #XX`
- 顶部「当前焦点」→ 本 spec 名称
- 「完成统计」→ 进行中 +1

## 第三步：制定计划

完整阅读 spec 的所有章节（目标、约束、文件清单、数据结构、函数签名、实现步骤、测试用例、验收标准、边界与异常），列出要创建/修改的文件及顺序。不偏离 spec，不自行发挥。

## 第四步：执行开发

严格按 spec「实现步骤」逐步执行：
1. 按顺序创建/修改文件，代码与 spec 的签名一致
2. 每完成一个文件立即 `cargo check -p {crate}`，编译错误立即修复
3. 不添加 spec 未要求的功能
4. 不修改 spec「约束」节禁止修改的文件

## 第五步：编写测试

1. 按 spec「测试用例」节编写所有测试
2. 运行 `cargo test -p {crate}`，全部通过
3. 失败则修复代码（不改测试预期，除非 spec 有明显笔误）

## 第六步：验收检查

逐条执行 spec「验收标准」节的命令：
```
cargo check -p {crate}
cargo test -p {crate}
cargo clippy -p {crate} -- -D warnings
```
任一失败 → 回到第四步修复。

## 第七步：回归测试

```
cargo test --workspace
cargo clippy --workspace -- -D warnings
```
失败则修复兼容性问题。

## 第八步：更新文档与 TODO

1. 如有实现与 spec 的差异，在 spec 末尾添加「实现备注」节

2. 编辑 `docs/prd/todo.md`：
   - `- [~] #XX` → `- [x] #XX`，子项全部 `[x]`
   - **解锁后续任务**：扫描所有 `[B]` 状态的任务，检查其 `依赖:` 字段中的所有编号是否都已 `[x]`。如果是，将该任务从 `[B]` 改为 `[ ]`（待开发）
   - 「当前焦点」→ 下一个 `[ ]` 状态的任务
   - 「完成统计」→ 重新统计各状态计数和完成率

3. 编辑 `docs/prd/进度追踪.md`：
   - 状态 `⬜` → `✅ 完成`，填写完成时间
   - 更新顶部进度条

## 完成输出

```
✅ Spec #XX [{名称}] 完成

产出:
  - {文件}: 新建/修改, {行数} 行
  ...

测试: {N} passed, 0 failed
Clippy: 0 warnings
回归: workspace 全部通过

下一个: #{next} {名称}
```
