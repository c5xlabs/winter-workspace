use std::path::{Path, PathBuf};

use super::*;
use crate::config_load;
use crate::dashboard::collect::{EnvState, Following, Read};
use crate::dashboard::plugins::resolve_plugins;
use crate::files::MemoryFiles;
use crate::process::Homes;
use crate::status::{HeadIdentity, Probed, WorktreeRow};

const CONFIG: &str = "main_branch = \"main\"\n\
    [[project_repository]]\nname = \"api\"\n\
    [[project_repository]]\nname = \"web\"\n\
    [[standalone_repository]]\nname = \"docs\"\n";

fn files() -> MemoryFiles {
    MemoryFiles::default()
        .with("/ws/.winter/config.toml", CONFIG.as_bytes())
        .with(
            "/home/me/.config/winter/plugins/gl/winter-plugin.toml",
            b"version = 1\nid = \"gl\"\n[[observations]]\nid = \"mr\"\n\
              scopes = [\"environment\", \"worktree\"]\ncommand = [\"./observe\"]\n",
        )
}

fn loaded() -> Loaded {
    config_load::load(&files(), Path::new("/ws")).expect("a workspace")
}

fn registry() -> PluginRegistry {
    let homes = Homes {
        own: Some(PathBuf::from("/home/me")),
        user: |_| None,
    };
    resolve_plugins(&files(), &homes, &loaded())
}

fn probed(head: &str) -> Read<Probed> {
    Read::Ok(Probed {
        unborn: false,
        identity: HeadIdentity {
            branch: Some(b"topic".to_vec()),
            upstream: Some(b"origin/topic".to_vec()),
            head: Some(head.as_bytes().to_vec()),
        },
        row: WorktreeRow {
            repo: "r".to_owned(),
            branch: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            tracking_ahead: 0,
            tracking_behind: 0,
            tracking_ref_present: false,
            staged: 0,
            unstaged: 0,
            untracked: 0,
            dirty: 0,
            last_commit_subject: None,
            pinned: false,
            main_branch: "main".to_owned(),
            nested: None,
        },
    })
}

fn environments() -> Vec<EnvironmentRead> {
    ["alpha", "beta"]
        .into_iter()
        .map(|name| EnvironmentRead {
            name: name.to_owned(),
            state: EnvState::Read {
                cells: vec![probed("1111"), probed("2222")],
                following: Following {
                    branch: None,
                    others: 0,
                },
            },
        })
        .collect()
}

#[test]
fn the_requests_for_named_subjects_are_byte_for_byte_those_the_dashboard_encodes() {
    let workspace = loaded();
    let registry = registry();
    let source = enabled(&registry, "gl").expect("enabled");
    let observation = &source.observations[0];
    let reads = environments();
    let snapshot = Snapshot {
        workspace: &workspace,
        environments: &reads,
    };
    let dashboard = observation::plan(
        "gl",
        "mr",
        &selection::workspace_info(&workspace).expect("workspace"),
        observation::subjects(&snapshot, &observation.scopes).present,
    );
    let named: Vec<Named> = [
        "alpha",
        "alpha/api",
        "alpha/web",
        "beta",
        "beta/api",
        "beta/web",
    ]
    .into_iter()
    .map(|text| Named::parse(&workspace, text))
    .collect();

    let ours = observation_plan(&workspace, &reads, "gl", observation, &named).expect("a plan");

    assert_eq!(ours.batches.len(), 1);
    assert_eq!(ours.batches[0].request, dashboard.batches[0].request);
}

#[test]
fn a_subject_outside_the_declared_scopes_is_refused_naming_them() {
    let workspace = loaded();
    let registry = registry();
    let observation = &enabled(&registry, "gl").expect("enabled").observations[0];
    let named = [Named::parse(&workspace, "docs")];

    let refused = observation_plan(&workspace, &environments(), "gl", observation, &named)
        .expect_err("a refusal");

    assert_eq!(
        refused.to_string(),
        "docs has the standalone scope; observation gl/mr applies to environment, worktree"
    );
}

#[test]
fn names_parse_in_the_dashboards_terms() {
    let workspace = loaded();
    assert_eq!(Named::parse(&workspace, "workspace"), Named::Workspace);
    assert_eq!(
        Named::parse(&workspace, "docs"),
        Named::Standalone("docs".into())
    );
    assert_eq!(
        Named::parse(&workspace, "alpha"),
        Named::Environment("alpha".into())
    );
    assert_eq!(
        Named::parse(&workspace, "alpha/api"),
        Named::Worktree {
            environment: "alpha".into(),
            repository: "api".into()
        }
    );
}

#[test]
fn an_unknown_plugin_and_a_malformed_name_are_refused() {
    let registry = registry();
    assert_eq!(
        enabled(&registry, "nope").err(),
        Some(PluginRefusal::Unknown("nope".into()))
    );
    assert_eq!(split("gl").err(), Some(PluginRefusal::Name("gl".into())));
}

#[test]
fn an_error_with_an_empty_reason_reads_as_an_error_without_one() {
    let subject = Subject::Environment(selection::EnvironmentInfo {
        name: "alpha".to_owned(),
        path: "/w/alpha".to_owned(),
        worktrees: Vec::new(),
    });
    let empty = ItemOutcome::Reported(String::new());
    assert_eq!(item_text(&subject, &empty, false), "alpha: error");
    assert_eq!(item_json(&subject, &empty, false)["reason"], Value::Null);
    let reported = ItemOutcome::Reported("down".to_owned());
    assert_eq!(item_text(&subject, &reported, false), "alpha: error: down");
}

#[test]
fn a_reply_that_cannot_be_redacted_is_withheld_unless_the_target_is_asked_for() {
    use crate::programs::Exchanged;
    let reply = |text: &str| Exchanged {
        reply: text.as_bytes().to_vec(),
        ..Exchanged::ended(crate::programs::Outcome::Success)
    };
    let secret = r#"{"items":[{"ref":"r0","empty":true,"target":{"t":"SECRET"}}]}"#;
    for raw in [
        format!("debug\n{secret}"),
        format!("{secret}\ntrailing"),
        r#"[{"ref":"r0","target":{"t":"SECRET"}}]"#.to_owned(),
    ] {
        let exchanged = reply(&raw);
        assert_eq!(reply_json(Some(&exchanged), false), Value::Null, "{raw}");
        assert_eq!(
            reply_json(Some(&exchanged), true),
            Value::String(raw.clone())
        );
    }
    let repeated = r#"{"items":[{"ref":"r0","target":{"t":"SECRET"}}],"items":[]}"#;
    let shown = reply_json(Some(&reply(repeated)), false);
    assert!(!shown.to_string().contains("SECRET"), "{shown}");
    let exchanged = reply(secret);
    let shown = reply_json(Some(&exchanged), false);
    assert!(!shown.as_str().expect("a reply").contains("SECRET"));
    let plain = r#"{"items":[{"ref":"r0","empty":true}]}"#;
    same_json(&reply_json(Some(&reply(plain)), false), plain);
    let escaped = r#"{"items":[{"t\u0061rget":"SECRET"}],"items":[]}"#;
    let shown = reply_json(Some(&reply(escaped)), false);
    assert!(!shown.to_string().contains("SECRET"), "{shown}");
}

#[test]
fn every_target_is_hidden_wherever_it_sits_and_extra_keys_keep_the_reply() {
    use crate::programs::Exchanged;
    let reply = |text: &str| Exchanged {
        reply: text.as_bytes().to_vec(),
        ..Exchanged::ended(crate::programs::Outcome::Success)
    };
    let extra = r#"{"version":1,"items":[{"ref":"r0","empty":true}]}"#;
    same_json(&reply_json(Some(&reply(extra)), false), extra);
    let nested = r#"{"items":[{"ref":"r0","spans":[{"text":"x","tone":"accent","target":{"t":"SECRET"}}]}],"more":[[{"target":"SECRET"}]]}"#;
    let shown = reply_json(Some(&reply(nested)), false);
    assert!(!shown.to_string().contains("SECRET"), "{shown}");
    assert!(shown.is_string());
}

/// Asserts that the shown reply decodes to the same value as `raw`.
#[track_caller]
fn same_json(shown: &Value, raw: &str) {
    let decoded: Value = serde_json::from_str(shown.as_str().expect("a reply")).expect("JSON");
    assert_eq!(decoded, serde_json::from_str::<Value>(raw).expect("JSON"));
}
