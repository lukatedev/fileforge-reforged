mod common;

use serde_json::{Value, json};

#[test]
fn a19_analyze_review_clean_and_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    // Windows gives a verbatim path, which the engine does not take as input.
    let root = std::path::PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
    let app = common::service(&root);
    let found = app.call("analyze", &json!({})).unwrap();
    let findings = found["findings"].as_array().unwrap();
    assert!(!findings.is_empty());
    let by_level = |level: &str| findings.iter().find(|f| f["level"] == level);
    let safe = by_level("Safe").expect("a safe finding");
    let review = by_level("Review").expect("a finding to review");
    let ids = json!([safe["id"], review["id"]]);

    let plan = app
        .call("plan", &json!({"ids": ids, "actions": []}))
        .unwrap();
    assert_eq!(plan["items"].as_array().unwrap().len(), 2);
    assert!(plan["freed"].as_u64().unwrap() > 0);
    assert!(plan["quarantined"].as_u64().unwrap() > 0);

    // A wrong hash changes nothing and drops the plan.
    assert!(app.call("apply", &json!({"hash": "0"})).is_err());
    let path = |f: &Value| std::path::PathBuf::from(f["path"].as_str().unwrap());
    assert!(path(safe).exists() && path(review).exists());

    let plan = app
        .call("plan", &json!({"ids": ids, "actions": []}))
        .unwrap();
    let report = app.call("apply", &json!({"hash": plan["hash"]})).unwrap();
    assert!(!path(safe).exists() && !path(review).exists(), "{report}");
    assert!(app.call("apply", &json!({"hash": plan["hash"]})).is_err());

    let history = app.call("history", &json!({})).unwrap();
    let held = history
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["restorable"] == true)
        .unwrap();
    app.call("restore", &json!({"id": held["id"], "to": null}))
        .unwrap();
    assert!(path(review).exists());

    let summary = app.call("summary", &json!({})).unwrap();
    assert!(summary["last"]["count"].as_u64().unwrap() > 0);
}

#[test]
fn the_other_screens_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let app = common::service(tmp.path());
    let downloads = tmp.path().join("home/user/Downloads");
    let downloads = downloads.to_str().unwrap();

    let space = app.call("scan", &json!({"root": downloads})).unwrap();
    assert_eq!(space["files"], 3);
    let groups = app.call("duplicates", &json!({"root": downloads})).unwrap();
    assert_eq!(groups["groups"].as_array().unwrap().len(), 1);
    let plan = app.call("duplicates.plan", &json!({})).unwrap();
    assert_eq!(plan["items"].as_array().unwrap().len(), 1);
    let empty = app.call("empty.plan", &json!({"root": downloads})).unwrap();
    assert_eq!(empty["items"].as_array().unwrap().len(), 1);

    let destination = tmp.path().join("home/user/Sorted");
    let preview = app
        .call(
            "organize.preview",
            &json!({"source": downloads, "destination": destination, "auto": false}),
        )
        .unwrap();
    let done = app
        .call("organize.apply", &json!({"hash": preview["hash"]}))
        .unwrap();
    assert_eq!(done["done"], done["total"]);
    let undone = app.call("undo", &json!({"plan": done["plan"]})).unwrap();
    assert_eq!(undone["failed"], json!([]));

    let mut settings = app.call("settings", &json!({})).unwrap();
    settings["language"] = json!("Es");
    app.call("settings.save", &json!({"settings": settings}))
        .unwrap();
    app.call("profiles.save", &json!({"name": "work"})).unwrap();
    let reset = app.call("settings.reset", &json!({})).unwrap();
    assert_eq!(reset["language"], "En");
    let loaded = app.call("profiles.load", &json!({"name": "work"})).unwrap();
    assert_eq!(loaded["language"], "Es");

    // The key is stored, used to answer "is there one", and never handed back.
    let ai = app
        .call("ai.key", &json!({"key": "test-secret-value"}))
        .unwrap();
    assert_eq!(ai["hasKey"], true);
    assert!(!ai.to_string().contains("test-secret-value"));
    assert!(
        app.call("ai.preview", &json!({"ids": []})).is_err(),
        "off by default"
    );

    let pdf = tmp.path().join("home/user/Downloads/invoice.pdf");
    let advice = app.call("explain", &json!({"path": pdf})).unwrap();
    assert_ne!(advice["verdict"], "clean");
    let report = tmp.path().join("history.csv");
    app.call("export", &json!({"kind": "history.csv", "to": report}))
        .unwrap();
    assert!(
        app.call("export", &json!({"kind": "history.csv", "to": report}))
            .is_err()
    );
    assert!(app.call("nope", &json!({})).is_err());
}
