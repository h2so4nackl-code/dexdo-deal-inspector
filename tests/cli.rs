use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn run(command: &str, file: PathBuf) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dexdo-deal-inspector"))
        .arg(command)
        .arg(file)
        .arg("--json")
        .output()
        .unwrap()
}

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name)
}

fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn distinguishes_buyer_order_from_quoted_seller_order_and_preserves_input() {
    let file = example("buyer-order-v3.json");
    let before = fs::read(&file).unwrap();
    let observation = report(run("journal", file.clone()));
    assert_eq!(observation["observation"], "buyer_order_recorded");
    assert_eq!(observation["buyer_order_id"], "1052");
    assert_eq!(observation["quoted_seller_order_id"], "731");
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(!observation.to_string().contains("boc-sha256"));
}

#[test]
fn log_tracks_resume_gateway_failure_and_keep_open_without_raw_data() {
    let observation = report(run("log", example("keep-open.ndjson")));
    let events = observation["events"].as_array().unwrap();
    let labels: Vec<_> = events
        .iter()
        .map(|e| e["observation"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        [
            "resumed_from_journal",
            "handover_waiting",
            "handover_received",
            "gateway_connection_failed",
            "deal_kept_open"
        ]
    );
    assert_eq!(events[0]["session"], "buyer-aabbcc");
    assert!(!observation.to_string().contains("TEST-PRIVATE-MARKER"));
    assert!(!observation.to_string().contains("https://"));
}

#[test]
fn missing_file_does_not_claim_no_deal() {
    let output = run("journal", example("absent"));
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .contains("absence alone"));
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(label: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("dexdo-inspector-{}-{label}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn compare(dir: &Scratch, a: &Value, b: &Value) -> Output {
    let a_path = dir.0.join("before.json");
    let b_path = dir.0.join("after.json");
    fs::write(&a_path, a.to_string()).unwrap();
    fs::write(&b_path, b.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dexdo-deal-inspector"))
        .env("PATH", "")
        .arg("compare")
        .arg(&a_path)
        .arg(&b_path)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(fs::read_to_string(a_path).unwrap(), a.to_string());
    assert_eq!(fs::read_to_string(b_path).unwrap(), b.to_string());
    output
}

fn fixture() -> Value {
    serde_json::from_slice(&fs::read(example("buyer-order-v3.json")).unwrap()).unwrap()
}

fn fill(token: &str, order_id: u64) -> Value {
    serde_json::json!({"token_contract":token,"order_id":order_id,"ticks":2,"clearing_price":120})
}

#[test]
fn same_attempt_reveals_only_redacted_aggregate_changes() {
    let scratch = Scratch::new("aggregation");
    let mut before = fixture();
    before["order_id"] = Value::Null;
    let mut after = fixture();
    after["resolved_match"] = fill("SYNTHETIC-PRIVATE-TOKEN-1", 67);
    after["resolved_matches"] = serde_json::json!([after["resolved_match"]]);
    let result = report(compare(&scratch, &before, &after));
    assert_eq!(result["status"], "new_records_observed");
    assert_eq!(result["buyer_order_record"], "added");
    assert_eq!(result["match_records"]["added"], 1);
    let rendered = result.to_string();
    for marker in [
        "SYNTHETIC-PRIVATE-TOKEN-1",
        "boc-sha256",
        "1052",
        "2050000000",
    ] {
        assert!(!rendered.contains(marker));
    }
    let backwards = report(compare(&scratch, &after, &before));
    assert_eq!(backwards["status"], "record_gap");
    assert_eq!(backwards["match_records"]["not_seen_after"], 1);
    assert_eq!(backwards["buyer_order_record"], "not_seen_after");
}

#[test]
fn record_reordering_does_not_hide_changes_or_turn_conflicts_into_matches() {
    let scratch = Scratch::new("conflicts");
    let mut before = fixture();
    before["resolved_matches"] = serde_json::json!([fill("a", 1), fill("b", 2)]);
    let mut after = before.clone();
    after["resolved_matches"].as_array_mut().unwrap().reverse();
    assert_eq!(
        report(compare(&scratch, &before, &after))["status"],
        "same_observations"
    );
    after["resolved_matches"][0]["clearing_price"] = 121.into();
    let result = report(compare(&scratch, &before, &after));
    assert_eq!(result["status"], "conflicting_observations");
    assert_eq!(result["match_records"]["changed"], 1);
    after["resolved_matches"][0]["token_contract"] = "A".into();
    let result = report(compare(&scratch, &before, &after));
    assert_eq!(result["status"], "inconclusive_conflicting_match_records");
    assert_eq!(result["match_records"], Value::Null);
    after["order_id"] = 99.into();
    assert_eq!(
        report(compare(&scratch, &before, &after))["buyer_order_record"],
        "changed"
    );
}

#[test]
fn rejects_other_attempts_with_the_same_amount_without_disclosing_identity() {
    let scratch = Scratch::new("scope");
    let before = fixture();
    let mut after = before.clone();
    after["submit_identity"] = format!("boc-sha256:{}", "b".repeat(64)).into();
    let output = compare(&scratch, &before, &after);
    assert_eq!(output.status.code(), Some(2));
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("same-attempt identity"));
    assert!(!err.contains("boc-sha256:"));
    after = before.clone();
    after["order_book"] = "SYNTHETIC-OTHER-BOOK".into();
    assert_eq!(compare(&scratch, &before, &after).status.code(), Some(2));
}

#[test]
fn timeline_preserves_a_gap_hidden_by_equal_endpoints_and_redacts_paths() {
    let dir = Scratch::new("timeline");
    let a = example("buyer-order-v3.json");
    let mut b: Value = serde_json::from_slice(&fs::read(&a).unwrap()).unwrap();
    b.as_object_mut().unwrap().remove("order_id");
    let b_path = dir.0.join("PRIVATE-SNAPSHOT-NAME.json");
    fs::write(&b_path, b.to_string()).unwrap();
    let result = report(
        Command::new(env!("CARGO_BIN_EXE_dexdo-deal-inspector"))
            .arg("timeline")
            .arg(&a)
            .arg(&b_path)
            .arg(&a)
            .arg("--json")
            .output()
            .unwrap(),
    );
    assert_eq!(result["snapshots"], 3);
    assert_eq!(result["status"], "record_gap");
    assert_eq!(result["transitions"][1]["buyer_order_record"], "added");
    let rendered = result.to_string();
    assert!(!rendered.contains("PRIVATE-SNAPSHOT"));
    assert!(!rendered.contains("1052"));
}

#[test]
fn timeline_does_not_emit_partial_json_when_a_late_snapshot_is_missing() {
    let a = example("buyer-order-v3.json");
    let output = Command::new(env!("CARGO_BIN_EXE_dexdo-deal-inspector"))
        .arg("timeline")
        .arg(&a)
        .arg(&a)
        .arg(example("absent"))
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("snapshot 3"));
}

#[test]
fn rejects_sparse_oversized_input() {
    let path =
        std::env::temp_dir().join(format!("dexdo-inspector-oversize-{}", std::process::id()));
    let f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    f.set_len(16 * 1024 * 1024 + 1).unwrap();
    drop(f);
    let output = run("journal", path.clone());
    fs::remove_file(path).unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("input exceeds 16 MiB"));
}
