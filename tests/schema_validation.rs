use jsonschema::JSONSchema;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn schema_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("schemas")
        .join(name)
}

fn load_schema(name: &str) -> JSONSchema {
    let raw = fs::read_to_string(schema_path(name))
        .unwrap_or_else(|err| panic!("failed to read schema {name}: {err}"));
    let value: Value = serde_json::from_str(&raw)
        .unwrap_or_else(|err| panic!("invalid JSON in schema {name}: {err}"));
    JSONSchema::compile(&value)
        .unwrap_or_else(|err| panic!("schema {name} failed to compile: {err}"))
}

fn assert_valid(validator: &JSONSchema, value: &Value, label: &str) {
    if let Err(errors) = validator.validate(value) {
        let messages: Vec<String> = errors.map(|err| err.to_string()).collect();
        panic!("{label} failed validation: {}", messages.join(" | "));
    }
}

#[test]
fn plan_schema_loads_and_accepts_design_sample() {
    let validator = load_schema("plan.schema.json");

    let sample_plan = serde_json::json!({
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
        "edges": []
    });

    assert_valid(&validator, &sample_plan, "plan sample");
}

#[test]
fn artifact_schema_loads_and_accepts_design_sample() {
    let validator = load_schema("artifact.schema.json");

    let sample_artifact = serde_json::json!({
        "envelope": {
            "schema_version": "1.0",
            "session_id": "session_20251108_001",
            "call_id": "001",
            "intent_label": "trace decision path in bgp_process",
            "intent_slug": "trace-decision-path-in-bgp-process",
            "worker_id": "codex_cli@generalist",
            "spec_signature": "sha256:7f3a9bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "short_spec_signature": "7f3a9bbb",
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
                "worker": { "name": "codex_cli", "version": "1.0.0" },
                "prompt_fingerprint": "sha256:abcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcdabcd"
            }
        },
        "body": {
            "schema_version": "1.0",
            "output_kind": "analysis/module_structure",
            "summary": "BGP 模块包含 23 个文件，入口为 bgp_process()。",
            "provenance": [
                { "source": "frr/bgpd/bgp_main.c", "start_line": 1, "end_line": 200 }
            ],
            "details": {
                "files": 23,
                "entry_point": "bgp_process"
            },
            "attachments": []
        }
    });

    assert_valid(&validator, &sample_artifact, "artifact sample");
}
