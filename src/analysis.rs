use crate::transcript::Transcript;
use anyhow::{Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Kind {
    Decision,
    Action,
    Question,
    Date,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Decision, Self::Action, Self::Question, Self::Date];

    pub fn label(self) -> &'static str {
        match self {
            Self::Decision => "Decision",
            Self::Action => "Action",
            Self::Question => "Open question",
            Self::Date => "Date mention",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum State {
    Pending,
    Included,
    Dismissed,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Included => "Included",
            Self::Dismissed => "Dismissed",
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Item {
    pub turn: usize,
    pub quote: String,
    pub why: String,
    pub kind: Kind,
    pub text: String,
    pub owner: String,
    pub date: String,
    pub state: State,
}

impl Item {
    fn proposal(turn: usize, quote: &str, kind: Kind, owner: &str, mut why: String) -> Self {
        let date = DATES
            .find_iter(quote)
            .map(|m| m.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        if !date.is_empty() {
            why.push_str(" Date wording copied literally; verify what it refers to.");
        }
        Self {
            turn,
            quote: quote.into(),
            why,
            kind,
            text: quote.into(),
            owner: owner.into(),
            date,
            state: State::Pending,
        }
    }

    pub fn manual(transcript: &Transcript, turn: usize, kind: Kind) -> Self {
        Self::proposal(
            turn,
            &transcript.turns[turn].text,
            kind,
            "",
            "Added manually from this turn.".into(),
        )
    }

    pub fn edited(&mut self) {
        self.state = State::Pending;
    }

    pub fn include(&mut self) -> Result<()> {
        ensure!(
            !self.text.trim().is_empty(),
            "Enter the wording to include."
        );
        self.state = State::Included;
        Ok(())
    }
}

fn pattern(s: &str) -> Regex {
    Regex::new(s).unwrap()
}

static DATES: LazyLock<Regex> = LazyLock::new(|| {
    let month = r"(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|aug(?:ust)?|sep(?:t(?:ember)?)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?";
    let weekday = r"(?:mon(?:day)?|tue(?:s(?:day)?)?|wed(?:nesday)?|thu(?:rs(?:day)?)?|fri(?:day)?|sat(?:urday)?|sun(?:day)?)";
    let day = r"\d{1,2}(?:st|nd|rd|th)?";
    let year = r"(?:,?\s+\d{4})?";
    pattern(&format!(
        r"(?ix)\b(?:
          \d{{4}}[-/.]\d{{1,2}}[-/.]\d{{1,2}}
        | \d{{1,2}}[-/]\d{{1,2}}(?:[-/]\d{{2,4}})?
        | {month}\s+(?:\d{{4}}|{day}{year})
        | {day}\s+(?:of\s+)?{month}{year}
        | (?:this\s+|next\s+)?{weekday}
        | (?:this|next)\s+(?:morning|afternoon|evening|week|weekend|month|quarter|year)
        | (?:the\s+)?end\s+of\s+(?:the\s+|this\s+|next\s+)?(?:day|week|month|quarter|year)
        | (?:within|in)\s+(?:\d+|one|two|three|four|five|six|seven|ten)\s+(?:business\s+)?(?:days?|weeks?|months?|hours?)
        | today|tonight|tomorrow(?:\s+(?:morning|afternoon|evening))?|eod|eow|cob|noon|midnight
        | q[1-4](?:\s+\d{{4}})?
        | \d{{1,2}}(?::[0-5]\d)?\s*(?:am|pm)
        | (?:[01]?\d|2[0-3]):[0-5]\d
    )\b"
    ))
});
static DECISION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?ix) ^(?:decision(?:\s+made)?|decided|approved|agreed|resolved)\s*[:–-]
    | \b(?:we|i|the\s+(?:team|group|board)|everyone|committee)\s+(?:have\s+|has\s+|all\s+)?(?:decided|agreed|approved|chose|selected|confirmed|settled\s+on|signed\s+off\s+on|voted\s+(?:for|to))\b
    | \b(?:we['’]ve\s+(?:decided|agreed|chosen|approved)|we['’]re\s+going\s+with|(?:the\s+)?decision\s+(?:is|was)|(?:was|is)\s+(?:approved|adopted|decided))\b",
    )
});
static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?ix) \? | ^(?:question|q|unresolved|open\s+(?:item|issue|question))\s*[:–-]
    | \b(?:still\s+open|remains?\s+(?:open|unresolved)|unanswered|undecided|to\s+be\s+determined|tbd|unresolved|open\s+question)\b
    | \b(?:haven['’]t|have\s+not|not\s+yet)\s+(?:yet\s+)?decided\b
    | \b(?:still\s+need\s+to|need\s+to)\s+(?:decide|find\s+out|determine|resolve)\b",
    )
});
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^(?:action(?:\s+item)?|next\s+step|to[ -]?do|task|follow[ -]?up|commitment)\s*[:–-]\s*",
    )
});
static SELF_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(?:i['’]ll|i\s+(?:will|shall|commit\s+to|promise\s+to|agreed\s+to|am\s+going\s+to|am\s+responsible\s+for)|i['’]m\s+going\s+to)\b",
    )
});
static TEAM_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(?:we['’]ll|we\s+(?:will|shall|are\s+going\s+to|commit\s+to)|we['’]re\s+going\s+to|the\s+team\s+(?:will|shall|is\s+going\s+to))\b",
    )
});
static NEGATED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)^\s*(?:not|never|no\s+longer|probably|maybe|possibly|perhaps|only\s+if|try\s+to)\b",
    )
});
const NAME: &str = r"(?:@[\p{L}\d_.-]+|\p{Lu}[\p{L}\p{M}’'_-]*(?:\s+\p{Lu}[\p{L}\p{M}’'_-]*){0,2})";
static NAMED_COMMIT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?:^|\s)({NAME})(?i:\s+(?:will|shall|has\s+agreed\s+to|agreed\s+to|committed\s+to|is\s+going\s+to|is\s+responsible\s+for|owns)|['’]ll)\b"
    ))
});
static SHORTHAND: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^({NAME})\s+(?i:to)\s+\p{{L}}")));
static TASK_VERB: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\bto\s+(?:send|prepare|contact|share|confirm|present|finish|provide|draft|complete|check|test|follow|review|update|call|submit|organize|create|coordinate|investigate|book|schedule|circulate|file|report|deliver|publish|sign|arrange|approve|write|run|fix|set|research|collect)\b",
    )
});
static OWNER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i:\b(?:(?:owner|assignee)\b\s*(?:[:=–-]|is\b)|assigned\s+to\b[:=–-]?))\s*({NAME}|[\p{{Ll}}][\p{{L}}_-]+)"
    ))
});
static LABEL_NAME: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r"^({NAME})\s*(?::|–|—|\s-)\s*")));
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"^({NAME}),\s*(?i:can|will|could|would|do|did|are|have)\s+you\b"
    ))
});
static ANSWER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)^(?:answer|a|resolved)\s*[:–-]"));
static SECOND_CLAUSE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i:\s+(?:and|but)\s+)({NAME}|(?i:i|we))(?i:\s+(?:will|shall|agreed\s+to)|['’]ll)\b"
    ))
});

fn usable_name(name: &str) -> bool {
    !matches!(
        name.to_lowercase().as_str(),
        "i" | "we"
            | "he"
            | "she"
            | "you"
            | "they"
            | "it"
            | "team"
            | "everyone"
            | "the team"
            | "the"
            | "a"
            | "an"
            | "this"
            | "that"
            | "who"
            | "what"
            | "when"
            | "how"
            | "to"
            | "is"
            | "tbd"
            | "none"
            | "unknown"
            | "not"
            | "unassigned"
            | "owner"
            | "the owner"
            | "milestone"
            | "deadline"
            | "thanks"
            | "welcome"
            | "time"
            | "need"
            | "will"
            | "somebody"
            | "someone"
            | "us"
            | "me"
    )
}

fn person<'a>(regex: &Regex, s: &'a str) -> Option<&'a str> {
    let name = regex.captures(s)?.get(1)?.as_str();
    usable_name(name).then_some(name)
}

fn action<'a>(s: &'a str, speaker: &'a str) -> Option<(&'a str, String)> {
    let label = LABEL.find(s);
    let body = &s[label.map_or(0, |m| m.end())..];
    if let Some(name) = person(&OWNER, body) {
        return Some((name, format!("Explicit owner or assignment: “{name}”.")));
    }
    if let Some(m) = SELF_COMMIT.find(body) {
        if NEGATED.is_match(&body[m.end()..]) {
            return None;
        }
        let reason = if speaker.is_empty() {
            "no speaker label; owner left blank"
        } else {
            "speaker label suggests the owner"
        };
        return Some((
            speaker,
            format!("First-person cue “{}”; {reason}.", m.as_str()),
        ));
    }
    if let Some(m) = TEAM_COMMIT.find(body) {
        if NEGATED.is_match(&body[m.end()..]) {
            return None;
        }
        return Some((
            "",
            format!("Group cue “{}”; no individual assigned.", m.as_str()),
        ));
    }
    if let Some(c) = NAMED_COMMIT.captures(body) {
        let m = c.get(0).unwrap();
        let name = c.get(1).unwrap().as_str();
        if NEGATED.is_match(&body[m.end()..]) {
            return None;
        }
        if usable_name(name) {
            return Some((
                name,
                format!(
                    "Named commitment “{}”; verify the proposed owner.",
                    m.as_str().trim()
                ),
            ));
        }
    }
    if (label.is_some() || TASK_VERB.is_match(body))
        && let Some(name) = person(&SHORTHAND, body)
    {
        return Some((
            name,
            format!("Task shorthand “{name} to …”; verify the assignment."),
        ));
    }
    label.map(|m| {
        let name = person(&LABEL_NAME, body).unwrap_or_default();
        (
            name,
            format!("Task label “{}”; check the assignee.", m.as_str().trim()),
        )
    })
}

fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, c) in text.match_indices(['.', '!', '?', ';']) {
        let end = i + c.len();
        let rest = &text[end..];
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            continue;
        }
        if c == "." {
            let last = text[start..i]
                .split_whitespace()
                .next_back()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                last.as_str(),
                "mr" | "ms"
                    | "mrs"
                    | "dr"
                    | "e.g"
                    | "i.e"
                    | "jan"
                    | "feb"
                    | "mar"
                    | "apr"
                    | "jun"
                    | "jul"
                    | "aug"
                    | "sep"
                    | "sept"
                    | "oct"
                    | "nov"
                    | "dec"
            ) {
                continue;
            }
        }
        if c == ";"
            && ["owner", "due", "assigned", "date"].iter().any(|k| {
                rest.trim_start()
                    .get(..k.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(k))
            })
        {
            continue;
        }
        parts.push(text[start..end].trim());
        start = end;
    }
    if !text[start..].trim().is_empty() {
        parts.push(text[start..].trim());
    }
    parts
}

fn analyze_sentence(items: &mut Vec<Item>, transcript: &Transcript, i: usize, s: &str) {
    let speaker = &transcript.turns[i].speaker;
    if let Some(cue) = QUESTION.find(s) {
        let who = person(&OWNER, s)
            .or_else(|| person(&ASKED, s))
            .unwrap_or_default();
        let mut why = format!(
            "Question or unresolved cue “{}”. Check later dialogue for an answer.",
            cue.as_str()
        );
        if let Some(next) = transcript
            .turns
            .get(i + 1)
            .filter(|next| ANSWER.is_match(&next.text))
        {
            why.push_str(&format!(" Possible answer: {}.", next.link()));
        }
        if !who.is_empty() {
            why.push_str(" Named addressee, not a commitment.");
        }
        items.push(Item::proposal(i, s, Kind::Question, who, why));
        return;
    }
    let before = items.len();
    if let Some(m) = DECISION.find(s) {
        items.push(Item::proposal(
            i,
            s,
            Kind::Decision,
            "",
            format!("Decision cue “{}”. Verify the wording.", m.as_str()),
        ));
    }
    if let Some((name, why)) = action(s, speaker) {
        items.push(Item::proposal(i, s, Kind::Action, name, why));
    }
    if items.len() == before && DATES.is_match(s) {
        items.push(Item::proposal(
            i,
            s,
            Kind::Date,
            "",
            "Date or time mentioned without a clear commitment. No deadline inferred.".into(),
        ));
    }
}

pub fn analyze(transcript: &Transcript, progress: impl Fn(usize) -> bool) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    for (i, turn) in transcript.turns.iter().enumerate() {
        if i % 250 == 0 {
            ensure!(progress(i), "Analysis cancelled.");
        }
        for sentence in sentences(&turn.text) {
            let mut start = 0;
            for next in SECOND_CLAUSE.captures_iter(sentence) {
                let before = sentence[start..next.get(0).unwrap().start()].trim();
                if action(before, &turn.speaker).is_some() {
                    analyze_sentence(&mut items, transcript, i, before);
                    start = next.get(1).unwrap().start();
                }
            }
            analyze_sentence(&mut items, transcript, i, sentence[start..].trim());
            ensure!(
                items.len() <= 50_000,
                "Too many candidate items. Split the meeting into smaller transcripts."
            );
        }
    }
    Ok(items)
}
