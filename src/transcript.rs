use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, sync::LazyLock};

pub const FORMATS: &[&str] = &["txt", "text", "md", "vtt", "srt", "transcript", "minutes"];
pub const MAX_TEXT: usize = 8 * 1024 * 1024;
const CLOCK: &str = r"(?:\d{1,3}:)?[0-5]?\d:[0-5]\d(?:[.,]\d{1,3})?";
static TIMING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^\s*({CLOCK})\s*-->\s*({CLOCK})(?:\s+.*)?$")).unwrap());
static LEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\s*[\[(]?({CLOCK})[\])]?(?:\s*[-–—:]\s*|\s+|$)")).unwrap()
});
static AFTER_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^([^:\[\]()<>]{{1,80}}?)\s+[\[(]?({CLOCK})[\])]?(?:\s*[-–—:]\s*|\s+|$)(.*)$"
    ))
    .unwrap()
});
static VOICE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<v(?:\.[^\s>]*)?\s+([^>]+)>").unwrap());
static CAPTION_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)</?(?:b|i|u|ruby|rt|c|lang|v|font)(?:[\s.][^>]*)?>|<{CLOCK}>"
    ))
    .unwrap()
});

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Debug)]
pub enum Format {
    Plain,
    Captions,
}

pub struct Turn {
    pub speaker: String,
    pub time: String,
    pub text: String,
    first: usize,
    last: usize,
}

impl Turn {
    pub fn link(&self) -> String {
        let mut label = if self.first == self.last {
            format!("L{}", self.first)
        } else {
            format!("L{}–{}", self.first, self.last)
        };
        for field in [&self.time, &self.speaker] {
            if !field.is_empty() {
                label.push_str(" · ");
                label.push_str(field);
            }
        }
        label
    }
}

pub struct Transcript {
    pub origin: String,
    pub raw: String,
    pub format: Format,
    pub turns: Vec<Turn>,
    pub speakers: Vec<String>,
    pub skipped: Vec<usize>,
    offsets: Vec<usize>,
}

pub fn decode(bytes: &[u8]) -> Result<String> {
    let text = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        ensure!(
            bytes.len().is_multiple_of(2),
            "Incomplete UTF-16 transcript."
        );
        let words = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|word| {
                if bytes[0] == 0xff {
                    u16::from_le_bytes(*word)
                } else {
                    u16::from_be_bytes(*word)
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&words).context("Invalid UTF-16 text.")?
    } else {
        std::str::from_utf8(bytes)
            .context("Save the transcript as UTF-8 or BOM-marked UTF-16.")?
            .to_owned()
    };
    Ok(text)
}

impl Transcript {
    pub fn parse(origin: String, raw: String, ext: &str) -> Result<Self> {
        let format = if matches!(ext, "srt" | "vtt")
            || raw
                .trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with("WEBVTT")
            || raw.lines().take(12).any(|l| TIMING.is_match(l))
        {
            Format::Captions
        } else {
            Format::Plain
        };
        Self::with_format(origin, raw, format)
    }

    pub fn with_format(origin: String, raw: String, format: Format) -> Result<Self> {
        ensure!(
            raw.len() <= MAX_TEXT,
            "Transcript exceeds 8 MiB. Split it into smaller meetings."
        );
        ensure!(
            !raw.chars().any(|c| c.is_control() && !c.is_whitespace()),
            "File contains binary data. Import a text transcript."
        );
        let raw = raw
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let mut offsets = vec![0];
        for (i, _) in raw.match_indices('\n') {
            ensure!(
                offsets.len() < 250_000,
                "Split transcripts over 250,000 lines."
            );
            offsets.push(i + 1);
        }
        let lines = raw.split('\n').collect::<Vec<_>>();
        let mut skipped = Vec::new();
        let turns = match format {
            Format::Plain => plain(&lines),
            Format::Captions => captions(&lines, &mut skipped),
        };
        ensure!(
            !turns.is_empty(),
            "No dialogue found. Check the text or caption timestamps and try again."
        );
        ensure!(turns.len() <= 100_000, "Split meetings over 100,000 turns.");
        ensure!(
            turns.iter().all(|t| t.text.len() <= 65_536),
            "A turn exceeds 64 KiB. Split it across shorter lines."
        );
        let speakers = turns
            .iter()
            .map(|t| t.speaker.as_str())
            .filter(|name| !name.is_empty())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect();
        Ok(Self {
            origin,
            raw,
            format,
            turns,
            speakers,
            skipped,
            offsets,
        })
    }

    pub fn original(&self, index: usize) -> &str {
        let turn = &self.turns[index];
        let end = self
            .offsets
            .get(turn.last)
            .copied()
            .unwrap_or(self.raw.len());
        self.raw[self.offsets[turn.first - 1]..end].trim_end_matches('\n')
    }
}

fn is_speaker(name: &str) -> bool {
    let name = name.trim();
    let words = name.split_whitespace().collect::<Vec<_>>();
    if name.len() > 100
        || !(1..=5).contains(&words.len())
        || !name.chars().any(char::is_alphabetic)
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " -.'’_@(),".contains(c))
    {
        return false;
    }
    let key = name.to_lowercase();
    if matches!(
        key.as_str(),
        "action"
            | "action item"
            | "action items"
            | "decision"
            | "decided"
            | "decision made"
            | "decisions"
            | "open question"
            | "question"
            | "questions"
            | "answer"
            | "q"
            | "a"
            | "resolved"
            | "todo"
            | "to do"
            | "owner"
            | "due"
            | "deadline"
            | "milestone"
            | "today"
            | "tomorrow"
            | "time"
            | "date"
            | "task"
            | "tasks"
            | "notes"
            | "agenda"
            | "summary"
            | "follow-up"
            | "follow up"
            | "next step"
            | "next steps"
            | "unresolved"
            | "agreed"
            | "approved"
            | "assigned to"
            | "commitment"
            | "http"
            | "https"
    ) {
        return false;
    }
    words.len() == 1
        || key.starts_with("speaker ")
        || words.iter().all(|w| {
            w.starts_with(char::is_uppercase)
                || w.starts_with(char::is_numeric)
                || matches!(*w, "van" | "de" | "von" | "di" | "da" | "der")
        })
}

fn split_label(line: &str) -> (&str, &str) {
    if let Some((label, body)) = line.split_once(':')
        && is_speaker(label)
    {
        return (label.trim(), body.trim());
    }
    if let Some((label, body)) = line.strip_prefix('[').and_then(|s| s.split_once(']'))
        && is_speaker(label)
        && !matches!(
            label.to_lowercase().as_str(),
            "music" | "laughter" | "inaudible" | "applause"
        )
    {
        return (label.trim(), body.trim_start_matches([':', ' ']));
    }
    ("", line.trim())
}

fn fields(line: &str) -> (&str, &str, &str) {
    let line = line.trim();
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("• "))
        .unwrap_or(line)
        .trim();
    if let Some(m) = LEADING.captures(line) {
        let (name, body) = split_label(line[m[0].len()..].trim());
        return (name, m.get(1).unwrap().as_str(), body);
    }
    if let Some(m) = AFTER_NAME.captures(line)
        && is_speaker(&m[1])
    {
        return (
            m.get(1).unwrap().as_str().trim(),
            m.get(2).unwrap().as_str(),
            m.get(3).unwrap().as_str().trim(),
        );
    }
    let (name, body) = split_label(line);
    if !name.is_empty()
        && let Some(m) = LEADING.captures(body)
    {
        return (name, m.get(1).unwrap().as_str(), body[m[0].len()..].trim());
    }
    (name, "", body)
}

fn plain(lines: &[&str]) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    let mut header = None;
    let mut header_block = false;
    for (i, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            header = None;
            header_block = false;
            continue;
        }
        let (speaker, time, body) = fields(line);
        if body.is_empty() {
            header = Some(match header {
                Some(("", stamp, start)) if time.is_empty() => (speaker, stamp, start),
                Some((name, "", start)) if speaker.is_empty() => (name, time, start),
                _ => (speaker, time, i + 1),
            });
            continue;
        }
        let (speaker, time, first) = if let Some((name, stamp, start)) = header.take() {
            header_block = speaker.is_empty() && time.is_empty();
            (
                if speaker.is_empty() { name } else { speaker },
                if time.is_empty() { stamp } else { time },
                start,
            )
        } else if speaker.is_empty()
            && time.is_empty()
            && (header_block || line.starts_with(char::is_whitespace))
            && let Some(prev) = turns.last_mut().filter(|t| t.last == i)
        {
            prev.text.push(' ');
            prev.text.push_str(body);
            prev.last = i + 1;
            continue;
        } else {
            header_block = false;
            (speaker, time, i + 1)
        };
        turns.push(Turn {
            speaker: speaker.into(),
            time: time.into(),
            text: body.into(),
            first,
            last: i + 1,
        });
    }
    turns
}

fn captions(lines: &[&str], skipped: &mut Vec<usize>) -> Vec<Turn> {
    let mut turns = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        if lines[start].trim().is_empty() {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < lines.len() && !lines[end].trim().is_empty() {
            end += 1;
        }
        let heading = lines[start].split_whitespace().next().unwrap_or("");
        if !matches!(heading, "NOTE" | "STYLE" | "REGION") {
            let mut times = (start..end)
                .filter(|&i| lines[i].contains("-->"))
                .peekable();
            if times.peek().is_none() && heading != "WEBVTT" {
                skipped.push(start + 1);
            }
            while let Some(i) = times.next() {
                let Some(m) = TIMING.captures(lines[i]) else {
                    skipped.push(i + 1);
                    continue;
                };
                let mut last = times.peek().copied().unwrap_or(end);
                if last < end && last > i + 2 && lines[last - 1].trim().parse::<usize>().is_ok() {
                    last -= 1;
                }
                let before = turns.len();
                let time = format!("{} → {}", &m[1], &m[2]);
                let mut pending_name = None;
                for line in &lines[i + 1..last] {
                    caption_line(&mut turns, line, &time, i + 1, last, &mut pending_name);
                }
                if before == turns.len() {
                    skipped.push(i + 1);
                }
            }
        }
        start = end;
    }
    turns
}

fn clean_caption(raw: &str) -> String {
    CAPTION_TAG
        .replace_all(raw, "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn caption_line(
    turns: &mut Vec<Turn>,
    line: &str,
    time: &str,
    first: usize,
    last: usize,
    pending_name: &mut Option<String>,
) {
    let mut fragment = |voice: &str, raw: &str| {
        let text = clean_caption(raw);
        let trimmed = text.trim();
        let body = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        let (speaker, body) = if voice.is_empty() {
            split_label(body)
        } else {
            (voice, body)
        };
        if body.is_empty() {
            if !speaker.is_empty() {
                *pending_name = Some(speaker.to_owned());
            }
            return;
        }
        let header = pending_name.take();
        let speaker = if speaker.is_empty() {
            header.as_deref().unwrap_or_default()
        } else {
            speaker
        };
        if let Some(previous) = turns.last_mut().filter(|t| t.first == first)
            && ((!trimmed.starts_with("- ") && speaker.is_empty())
                || (!speaker.is_empty() && speaker == previous.speaker))
        {
            previous.text.push(' ');
            previous.text.push_str(body);
        } else {
            turns.push(Turn {
                speaker: speaker.to_owned(),
                time: time.to_owned(),
                text: body.to_owned(),
                first,
                last,
            });
        }
    };
    let mut previous = 0;
    let mut voice = "";
    for tag in VOICE.captures_iter(line) {
        let span = tag.get(0).unwrap();
        fragment(voice, &line[previous..span.start()]);
        previous = span.end();
        voice = tag.get(1).unwrap().as_str().trim();
    }
    fragment(voice, &line[previous..]);
}
