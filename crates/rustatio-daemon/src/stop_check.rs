//! Looks for rules that replace the stop conditions of the torrents, without running them.
//!
//! [`crate::rule_check`] studies the rules alone. Here they are applied to the torrents of the
//! app, with their own stop conditions, in two situations that did not happen yet: just before
//! each limit, then once it is reached. A random threshold (`1.8 - 2.4`) is taken at its low end:
//! what is found can happen, not always.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::engine::{
    announce_of, assigned_default, assignment_value, fields_of, is_action_valid, name_of,
    split_list, state_of, tags_of,
};
use crate::rule_check::{Finding, Severity};
use crate::rules::{get_path, has_field, parse_rules, EvalContext, RandomCache, Rule};

/// Cycles followed: enough for a few tags that lead to one another.
const MAX_CYCLES: usize = 8;

const LIMITS: [&str; 4] =
    ["stop_at_ratio", "stop_at_uploaded", "stop_at_downloaded", "stop_at_seed_time"];

/// The other settings of the "Stop conditions" panel.
const OTHER_SETTINGS: [&str; 9] = [
    "randomize_ratio",
    "random_ratio_range_percent",
    "idle_when_no_leechers",
    "idle_when_no_seeders",
    "post_stop_action",
    "archive_on_delete",
    "archive_dir",
    "delete_torrent_file",
    "tracker_error_action",
];

/// What the rules end up doing to a torrent, and those that acted until then.
struct Outcome<'a> {
    action: &'a str,
    rule: usize,
    steps: Vec<usize>,
}

struct Rules<'a> {
    list: Vec<(usize, &'a Rule)>,
    defaults: &'a Value,
}

fn is_stop_setting(key: &str) -> bool {
    LIMITS.contains(&key) || OTHER_SETTINGS.contains(&key)
}

/// The setting changed by an `update` rule and its new value.
fn assignment(rule: &Rule, defaults: &Value) -> Option<(String, Value)> {
    if rule.action != "update" {
        return None;
    }
    let (left, right) = rule.assign.split_once('=')?;
    let key = left.trim().strip_prefix("config.")?.trim().to_string();
    Some((key, assignment_value(right.trim().trim_end_matches(';'), defaults)))
}

/// The limit of this torrent. The ratio is the one drawn when it is randomized.
fn limit_of(torrent: &Value, limit: &str) -> Option<f64> {
    let config = get_path(torrent, &format!("config.{limit}"))?.as_f64()?;
    let drawn = (limit == "stop_at_ratio")
        .then(|| get_path(torrent, "stats.effective_stop_at_ratio").and_then(Value::as_f64))
        .flatten();
    Some(drawn.unwrap_or(config))
}

/// What the limit is compared with.
fn reached_by(torrent: &Value, limit: &str) -> f64 {
    let path = match limit {
        "stop_at_ratio" => "stats.ratio",
        "stop_at_uploaded" => "stats.uploaded",
        "stop_at_downloaded" => "stats.downloaded",
        _ => "stats.seeding_time.secs",
    };
    get_path(torrent, path).and_then(Value::as_f64).unwrap_or_default()
}

fn set_reached(torrent: &mut Value, limit: &str, value: f64) {
    let stats = &mut torrent["stats"];
    match limit {
        "stop_at_ratio" => stats["ratio"] = json!(value),
        "stop_at_uploaded" => stats["uploaded"] = json!(value as u64),
        "stop_at_downloaded" => stats["downloaded"] = json!(value as u64),
        _ => {
            let time = json!({ "secs": value as u64, "nanos": 0 });
            stats["seeding_time"] = time.clone();
            stats["elapsed_time"] = time;
        }
    }
}

/// Just under the limit: the app does not stop the torrent yet.
fn just_below(limit: &str, value: f64) -> f64 {
    if limit == "stop_at_ratio" { value - 0.002 } else { value - 1.0 }.max(0.0)
}

fn set_status(torrent: &mut Value, state: &str, met: bool) {
    let held = met && state == "Running";
    let stats = &mut torrent["stats"];
    stats["state"] = json!(state);
    stats["stop_condition_met"] = json!(met);
    stats["is_idling"] = json!(held);
    stats["idling_reason"] = if held { json!("stop_condition_met") } else { Value::Null };
}

impl Rules<'_> {
    /// Applies the rules, cycle after cycle, until one of them does one of these actions or
    /// nothing changes any more. `keep`: last torrent of its tracker, never stopped nor deleted.
    fn follow(&self, mut torrent: Value, until: &[&str], keep: bool) -> Option<Outcome<'_>> {
        let met = get_path(&torrent, "stats.stop_condition_met") == Some(&Value::Bool(true));
        let mut random = RandomCache::with_source(Box::new(|low, _| low));
        let mut steps = Vec::new();
        // Kept while the rules go on: a torrent that is stopped may then be deleted
        let mut outcome = None;
        for _ in 0..MAX_CYCLES {
            let mut changed = false;
            for &(number, rule) in &self.list {
                let action = rule.action.as_str();
                if !is_action_valid(action, &state_of(&torrent))
                    || keep && matches!(action, "stop" | "delete")
                {
                    continue;
                }
                let context = EvalContext { instance: &torrent, defaults: self.defaults };
                if !rule.expr.eval(&context, &mut random, &mut Vec::new()) {
                    continue;
                }
                let acted = match action {
                    "addtags" | "removetags" => change_tags(&mut torrent, rule),
                    "update" => {
                        let Some((key, value)) = assignment(rule, self.defaults) else {
                            continue;
                        };
                        let changed = !same_value(&torrent["config"][key.as_str()], &value);
                        // Another limit from now on: reported on its own
                        if changed && (LIMITS.contains(&key.as_str()) || key == "post_stop_action")
                        {
                            return outcome;
                        }
                        torrent["config"][key.as_str()] = value;
                        changed
                    }
                    "delete" => rule.assign.contains("instance"),
                    _ => {
                        let state = match action {
                            "stop" => "Stopped",
                            "pause" => "Paused",
                            _ => "Running",
                        };
                        torrent["stats"]["state"] = json!(state);
                        true
                    }
                };
                if !acted {
                    continue;
                }
                changed = true;
                if !steps.contains(&number) {
                    steps.push(number);
                }
                if until.contains(&action) {
                    outcome = Some(Outcome { action, rule: number, steps: steps.clone() });
                    if matches!(action, "delete" | "start") {
                        return outcome;
                    }
                }
            }
            if !changed {
                break;
            }
            let state = state_of(&torrent);
            set_status(&mut torrent, &state, met);
        }
        outcome
    }
}

fn change_tags(torrent: &mut Value, rule: &Rule) -> bool {
    let mut tags = tags_of(torrent);
    let before = tags.len();
    let named = split_list(&rule.assign);
    if rule.action == "addtags" {
        for tag in named {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    } else {
        tags.retain(|tag| !named.contains(tag));
    }
    let changed = tags.len() != before;
    torrent["tags"] = json!(tags);
    changed
}

/// Code, deciding rule, setting and action.
type Problem = (&'static str, usize, String, String);

/// The problems found, each one with the rules that acted and the torrents concerned.
#[derive(Default)]
struct Found {
    list: BTreeMap<Problem, (Vec<usize>, Vec<String>)>,
}

impl Found {
    fn add(&mut self, code: &'static str, setting: &str, outcome: &Outcome<'_>, name: String) {
        self.list
            .entry((code, outcome.rule, setting.to_string(), outcome.action.to_string()))
            .or_insert_with(|| (outcome.steps.clone(), Vec::new()))
            .1
            .push(name);
    }

    fn findings(self) -> impl Iterator<Item = Finding> {
        self.list.into_iter().map(|((code, rule, setting, action), (steps, names))| {
            // Started again although its limit is reached: stopped again at once, for ever
            let severity =
                if code == "stop_restarted" { Severity::Error } else { Severity::Warning };
            let mut finding = Finding::new(code, severity, vec![rule])
                .with("setting", setting)
                .with("action", action)
                .with_torrents(names);
            finding.steps = steps;
            finding
        })
    }
}

fn check_torrent(rules: &Rules<'_>, torrent: &Value, keep: bool, found: &mut Found) {
    const ENDS: [&str; 3] = ["stop", "pause", "delete"];
    let after =
        get_path(torrent, "config.post_stop_action").and_then(Value::as_str).unwrap_or("idle");
    let mut ended = false;

    for limit in LIMITS {
        let Some(target) = limit_of(torrent, limit) else {
            continue;
        };
        let mut running = torrent.clone();
        let is_idling = get_path(torrent, "stats.is_idling") == Some(&Value::Bool(true));
        let is_held = get_path(torrent, "stats.stop_condition_met") == Some(&Value::Bool(true));
        if state_of(torrent) != "Running" || is_held || !is_idling {
            set_status(&mut running, "Running", false);
        }

        // Stopped whatever this value is: the limit has nothing to do with it
        let mut start = running.clone();
        set_reached(&mut start, limit, 0.0);
        let always_ended = rules.follow(start, &ENDS, keep).is_some();
        let mut before = running.clone();
        set_reached(&mut before, limit, just_below(limit, target));
        let early = if always_ended { None } else { rules.follow(before, &ENDS, keep) };
        if let Some(outcome) = early {
            if !is_held && reached_by(torrent, limit) < target {
                found.add("stop_early", limit, &outcome, name_of(torrent));
            }
            continue;
        }

        // The app then does the same for every limit
        let stops = after == "stop_seeding";
        if ended || after == "delete_instance" || always_ended && !stops {
            continue;
        }
        set_reached(&mut running, limit, target.max(reached_by(torrent, limit)));
        set_status(&mut running, if stops { "Stopped" } else { "Running" }, true);
        let until: &[&str] = if stops { &["start", "delete"] } else { &ENDS };
        // Only a new start still has to do with the limit when the rules end it in any case
        let outcome = rules.follow(running, until, keep);
        if let Some(outcome) = outcome.filter(|end| !always_ended || end.action == "start") {
            let code = if outcome.action == "start" { "stop_restarted" } else { "stop_replaced" };
            found.add(code, after, &outcome, name_of(torrent));
            ended = true;
        }
    }
}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left.as_f64(), right.as_f64()) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

/// The rules that replace the stop conditions of these torrents.
///
/// `keep_last`: the daemon never stops nor deletes the last torrent of a tracker.
pub fn check(rules: &str, defaults: &Value, torrents: &[Value], keep_last: bool) -> Vec<Finding> {
    let (parsed, _) = parse_rules(rules);
    let sample = fields_of(torrents);
    // The engine skips the others (see `Engine::validate_rule_keys`)
    let list: Vec<(usize, &Rule)> = parsed
        .iter()
        .enumerate()
        .map(|(index, rule)| (index + 1, rule))
        .filter(|(_, rule)| {
            let keys = rule.default_keys.iter().map(String::as_str);
            keys.chain(assigned_default(rule)).all(|key| get_path(defaults, key).is_some())
                && sample
                    .as_ref()
                    .is_none_or(|one| rule.instance_keys.iter().all(|key| has_field(one, key)))
        })
        .collect();
    let rules = Rules { list, defaults };

    let mut findings = Vec::new();
    for &(number, rule) in &rules.list {
        let Some((key, value)) = assignment(rule, defaults).filter(|(key, _)| is_stop_setting(key))
        else {
            continue;
        };
        let names = torrents
            .iter()
            .filter(|torrent| {
                let own = get_path(torrent, &format!("config.{key}")).unwrap_or(&Value::Null);
                !same_value(own, &value)
            })
            .map(name_of)
            .collect();
        findings.push(
            Finding::new("stop_setting", Severity::Warning, vec![number])
                .with("setting", key)
                .with_torrents(names),
        );
    }

    let mut trackers: BTreeMap<String, usize> = BTreeMap::new();
    for torrent in torrents {
        *trackers.entry(announce_of(torrent)).or_default() += 1;
    }
    let mut found = Found::default();
    for torrent in torrents {
        let keep = keep_last && trackers.get(&announce_of(torrent)) == Some(&1);
        check_torrent(&rules, torrent, keep, &mut found);
    }
    findings.extend(found.findings());
    findings.sort_by_key(|finding| finding.severity);
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn torrent(name: &str, config: &Value) -> Value {
        json!({
            "id": name,
            "torrent": { "name": name, "announce": "http://x/1" },
            "config": config,
            "stats": {
                "state": "Running", "ratio": 0.5, "seeders": 5, "leechers": 5,
                "is_idling": false, "idling_reason": null, "stop_condition_met": false,
            },
            "tags": [],
        })
    }

    /// Code, rules, setting, action and number of torrents of a problem.
    type Seen = (String, Vec<usize>, String, String, u64);

    fn found(rules: &str, config: &Value) -> Vec<Seen> {
        let torrents = [torrent("A", config), torrent("B", &json!({ "upload_rate": 5.0 }))];
        check(rules, &json!({ "upload_rate": 50.0 }), &torrents, true)
            .into_iter()
            .map(|finding| {
                let text = |key: &str| {
                    finding.values.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
                };
                let count = finding.values["count"].as_u64().unwrap();
                (finding.code.to_string(), finding.rules, text("setting"), text("action"), count)
            })
            .collect()
    }

    fn one(code: &str, rule: usize, setting: &str, action: &str) -> Vec<Seen> {
        vec![(code.into(), vec![rule], setting.into(), action.into(), 1)]
    }
    #[test]
    fn a_rule_that_changes_a_stop_setting_is_found() {
        let rules = "stats.ratio > 1 | update | config.stop_at_ratio = 3";
        let same = json!({ "stop_at_ratio": 3 });
        // B has no target: it gets one
        assert_eq!(found(rules, &same), one("stop_setting", 1, "stop_at_ratio", ""));
        assert_eq!(found(rules, &json!({ "stop_at_ratio": 2.0 }))[0].4, 2);
        assert_eq!(found("stats.ratio > 1 | update | config.upload_rate = 3", &same), []);
    }

    #[test]
    fn a_rule_that_acts_before_the_limit_is_found() {
        let config = json!({ "stop_at_ratio": 5.0 });
        // Through a tag, at the second cycle
        let rules = "tags = old | delete | instance\nstats.ratio: 2 - 3 | addtags | old";
        assert_eq!(found(rules, &config), one("stop_early", 1, "stop_at_ratio", "delete"));
        // Above the limit, or for another reason
        assert_eq!(found("stats.ratio >= 6 | stop |", &config), []);
        assert_eq!(found("stats.seeders = 5 | stop |", &config), []);
        // The limit already drawn in the range of the torrent is the one that counts
        let mut drawn = torrent("A", &config);
        drawn["stats"]["effective_stop_at_ratio"] = json!(1.9);
        let rule = "stats.ratio >= 2 | pause |";
        assert!(check(rule, &json!({}), &[drawn], true).is_empty());
        assert_eq!(found(rule, &config), one("stop_early", 1, "stop_at_ratio", "pause"));
    }

    #[test]
    fn the_other_limits_are_followed_too() {
        for (limit, field) in [
            ("stop_at_uploaded", "stats.uploaded"),
            ("stop_at_downloaded", "stats.downloaded"),
            ("stop_at_seed_time", "stats.seeding_time.secs"),
        ] {
            let mut torrents = [torrent("A", &json!({ limit: 100 })), torrent("B", &json!({}))];
            for torrent in &mut torrents {
                for limit in LIMITS {
                    set_reached(torrent, limit, 0.0);
                }
            }
            for (value, problems) in [(50, 1), (101, 0)] {
                let rule = format!("{field} >= {value} | pause |");
                let findings = check(&rule, &json!({}), &torrents, true);
                assert_eq!(findings.len(), problems, "{rule}");
            }
        }
    }

    #[test]
    fn the_default_rules_delete_the_torrents_that_should_stay_idle() {
        let rules = crate::DEFAULT_RULES;
        let config = |after: &str| json!({ "stop_at_ratio": 2.0, "post_stop_action": after, "upload_rate": 50.0 });
        assert_eq!(found(rules, &config("idle")), one("stop_replaced", 17, "idle", "delete"));
        assert_eq!(found(rules, &config("stop_seeding")), []);
        assert_eq!(found(rules, &config("delete_instance")), []);
        assert_eq!(found(rules, &json!({ "upload_rate": 50.0 })), []);
    }

    #[test]
    fn a_torrent_started_again_after_its_limit_is_found() {
        let config = json!({ "stop_at_ratio": 2.0, "post_stop_action": "stop_seeding" });
        let rules = "stats.state = Stopped | start |";
        assert_eq!(found(rules, &config), one("stop_restarted", 1, "stop_seeding", "start"));
        let careful = "stats.state = Stopped AND stats.stop_condition_met = false | start |";
        assert_eq!(found(careful, &config), []);
    }

    #[test]
    fn a_limit_set_to_the_value_it_has_hides_nothing() {
        let config = json!({ "stop_at_ratio": 5.0 });
        let rules = "stats.ratio >= 0 | update | config.stop_at_ratio = 5\n\
                     stats.ratio >= 2 | delete | instance";
        let problems = found(rules, &config);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(problems[1..], one("stop_early", 2, "stop_at_ratio", "delete"));
    }

    #[test]
    fn a_restart_is_found_even_when_another_rule_stops_the_torrent() {
        let config = json!({ "stop_at_ratio": 2.0, "post_stop_action": "stop_seeding" });
        let rules = "stats.seeders = 5 AND stats.state = Running | pause |\n\
                     stats.state = Stopped | start |";
        assert_eq!(found(rules, &config), one("stop_restarted", 2, "stop_seeding", "start"));
    }

    #[test]
    fn the_torrents_are_counted_and_the_first_ones_named() {
        let config = json!({
            "stop_at_ratio": 2.0, "stop_at_uploaded": 9_000_000, "stop_at_seed_time": 90_000,
            "upload_rate": 50.0,
        });
        let torrents: Vec<Value> =
            (0..60).map(|number| torrent(&number.to_string(), &config)).collect();
        let findings =
            check(crate::DEFAULT_RULES, &json!({ "upload_rate": 50.0 }), &torrents, true);
        assert_eq!(findings[0].values["count"], json!(60));
        assert_eq!(findings[0].values["names"].as_array().map(Vec::len), Some(50));
    }

    #[test]
    fn the_last_torrent_of_a_tracker_is_kept() {
        let torrents = [torrent("A", &json!({ "stop_at_ratio": 5.0 }))];
        let rules = "stats.ratio >= 2 | delete | instance";
        assert!(check(rules, &json!({}), &torrents, true).is_empty());
        assert_eq!(check(rules, &json!({}), &torrents, false).len(), 1);
    }
}
