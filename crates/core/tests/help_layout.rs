//! The layout every command's help shares: line widths, a description for each argument and option that starts
//! with a capital and ends without a period, an `Arguments:` entry for every value its usage names, target
//! options after `Options:`, and a last line pointing at the guide that covers the command.
//!
//! `-h, --help` is the last entry of `Options:`; `Target options:` is a part of its own after that.

#[path = "support/in_process.rs"]
mod in_process;

use in_process::InProcess;

const LINE_WIDTH: usize = 100;
const LISTING_WIDTH: usize = 80;

/// The headings under which a help lists arguments or options rather than commands.
const PARAMETER_HEADINGS: &[&str] = &["Arguments:", "Options:", "Target options:"];

/// Headings whose lines list neither commands nor parameters.
const OTHER_HEADINGS: &[&str] = &["Examples:"];

/// The options whose description is the same everywhere, with the descriptions each may have.
const FIXED: &[(&str, &[&str])] = &[
    ("-h, --help", &["Print help"]),
    ("-V, --version", &["Print version"]),
    (
        "--dry-run",
        &["Report what would change, and change nothing"],
    ),
    ("--yes", &["Skip the confirmation prompt"]),
    (
        "--json",
        &[
            "Print the result as one JSON document",
            "Print each event as one line of JSON",
            "Print the result as JSON after any event lines",
        ],
    ),
];

/// The faults of the fixed options among `options`, the entries of one help's `Options:`: a description of
/// its own, or a place other than the shared ones after the command's own options.
fn check_fixed(path: &[String], options: &[(String, String)], faults: &mut Vec<String>) {
    let mut shared_seen = false;
    for (index, (spec, text)) in options.iter().enumerate() {
        let name = spec.split(" <").next().unwrap_or_default();
        let fixed = FIXED.iter().find(|(fixed, _)| name == *fixed);
        match fixed {
            Some((_, texts)) => {
                shared_seen = true;
                let described = text.split(" [").next().unwrap_or_default();
                if !texts.contains(&described) {
                    faults.push(format!("{path:?}: {spec} is described as {text:?}"));
                }
            }
            None if shared_seen => {
                faults.push(format!("{path:?}: {spec} follows a shared option"));
            }
            None => {}
        }
        if spec == "-h, --help"
            && options[index + 1..]
                .iter()
                .any(|(spec, _)| spec != "-V, --version")
        {
            faults.push(format!("{path:?}: -h, --help is not last"));
        }
    }
}

/// The value an `Arguments:` entry names, without brackets or a trailing `...`.
fn text_spec(entry: &str) -> String {
    let spec = entry.split("  ").next().unwrap_or_default().trim();
    spec.trim_end_matches("...")
        .trim_matches(['<', '>', '[', ']'])
        .to_owned()
}

/// The values a usage names as operands: each `<X>` or `[X]` that isn't an option's value or `[OPTIONS]`.
fn usage_values(usage: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut previous = "";
    for word in usage.split_whitespace() {
        let bare = word
            .trim_end_matches("...")
            .trim_matches(['<', '>', '[', ']']);
        let bracketed = (word.starts_with('<') || word.starts_with('['))
            && !bare.is_empty()
            && !bare.starts_with('-')
            && !bare.contains(' ');
        let option_value = previous.starts_with('-') || previous.starts_with("[-");
        if bracketed
            && !option_value
            && bare != "OPTIONS"
            && bare != "COMMAND"
            && !values.contains(&bare.to_owned())
        {
            values.push(bare.to_owned());
        }
        previous = word;
    }
    values
}

fn help_of(path: &[String]) -> String {
    let args: Vec<&str> = path.iter().map(String::as_str).chain(["--help"]).collect();
    let ended = InProcess::new(&args).run();
    assert_eq!(ended.stderr, "", "{path:?}");
    ended.stdout
}

#[test]
fn destructive_commands_explain_exceptions_in_help() {
    let clean = help_of(&["env".into(), "clean".into()]);
    assert!(clean.contains("irreversible"), "{clean}");
    assert!(
        clean.contains("Pinned worktrees are always skipped"),
        "{clean}"
    );
    let destroy = help_of(&["env".into(), "destroy".into()]);
    for effect in [
        "irreversible",
        "destroys provisioned data and resources",
        "stops services",
        "removes worktrees",
        "--force can discard uncommitted work, including in nested workspaces",
        "One literal environment name never prompts",
        "winter-workspace context env/destroy",
    ] {
        assert!(destroy.contains(effect), "missing {effect}: {destroy}");
    }
    for text in [&destroy, &help_of(&["reset".into()])] {
        assert!(
            text.contains("text prompt on stdout before --json events")
                && text.contains("Use --yes to suppress the prompt"),
            "{text}"
        );
    }
    let prune = help_of(&["prune".into()]);
    assert!(
        prune.contains("event lines may precede the JSON document")
            && prune.contains("Print the result as JSON after any event lines"),
        "{prune}"
    );
}

/// The faults of one help text, and the names of the commands it lists.
fn inspect(path: &[String], help: &str, faults: &mut Vec<String>) -> Vec<String> {
    let mut children = Vec::new();
    let mut heading: Option<&str> = None;
    let mut options = Vec::new();
    let mut usage = String::new();
    let mut arguments: Vec<String> = Vec::new();
    for line in help.lines() {
        let width = line.chars().count();
        if width > LINE_WIDTH {
            faults.push(format!("{path:?}: {width} columns: {line}"));
        }
        if !line.starts_with(' ') {
            if let Some(rest) = line.strip_prefix("Usage:") {
                usage.push_str(rest);
                heading = Some("Usage:");
            } else {
                heading = line.ends_with(':').then_some(line);
            }
            continue;
        }
        let Some(heading) = heading else { continue };
        if heading.starts_with("Usage:") {
            usage.push_str(line);
            continue;
        }
        if OTHER_HEADINGS.contains(&heading) {
            continue;
        }
        if PARAMETER_HEADINGS.contains(&heading) {
            // An entry starts with its option or value; a deeper line without either continues one.
            let entry = line.trim_start();
            if !entry.starts_with(['-', '<', '[']) {
                continue;
            }
            let described = entry
                .split_once("  ")
                .is_some_and(|(_, text)| !text.trim().is_empty());
            if !described {
                faults.push(format!("{path:?}: no description: {line}"));
            }
            if let Some((_, text)) = entry.split_once("  ") {
                let text = text.trim();
                if text
                    .chars()
                    .next()
                    .is_some_and(|first| !first.is_uppercase())
                {
                    faults.push(format!("{path:?}: description without a capital: {line}"));
                }
                let described = text.split(" [").next().unwrap_or_default();
                if described.ends_with('.') {
                    faults.push(format!("{path:?}: description ends with a period: {line}"));
                }
                if heading == "Arguments:" {
                    arguments.push(text_spec(entry));
                }
            }
            if heading == "Options:"
                && let Some((spec, text)) = entry.split_once("  ")
            {
                options.push((spec.trim().to_owned(), text.trim().to_owned()));
            }
        } else {
            let Some(entry) = line.strip_prefix("  ") else {
                continue;
            };
            if entry.starts_with(' ') {
                continue;
            }
            if width > LISTING_WIDTH {
                faults.push(format!("{path:?}: listing of {width} columns: {line}"));
            }
            if let Some(name) = entry.split_whitespace().next() {
                children.push(name.to_owned());
            }
        }
    }
    check_fixed(path, &options, faults);
    if children.is_empty() {
        for value in usage_values(&usage) {
            if !arguments.contains(&value) {
                faults.push(format!(
                    "{path:?}: {value} is in the usage but not under Arguments:"
                ));
            }
        }
    }
    children
}

#[test]
fn every_help_fits_its_widths_and_describes_each_argument_and_option() {
    let mut faults = Vec::new();
    let mut pending: Vec<Vec<String>> = vec![Vec::new()];
    let mut walked = 0;
    while let Some(path) = pending.pop() {
        let help = help_of(&path);
        walked += 1;
        for child in inspect(&path, &help, &mut faults) {
            if path.is_empty() && child == "help" {
                continue;
            }
            let mut below = path.clone();
            below.push(child);
            pending.push(below);
        }
    }
    assert!(walked > 30, "walked only {walked} helps");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The ids `context topics` lists.
fn topic_ids() -> Vec<String> {
    let ended = InProcess::new(&["context", "topics"]).run();
    ended
        .stdout
        .lines()
        .filter_map(|line| line.split_once(" context ").map(|(_, rest)| rest))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(|id| id.trim_matches(['`', ':']).to_owned())
        .collect()
}

/// A command that also holds commands, such as `provision`, may point at its guide too; a pointer always names
/// the node's own topic.
#[test]
fn every_command_a_guide_covers_ends_by_pointing_at_it() {
    let topics = topic_ids();
    let mut faults = Vec::new();
    let mut pending: Vec<Vec<String>> = vec![Vec::new()];
    let mut pointed = 0;
    while let Some(path) = pending.pop() {
        let help = help_of(&path);
        let children = inspect(&path, &help, &mut Vec::new());
        let topic = path.join("/");
        let pointer = format!("For guidance, run 'winter-workspace context {topic}'.");
        let last = help.trim_end().lines().last().unwrap_or_default();
        if children.is_empty() && !path.is_empty() && topics.contains(&topic) {
            pointed += 1;
            if last != pointer {
                faults.push(format!("{path:?}: ends with {last:?}"));
            }
        } else if last.starts_with("For guidance, run ") && last != pointer {
            faults.push(format!("{path:?}: points at a guide: {last:?}"));
        }
        for child in children {
            if path.is_empty() && child == "help" {
                continue;
            }
            let mut below = path.clone();
            below.push(child);
            pending.push(below);
        }
    }
    assert!(
        pointed > 20,
        "only {pointed} helps point at a guide: {topics:?}"
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn target_options_follow_the_options() {
    let help = help_of(&["push".to_owned()]);
    let options = help.find("\nOptions:\n").expect("an Options: part");
    let targets = help
        .find("\nTarget options:\n")
        .expect("a Target options: part");
    assert!(options < targets, "{help}");
    let target_part = &help[targets..];
    for option in ["--standalone", "--all", "--include-pinned", "--only-pinned"] {
        assert!(
            target_part.contains(option),
            "{option} not under Target options:\n{help}"
        );
    }
    assert!(!target_part.contains("--help"), "{help}");
}
