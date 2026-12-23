//! `inspect plugins` and the `plugins` rows of `doctor`: every source kind and label with the inventory's reason,
//! the legacy rows, and that no plugin program runs.

#[path = "support/in_process.rs"]
mod in_process;
#[path = "support/plugins.rs"]
mod plugins;

use std::fs;

use plugins::Fixture;
use serde_json::Value;

fn declaration(id: &str) -> String {
    format!(
        "version = 1\nid = \"{id}\"\n[[actions]]\nid = \"open\"\ntitle = \"Open\"\nkey = \"o\"\n\
         scopes = [\"worktree\"]\nmode = \"background\"\ncommand = [\"./ran\"]\n\
         [[observations]]\nid = \"mr\"\nscopes = [\"worktree\"]\ncommand = [\"./ran\"]\n"
    )
}

/// A personal enabled plugin, an ungranted workspace plugin, an invalid personal one, a duplicate pair, an older
/// `plugin.py`, and an unresolved `plugin.` binding. Each program would leave a file named `ran` if it ran.
fn inventory() -> Fixture {
    let f = Fixture::new();
    for id in ["nvim", "dup"] {
        let directory = f.personal(id);
        f.declare(&directory, &declaration(id));
        f.tree
            .executable(&directory.join("ran"), "#!/bin/sh\ntouch was-run\n")
            .expect("a program");
    }
    f.declare(&f.personal("broken"), "version = \n");
    let dup = f.root.join(".winter/plugins/dup");
    f.declare(&dup, &declaration("dup"));
    f.declare(
        &f.root.join(".winter/plugins/gitlab"),
        &declaration("gitlab"),
    );
    fs::write(f.personal("nvim").join("plugin.py"), "").expect("legacy");
    fs::create_dir_all(f.home().join(".config/winter")).expect("config");
    fs::write(
        f.home().join(".config/winter/dashboard.toml"),
        format!(
            "[[enable]]\nworkspace = \"{}\"\ndirectory = \"{}\"\nid = \"dup\"\n",
            f.root.display(),
            dup.display()
        ),
    )
    .expect("grants");
    let config = f.root.join(".winter/config.toml");
    let mut text = fs::read_to_string(&config).expect("config");
    text.push_str("\n[keybindings.bindings]\n\"plugin.gone.open\" = \"g\"\n");
    fs::write(&config, text).expect("config");
    f
}

fn ran(f: &Fixture) -> bool {
    ["nvim", "dup"]
        .iter()
        .any(|id| f.personal(id).join("was-run").exists())
}

#[test]
fn every_label_is_listed_with_the_inventorys_reason_and_nothing_runs() {
    let f = inventory();

    let document = f.run(&["inspect", "plugins", "--json"]).document("json");

    let plugins = document["plugins"].as_array().expect("plugins");
    let labelled = |id: &str, source: &str| {
        plugins
            .iter()
            .find(|plugin| plugin["id"] == id && plugin["source"] == source)
            .unwrap_or_else(|| panic!("{id} {source}: {plugins:?}"))
            .clone()
    };
    assert_eq!(labelled("nvim", "personal")["label"], "enabled");
    assert_eq!(labelled("nvim", "personal")["reason"], Value::Null);
    assert_eq!(
        labelled("nvim", "personal")["actions"][0]["mode"],
        "background"
    );
    assert_eq!(labelled("nvim", "personal")["observations"][0]["id"], "mr");
    assert_eq!(labelled("broken", "personal")["label"], "invalid");
    assert_eq!(labelled("dup", "personal")["label"], "duplicate");
    assert_eq!(
        labelled("dup", "workspace")["reason"],
        "another enabled source claims this id"
    );
    assert_eq!(labelled("gitlab", "workspace")["label"], "not granted");
    assert_eq!(
        labelled("gitlab", "workspace")["reason"],
        "no [[enable]] grant names this workspace, directory, and id"
    );
    assert_eq!(document["grants"]["records"], 1);
    let legacy = document["legacy"].as_array().expect("legacy");
    assert_eq!(legacy[0]["kind"], "file");
    assert_eq!(legacy[1]["id"], "plugin.gone.open");
    assert!(!f.run(&["inspect", "plugins"]).stdout.contains("./ran"));
    assert!(!ran(&f));
}

#[test]
fn doctor_fails_an_invalid_or_duplicate_declaration_and_warns_of_the_rest() {
    let f = inventory();

    let ended = f.run(&["doctor", "--json"]);

    let rows: Vec<Value> = ended
        .stdout
        .lines()
        .map(|line| serde_json::from_str(line).expect("an event"))
        .filter(|event: &Value| event["source"] == "plugins")
        .collect();
    let status = |prefix: &str| {
        rows.iter()
            .filter(|row| {
                row["name"]
                    .as_str()
                    .is_some_and(|name| name.starts_with(prefix))
            })
            .map(|row| row["status"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(status("nvim "), ["pass"]);
    assert_eq!(status("broken "), ["fail"]);
    assert_eq!(status("dup "), ["fail", "fail"]);
    assert_eq!(status("gitlab "), ["warn"]);
    assert_eq!(status("legacy plugin.py"), ["warn"]);
    assert_eq!(status("unresolved binding plugin.gone.open"), ["warn"]);
    let gitlab = rows
        .iter()
        .find(|row| row["name"] == "gitlab [workspace]")
        .expect("gitlab");
    assert!(
        gitlab["message"]
            .as_str()
            .is_some_and(|message| message.contains("no [[enable]] grant names this workspace")),
        "{gitlab}"
    );
    assert!(!ran(&f));
}

#[test]
fn names_from_the_workspace_reach_the_terminal_as_one_escaped_line() {
    let f = Fixture::new();
    let forged = "e\u{1b}[2J\nplug [personal] enabled";
    f.declare(
        &f.root.join(".winter/plugins").join(forged),
        &declaration("x"),
    );
    let config = f.root.join(".winter/config.toml");
    let mut text = fs::read_to_string(&config).expect("config");
    text.push_str("\n[keybindings.bindings]\n\"plugin.a\\u001b]0;pwn\\u0007.b\" = \"g\"\n");
    fs::write(&config, text).expect("config");

    for args in [&["inspect", "plugins"][..], &["doctor"][..]] {
        let ended = f.run(args);
        let all = format!("{}{}", ended.stdout, ended.stderr);
        assert!(!all.contains('\u{1b}'), "{args:?}: {all}");
        assert!(!all.contains('\u{7}'), "{args:?}: {all}");
        assert!(
            !all.lines()
                .any(|line| line.starts_with("plug [personal] enabled")),
            "{args:?}: {all}"
        );
        assert!(all.contains("e^[[2J^Jplug"), "{args:?}: {all}");
    }
}

#[test]
fn an_extension_name_from_the_configuration_is_one_escaped_line() {
    let f = Fixture::new();
    let config = f.root.join(".winter/config.toml");
    let mut text = fs::read_to_string(&config).expect("config");
    text.push_str(
        "\n[[standalone_repository]]\nname = \"x\\u001b[2J\\u009b1m\\u0007\\nFORGED [personal] enabled\"\npath = \"ext\"\n",
    );
    fs::write(&config, text).expect("config");
    let ext = f.root.join("ext");
    fs::create_dir_all(&ext).expect("the extension");
    fs::write(ext.join("winter-ext.toml"), "prefix = \"ext\"\n").expect("winter-ext.toml");
    f.declare(&ext, &declaration("ext"));

    let ended = f.run(&["inspect", "plugins"]);
    ended.assert_success("inspect");
    assert!(
        ended.stdout.contains("extension x^[[2J"),
        "{}",
        ended.stdout
    );
    for control in ['\u{1b}', '\u{9b}', '\u{7}'] {
        assert!(!ended.stdout.contains(control), "{}", ended.stdout);
    }
    assert!(
        !ended.stdout.lines().any(|line| line.starts_with("FORGED")),
        "{}",
        ended.stdout
    );
}
