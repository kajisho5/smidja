use smidja_core::{Document, Edit, Error, GuardFailure, audio_frame, guard};

fn reply() -> Document {
    serde_json::from_str(include_str!("../examples/reply.json")).unwrap()
}

#[test]
fn gain_round_trip() {
    let d: Document = serde_json::from_str(include_str!("../examples/gain.json")).unwrap();
    let saved = serde_json::to_vec(&d).unwrap();
    let loaded: Document = serde_json::from_slice(&saved).unwrap();
    let s = loaded.replay().unwrap();
    assert_eq!(
        s.iter().map(|v| v.gain_mdb).collect::<Vec<_>>(),
        [0, -6000, 0, -6000]
    );
    assert_eq!(s[0], s[2]);
}

#[test]
fn only_the_middle_occurrence_changes() {
    let s = reply().replay().unwrap();
    assert_eq!(
        s[1].clips.iter().map(|c| c.asset).collect::<Vec<_>>(),
        [1, 2, 1]
    );
    assert_eq!(s[0], s[2]);
}

#[test]
fn delayed_edit_is_not_retargeted_even_after_restore() {
    let mut d = reply();
    let mut late = d.edits[0].clone();
    late.id = 3;
    d.edits.push(late);
    assert_eq!(d.replay(), Err(Error::StaleParent));
    d.edits[2].project = 99;
    assert_eq!(d.replay(), Err(Error::WrongProject));
}

#[test]
fn duplicates_do_not_reapply() {
    let mut d = reply();
    d.edits.push(d.edits[0].clone());
    assert_eq!(d.replay().unwrap().len(), 3);
    d.edits[2].edit = Edit::SetGain { mdb: 0 };
    assert_eq!(d.replay(), Err(Error::ReusedRequest));
}

#[test]
fn reject_illegal_edits() {
    let mut d = reply();
    for (edit, error) in [
        (Edit::Replace { clip: 9, asset: 1 }, Error::UnknownClip),
        (Edit::Replace { clip: 20, asset: 3 }, Error::InvalidAsset),
        (Edit::Restore { revision: 1 }, Error::UnknownRevision),
        (Edit::SetGain { mdb: 12001 }, Error::InvalidGain),
    ] {
        d.edits[0].edit = edit;
        assert_eq!(d.replay(), Err(error));
    }
}

#[test]
fn reject_unknown_format_and_fields() {
    let mut d = reply();
    d.version = 2;
    assert_eq!(d.replay(), Err(Error::UnsupportedVersion));
    let mut v = serde_json::to_value(reply()).unwrap();
    v["edits"][0]["edit"]["route"] = true.into();
    assert!(serde_json::from_value::<Document>(v).is_err());
}

#[test]
fn reject_invalid_ranges_and_duplicate_ids() {
    let mut d = reply();
    d.assets[1].frames -= 1;
    assert_eq!(d.replay(), Err(Error::InvalidClip));
    let mut d = reply();
    d.initial.clips[2].start = u64::MAX;
    assert_eq!(d.replay(), Err(Error::InvalidClip));
    d.initial.clips[2].start = 100;
    assert_eq!(d.replay(), Err(Error::OverlapOrUnsorted));
    d.initial.clips[2].id = 20;
    assert_eq!(d.replay(), Err(Error::InvalidClip));
}

#[test]
fn absolute_time_does_not_accumulate_rounding() {
    assert_eq!(audio_frame(30000, 1001, 30000, 48000), Some(48048000));
    assert_eq!(audio_frame(1, 1, 96000, 48000), Some(1));
    assert_eq!(audio_frame(1, 1, 0, 48000), None);
    assert_eq!(audio_frame(u64::MAX, 1, 1, 48000), None);
}

#[test]
fn tail_and_visual_only_edits() {
    let before = [[0u8; 4]; 6];
    let mut after = before;
    after[2][1] = 1;
    assert_eq!(guard(&before, &after, 2..4), Ok(()));
    assert_eq!(guard(&before, &after, 0..0), Err(GuardFailure::Changed(2)));
    after[4][3] = 1;
    assert_eq!(guard(&before, &after, 2..4), Err(GuardFailure::Changed(4)));
    assert_eq!(guard(&before, &after[..5], 2..4), Err(GuardFailure::Length));
    assert_eq!(
        guard(&before, &after, 1..7),
        Err(GuardFailure::InvalidRange)
    );
}
