# Sherpa 设计文档（Dynamic Intent Planning + Codex CLI One‑Shot v1.5）

- 文档版本：1.5
- 最新更新：2025-11-08
- 目标：Orchestrator 通过提示词让 Codex CLI 先“规划出动态意图（Intent）与步骤”，再逐步执行每个步骤为 one‑shot Worker；所有智能都由 Codex CLI 完成；产物仅落盘为本地文件（文件即协议）。

---

## 1. 设计原则

- 极简优先：不管理模型/Token/限流，不引入数据库/索引；只用文件系统。
- 动态意图：Intent 由 Orchestrator 调用 Codex CLI 规划生成，而非预置枚举。
- 文件即协议：每步调用产出一个结构化文件；通过“文件命名 + 文件头（Envelope）”实现调用↔产物的强绑定。
- 纯本地：Worker 负责写盘，Orchestrator 仅编排与汇总；最终回答也由 Codex CLI 生成。
- 确定性与可复现：签名与产物写入采用稳定序列化与显式版本化。
- 可演化协议：遵循 SemVer；读端忽略未知字段，写端严格校验 Schema。

---

## 2. 端到端流程（最小）

1) 规划（Planning，one‑shot）  
   - 输入：用户问题 + 可选的仓库简要信息（例如目录树摘要）。  
   - 输出：`plan.json`（Plan Graph），包含若干“动态意图步骤”，每步给出意图标签与任务规范（TaskSpec）。
2) 执行（Execution，N×one‑shot）  
   - 对 `plan.json` 中的每个步骤，生成 `call_id` 与输出路径，调用 Codex CLI 完成该步，并由 Worker 自行写盘（Envelope + Body）。  
3) 汇总（Summarization，one‑shot）  
   - 输入：用户问题 + 全部产物文件路径（仅先读 Envelope，按需读 Body）。  
   - 输出：`final/analysis_report.md`（用户提问的最终解答文档）。

注：无需固定的 Intent 列表；Intent 由规划阶段自由生成。  

---

## 3. 规划产物（Plan Graph）

文件：`sessions/<session_id>/plan.json`

```json
{
  "schema_version": "1.0",
  "session_id": "session_20251108_001",
  "created_at": "2025-11-08T00:40:00Z",
  "objective": "回答：FRR 的 BGP 路由决策流程是什么？",
  "nodes": [
    {
      "id": "n1",
      "intent_label": "map bgpd module structure",
      "spec": { "targets": ["frr/bgpd"], "depth": 2 }
    },
    {
      "id": "n2",
      "intent_label": "trace decision path in bgp_process",
      "spec": { "function": "bgp_process", "direction": "both", "depth": 3 }
    }
  ],
  "edges": [
  ]
}
```

说明（MVP 无依赖）：
- 初版不引入依赖与并发语义，Orchestrator 仅创建“相互独立”的多个任务并顺序或并行执行。
- `edges` 字段可省略，或置空数组；后续若引入依赖再启用该字段。
 
---

## 4. 文件协议（Envelope + Body）

Worker 直接写盘，一个调用对应一个文件。

### 4.1 命名规则
- 公式：`{call_id}_{intent_slug}_{short_spec_signature}.{ext}`
- 示例：`001_trace-decision-path-in-bgp-process_7f3a9b.json`
- 生成：  
  - `intent_slug = slugify(intent_label)`（小写、字母数字和连字符，其它字符去除/替换）。  
  - `spec_signature = sha256(intent_label, spec, context_snapshot, prompt_template)`，`short_spec_signature` 取前 6–8 位。

### 4.2 Envelope（文件头，必含）
```json
{
  "schema_version": "1.0",
  "session_id": "session_20251108_001",
  "call_id": "001",
  "intent_label": "trace decision path in bgp_process",
  "intent_slug": "trace-decision-path-in-bgp-process",
  "worker_id": "codex_cli@generalist",
  "spec_signature": "sha256:7f3a9b...",
  "created_at": "2025-11-08T00:45:03Z",
  "status": "success",
  "attempt": 1,
  "started_at": "2025-11-08T00:45:03Z",
  "finished_at": "2025-11-08T00:45:05Z",
  "duration_ms": 2145,
  "exit_code": 0,
  "error": null,
  "tooling": {
    "orchestrator": { "name": "sherpa", "version": "0.1.0" },
    "worker": { "name": "codex_cli", "version": ">=1.0.0" },
    "prompt_fingerprint": "sha256:abcd..."
  ]
}
```

实现建议：
- JSON 工件：顶层 `{ "envelope": {…}, "body": {…} }`
- Markdown 工件：YAML Front Matter（Envelope）+ 正文（Body）
- 最小状态模型：
  - `status`: `success | failed | skipped | canceled`
  - `error`（仅当 `status="failed"` 时存在）：`{ "code": "timeout|tool_error|schema_validation_failed|execution_failed", "message": "…", "retryable": true }`

### 4.3 Body（业务结果，最小字段）
```json
{
  "schema_version": "1.0",
  "output_kind": "analysis/module_structure | analysis/call_chain | ...",
  "summary": "BGP 模块包含 23 个文件，入口为 bgp_process()。",
  "provenance": [
    { "source": "frr/bgpd/bgp_main.c", "start_line": 1, "end_line": 200 }
  ],
  "details": { /* 结构化结果，由 Worker 自主定义 */ },
  "attachments": []
}
```

### 4.4 规范签名（Spec Signature）

目的：在不同运行环境下保持可复现的签名；用于产物文件名与去重。

规范：
- 组装签名材料对象（示例键，允许扩展）：
  ```json
  {
    "intent_label": "...",
    "spec": { /* 原始 JSON 结构 */ },
    "context_snapshot": ["…"], 
    "prompt_template": { "name": "default", "version": "1.0.0", "fingerprint": "sha256:…" },
    "orchestrator": { "name": "sherpa", "version": "0.1.0" },
    "worker": { "name": "codex_cli", "version": ">=1.0.0" },
    "repo": { "root": "/abs/path/or/normalized", "commit": "abcdef..." }
  }
  ```
- 使用 JSON Canonicalization Scheme（JCS，RFC 8785）对上述对象进行“规范序列化”：UTF‑8、键名按代码点升序、无多余空白、布尔/空值与数字严格规范化。
- 对规范化字节做 `SHA‑256`；以十六进制小写输出；最终 `spec_signature="sha256:<hex32>"`。
- `short_spec_signature` 为 `<hex32>` 的前 6–8 位，推荐 8 位以降低碰撞。
- 注：签名材料对象的字段名与顺序固定，但允许新增字段；新增字段在 JCS 下不会影响现有键序行为。

---

## 5. 目录与生命周期

```
project_analysis/
├── sessions/
│   └── session_20251108_001/
│       ├── plan.json
│       ├── outputs/
│       │   ├── 001_map-bgpd-module-structure_1a2b3c.json
│       │   └── 002_trace-decision-path-in-bgp-process_7f3a9b.json
│       └── final/
│           └── analysis_report.md
└── archives/
    └── session_20251107_003.tar.gz
```

- Worker 原子写：`*.tmp` → `fsync` → `rename()`  
- Orchestrator 校验：存在性 + Envelope 必填  
- 会话完成后可归档压缩到 `archives/`
- 输出根目录可配置：CLI `--out-dir PATH`（默认 `project_analysis/`）；该路径记录在每个 Envelope 的 `tooling.orchestrator` 配置与（可选）`context.out_dir` 字段中，便于迁移后追溯。

---

## 6. Orchestrator 交互（伪代码）

```rust
fn plan(query: &str, repo_hint: &str, plan_path: &Path) -> Result<()> {
    // one-shot: 让 Codex 生成 plan.json（动态 intent_label + spec）
    shell_spawn("codex", args_for_plan(query, repo_hint, plan_path))?;
    ensure_json(plan_path, ["nodes"]) // MVP 无依赖，edges 可选
}

fn run_step(intent_label: &str, spec: &Value, ctx: &[String], out: &Path) -> Result<()> {
    let slug = slugify(intent_label);
    let sig = sha256_jcs(intent_label, spec, ctx); // JCS 规范签名
    // one-shot: 让 Codex 写出 { "envelope":..., "body":... } 的 JSON 到 out
    shell_spawn("codex", args_for_worker(intent_label, spec, ctx, &slug, &sig, out))?;
    match validate_schema(out, "artifact.schema.json") {
        Ok(_) => Ok(()),
        Err(e) => {
            // 失败处置（最小）：将文件改名为 .invalid，写入失败 Envelope 并继续流水线
            let invalid = out.with_extension("json.invalid");
            fs::rename(out, &invalid)?;
            write_minimal_failure_envelope(&invalid, "schema_validation_failed", &format!("{}", e))?;
            Ok(()) // 不中断会话
        }
    }
}

fn summarize(query: &str, outputs: &[PathBuf], report_path: &Path) -> Result<()> {
    // one-shot: 让 Codex 读取所有产物并生成最终解答文档
    let valid_only: Vec<PathBuf> = outputs.iter().filter(|p| !p.extension_is("invalid")).cloned().collect();
    shell_spawn("codex", args_for_summary(query, &valid_only, report_path))?;
    ensure_file(report_path)
}
```

说明：以上均为示意；实际 `codex` CLI 参数按本地环境实现。

---

## 7. 观测与恢复（最小）

- 日志：步骤开始/结束/耗时/错误（不记录 Token/模型）。
- 断点：记录最后成功的 `call_id`；失败可重试或跳过。
- 清理：按会话归档/删除由 CLI 选项控制。

---

## 8. 安全与边界（最小）

- 只读源代码目录；写入仅限 `project_analysis/`。
- 拒绝跟随仓库外符号链接；忽略敏感文件（如 `.env`）。
- 许可证合规：引用第三方代码时保留来源与许可证；产物遵循对应条款。

---

## 9. 路线图（极简）

- MVP（1–2 周）  
  - 增加“规划调用”，让 Codex 产出 `plan.json`  
  - 顺序执行各步骤，生成产物与最终报告
- 增强（2–4 周）  
  - 支持简单依赖与失败跳过/断点续跑  
  - 规划提示词加入“资源预算/粒度建议”，以减少无效步骤
- 生产（4–8 周）  
  - 归档/告警/CLI 体验；更多规划模板

---

## 10. 示例

```
$ sherpa analyze --repo ~/code/frr --query "BGP 路由决策流程"
  ✓ Plan         → sessions/.../plan.json
  ✓ Run 001      → outputs/001_map-bgpd-module-structure_1a2b3c.json
  ✓ Run 002      → outputs/002_trace-decision-path-in-bgp-process_7f3a9b.json
  ✓ Summarize    → final/analysis_report.md
Artifacts: project_analysis/sessions/session_20251108_001/
```

—

本版将 Intent 完全交给 Orchestrator 的“规划提示词”动态生成，避免维护预置的 Intent 集；同时坚持 Codex CLI one‑shot 为唯一智能体、文件即协议与极简落地，便于快速实现与演进。 

---

## 11. 协议演化与 Schema 验证（MVP 规则）

- 版本规范（SemVer）
  - `schema_version` 采用 `MAJOR.MINOR` 字符串。
  - 仅在破坏性变更时递增 `MAJOR`；向后兼容新增或可选字段递增 `MINOR`。
- 读写准则
  - 写端（Worker/Orchestrator）“严格写”：落盘前必须通过 JSON Schema 校验（`schemas/*.schema.json`）。
  - 读端（Orchestrator/Summarizer）“宽松读”：同一 `MAJOR` 版本下，忽略未知字段；遇到更高 `MAJOR` 版本则跳过该产物并记录告警。
- Schema 文件
  - 计划产物：`schemas/plan.schema.json`
  - 工件产物：`schemas/artifact.schema.json`
- 验证失败的处置（不中断流水线）
  - 将原文件重命名为同名 `*.json.invalid`。
  - 额外落一个最小 Envelope（或更新原 Envelope），将 `status` 置为 `failed`，`error.code="schema_validation_failed"`，保留原始内容路径。
  - 下游汇总阶段仅消费非 `*.invalid` 文件；会话可继续。
- 兼容策略
  - `MINOR` 升级仅新增可选字段或扩展枚举值；读端不得因未知字段失败。
  - 对于历史产物，建议在汇总阶段尝试轻量“自动升级”（可选）：若仅缺少可推导字段，补齐后再消费；否则维持跳过。 
