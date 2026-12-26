//! Slash commands: built in, run by the client before anything
//! is sent. Same rules as the web's `lib/commands.ts`, checked by both on
//! `design/commands/cases.json`.

/// One command, with the translation keys of its description and argument.
pub struct Command {
    pub name: &'static str,
    pub desc: &'static str,
    pub arg: &'static str,
    /// Without its text the command does nothing.
    pub required: bool,
}

/// In the order the list shows them (the web's order).
pub const COMMANDS: [Command; 7] = [
    Command { name: "giphy", desc: "chat.cmd.giphy", arg: "chat.cmd.arg.search", required: false },
    Command { name: "poll", desc: "chat.cmd.poll", arg: "chat.cmd.arg.question", required: false },
    Command { name: "spoiler", desc: "chat.cmd.spoiler", arg: "chat.cmd.arg.text", required: true },
    Command { name: "me", desc: "chat.cmd.me", arg: "chat.cmd.arg.text", required: true },
    Command { name: "shrug", desc: "chat.cmd.shrug", arg: "chat.cmd.arg.text", required: false },
    Command { name: "tableflip", desc: "chat.cmd.tableflip", arg: "chat.cmd.arg.text", required: false },
    Command { name: "unflip", desc: "chat.cmd.unflip", arg: "chat.cmd.arg.text", required: false },
];

/// What the composer's text does when sent.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Send(String),
    /// Open the GIF picker with this search.
    Gif(String),
    /// Open the poll form with this question.
    Poll(String),
    /// A command still missing its text: nothing happens.
    Incomplete,
}

/// `None` when the text isn't a command (it is sent as typed).
pub fn run(text: &str) -> Option<Outcome> {
    let rest = text.trim().strip_prefix('/')?;
    let name_len = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    let (name, after) = rest.split_at(name_len);
    // The name ends the text or is followed by whitespace (`/usr/bin` isn't a command).
    if name.is_empty() || after.chars().next().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let cmd = COMMANDS.iter().find(|c| c.name.eq_ignore_ascii_case(name))?;
    let arg = after.trim();
    if cmd.required && arg.is_empty() {
        return Some(Outcome::Incomplete);
    }
    let face = |f: &str| if arg.is_empty() { f.to_string() } else { format!("{arg} {f}") };
    Some(match cmd.name {
        "giphy" => Outcome::Gif(arg.to_string()),
        "poll" => Outcome::Poll(arg.to_string()),
        "spoiler" => Outcome::Send(format!("||{arg}||")),
        "me" => Outcome::Send(format!("_{arg}_")),
        "shrug" => Outcome::Send(face("¯\\_(ツ)_/¯")),
        "tableflip" => Outcome::Send(face("(╯°□°)╯︵ ┻━┻")),
        _ => Outcome::Send(face("┬─┬ノ( º _ ºノ)")),
    })
}

/// The commands the list offers while the text before the cursor is `/`
/// and part of a name, at the very start of the box (else `None`).
pub fn suggestions(before_cursor: &str) -> Option<Vec<&'static Command>> {
    let q = before_cursor.strip_prefix('/')?;
    if !q.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let q = q.to_ascii_lowercase();
    Some(COMMANDS.iter().filter(|c| c.name.starts_with(&q)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases the web runs too (design/commands/cases.json).
    #[test]
    fn shared_cases() {
        let cases: serde_json::Value = serde_json::from_str(include_str!("../../../../../design/commands/cases.json")).expect("cases.json");
        for c in cases["commands"].as_array().expect("commands") {
            let got = match run(c["input"].as_str().unwrap()) {
                None => serde_json::Value::Null,
                Some(Outcome::Incomplete) => serde_json::json!("incomplete"),
                Some(Outcome::Send(s)) => serde_json::json!({ "send": s }),
                Some(Outcome::Gif(s)) => serde_json::json!({ "gif": s }),
                Some(Outcome::Poll(s)) => serde_json::json!({ "poll": s }),
            };
            assert_eq!(got, c["result"], "{}", c["name"]);
        }
    }

    #[test]
    fn suggestions_filter_by_the_start_of_the_name() {
        assert_eq!(suggestions("/").map(|l| l.len()), Some(7));
        assert_eq!(suggestions("/sp").map(|l| l.iter().map(|c| c.name).collect::<Vec<_>>()), Some(vec!["spoiler"]));
        assert_eq!(suggestions("/T").map(|l| l.iter().map(|c| c.name).collect::<Vec<_>>()), Some(vec!["tableflip"]));
        assert!(suggestions("/shrug ").is_none());
        assert!(suggestions("oi /").is_none());
        assert!(suggestions("").is_none());
    }
}
