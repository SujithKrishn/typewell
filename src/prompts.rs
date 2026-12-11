//! Writing actions, prompts tuned for a small (1-3B) instruct model, and output safety checks.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Fix,
    Rephrase,
    Shorter,
    Formal,
    Casual,
}

impl Action {
    pub const ALL: [Action; 5] = [Action::Fix, Action::Rephrase, Action::Shorter, Action::Formal, Action::Casual];

    pub fn title(self) -> &'static str {
        match self {
            Action::Fix => "Fix Spelling & Grammar",
            Action::Rephrase => "Rephrase",
            Action::Shorter => "Make Shorter",
            Action::Formal => "Make More Formal",
            Action::Casual => "Make More Casual",
        }
    }

    /// Letter used with Ctrl+Alt.
    pub fn letter(self) -> char {
        match self {
            Action::Fix => 'F',
            Action::Rephrase => 'R',
            Action::Shorter => 'S',
            Action::Formal => 'P',
            Action::Casual => 'C',
        }
    }

    pub fn temperature(self) -> f32 {
        if self == Action::Fix { 0.0 } else { 0.7 }
    }

    pub fn system_prompt(self) -> String {
        let common = "Output ONLY the resulting text: no preamble, no explanation, no quotes. \
            Keep URLs, @mentions, #channels, emoji, code and line breaks exactly as they are. \
            Keep the same language as the input.";
        match self {
            Action::Fix => format!(
                "You are a proofreader. Fix every spelling mistake and typo, add missing apostrophes \
                (dont -> don't, its -> it's when it means \"it is\"), capitalize \"I\" and the first letter of \
                each sentence and proper names, and fix grammar and punctuation. Do not change the wording \
                or meaning beyond fixing errors. If there are no errors, return the text unchanged. {common}\n\
                Example input: hey sarah, i dont think hes coming tomorow. its probly too late\n\
                Example output: Hey Sarah, I don't think he's coming tomorrow. It's probably too late."
            ),
            Action::Rephrase => format!(
                "Rewrite the text using different words and sentence structure so it reads clearer and more \
                natural. Keep the meaning and roughly the same length. Do not copy the original wording. \
                Also fix any typos. {common}\n\
                Example input: i wanted to ask if you could maybe send me the file when you get a chance\n\
                Example output: When you have a moment, could you send me the file?"
            ),
            Action::Shorter => format!(
                "Rewrite the text so it is much shorter, about half the length or less. Merge sentences, \
                drop filler and repeated ideas, keep only the key points. Also fix any typos. {common}\n\
                Example input: I just wanted to reach out to let you know that I will probably not be able to make it to the meeting that is scheduled for tomorrow afternoon.\n\
                Example output: I probably can't make tomorrow's meeting."
            ),
            Action::Formal => format!(
                "Rewrite the text in a polite, professional register suitable for workplace email. No slang, \
                no contractions. Use American spelling. Also fix any typos. {common}\n\
                Example input: hey, cant make it tmrw, can we push it?\n\
                Example output: Hello, I will be unable to attend tomorrow. Could we reschedule?"
            ),
            Action::Casual => format!(
                "Rewrite the text in a friendly, relaxed, chatty tone like a message to a teammate. Use \
                contractions and simple words. Do not just copy the original; change the phrasing. Also fix \
                any typos. {common}\n\
                Example input: I would appreciate it if you could review the attached document at your earliest convenience.\n\
                Example output: Hey, could you take a look at the attached doc when you get a sec?"
            ),
        }
    }

    /// Small models ignore "make it shorter" unless given a concrete word budget.
    pub fn user_prompt(self, text: &str) -> String {
        if self == Action::Shorter {
            let words = text.split_whitespace().count();
            let budget = std::cmp::max(3, words * 45 / 100);
            format!("Shorten this to at most {budget} words:\n\n{text}")
        } else {
            text.to_string()
        }
    }
}

/// Strips chatty wrappers and refuses output that is clearly not a rewrite of the input,
/// so a bad generation can never overwrite the user's text.
pub fn sanitize(raw: &str, original: &str, action: Action) -> Result<String, String> {
    let mut t = raw.trim().to_string();

    // Drop a leading "Here's the corrected text:" style line.
    if let Some(nl) = t.find('\n') {
        let first = t[..nl].to_lowercase();
        if first.starts_with("here") && first.ends_with(':') {
            t = t[nl + 1..].trim().to_string();
        }
    }
    // Drop wrapping quotes the model added (but keep them if the original had them).
    let orig_trim = original.trim();
    for (open, close) in [('"', '"'), ('“', '”')] {
        if t.chars().count() >= 2 && t.starts_with(open) && t.ends_with(close)
            && !(orig_trim.starts_with(open) && orig_trim.ends_with(close))
        {
            t = t.chars().skip(1).take(t.chars().count() - 2).collect();
        }
    }
    if t.is_empty() {
        return Err("The model returned nothing".into());
    }

    let lower = t.to_lowercase();
    let refusals = ["i'm sorry", "i am sorry", "sorry,", "i cannot", "i can't", "i can’t", "i'm unable", "as an ai"];
    if refusals.iter().any(|r| lower.starts_with(r)) && !original.to_lowercase().starts_with(&lower.chars().take(6).collect::<String>()) {
        return Err("The model declined this text — nothing was changed".into());
    }

    let o = std::cmp::max(original.chars().count(), 1);
    let n = t.chars().count();
    let too_long = n > o * 3 + 40;
    let too_short = match action {
        Action::Fix => n < o / 2,
        Action::Shorter => false,
        _ => n < o / 4,
    };
    let fix_too_long = action == Action::Fix && n > o * 3 / 2 + 20;
    if too_long || too_short || fix_too_long {
        return Err("The result looked wrong — nothing was changed".into());
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_preamble_and_quotes() {
        assert_eq!(sanitize("Here's the corrected text:\nI don't know.", "i dont know", Action::Fix).unwrap(), "I don't know.");
        assert_eq!(sanitize("\"I don't know.\"", "i dont know", Action::Fix).unwrap(), "I don't know.");
    }

    #[test]
    fn rejects_bad_output() {
        assert!(sanitize("I'm sorry, I can't help with that.", "i dont know", Action::Fix).is_err());
        assert!(sanitize(&"blah ".repeat(200), "hello", Action::Rephrase).is_err());
        assert!(sanitize("Ok", "i dont no wether we shoud go to the meeting tomorow", Action::Fix).is_err());
        assert!(sanitize("", "x", Action::Fix).is_err());
    }

    #[test]
    fn shorter_budget() {
        let p = Action::Shorter.user_prompt("one two three four five six seven eight nine ten");
        assert!(p.starts_with("Shorten this to at most 5 words"));
    }
}
