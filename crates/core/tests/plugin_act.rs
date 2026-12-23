//! `plugin act`: the request it prints and sends, the observer → target flow of `requires`, the outcome as the
//! dashboard's notice words it, and the refusals that run nothing.

#[macro_use]
#[path = "support/contained.rs"]
mod contained;
#[path = "support/in_process.rs"]
mod in_process;
#[path = "support/plugins.rs"]
mod plugins;

use plugins::Fixture;
use serde_json::Value;

const ACTION: &str = "version = 1\nid = \"gl\"\n\
    [[observations]]\nid = \"mr\"\nscopes = [\"worktree\"]\ncommand = [\"./observe\"]\n\
    [[actions]]\nid = \"open\"\ntitle = \"Open\"\nkey = \"o\"\nscopes = [\"worktree\"]\n\
    mode = \"background\"\ncommand = [\"./open\"]\n\
    [[actions]]\nid = \"view\"\ntitle = \"View\"\nkey = \"v\"\nscopes = [\"worktree\"]\n\
    requires = \"mr\"\nmode = \"background\"\ncommand = [\"./view\"]\n";

fn plugin(observer_reply: &str) -> (Fixture, std::path::PathBuf) {
    let f = Fixture::new();
    let directory = f.personal("gl");
    f.declare(&directory, ACTION);
    f.program(&directory, "observe", observer_reply);
    f.program(&directory, "open", "done");
    f.program(&directory, "view", "");
    (f, directory)
}

#[test]
fn a_background_action_is_sent_the_request_the_request_only_option_prints() {
    let (f, directory) = plugin(r#"{"items":[]}"#);

    let printed = f.run(&["plugin", "act", "gl/open", "alpha/api", "--request-only"]);
    printed.assert_success("request only");
    assert_eq!(f.received(&directory, "open"), None, "nothing ran");

    let ended = f.run(&["plugin", "act", "gl/open", "alpha/api", "--json"]);
    ended.assert_success("ran");
    let sent = f.received(&directory, "open").expect("the program ran");
    assert_eq!(printed.stdout.as_bytes(), [sent.as_slice(), b"\n"].concat());
    let document: Value = serde_json::from_str(&ended.stdout).expect("one document");
    assert_eq!(document["outcome"], "succeeded");
    assert_eq!(document["summary"], "Open succeeded");
    assert_eq!(document["reply"], "done");
    let request: Value = serde_json::from_slice(&sent).expect("JSON");
    assert_eq!(request["kind"], "action");
    assert_eq!(request["id"], "open");
    assert_eq!(request["selection"]["scope"], "worktree");
    assert_eq!(request["selection"]["repository"]["name"], "api");
}

#[test]
fn a_required_observation_hands_its_target_to_the_action_without_showing_it() {
    let reply = r#"{"items":[{"ref":"r0","spans":[{"text":"!1","tone":"accent"}],"target":{"mr":"secret"}}]}"#;
    let (f, directory) = plugin(reply);

    let ended = f.run(&["plugin", "act", "gl/view", "alpha/web"]);

    ended.assert_success("ran");
    assert!(!ended.stdout.contains("secret"), "{}", ended.stdout);
    assert!(
        ended.stdout.ends_with("View succeeded\n"),
        "{}",
        ended.stdout
    );
    let sent: Value =
        serde_json::from_slice(&f.received(&directory, "view").expect("ran")).expect("JSON");
    assert_eq!(sent["target"]["mr"], "secret");

    let ended = f.run(&["plugin", "act", "gl/view", "alpha/web", "--json"]);
    ended.assert_success("json");
    assert!(!ended.stdout.contains("secret"), "{}", ended.stdout);
}

#[test]
fn without_a_target_the_action_does_not_run_and_says_why() {
    let (f, directory) = plugin(r#"{"items":[{"ref":"r0","empty":true}]}"#);

    let ended = f.run(&["plugin", "act", "gl/view", "alpha/web"]);

    ended.assert_reported("no target");
    assert!(
        ended.stdout.ends_with(
            "View did not run: Action needs a current, fully visible observation with a target\n"
        ),
        "{}",
        ended.stdout
    );
    assert_eq!(f.received(&directory, "view"), None);
}

#[test]
fn a_failing_program_is_reported_as_the_dashboards_notice_reports_it() {
    let (f, directory) = plugin(r#"{"items":[]}"#);
    f.tree
        .executable(
            &directory.join("open"),
            "#!/bin/sh\ncat >/dev/null\nexit 3\n",
        )
        .expect("a program");

    let ended = f.run(&["plugin", "act", "gl/open", "alpha/api"]);

    ended.assert_reported("failed");
    assert_eq!(
        ended.stdout,
        "Open failed: its program exited with status 3\n"
    );
}

#[test]
fn a_subject_outside_the_scopes_and_an_invalid_plugin_are_refused_without_running() {
    let (f, directory) = plugin(r#"{"items":[]}"#);
    assert_eq!(
        plugins::refusal(f.run(&["plugin", "act", "gl/open", "alpha"])),
        "alpha has the environment scope; action gl/open applies to worktree"
    );
    let broken = f.personal("bad");
    f.declare(&broken, "version = \n");
    assert!(
        plugins::refusal(f.run(&["plugin", "act", "bad/open", "alpha/api"]))
            .starts_with("plugin bad is invalid: "),
    );
    assert_eq!(f.received(&directory, "open"), None);
}

case!(
    an_interrupt_stops_a_background_action_program_and_ends_the_invocation_as_interrupted,
    fixture_an_interrupt_stops_the_background_action,
    {
        let f = Fixture::new();
        let directory = f.personal("gl");
        f.declare(&directory, ACTION);
        f.program(&directory, "observe", "{}");
        f.stoppable_program(&directory, "open");

        let (ended, deferred) = f.run_interrupted_once_started(
            &["plugin", "act", "gl/open", "alpha/api"],
            &directory,
            "open",
        );

        assert_eq!(
            deferred,
            Some(true),
            "the program started, and the command held the interrupt while it ran"
        );
        assert!(f.stopped(&directory, "open"), "the program was stopped");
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
    let (f, directory) = plugin(r#"{"items":[]}"#);
    std::fs::create_dir_all(f.root.join("docs/api")).expect("a plain directory");
    for subject in ["projects/api", "docs/api", "./api", "../api"] {
        let refused = plugins::refusal(f.run(&["plugin", "act", "gl/open", subject]));
        assert!(
            refused.contains("is not an environment the dashboard lists"),
            "{subject}: {refused}"
        );
    }
    assert_eq!(f.received(&directory, "open"), None, "nothing ran");
}

#[test]
fn an_action_whose_selection_went_stale_reports_that_nothing_was_sent() {
    let reply =
        r#"{"items":[{"ref":"r0","spans":[{"text":"!1","tone":"accent"}],"target":{"mr":"1"}}]}"#;
    let (f, directory) = plugin(reply);
    let worktree = f.root.join("alpha/web");
    f.tree
        .executable(
            &directory.join("observe"),
            &format!(
                "#!/bin/sh\ncat > observe.request\ngit -C '{}' -c user.name=t -c user.email=t@t.invalid \
                 commit -q --allow-empty -m moved\nprintf '%s' '{reply}'\n",
                worktree.display()
            ),
        )
        .expect("an observer that moves the worktree");

    let ended = f.run(&["plugin", "act", "gl/view", "alpha/web", "--json"]);

    let document: Value = serde_json::from_str(&ended.stdout).expect("one document");
    assert_eq!(document["outcome"], "stale", "{document}");
    assert_eq!(document["sent"], false, "{document}");
    assert_eq!(f.received(&directory, "view"), None, "the action never ran");
}
