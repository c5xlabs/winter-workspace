//! `plugin observe`: the request it prints and sends, the dashboard's decoding of the reply, and the refusals that
//! run nothing, over a fixture workspace and personal plugins that are `/bin/sh` scripts in the tree.

#[macro_use]
#[path = "support/contained.rs"]
mod contained;
#[path = "support/in_process.rs"]
mod in_process;
#[path = "support/plugins.rs"]
mod plugins;

use plugins::Fixture;
use serde_json::{Value, json};

const OBSERVER: &str = "version = 1\nid = \"gl\"\n[[observations]]\nid = \"mr\"\n\
    scopes = [\"environment\", \"worktree\"]\ncommand = [\"./observe\"]\n";

fn observed(reply: &str) -> (Fixture, std::path::PathBuf) {
    let f = Fixture::new();
    let directory = f.personal("gl");
    f.declare(&directory, OBSERVER);
    f.program(&directory, "observe", reply);
    (f, directory)
}

#[test]
fn the_request_only_option_prints_the_request_that_a_run_sends_and_runs_nothing() {
    let (f, directory) = observed(r#"{"items":[]}"#);

    let printed = f.run(&[
        "plugin",
        "observe",
        "gl/mr",
        "alpha",
        "alpha/api",
        "--request-only",
    ]);
    printed.assert_success("request only");
    assert_eq!(f.received(&directory, "observe"), None, "nothing ran");

    let _ = f.run(&["plugin", "observe", "gl/mr", "alpha", "alpha/api"]);
    let sent = f.received(&directory, "observe").expect("the program ran");
    assert_eq!(printed.stdout.as_bytes(), [sent.as_slice(), b"\n"].concat());

    let request: Value = serde_json::from_slice(&sent).expect("JSON");
    assert_eq!(request["kind"], "observe");
    assert_eq!(request["id"], "mr");
    assert_eq!(request["items"][0]["ref"], "r0");
    assert_eq!(request["items"][0]["selection"]["scope"], "environment");
    assert_eq!(request["items"][1]["selection"]["scope"], "worktree");
    assert_eq!(
        request["items"][1]["selection"]["repository"]["name"],
        "api"
    );
}

#[test]
fn each_item_is_decoded_as_the_dashboard_decodes_it_and_a_target_is_shown_only_when_asked() {
    let reply = r#"{"items":[{"ref":"r0","spans":[{"text":"!1","tone":"accent"}],"target":{"url":"secret"}},{"ref":"r1","empty":true},{"ref":"r2","error":"no token"},{"ref":"r3","spans":[{"text":"x","tone":"loud"}]},{"ref":"r4","empty":true},{"ref":"r4","empty":true},{"ref":"r9","empty":true}]}"#;
    let (f, _) = observed(reply);
    let subjects = [
        "alpha",
        "alpha/api",
        "alpha/web",
        "alpha/api",
        "alpha/web",
        "alpha",
    ];

    let mut args = vec!["plugin", "observe", "gl/mr"];
    args.extend(subjects);
    let ended = f.run(&args);
    ended.assert_reported("failed items");
    assert!(!ended.stdout.contains("secret"), "{}", ended.stdout);
    assert_eq!(
        ended.stdout.lines().collect::<Vec<_>>(),
        [
            "alpha: spans [accent] !1; target returned",
            "alpha/api: empty",
            "alpha/web: error: no token",
            "alpha/api: invalid: the result is not exactly one of spans, empty, or error, or a part of it is invalid",
            "alpha/web: invalid: the reply has more than one result for this ref",
            "alpha: invalid: the reply has no result for this ref",
        ]
    );

    let mut hidden = args.clone();
    hidden.push("--json");
    let ended = f.run(&hidden);
    ended.assert_reported("json without the target");
    assert!(!ended.stdout.contains("secret"), "{}", ended.stdout);
    let document: Value = serde_json::from_str(&ended.stdout).expect("one document");
    let reply_seen: Value =
        serde_json::from_str(document["batches"][0]["reply"].as_str().expect("the reply"))
            .expect("JSON");
    assert_eq!(reply_seen["items"][0]["target"], true);

    args.extend(["--json", "--show-target"]);
    let ended = f.run(&args);
    ended.assert_reported("json");
    let document: Value = serde_json::from_str(&ended.stdout).expect("one document");
    let batch = &document["batches"][0];
    assert_eq!(batch["reply"], reply);
    assert_eq!(batch["items"][0]["target"], json!({"url": "secret"}));
    assert_eq!(
        batch["items"][0]["spans"],
        json!([{"text": "!1", "tone": "accent"}])
    );
    assert_eq!(batch["request"]["items"].as_array().map(Vec::len), Some(6));
}

#[test]
fn a_reply_that_is_not_an_items_object_fails_the_batch_with_the_dashboards_reason() {
    let (f, _) = observed("nonsense");

    let ended = f.run(&["plugin", "observe", "gl/mr", "alpha"]);

    ended.assert_reported("invalid reply");
    assert_eq!(
        ended.stdout,
        "alpha: batch failed: the reply is not one JSON object with an `items` array\n"
    );
}

#[test]
fn a_subject_outside_the_scopes_and_an_ungranted_plugin_are_refused_without_running() {
    let (f, directory) = observed(r#"{"items":[]}"#);
    assert_eq!(
        plugins::refusal(f.run(&["plugin", "observe", "gl/mr", "lib"])),
        "lib has the standalone scope; observation gl/mr applies to environment, worktree"
    );

    let workspace = f.root.join(".winter/plugins/ws");
    f.declare(&workspace, &OBSERVER.replace("\"gl\"", "\"ws\""));
    f.program(&workspace, "observe", r#"{"items":[]}"#);
    assert_eq!(
        plugins::refusal(f.run(&["plugin", "observe", "ws/mr", "alpha"])),
        "plugin ws is not granted: no [[enable]] grant names this workspace, directory, and id"
    );
    assert_eq!(f.received(&workspace, "observe"), None);
    assert_eq!(f.received(&directory, "observe"), None);
}

case!(
    an_interrupt_stops_the_program_and_ends_the_invocation_as_interrupted,
    fixture_an_interrupt_stops_the_observer,
    {
        let f = Fixture::new();
        let directory = f.personal("gl");
        f.declare(&directory, OBSERVER);
        f.stoppable_program(&directory, "observe");

        let (ended, deferred) = f.run_interrupted_once_started(
            &["plugin", "observe", "gl/mr", "alpha/api"],
            &directory,
            "observe",
        );

        assert_eq!(
            deferred,
            Some(true),
            "the program started, and the command held the interrupt while it ran"
        );
        assert!(f.stopped(&directory, "observe"), "the program was stopped");
        assert!(
            matches!(
                ended.termination,
                winter_workspace_core::Termination::Interrupted
            ),
            "{:?}",
            ended.termination
        );
    }
);

#[test]
fn a_directory_that_is_not_a_listed_environment_is_refused_without_running() {
    let (f, directory) = observed(r#"{"items":[]}"#);
    std::fs::create_dir_all(f.root.join("docs")).expect("a plain directory");
    for subject in ["docs", ".", "..", "projects", "projects/api", ".winter"] {
        let refused = plugins::refusal(f.run(&["plugin", "observe", "gl/mr", subject]));
        assert!(
            refused.contains("is not an environment the dashboard lists"),
            "{subject}: {refused}"
        );
    }
    assert_eq!(f.received(&directory, "observe"), None, "nothing ran");
}
