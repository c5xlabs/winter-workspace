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

#[test]
fn the_keys_of_the_screen_are_listed_and_take_the_keyboard_until_closed() {
    let rig = served();
    rig.files.put(
        CONFIG_PATH,
        format!("{CONFIG}[keybindings.bindings]\n'copy.path' = 'zp'\n").as_bytes(),
    );
    let ran = rig.run(vec![
        Step::Wait(WORKSPACE),
        press('?'),
        Step::Wait("Keys · Repositories"),
        Step::Snap,
        // Neither a tab nor a quit: the list has the keyboard.
        press('2'),
        press('G'),
        Step::Wait("go to a tab"),
        Step::Key(Key {
            code: KeyCode::Esc,
            modifiers: Modifiers::default(),
        }),
        press('2'),
        Step::Wait("beta/api"),
        press('?'),
        Step::Wait("Keys · Services"),
        Step::Snap,
        press('?'),
        Step::Wait("? Keys"),
        Step::Key(ctrl('q')),
    ]);
    ran.success();
    let [overview, services] = &ran.seen.snaps[..] else {
        panic!("two lists")
    };
    for (screen, shown) in [
        (overview, "zp  "),
        (overview, "copy the path"),
        (overview, "previous repository with changes"),
        (overview, "j/k Scroll  ?/esc Close"),
        (services, "start every service of the environment"),
    ] {
        assert!(screen.contains(shown), "{shown}\n{screen}");
    }
    assert!(!overview.contains("yy "), "{overview}");
    assert!(!services.contains("fetch every"), "{services}");
}

#[test]
fn the_row_of_keys_is_the_same_whatever_key_is_half_typed_and_fits_a_narrow_terminal() {
    // What the countdown and its icon take from a row of 80 columns.
    const ROOM: usize = 80 - 7;
    let rig = served();
    let screens: [(Vec<Step<'_>>, &str); 7] = [
        (vec![Step::Wait(WORKSPACE)], OVERVIEW_KEYS),
        (
            vec![tab(), enter(), Step::Wait("Alpha")],
            "? Keys  r Refresh  q Back",
        ),
        (
            vec![press('2'), Step::Wait("beta/api")],
            "? Keys  ⏎ Details  u Up  d Down  R Restart  q Quit",
        ),
        (
            vec![enter(), Step::Wait("Pane PID")],
            "? Keys  Esc/q Back  f Follow  u Up  d Down  R Restart",
        ),
        (
            vec![press('3'), Step::Wait("setup")],
            "? Keys  q Quit  r Refresh  I setup",
        ),
        (
            vec![press('4'), Step::Wait("tmux not found")],
            "? Keys  ⏎ Details  q Quit  c Clear  r Refresh  p Plugins",
        ),
        (
            vec![enter(), Step::Wait("q/Esc Back")],
            "? Keys  q/Esc Back  ↑/↓ Scroll",
        ),
    ];
    let mut steps = Vec::new();
    let mut rows = Vec::new();
    for (open, row) in screens {
        steps.extend(open);
        steps.push(Step::Snap);
        rows.push(row);
        for key in [']', '[', 'g', 'y'] {
            // Each is dropped after the time a sequence may take.
            steps.extend([
                press(key),
                Step::Snap,
                Step::Pass(Duration::from_secs(2)),
                Step::Snap,
            ]);
            rows.extend([row; 2]);
        }
    }
    steps.push(Step::Key(ctrl('q')));
    let ran = rig.run(steps);
    ran.success();
    assert_eq!(ran.seen.snaps.len(), rows.len());
    for (screen, row) in ran.seen.snaps.iter().zip(rows) {
        assert!(row.chars().count() <= ROOM, "{row}");
        let rest = last_row(screen).strip_prefix(row).map(str::to_owned);
        assert!(
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("   ")),
            "{row}\n{screen}"
        );
    }
}

#[test]
fn a_half_typed_key_is_dropped_in_silence_by_time_and_by_a_key_that_does_not_follow_it() {
    let rig = served();
    let ran = rig.run(vec![
        Step::Wait(WORKSPACE),
        press('g'),
        Step::Pass(Duration::from_secs(2)),
        press('s'),
        press('g'),
        press('x'),
        press('s'),
        Step::Snap,
        press('g'),
        press('s'),
        Step::Wait("Select an environment to see its services"),
        Step::Key(ctrl('q')),
    ]);
    ran.success();
    assert!(!ran.seen.snaps[0].contains("Select an environment"));
}
