//! The layout every command's help shares: line widths and a description for each argument and option.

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

fn help_of(path: &[String]) -> String {
    let args: Vec<&str> = path.iter().map(String::as_str).chain(["--help"]).collect();
    let ended = InProcess::new(&args).run();
    assert_eq!(ended.stderr, "", "{path:?}");
    ended.stdout
}

/// The faults of one help text, and the names of the commands it lists.
fn inspect(path: &[String], help: &str, faults: &mut Vec<String>) -> Vec<String> {
    let mut children = Vec::new();
    let mut heading: Option<&str> = None;
    let mut options = Vec::new();
    for line in help.lines() {
        let width = line.chars().count();
        if width > LINE_WIDTH {
            faults.push(format!("{path:?}: {width} columns: {line}"));
        }
        if !line.starts_with(' ') {
            heading = line.ends_with(':').then_some(line);
            continue;
        }
        let Some(heading) = heading else { continue };
        if heading.starts_with("Usage:") || OTHER_HEADINGS.contains(&heading) {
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
