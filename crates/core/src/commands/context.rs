//! `context`: one topic of the guidance compiled into the binary. It reads no workspace, no file, and no
//! environment, so it runs the same in any directory.

use clap::{Arg, ArgAction, ArgMatches};

use crate::arguments;
use crate::context::{Context, Invoked};
use crate::naming;
use crate::output;
use crate::registry::Registration;
use crate::termination::{CommandError, Termination};
use crate::topics::{self, Topic};

pub(crate) const REGISTRATION: Registration = Registration::Command {
    validate: Some(|matches, invoked| {
        params(matches)?
            .resolve(naming::EXECUTABLE, invoked)
            .map(drop)
    }),
    args,
    run,
    hidden: false,
};

const TOPIC: &str = "TOPIC";

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
struct Params {
    topic: Option<String>,
    json: bool,
}

fn args(command: clap::Command) -> clap::Command {
    let path = arguments::invocation(&command);
    command
        .after_help(format!("Examples:\n  {path} env/create"))
        .about("Read built-in guides by topic")
        .arg(
            Arg::new(TOPIC)
                .value_name(TOPIC)
                .help("Topic ID as listed by 'context topics'"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Print the result as one JSON document"),
        )
}

fn params(matches: &ArgMatches) -> Result<Params, Termination> {
    Ok(Params {
        topic: arguments::optional::<String>(matches, TOPIC)?.cloned(),
        json: matches.get_flag("json"),
    })
}

fn run(matches: &ArgMatches, cx: &mut Context<'_>) -> Termination {
    let params = match params(matches) {
        Ok(params) => params,
        Err(termination) => return termination,
    };
    let topic = match params.resolve(cx.identity.invoked, cx.invoked) {
        Ok(topic) => topic,
        Err(end) => return end,
    };
    if params.json {
        output::document(cx.out, &document(topic, cx.identity.invoked))
    } else {
        output::text(cx.out, &text(topic, cx.identity.invoked))
    }
}

impl Params {
    fn resolve(
        &self,
        program: &'static str,
        invoked: &Invoked,
    ) -> Result<&'static Topic, Termination> {
        match &self.topic {
            None => Ok(topics::root()),
            Some(id) => topics::find(id).ok_or_else(|| {
                let error = topics::ContextError::UnknownTopic {
                    id: id.clone(),
                    program,
                    usage: invoked.usage.clone(),
                };
                Termination::Command(Box::new(CommandError::Context(error)))
            }),
        }
    }
}

/// Print the index as plain rows and each guide as Markdown.
fn text(topic: &Topic, program: &str) -> String {
    if topic.id.0 == "topics" {
        return topics::TOPICS
            .iter()
            .filter(|guide| guide.id != topic.id)
            .map(|guide| {
                let title = naming::render(guide.title, program);
                format!("{program} context {}  {title}\n", guide.id.0)
            })
            .collect();
    }
    let mut printed = format!(
        "# {}\n\n{}",
        naming::render(topic.title, program),
        naming::render(topic.text, program)
    );
    if !printed.ends_with('\n') {
        printed.push('\n');
    }
    printed
}

fn document(topic: &Topic, program: &str) -> serde_json::Value {
    serde_json::json!({
        "id": topic.id.0,
        "title": naming::render(topic.title, program),
        "text": naming::render(topic.text, program),
        "next": topic.next.iter().map(|id| id.0).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<ArgMatches, clap::Error> {
        args(clap::Command::new("context").no_binary_name(true)).try_get_matches_from(arguments)
    }

    #[test]
    fn the_arguments_pass_the_parser_s_own_checks() {
        args(clap::Command::new("context")).debug_assert();
    }

    #[test]
    fn the_topic_and_the_flag_are_optional() {
        let bare = params(&parsed(&[]).unwrap()).unwrap();
        let both = params(&parsed(&["env/create", "--json"]).unwrap()).unwrap();

        assert_eq!(
            bare,
            Params {
                topic: None,
                json: false
            }
        );
        assert_eq!(
            both,
            Params {
                topic: Some("env/create".to_owned()),
                json: true
            }
        );
        assert!(parsed(&["a", "b"]).is_err());
    }

    fn topic_with(text: &'static str) -> Topic {
        Topic {
            id: topics::TopicId("x"),
            title: "Title",
            text,
            next: &[],
        }
    }

    #[test]
    fn a_text_without_a_final_line_break_gains_one_and_one_with_it_gains_none() {
        assert_eq!(text(&topic_with("body"), "w"), "# Title\n\nbody\n");
        assert_eq!(text(&topic_with("body\n"), "w"), "# Title\n\nbody\n");
    }

    #[test]
    fn the_text_and_the_document_name_the_program_as_given() {
        let topic = topic_with("Run `%program% setup`.\n");

        assert_eq!(
            text(&topic, "winter workspace"),
            "# Title\n\nRun `winter workspace setup`.\n"
        );
        assert_eq!(
            document(&topic, "w w")["text"],
            serde_json::json!("Run `w w setup`.\n")
        );
    }
}
