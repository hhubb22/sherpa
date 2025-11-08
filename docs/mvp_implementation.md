# Sherpa MVP 实现计划（基于 DESIGN.md v1.5）

- 文档目的：将 DESIGN.md v1.5 的 MVP 范围转为可执行的实现顺序、交付物与验收标准。
- 适用范围：仅涵盖 MVP（无依赖图执行，最小状态/错误模型，JCS+SHA‑256 规范签名，Schema 校验与失败处置，可配置 `--out-dir`）。

## 1. 目标与非目标

- 目标
  - 支持 `sherpa analyze --repo <PATH> --query "<Q>" [--out-dir <PATH>]` 的端到端流程：规划 → 执行（N 个独立任务）→ 汇总。
  - 每步产出以“Envelope + Body”的 JSON 文件落盘，包含最小状态与错误信息。
  - 采用规范签名（JCS+SHA‑256）生成稳定文件名片段；实现原子写与 Schema 校验。
  - 汇总阶段自动跳过 `*.invalid` 文件，并完成最终报告。
- 非目标（MVP 暂不做）
  - 依赖关系与拓扑执行、复杂并发与资源调度。
  - 远程数据源与复杂安全策略（仅基本路径约束）。
  - 丰富的 UI/交互与告警系统。

## 2. 分阶段实现顺序（里程碑→任务→交付→验收）

### M1. Schema 与协议落锤（优先）
- 任务
  - 在 `schemas/` 放置骨架：`plan.schema.json`、`artifact.schema.json`（与 DESIGN.md v1.5 对齐）。
  - 定义 Envelope 最小字段与枚举：`status`、`attempt`、`started_at/finished_at/duration_ms`、`exit_code`、`error{code,message,retryable}`。
  - 约定 `status ∈ {success, failed, skipped, canceled}`；`error.code ∈ {timeout, tool_error, schema_validation_failed, execution_failed}`。
- 交付
  - `schemas/plan.schema.json`
  - `schemas/artifact.schema.json`
- 验收
  - 两个 Schema 能被 JSON Schema 校验器加载。
  - 示例工件（DESIGN.md 样例）可通过 `artifact.schema.json` 校验。

### M2. 基础工具与原子写
- 任务
  - `slugify`（小写、字母数字、连字符，其它替换）；保障与主流文件系统兼容。
  - 规范签名：实现 `sha256_jcs(materials)`：
    - 优先使用 RFC 8785 JCS 库；若不可用，MVP 实现“稳定键排序 + UTF‑8 + 无空白”的子集，前提是 `spec/context` 不含浮点。
    - 产出 `spec_signature="sha256:<hex32>"`，`short_spec_signature` 取前 8 位。
  - `AtomicWriter`：`*.tmp` 写入 → `fsync` → 同分区 `rename()`；权限 `0600/0700`；失败自动清理临时文件。
- 交付
  - `src/utils/slugify.rs`
  - `src/utils/jcs.rs`（或 `src/utils/canon.rs`）
  - `src/utils/atomic_writer.rs`
- 验收
  - 相同 inputs 产生相同 `spec_signature`；不同 `intent/spec` 产生不同签名。
  - 写文件中途杀进程不产生半成品（仅残留 `.tmp` 被清理）。

### M3. 会话与目录结构
- 任务
  - 生成 `session_id`（`session_YYYYMMDD_HHMMSS`），并创建：
    - `sessions/<id>/plan.json`
    - `sessions/<id>/outputs/`
    - `sessions/<id>/final/`
  - 支持 `--out-dir`（默认 `project_analysis/`）。
- 交付
  - `src/orchestrator/session.rs`
- 验收
  - 在默认与自定义 `--out-dir` 下均能创建会话目录。

### M4. 规划阶段（Plan）
- 任务
  - 通过外部 Codex CLI 生成 `plan.json`（MVP 可用占位/回环实现，接口与后续兼容）。
  - 校验 `plan.json`（仅 `nodes` 必填，MVP 无 `edges`）。
- 交付
  - `src/orchestrator/plan.rs`
- 验收
  - 生成的 `plan.json` 通过 `plan.schema.json` 校验；最少包含一个 `node`。

### M5. 执行阶段（Run N 个独立任务）
- 任务
  - 对每个 `node`：
    - 计算 `slug`、`spec_signature`；生成输出文件名：`{call_id}_{slug}_{short_sig}.json`。
    - 调 Codex CLI 完成该步；以原子写方式落 `{"envelope":{…}, "body":{…}}`。
    - `status` 默认 `success`；如子进程非 0 或本地异常，则 `failed` 并补 `error`。
  - 写入 `tooling`（orchestrator/worker 版本、prompt 指纹等）。
- 交付
  - `src/orchestrator/run.rs`
- 验收
  - 有效工件落到 `outputs/`；Envelope 字段齐全；`call_id` 从 `001` 递增。

### M6. Schema 校验与失败处置
- 任务
  - 对每个落盘工件执行 Schema 校验：通过则保持；不通过：
    - 将原文件改名为同名 `*.json.invalid`；
    - 写入/更新 Envelope：`status=failed`、`error.code="schema_validation_failed"`；
    - 不中断流水线（继续处理其它节点）。
- 交付
- `src/validator/schema.rs`
- 验收
  - 构造一个不合规工件时，能产生相邻的 `*.json.invalid`，且后续汇总会跳过它。

### M7. 汇总阶段（Summarize）
- 任务
  - 收集 `outputs/` 中非 `.invalid` 的文件路径，传给 Codex CLI 汇总，生成 `final/analysis_report.md`。
  - `ensure_file(report_path)` 验证存在性。
- 交付
  - `src/orchestrator/summarize.rs`
- 验收
  - 最终报告生成；包含产物清单与简要统计（可选）。

### M8. CLI 与用户体验（MVP）
- 任务
  - 子命令：`sherpa analyze`；参数：`--repo`（必填）、`--query`（必填）、`--out-dir`（可选）。
  - 进度输出与关键路径日志：Plan/Run/Summarize 的 ✓/✗ 提示，与目标路径回显。
- 交付
  - `src/main.rs`（CLI 解析）
  - `src/cli/analyze.rs`
- 验收
  - 命令可在空仓工程下以 mock 返回值运行，目录与文件按预期生成。

## 3. 接口与数据契约（MVP）

- Envelope（最小）
  - `schema_version: "1.0"`
  - `session_id, call_id, intent_label, intent_slug, worker_id, spec_signature`
  - `created_at, status, attempt, started_at, finished_at, duration_ms, exit_code`
  - `error: { code, message, retryable } | null`
  - `tooling: { orchestrator{name,version}, worker{name,version}, prompt_fingerprint }`
- Body（最小）
  - `schema_version: "1.0"`
  - `output_kind, summary, provenance[], details{}, attachments[]`
- 规范签名
  - 材料：`intent_label/spec/context_snapshot/prompt_template/orchestrator/worker/repo`。
  - 序列化：JCS；哈希：SHA‑256；十六进制小写；前 8 位用于文件名段。

## 4. 目录结构与路径

```
<out-dir>/
└── sessions/<session_id>/
    ├── plan.json
    ├── outputs/
    │   ├── 001_<slug>_<sig8>.json
    │   └── 002_<slug>_<sig8>.json.invalid   # 校验失败示例
    └── final/
        └── analysis_report.md
```

- `--out-dir` 默认为 `project_analysis/`；在 Envelope 的 `tooling` 与可选 `context.out_dir` 留痕。

## 5. 错误与恢复（MVP）

- 子进程失败或超时 → `status=failed`、`error.code=execution_failed|timeout`。
- Schema 校验失败 → 重命名为 `*.json.invalid`，并补写失败 Envelope；不中断其它节点执行。
- 会话失败不终止归档与汇总（汇总会跳过无效工件）。

## 6. 验收与测试清单

- 正常流程
  - 运行示例命令，生成 `plan.json`、`outputs/*.json`、`final/analysis_report.md`。
  - 产物文件名包含 `slug` 与 8 位签名片段，Envelope 字段齐全。
- 确定性
  - 在相同 `repo/query`、相同 prompt 指纹与上下文下，`spec_signature` 稳定不变。
- 失败流程
  - 人工篡改一个工件使其违背 Schema → 产生 `*.invalid` 并被汇总跳过。
- 配置路径
  - `--out-dir` 指向新目录时，产物与报告均在新目录下生成。

## 7. 技术选型建议（MVP）

- Rust 生态
  - JSON：`serde/serde_json`。
  - CLI：`clap` 或 `argo` 等（任选其一，MVP 选 `clap`）。
  - Schema 校验：优先 `jsonschema`（Rust 版本），不足则以外部工具/最小校验替代。
  - JCS：若有现成 crate 则复用；否则实现“稳定键排序 + 无空白”的最小子集，限制输入不含浮点。
- 子进程与超时
  - 通过 `std::process::Command` 启动 Codex CLI；加超时与退出码采集。

## 8. 后续路线（非 MVP）

- 依赖与并发：拓扑排序、`max-parallel`、软/硬依赖语义。
- 事件与观测：`events.jsonl`、统计与可视化。
- 安全与路径治理：更严格的符号链接/越界检测与权限策略。

---

附：典型运行期望输出（示例）

```
$ sherpa analyze --repo ~/code/frr --query "BGP 路由决策流程"
  ✓ Plan         → sessions/.../plan.json
  ✓ Run 001      → outputs/001_map-bgpd-module-structure_1a2b3c.json
  ✓ Run 002      → outputs/002_trace-decision-path-in-bgp-process_7f3a9b.json
  ✓ Summarize    → final/analysis_report.md
Artifacts: project_analysis/sessions/session_20251108_001/
```

