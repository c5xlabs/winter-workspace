//! Keys that move between screens, through the session and its loop.

use super::*;

const SERVICES: &str = "[[service]]\nname = \"api\"\ntarget = \"0.0\"\ncmd = \"run\"\n";

/// A workspace of `alpha` and `beta`, both with a service.
pub(super) fn served() -> Rig {
    let mut files = MemoryFiles::default()
        .with("/ws/.winter/config.toml", CONFIG.as_bytes())
        .with(
            "/ws/.winter/state.toml",
            b"[env_index]\nalpha = 1\nbeta = 2\n",
        )
        .with(
            "/ws/.winter/config/service-tmux/config.toml",
            SERVICES.as_bytes(),
        );
    for path in ["/ws", "/ws/projects/api", "/ws/alpha/api", "/ws/beta/api"] {
        files = files.with(&format!("{path}/.git"), b"gitdir: /elsewhere\n");
    }
    Rig::over(files)
}

pub(super) fn typed<'r>(keys: &str) -> impl Iterator<Item = Step<'r>> {
    keys.chars().map(press).collect::<Vec<_>>().into_iter()
}

fn tab<'r>() -> Step<'r> {
    Step::Key(Key {
        code: KeyCode::Tab,
        modifiers: Modifiers::default(),
    })
}

#[test]
fn gs_opens_the_services_of_the_environment_and_ge_returns_to_it() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE), press('2'), Step::Wait("beta/api")];
    steps.extend(typed("1gs"));
    steps.extend([
        Step::Wait("Select an environment to see its services"),
        Step::Pass(Duration::from_secs(5)),
    ]);
    steps.push(tab());
    steps.extend(typed("jgs"));
    steps.extend([Step::Wait("Feature Environment Services"), enter()]);
    steps.extend([Step::Wait("beta/api"), Step::Snap]);
    steps.extend(typed("ge"));
    steps.extend([
        Step::Wait(WORKSPACE),
        enter(),
        Step::Wait("Beta"),
        Step::Snap,
    ]);
    steps.push(Step::Key(ctrl('q')));

    let ran = rig.run(steps);

    ran.success();
    assert!(!ran.seen.snaps[0].contains("alpha/api"));
}

#[test]
fn ge_turns_an_open_detail_into_that_of_the_service_and_the_overview_follows() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE), tab(), enter(), Step::Wait("Alpha")];
    steps.extend([press('2'), Step::Wait("beta/api"), press('j')]);
    steps.extend(typed("ge"));
    steps.extend([Step::Wait("Beta"), Step::Snap]);
    // Back on the overview, the cursor is on the environment the detail was of.
    steps.extend([
        press('q'),
        Step::Wait(WORKSPACE),
        enter(),
        Step::Wait("Beta"),
        Step::Key(ctrl('q')),
    ]);

    let ran = rig.run(steps);

    ran.success();
    assert!(!ran.seen.snaps[0].contains("Alpha"));
}

#[test]
fn a_jump_with_nowhere_to_go_says_so() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE)];
    steps.extend(typed("]c"));
    steps.push(Step::Wait("No next repository with changes"));
    steps.extend([press('2'), Step::Wait("beta/api")]);
    // Neither service can be observed, so both count as failed.
    steps.extend(typed("]f]f"));
    steps.extend([Step::Wait("No next failed service"), Step::Key(ctrl('q'))]);
    rig.run(steps).success();
}

/// The session of `keys` typed on the worktree of `alpha`, each followed by the notice it shows.
fn copied(rig: &Rig, keys: &[(&str, &'static str)]) -> Ran {
    let mut steps = vec![Step::Wait(WORKSPACE), tab(), enter(), Step::Wait("Alpha")];
    for (keys, wanted) in keys {
        steps.extend(typed(keys));
        steps.push(Step::Wait(wanted));
    }
    steps.push(Step::Key(ctrl('q')));
    let ran = rig.run(steps);
    ran.success();
    ran
}

#[test]
fn with_no_program_the_terminal_is_asked_and_success_is_not_claimed() {
    let ran = copied(
        &served(),
        &[
            ("yy", "Sent the path to the terminal's clipboard"),
            ("yb", "Sent the branch name to"),
            ("yc", "Sent the commit id to"),
            ("ye", "Sent the environment name to"),
            ("yr", "https://example.test/team/api"),
        ],
    );
    assert_eq!(
        ran.seen.copied,
        [
            "/ws/alpha/api",
            "topic",
            "0123abcd",
            "alpha",
            "https://example.test/team/api"
        ]
    );
}

#[test]
fn a_clipboard_program_that_took_the_text_is_what_copied_means() {
    let mut rig = served();
    rig.env = ProcessEnv::from_vars([
        ("DISPLAY".into(), ":0".into()),
        ("TMUX".into(), "/tmp/tmux,1,0".into()),
    ]);
    rig.events.clipboards = vec!["xsel", "tmux"];
    let ran = copied(&rig, &[("yb", "Copied the branch name")]);
    assert!(ran.seen.copied.is_empty());
    let given = locked(&rig.events.given);
    assert_eq!(given.len(), 2);
    assert!(given[0].0.starts_with("xsel --clipboard"));
    assert!(
        given
            .iter()
            .all(|(line, text)| { text == "topic" && line.ends_with(" >/dev/null 2>&1") })
    );
}

#[test]
fn over_ssh_in_tmux_the_text_goes_to_tmux_alone() {
    let mut rig = served();
    rig.env = ProcessEnv::from_vars([
        ("DISPLAY".into(), ":0".into()),
        ("SSH_CONNECTION".into(), "192.0.2.1 1 192.0.2.2 22".into()),
        ("TMUX".into(), "/tmp/tmux,1,0".into()),
    ]);
    rig.events.clipboards = vec!["xsel", "tmux"];
    let ran = copied(
        &rig,
        &[("ye", "Sent the environment name to tmux and the terminal's")],
    );
    assert!(ran.seen.copied.is_empty());
    let given = locked(&rig.events.given);
    assert_eq!(given.len(), 1);
    assert!(given[0].0.starts_with("tmux load-buffer -w -"));
}

#[test]
fn a_service_page_copies_its_folder_and_says_what_it_lacks() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE), press('2'), Step::Wait("beta/api")];
    for (keys, wanted) in [
        ("yy", "/ws/alpha"),
        ("yu", "No port of api is known"),
        ("yl", "Open a service's log to copy its lines"),
    ] {
        steps.extend(typed(keys));
        steps.push(Step::Wait(wanted));
    }
    steps.push(Step::Key(ctrl('q')));
    let ran = rig.run(steps);
    ran.success();
    assert_eq!(ran.seen.copied, ["/ws/alpha"]);
}

#[test]
fn the_ends_of_what_has_the_focus_are_reached_on_each_screen() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE), press('2'), Step::Wait("beta/api")];
    // The last service is beta's, the first alpha's.
    for (keys, wanted) in [("Gyy", "/ws/beta"), ("ggyy", "/ws/alpha")] {
        steps.extend(typed(keys));
        steps.push(Step::Wait(wanted));
    }
    // An action that names no row does nothing on a screen without one.
    steps.extend(typed("3Ggg4Ggg"));
    steps.extend([Step::Wait("tmux not found"), Step::Key(ctrl('q'))]);
    let ran = rig.run(steps);
    ran.success();
    assert_eq!(ran.seen.copied, ["/ws/beta", "/ws/alpha"]);
}

/// Presses `U` and `X` on services that cannot be observed, which are never acted on.
#[test]
fn services_that_cannot_be_verified_are_neither_started_nor_stopped_together() {
    let rig = served();
    let mut steps = vec![Step::Wait(WORKSPACE), press('2'), Step::Wait("beta/api")];
    for key in ['U', 'X'] {
        steps.extend([
            press(key),
            Step::Wait("alpha/api cannot be verified"),
            Step::Pass(Duration::from_secs(3)),
        ]);
    }
    steps.push(Step::Key(ctrl('q')));
    rig.run(steps).success();
    assert!(!rig.events.programs().contains(&Program::Workspace));
}

/// A session on the Services page of `alpha` and `beta`, whose service runs in docker, that ends with `keys` answered
/// by `said`.
fn asked_to_stop<'r>(rig: &'r Rig, answer: Step<'r>, said: &'static str) -> Ran {
    let steps = vec![
        Step::Wait(WORKSPACE),
        press('2'),
        Step::Wait("beta/api"),
        press('G'),
        press('X'),
        Step::Wait("Stop every service of beta? Press y to stop them"),
        // Nothing is read while the question stands, so it stays about what is shown.
        Step::Pass(Duration::from_secs(20)),
        Step::Snap,
        answer,
        Step::Wait(said),
        Step::Key(ctrl('q')),
    ];
    let ran = rig.run(steps);
    ran.success();
    ran
}

fn in_docker() -> Rig {
    use crate::services::host::ProviderHost;
    let rig = Rig::over(
        MemoryFiles::default()
            .with("/ws/.winter/config.toml", CONFIG.as_bytes())
            .with("/ws/.winter/state.toml", b"[env_index]\nalpha = 1\nbeta = 2\n")
            .with(
                "/ws/.winter/config/service-docker/config.toml",
                b"environment_compose_file = 'env.yml'\n[[service]]\nname = 'api'\nscope = 'project'\n",
            ),
    );
    let folder = Path::new("/ws/.winter/config/service-docker");
    rig.host.create_dir_all(folder, 0o755).expect("a folder");
    rig.host
        .replace(&folder.join("env.yml"), b"")
        .expect("a file");
    rig
}

#[test]
fn only_y_stops_the_services_and_only_those_of_the_environment_asked_about() {
    let rig = in_docker();
    let ran = asked_to_stop(&rig, press('y'), "Down all of beta · request accepted");
    assert!(ran.seen.snaps[0].contains("y Stop them  any other key Leave them"));
    let made = locked(&rig.events.docker);
    assert_eq!(made.len(), 1, "{made:?}");
    assert!(made[0].contains(" -p winter-beta ") && made[0].contains(" down"));
}

#[test]
fn any_other_key_leaves_the_services_and_does_nothing_else() {
    for answer in [press('q'), press('1'), press('X'), press('Y'), enter()] {
        let rig = in_docker();
        asked_to_stop(&rig, answer, "The services of beta were left alone");
        assert!(locked(&rig.events.docker).is_empty());
    }
}
