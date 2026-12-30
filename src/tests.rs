use crate::{
    analysis::{Item, Kind, State},
    notes::{Edit, Input, Meeting, write_new},
    transcript::{Format, Transcript, decode},
};
use std::{fs, path::PathBuf};

fn meeting(text: &str) -> Meeting {
    Meeting::load(Input::Paste(text.to_owned()), |_, _| true).unwrap()
}

#[test]
fn vtt_preserves_voice_changes_timing_and_raw_evidence() {
    let raw = "\u{feff}WEBVTT\r\n\r\nNOTE This is ignored\r\nI will not appear.\r\n\r\ncue-3\r\n\
        00:01.400 --> 00:07.000 align:start\r\n<v Alex Chen>I'll share <i>designs</i> &amp; notes\r\nby Friday.</v> <v Maya>What about testing?</v>\r\n";
    let meeting = meeting(raw);
    let transcript = &meeting.transcript;
    assert_eq!(transcript.format, Format::Captions);
    assert_eq!(transcript.turns.len(), 2);
    assert_eq!(
        transcript.turns[0].text,
        "I'll share designs & notes by Friday."
    );
    assert_eq!(
        transcript.turns[0].link(),
        "L7–9 · 00:01.400 → 00:07.000 · Alex Chen"
    );
    assert!(transcript.original(1).contains("<v Maya>"));
    assert_eq!(meeting.items[0].owner, "Alex Chen");
    assert_eq!(meeting.items[0].date, "Friday");
    assert_eq!(meeting.items[1].kind, Kind::Question);
    assert!(meeting.items[1].owner.is_empty());
}

#[test]
fn speaker_only_caption_headers_do_not_leak_to_other_cues() {
    let result = meeting(
        "WEBVTT\n\n00:00.000 --> 00:03.000\n<v Mira>\nI will send it.\n\n00:04.000 --> 00:09.000\nI will reply.\n",
    );
    assert_eq!(result.items[0].owner, "Mira");
    assert!(result.items[1].owner.is_empty());
    let text = meeting(
        "Welcome to the meeting.\nPlease ask whether the owner will attend.\nJack Lee\t0:15\tI'll review.",
    );
    assert_eq!(text.items.len(), 1);
    assert_eq!(text.items[0].owner, "Jack Lee");
}

#[test]
fn srt_skips_broken_cues_without_shifting_lines_or_guessing_speaker() {
    let text = "1\n00:00:01,000 --> 00:00:04,400\n- Pia: We decided to renew.\n- Lee: I will sign.\n\n\
        2\nbad --> time\nI will be skipped.\n\n3\n00:00:12,500 --> 00:00:20,000\nI'll reply tomorrow.\n";
    let result = meeting(text);
    assert_eq!(result.transcript.skipped, [7]);
    assert_eq!(result.items.len(), 3);
    assert_eq!(result.items[0].kind, Kind::Decision);
    assert_eq!(result.items[1].owner, "Lee");
    assert_eq!(result.items[2].owner, "");
    assert_eq!(result.items[2].date, "tomorrow");
    assert_eq!(
        result.transcript.turns[2].link(),
        "L11–12 · 00:00:12,500 → 00:00:20,000"
    );
    assert!(Transcript::parse("broken.srt".into(), "1\nbad --> time\nlost".into(), "srt").is_err());
}

#[test]
fn parses_plain_headers_and_literal_dates_and_explains_cues() {
    let raw = "[00:02:01] Morgan Lee: We agreed to ship on 2027-03-12. I’ll send the draft by March 5, 2027.\n\
        Zoë  2:14\nI'll QA next Wednesday at 3 pm.\n\
        Alex: [02:30] Who will approve it?\nAnswer: We have not decided.\n\
        Action: Robin to send invoices by 05/12/2027.\nDecision: Adopt the new colors.";
    let result = meeting(raw);
    assert_eq!(result.transcript.turns[0].speaker, "Morgan Lee");
    assert_eq!(result.transcript.turns[1].link(), "L2–3 · 2:14 · Zoë");
    assert_eq!(result.transcript.turns[2].time, "02:30");
    assert_eq!(result.items[0].kind, Kind::Decision);
    assert_eq!(result.items[0].date, "2027-03-12");
    assert_eq!(result.items[1].owner, "Morgan Lee");
    assert!(result.items[1].why.contains("speaker"));
    assert_eq!(result.items[1].date, "March 5, 2027");
    assert_eq!(result.items[2].owner, "Zoë");
    assert_eq!(result.items[2].date, "next Wednesday · 3 pm");
    assert_eq!(result.items[3].kind, Kind::Question);
    assert!(result.items[3].why.contains("Possible answer"));
    assert_eq!(result.items[4].kind, Kind::Question);
    assert_eq!(result.items[5].owner, "Robin");
    assert_eq!(result.items[5].date, "05/12/2027");
    assert_eq!(result.items[6].kind, Kind::Decision);
    assert!(result.items.iter().all(|item| item.state == State::Pending));
}

#[test]
fn questions_negations_and_group_promises_do_not_assign_false_owners() {
    let result = meeting(
        "Dana: I will not ship. I might try. Will Maya approve the plan?\n\
        Robin: We will check. Lee will not sign. Pat, could you contact legal?\n\
        Mina: We have not decided who owns the plan.\n\
        Alex: This is context only.",
    );
    assert_eq!(result.items.len(), 4);
    assert_eq!(result.items[0].kind, Kind::Question);
    assert!(result.items[0].owner.is_empty());
    assert_eq!(result.items[1].kind, Kind::Action);
    assert!(result.items[1].owner.is_empty());
    assert_eq!(result.items[2].kind, Kind::Question);
    assert_eq!(result.items[2].owner, "Pat");
    assert_eq!(result.items[3].kind, Kind::Question);
    assert!(result.drafts().is_empty());
}

#[test]
fn separate_assignees_and_task_labels_preserve_their_own_dates() {
    let result = meeting(
        "Maya: I will prepare by Friday and Sam will review on Monday.\n\
        Action item: Contact the vendor; owner: Robin Lee; due: next week.\nTask: Lee – file the form.\n\
        Open question: Is the rollout blocked?",
    );
    let owners = result
        .items
        .iter()
        .map(|i| i.owner.as_str())
        .collect::<Vec<_>>();
    assert_eq!(owners, ["Maya", "Sam", "Robin Lee", "Lee", ""]);
    assert_eq!(result.items[0].date, "Friday");
    assert_eq!(result.items[1].date, "Monday");
    assert_eq!(result.items[2].date, "next week");
    assert!(result.items[2].why.contains("Explicit owner"));
}

#[test]
fn review_and_followups_include_only_approved_items_for_the_right_person() {
    let mut result = meeting(
        "Lia: I'll email Morgan tomorrow.\n\
        LiA: I'll bring coffee.\nJon: I will book the room.\n\
        Lia: I'll confirm a secret number.\nWe will plan lunch.\nWho is the host?",
    );
    assert!(result.drafts().is_empty());
    result.items[0].text = "Email Morgan the slide deck.".into();
    result.items[3].state = State::Dismissed;
    for i in [0, 1, 2, 4] {
        result.items[i].include().unwrap();
    }
    let drafts = result.drafts();
    assert_eq!(drafts.len(), 2);
    let liaison = drafts.iter().find(|d| d.key == "lia").unwrap();
    assert!(liaison.generated.contains("Email Morgan the slide deck."));
    assert!(liaison.generated.contains("coffee") && liaison.generated.contains("L1"));
    assert!(!liaison.generated.contains("book the room"));
    let minutes = result.minutes(true);
    assert!(minutes.contains("Owner: Unassigned"));
    assert!(minutes.contains("I'll email Morgan tomorrow."));
    assert!(
        !result
            .minutes(false)
            .contains("I'll email Morgan tomorrow.")
    );
    assert!(!minutes.contains("secret number") && !minutes.contains("Who is the host?"));
    result.edits.insert(
        liaison.key.clone(),
        Edit {
            based_on: liaison.generated.clone(),
            text: "My own note".into(),
        },
    );
    result.items[0].edited();
    assert!(
        result
            .drafts()
            .iter()
            .find(|d| d.key == "lia")
            .unwrap()
            .stale(&result.edits)
    );
}

#[test]
fn header_turns_keep_multiline_promises_and_distinguish_standalone_dates() {
    let mut m = meeting(
        "[12:30]\nAna:\nHere is the update.\nI will test the change.\n\nMilestone: July 9, 2027.\n",
    );
    assert_eq!(m.transcript.turns[0].link(), "L1–4 · 12:30 · Ana");
    assert_eq!(m.items[0].owner, "Ana");
    assert_eq!(m.items[1].kind, Kind::Date);
    assert_eq!(m.items[1].date, "July 9, 2027");
    m.items[1].include().unwrap();
    assert!(m.minutes(false).contains("Dates mentioned"));
    assert!(m.drafts().is_empty());
}

#[test]
fn workspace_round_trip_restores_source_and_edits_and_rejects_bad_links() {
    let mut original = meeting("Jo: I will share the budget.\nUna: We are on track.");
    let mut manual = Item::manual(&original.transcript, 1, Kind::Decision);
    manual.text = "Keep current schedule".into();
    manual.include().unwrap();
    original.items.push(manual);
    original.items[0].include().unwrap();
    let draft = original.drafts().pop().unwrap();
    original.edits.insert(
        draft.key,
        Edit {
            based_on: draft.generated,
            text: "Revised message".into(),
        },
    );
    let bytes = original.workspace().bytes().unwrap();
    let root = PathBuf::from(format!("minutes-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let path = root.join("Q3.minutes");
    let tampered = root.join("bad.minutes");
    write_new(&path, &bytes).unwrap();
    let duplicate = write_new(&path, b"change existing");
    let reopened = Meeting::load(Input::File(path.clone()), |_, _| true);
    let mut changed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    changed["items"][0]["turn"] = 999.into();
    write_new(&tampered, &serde_json::to_vec(&changed).unwrap()).unwrap();
    let invalid = Meeting::load(Input::File(tampered.clone()), |_, _| true);
    fs::remove_file(path).unwrap();
    fs::remove_file(tampered).unwrap();
    fs::remove_dir(root).unwrap();
    let restored = reopened.unwrap();
    assert!(duplicate.is_err() && invalid.is_err());
    assert_eq!(restored.minutes(true), original.minutes(true));
    assert_eq!(
        restored.drafts()[0].body(&restored.edits),
        "Revised message"
    );
    assert_eq!(restored.transcript.original(1), "Una: We are on track.");
}

#[test]
fn rejects_empty_invalid_or_cancelled_inputs_and_reads_bom_text() {
    assert!(decode(b"\xff\xfe\x61").is_err());
    assert!(decode(b"bad\xff").is_err());
    let bytes = "\u{feff}René: I'll call."
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect::<Vec<_>>();
    let result = meeting(&decode(&bytes).unwrap());
    assert_eq!(result.items[0].owner, "René");
    for bad in ["", "\n\n", "binary\0blob"] {
        assert!(Meeting::load(Input::Paste(bad.into()), |_, _| true).is_err());
    }
    assert!(Meeting::load(Input::Paste("Hi".into()), |_, _| false).is_err());
}
