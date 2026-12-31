use super::*;
use crate::watch_rules::{parse_watch_rules, DEFAULT_WATCH_RULES};

const PARAMS: Params = Params { announce_timeout: 130.0, info_capable: true };

fn event(level: &str, message: &str) -> LogEvent {
    LogEvent { level: level.into(), message: message.into(), instance_id: None }
}

#[allow(clippy::unnecessary_wraps)]
fn running(_: &str) -> Option<Value> {
    Some(json!({ "stats": { "state": "Running" }, "tags": ["SR"] }))
}

fn rules(text: &str) -> Vec<WatchRule> {
    let (rules, problems) = parse_watch_rules(text);
    assert!(problems.is_empty(), "{problems:?}");
    rules
}

fn feed(state: &mut WatcherState, level: &str, msg: &str, now: f64) -> EventOutcome {
    state.on_event(&event(level, msg), &running, &rules(DEFAULT_WATCH_RULES), &PARAMS, now)
}

#[test]
fn the_tag_is_the_first_bracket() {
    assert_eq!(
        extract_bracket("x [Ubuntu 24] failed"),
        Some(("Ubuntu 24".into(), "failed".into()))
    );
    assert_eq!(extract_bracket("[a [b] c] d"), Some(("a [b] c".into(), "d".into())));
    assert_eq!(extract_bracket("[open"), Some(("[open".into(), String::new())));
    assert_eq!(extract_bracket("nothing"), None);
}

#[test]
fn durations_are_short() {
    assert_eq!(format_duration(0), "0min");
    assert_eq!(format_duration(42 * 60), "42min");
    assert_eq!(format_duration(3 * 3600), "3h");
    assert_eq!(format_duration(14 * 3600 + 5 * 60), "14h05");
}

#[test]
fn links_are_masked() {
    assert_eq!(normalize_error("Failed GET https://t.example/a?x=1 now"), "Failed GET <url> now");
    assert_eq!(
        normalize_error("http is fine, http://a and https://b"),
        "http is fine, <url> and <url>"
    );
}

#[test]
fn the_default_rule_pauses_after_three_errors_in_announces() {
    let mut state = WatcherState::default();
    for n in 0..3 {
        let now = f64::from(n).mul_add(10.0, 100.0);
        assert!(feed(&mut state, "INFO", "[T] announcing to https://a", now).trigger.is_none());
        let out = feed(&mut state, "WARN", "[T] tracker error https://a", now + 1.0);
        assert!(out.save);
        assert_eq!(out.trigger.is_some(), n == 2);
        if let Some(trigger) = out.trigger {
            assert_eq!(trigger.action, WatchAction::Pause);
            assert_eq!(trigger.tags, vec![err_tag(121.0)]);
            assert_eq!(trigger.strikes, 3);
        }
    }
    assert!(state.tags["T"].action > 0.0);
    // Acted on: further lines are ignored
    assert_eq!(feed(&mut state, "WARN", "[T] again", 200.0), EventOutcome::default());
}

/// `watcher_rules.txt` does what the watcher did before its rules: same levels, same
/// counting by error, same 3 strikes in 1 h, 1 h pause with an `Err` tag, 130 s announces.
#[test]
fn the_default_file_matches_the_former_watcher() {
    let rules = rules(DEFAULT_WATCH_RULES);
    assert_eq!(rules.len(), 1);
    let rule = &rules[0];
    assert_eq!((rule.strikes, rule.window, rule.duration), (3, 3600.0, 3600.0));
    assert!((rule.announce - 130.0).abs() < f64::EPSILON);
    assert_eq!(rule.tag_templates(), vec!["Err {time}".to_string()]);

    let known: HashSet<String> = ["T".to_string()].into();
    let mut state = WatcherState::default();
    // Any level holding "warn" counts, other levels never do
    for (n, level) in [(0.0_f64, "warn"), (1.0, "ERROR"), (2.0, "Warning")] {
        let now = n.mul_add(10.0, 100.0);
        feed(&mut state, "INFO", "[T] announcing", now);
        feed(&mut state, level, "[T] tracker error https://a/1", now + 1.0);
    }
    assert_eq!(state.tags["T"].counts.values().sum::<u64>(), 2);
    // Errors are counted apart: another message does not add to this one
    feed(&mut state, "INFO", "[T] announcing", 130.0);
    assert!(feed(&mut state, "WARN", "[T] other error", 131.0).trigger.is_none());
    // The same error again (another link): third strike, pause
    feed(&mut state, "INFO", "[T] announcing", 140.0);
    let trigger = feed(&mut state, "WARN", "[T] tracker error https://b/2", 141.0)
        .trigger
        .expect("third strike");
    assert_eq!(trigger.action, WatchAction::Pause);
    assert_eq!(trigger.tags, vec![err_tag(141.0)]);
    // Resumed and untagged one hour later
    assert_eq!(state.expire(&known, &PARAMS, 141.0 + 3600.0).revert.len(), 0);
    let out = state.expire(&known, &PARAMS, 141.0 + 3601.0);
    assert_eq!(
        out.revert,
        vec![Revert {
            torrent: "T".into(),
            action: WatchAction::Pause,
            tags: vec![err_tag(141.0)],
            rule: 1,
        }]
    );
}

#[test]
fn an_error_outside_an_announce_is_ignored_by_the_default_rule() {
    let mut state = WatcherState::default();
    assert!(!feed(&mut state, "WARN", "[T] boom", 100.0).save);
    feed(&mut state, "INFO", "[T] announcing", 100.0);
    assert!(!feed(&mut state, "WARN", "[T] boom", 500.0).save);
    let mut quiet = PARAMS;
    quiet.info_capable = false;
    let out = state.on_event(
        &event("WARN", "[T] boom"),
        &running,
        &rules(DEFAULT_WATCH_RULES),
        &quiet,
        900.0,
    );
    assert!(out.save);
}

#[test]
fn a_word_in_any_line_can_trigger_its_own_action() {
    let rules =
        rules("log.message ~ \"unregistered torrent\" | stop | Dead {time} | strikes=2 duration=0");
    let mut state = WatcherState::default();
    let line = event("ERROR", "[T] tracker says: Unregistered Torrent");
    assert!(state.on_event(&line, &running, &rules, &PARAMS, 10.0).trigger.is_none());
    let out = state.on_event(&line, &running, &rules, &PARAMS, 20.0);
    let trigger = out.trigger.expect("second match");
    assert_eq!(trigger.action, WatchAction::Stop);
    assert_eq!(trigger.tags, vec![format!("Dead {}", time_label(20.0))]);
    assert_eq!(trigger.duration, 0.0);
    // Never undone: nothing kept
    assert!(!state.tags.contains_key("T"));
}

#[test]
fn each_rule_has_its_own_announce_delay() {
    let rules = rules(
        "log.level = WARN AND log.announcing = true | pause | | strikes=1 announce=10\n\
         log.level = WARN AND log.announcing = true | addtags | Late | strikes=1 announce=5min",
    );
    let mut state = WatcherState::default();
    state.on_event(&event("INFO", "[T] announcing"), &running, &rules, &PARAMS, 100.0);
    // 60 s after the announce: only the second rule still sees it
    let out = state.on_event(&event("WARN", "[T] boom"), &running, &rules, &PARAMS, 160.0);
    let trigger = out.tagging.first().expect("second rule");
    assert_eq!((trigger.rule, trigger.action), (2, WatchAction::AddTags));
    assert!(out.trigger.is_none());
}

#[test]
fn each_rule_has_its_own_keywords() {
    let rules = rules(
        "log.level ~ WARN AND log.announcing = true | pause | | strikes=2 \
         announce_on=\"sending announce\" reset_on=accepted\n\
         log.level ~ WARN | addtags | Seen | strikes=5 reset_on=\"\"",
    );
    let mut state = WatcherState::default();
    let warn = event("WARN", "[T] tracker error");
    // "announcing" is not a keyword of rule 1: its error is not counted
    state.on_event(&event("INFO", "[T] announcing"), &running, &rules, &PARAMS, 1.0);
    state.on_event(&warn, &running, &rules, &PARAMS, 2.0);
    assert_eq!(state.tags["T"].counts.get("R1: tracker error"), None);
    assert_eq!(state.tags["T"].counts["R2: tracker error"], 1);

    state.on_event(&event("INFO", "[T] sending announce"), &running, &rules, &PARAMS, 3.0);
    state.on_event(&warn, &running, &rules, &PARAMS, 4.0);
    assert_eq!(state.tags["T"].counts["R1: tracker error"], 1);
    // "accepted" forgets the strikes of rule 1 only
    state.on_event(&event("INFO", "[T] announce accepted"), &running, &rules, &PARAMS, 5.0);
    assert_eq!(state.tags["T"].counts.get("R1: tracker error"), None);
    assert_eq!(state.tags["T"].counts["R2: tracker error"], 2);
    // The former success words do nothing here
    state.on_event(&event("INFO", "[T] completed successfully"), &running, &rules, &PARAMS, 6.0);
    assert_eq!(state.tags["T"].counts["R2: tracker error"], 2);
}

#[test]
fn addtags_does_not_keep_the_torrent_aside() {
    let known: HashSet<String> = ["T".to_string()].into();
    let rules = rules(
        "log.message ~ slow | addtags | Slow {time} | strikes=1 duration=10min\n\
         log.message ~ refused | pause | | strikes=2 duration=1h",
    );
    let mut state = WatcherState::default();
    let out = state.on_event(&event("WARN", "[T] slow"), &running, &rules, &PARAMS, 100.0);
    assert_eq!(out.tagging.len(), 1);
    assert!(out.trigger.is_none());
    assert_eq!(state.tags["T"].action, 0.0);
    // The tagged torrent is still watched: the pause rule counts and fires
    state.on_event(&event("WARN", "[T] refused"), &running, &rules, &PARAMS, 110.0);
    let out = state.on_event(&event("WARN", "[T] refused"), &running, &rules, &PARAMS, 120.0);
    assert_eq!(out.trigger.map(|t| t.action), Some(WatchAction::Pause));
    // The same rule does not tag twice while its tags are on
    let out = state.on_event(&event("WARN", "[T] slow"), &running, &rules, &PARAMS, 130.0);
    assert_eq!(out.tagging.len(), 0);

    // The tags end first, the pause stays; then the pause ends
    let out = state.expire(&known, &PARAMS, 800.0);
    assert_eq!(out.revert.len(), 1);
    assert_eq!(out.revert[0].action, WatchAction::AddTags);
    assert!(state.tags["T"].action > 0.0 && state.tags["T"].tagged.is_empty());
    let out = state.expire(&known, &PARAMS, 4000.0);
    assert_eq!(out.revert.len(), 1);
    assert_eq!(out.revert[0].action, WatchAction::Pause);
    assert!(state.tags.is_empty());
}

#[test]
fn a_pause_that_ends_keeps_the_tags_of_addtags() {
    let known: HashSet<String> = ["T".to_string()].into();
    let rules = rules(
        "log.message ~ slow | addtags | Slow | strikes=1 duration=2h\n\
         log.message ~ refused | pause | | strikes=1 duration=10min",
    );
    let mut state = WatcherState::default();
    state.on_event(&event("WARN", "[T] slow"), &running, &rules, &PARAMS, 100.0);
    state.on_event(&event("WARN", "[T] refused"), &running, &rules, &PARAMS, 110.0);
    let out = state.expire(&known, &PARAMS, 1000.0);
    assert_eq!(out.revert.len(), 1);
    assert_eq!(out.revert[0].action, WatchAction::Pause);
    assert_eq!(state.tags["T"].tagged.len(), 1);
    assert_eq!(state.tags["T"].action, 0.0);
    // Saved and loaded again
    let back = WatcherState::from_json(&state.to_json());
    assert_eq!(back.tags["T"].tagged, state.tags["T"].tagged);
    let value = state.snapshot(&PARAMS, 1100.0);
    assert_eq!(value["state"]["T"]["status"], "tagged");
}

#[test]
fn rules_can_read_the_torrent() {
    let rules = rules("log.level = WARN AND tags = SR | addtags | Slow | strikes=1");
    let mut state = WatcherState::default();
    let out = state.on_event(&event("WARN", "[T] slow"), &running, &rules, &PARAMS, 1.0);
    assert_eq!(out.tagging.first().map(|t| t.tags.clone()), Some(vec!["Slow".to_string()]));

    let untagged = |_: &str| Some(json!({ "stats": { "state": "Running" }, "tags": [] }));
    let out = state.on_event(&event("WARN", "[U] slow"), &untagged, &rules, &PARAMS, 1.0);
    assert!(!out.save);
}

#[test]
fn each_rule_has_its_window_and_duration() {
    let rules = rules("log.level = ERROR | pause | | strikes=2 window=60 duration=10min");
    let known: HashSet<String> = ["T".to_string()].into();
    let mut state = WatcherState::default();
    let line = event("ERROR", "[T] boom");
    state.on_event(&line, &running, &rules, &PARAMS, 100.0);
    // Window of 60 s: the strike is forgotten
    let out = state.expire(&known, &PARAMS, 200.0);
    assert!(out.save);
    assert!(state.tags.is_empty());

    state.on_event(&line, &running, &rules, &PARAMS, 300.0);
    assert!(state.on_event(&line, &running, &rules, &PARAMS, 310.0).trigger.is_some());
    assert_eq!(state.expire(&known, &PARAMS, 800.0).revert.len(), 0);
    let out = state.expire(&known, &PARAMS, 1000.0);
    assert_eq!(out.revert.len(), 1);
    assert_eq!(out.revert[0].action, WatchAction::Pause);
    assert_eq!(out.revert[0].tags, vec![err_tag(310.0)]);
}

#[test]
fn torrents_of_the_same_name_have_their_own_strikes() {
    let rules = rules("log.level = ERROR | pause | | strikes=2 duration=1h");
    let from = |id: &str| LogEvent {
        instance_id: Some(id.to_string()),
        ..event("ERROR", "[Ubuntu] boom")
    };
    let mut state = WatcherState::default();
    let mut feed = |id: &str, now: f64| {
        state.on_event(&from(id), &running, &rules, &PARAMS, now).trigger.is_some()
    };
    assert!(!feed("a", 1.0));
    assert!(!feed("b", 2.0));
    assert!(feed("b", 3.0));
    assert_eq!(state.tags["a"].action, 0.0);
    assert_eq!(state.tags["b"].action, 3.0);
    assert_eq!(state.snapshot(&PARAMS, 4.0)["state"]["b"]["name"], "Ubuntu");
    // The name survives a restart
    assert_eq!(WatcherState::from_json(&state.to_json()).tags["b"].name, "Ubuntu");
}

#[test]
fn success_and_paused_torrents_reset_or_skip() {
    let mut state = WatcherState::default();
    feed(&mut state, "INFO", "[T] announcing", 1.0);
    feed(&mut state, "INFO", "[T] announce completed successfully", 2.0);
    assert!(!state.tags.contains_key("T"));

    let paused = |_: &str| Some(json!({ "stats": { "state": "Paused" } }));
    state.on_event(
        &event("INFO", "[P] announcing"),
        &paused,
        &rules(DEFAULT_WATCH_RULES),
        &PARAMS,
        3.0,
    );
    assert!(state.tags.is_empty());
}

#[test]
fn strikes_and_pauses_expire() {
    let known: HashSet<String> = ["T".to_string()].into();
    let mut state = WatcherState::default();
    state.tags.insert(
        "T".into(),
        TagState {
            counts: [("e".to_string(), 2)].into(),
            last_count_time: 1000.0,
            ..TagState::default()
        },
    );
    assert_eq!(state.expire(&known, &PARAMS, 2000.0), ExpireOutcome::default());
    let out = state.expire(&known, &PARAMS, 5000.0);
    assert!(out.save && out.revert.is_empty());
    assert!(state.tags.is_empty());

    // A pause saved by an earlier version
    state.tags.insert(
        "T".into(),
        TagState { counts: [("e".to_string(), 3)].into(), action: 1000.0, ..TagState::default() },
    );
    let out = state.expire(&known, &PARAMS, 5000.0);
    assert_eq!(
        out.revert,
        vec![Revert {
            torrent: "T".into(),
            action: WatchAction::Pause,
            tags: vec![err_tag(1000.0)],
            rule: 0,
        }]
    );
    assert!(state.tags.is_empty());
}

#[test]
fn a_vanished_torrent_is_forgotten() {
    let mut state = WatcherState::default();
    state.tags.insert("Gone".into(), TagState { action: 10.0, ..TagState::default() });
    let out = state.expire(&HashSet::new(), &PARAMS, 20.0);
    assert!(out.save && state.tags.is_empty());
}

#[test]
fn the_state_file_round_trips_without_the_announce() {
    let mut state = WatcherState::default();
    state.tags.insert(
        "T".into(),
        TagState {
            name: "T".into(),
            counts: [("e".to_string(), 2)].into(),
            action: 5.0,
            last_count_time: 6.0,
            announcing_time: 7.0,
            announces: [(1, 7.0)].into(),
            window: 60.0,
            matches: [(1, (6.0, 60.0))].into(),
            active: Some(Active {
                action: WatchAction::AddTags,
                tags: vec!["X".into()],
                duration: 30.0,
                rule: 2,
            }),
            tagged: Vec::new(),
        },
    );
    state.tags.insert("Idle".into(), TagState { announcing_time: 9.0, ..TagState::default() });

    let json = state.to_json();
    assert!(json.get("Idle").is_none());
    assert!(json["T"].get("announcing_time").is_none());
    let back = WatcherState::from_json(&json);
    assert_eq!(back.tags["T"].counts["e"], 2);
    assert!((back.tags["T"].action - 5.0).abs() < f64::EPSILON);
    assert_eq!(back.tags["T"].active, state.tags["T"].active);
    assert!((back.tags["T"].window - 60.0).abs() < f64::EPSILON);
    assert_eq!(back.tags["T"].matches, state.tags["T"].matches);
}

#[test]
fn the_snapshot_names_the_status() {
    let mut state = WatcherState::default();
    state.tags.insert("P".into(), TagState { action: 1000.0, ..TagState::default() });
    state.tags.insert("A".into(), TagState { announcing_time: 1000.0, ..TagState::default() });
    state.tags.insert(
        "S".into(),
        TagState {
            action: 1000.0,
            active: Some(Active {
                action: WatchAction::Stop,
                tags: vec![],
                duration: 200.0,
                rule: 1,
            }),
            ..TagState::default()
        },
    );
    let value = state.snapshot(&PARAMS, 1100.0);
    assert_eq!(value["state"]["P"]["status"], "paused");
    assert_eq!(value["state"]["P"]["time_left"], 3500);
    assert_eq!(value["state"]["A"]["status"], "announce");
    assert_eq!(value["state"]["A"]["time_left"], 30);
    assert_eq!(value["state"]["S"]["status"], "stopped");
    assert_eq!(value["state"]["S"]["time_left"], 100);
    assert_eq!(value["state"]["S"]["rule"], 1);
}

#[test]
fn an_action_that_was_not_undone_is_undone_later() {
    let known: HashSet<String> = ["T".to_string()].into();
    for action in [WatchAction::Pause, WatchAction::Stop, WatchAction::AddTags] {
        let mut state = WatcherState::default();
        let revert = Revert { torrent: "T".into(), action, tags: vec!["Bad".into()], rule: 2 };
        state.revert_failed(revert.clone(), "T", 100.0);
        // A restart in between changes nothing
        let mut state = WatcherState::from_json(&state.to_json());
        assert_eq!(state.expire(&known, &PARAMS, 100.0 + REVERT_RETRY).revert, []);
        assert_eq!(state.expire(&known, &PARAMS, 101.0 + REVERT_RETRY).revert, [revert]);
        assert!(state.tags.is_empty());
    }
}

#[test]
fn strikes_and_tags_follow_their_rule() {
    use crate::watch_rules::moved_rules;

    let pause = "log.message ~ boom | pause | | strikes=3";
    let tag = "log.message ~ boom | addtags | Bad | strikes=1";
    let old = rules(&format!("{pause}\n{tag}"));
    let mut state = WatcherState::default();
    let line = event("ERROR", "[T] boom");
    state.on_event(&line, &running, &old, &PARAMS, 1.0);
    state.on_event(&line, &running, &old, &PARAMS, 2.0);

    // Another order: still two strikes for the pause, the tags still belong to the other rule
    let new = rules(&format!("{tag}\n{pause}"));
    assert!(state.renumber(&moved_rules(&old, &new)));
    assert_eq!(state.tags["T"].counts, [("R2: boom".to_string(), 2)].into());
    assert_eq!(state.tags["T"].tagged[0].rule, 1);
    let out = state.on_event(&line, &running, &new, &PARAMS, 3.0);
    assert_eq!(out.tagging, []);
    assert_eq!(out.trigger.map(|trigger| trigger.rule), Some(2));

    // A rule edited in place keeps its strikes, those of a deleted one are forgotten
    assert_eq!(moved_rules(&old, &rules(&format!("{pause} window=2h\n{tag}")))[&1], 1);
    assert_eq!(moved_rules(&old, &rules(tag)), [(2, 1)].into());
}

#[test]
fn the_window_of_a_rule_does_not_shorten_the_one_of_another() {
    let rules = rules(
        "log.message ~ unregistered | pause | | strikes=3 window=1d\n\
         log.message ~ timeout | pause | | strikes=5 window=60",
    );
    let known: HashSet<String> = ["T".to_string()].into();
    let mut state = WatcherState::default();
    let slow = event("ERROR", "[T] unregistered torrent");
    state.on_event(&slow, &running, &rules, &PARAMS, 100.0);
    state.on_event(&slow, &running, &rules, &PARAMS, 200.0);
    state.on_event(&event("ERROR", "[T] timeout"), &running, &rules, &PARAMS, 300.0);
    let day = 24.0 * 3600.0;
    assert_eq!(state.snapshot(&PARAMS, 300.0)["state"]["T"]["time_left"], json!(86_300));

    // Only the strike of the short window is forgotten, also after a restart
    let mut state = WatcherState::from_json(&state.to_json());
    assert!(state.expire(&known, &PARAMS, 400.0).save);
    assert_eq!(state.tags["T"].counts, [("R1: unregistered torrent".to_string(), 2)].into());
    assert!(!state.expire(&known, &PARAMS, 200.0 + day).save);
    assert!(state.on_event(&slow, &running, &rules, &PARAMS, 500.0).trigger.is_some());
}

#[test]
fn a_keyword_in_the_name_of_the_torrent_does_not_count() {
    let mut state = WatcherState::default();
    let name = "[The Complete Series]";
    for n in 0..3 {
        let now = f64::from(n).mul_add(10.0, 100.0);
        feed(&mut state, "INFO", &format!("{name} Announcing to tracker: https://a"), now);
        let out = feed(&mut state, "WARN", &format!("{name} tracker error"), now + 1.0);
        // An INFO line that is not a success keeps the strikes
        feed(&mut state, "INFO", &format!("{name} Scraping tracker: https://a"), now + 2.0);
        assert_eq!(out.trigger.is_some(), n == 2);
    }
    // A success still forgets them
    let mut state = WatcherState::default();
    feed(&mut state, "INFO", "[T] announcing", 1.0);
    assert!(feed(&mut state, "WARN", "[T] boom", 2.0).save);
    assert!(feed(&mut state, "INFO", "[T] Scrape complete", 3.0).save);
    // A bracket never closed: the whole line is kept
    assert_eq!(without_name("[a [b] Scrape complete", ""), "[a [b] Scrape complete");
}
