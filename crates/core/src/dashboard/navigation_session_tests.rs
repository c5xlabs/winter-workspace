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
