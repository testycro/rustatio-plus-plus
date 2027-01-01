//! Log watcher: counts the log lines that match a watcher rule, torrent by torrent, and acts
//! when a rule matched often enough (see [`crate::watch_rules`]).
//!
//! This module is the pure state machine: it never talks to the app, it only says what to do
//! (act on a torrent, undo it). Times are Unix seconds.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use chrono::{Local, TimeZone, Timelike};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::rules::{EvalContext, RandomCache};
use crate::watch_rules::{WatchAction, WatchRule, DEFAULT_DURATION, DEFAULT_WINDOW};

/// Seconds before an action that could not be undone is undone again.
pub const REVERT_RETRY: f64 = 60.0;

/// A line of the log stream of the app.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LogEvent {
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub message: String,
    /// The torrent the line is about. Without it, its name in brackets is all there is.
    #[serde(default)]
    pub instance_id: Option<String>,
}

/// What does not belong to one rule.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// The longest `announce` of the rules: how long an announce is remembered.
    pub announce_timeout: f64,
    /// The app logs its announces (`RUST_LOG` allows INFO): `log.announcing` is only true
    /// during one. Otherwise it is always true.
    pub info_capable: bool,
}

/// What the watcher did to a torrent, to undo it later.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    pub action: WatchAction,
    /// Tags put on the torrent (already resolved).
    pub tags: Vec<String>,
    /// Seconds; 0 = never undone.
    pub duration: f64,
    /// Number of the rule.
    pub rule: usize,
}

/// Tags put by an `addtags` rule. It never keeps the torrent aside: the other rules go on
/// counting, so a rule can tag a torrent and another one pause it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tagged {
    pub rule: usize,
    /// Time the tags were put.
    pub time: f64,
    pub tags: Vec<String>,
    /// Seconds before the tags are removed (> 0: a rule that lasts for good keeps nothing).
    pub duration: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TagState {
    /// Name of the torrent, for the Daemon view.
    pub name: String,
    /// Matches, by `R<rule>: <error>`.
    pub counts: BTreeMap<String, u64>,
    /// Time of the action, 0 when the watcher did nothing to the torrent.
    pub action: f64,
    pub last_count_time: f64,
    /// Time of the last announce seen, whatever the rule. Not saved.
    pub announcing_time: f64,
    /// Start of the announce running for each rule (by number). Not saved.
    pub announces: BTreeMap<usize, f64>,
    /// Strike window of the rule that matched last (seconds), 0 = the built-in value.
    pub window: f64,
    /// Last match of each rule (by number) and its own strike window. A rule that is not there
    /// (state of an earlier version) uses `last_count_time` and `window`.
    pub matches: BTreeMap<usize, (f64, f64)>,
    /// What was done. `None` with `action > 0` comes from an earlier version: a pause with an
    /// `Err` tag.
    pub active: Option<Active>,
    /// Tags of the `addtags` rules, to remove when their time is over.
    pub tagged: Vec<Tagged>,
}

impl TagState {
    /// What is written to the state file.
    fn is_persistent(&self) -> bool {
        self.action > 0.0 || !self.counts.is_empty() || !self.tagged.is_empty()
    }

    /// Forgets the action that kept the torrent aside (and the strikes), keeps the tags.
    fn end_action(&mut self) {
        self.action = 0.0;
        self.active = None;
        self.counts.clear();
        self.last_count_time = 0.0;
        self.window = 0.0;
        self.matches.clear();
    }

    /// When the strikes of a counter are forgotten.
    fn strikes_end(&self, counter: &str) -> f64 {
        let (time, window) = split_counter(counter)
            .and_then(|(rule, _)| self.matches.get(&rule).copied())
            .unwrap_or_else(|| (self.last_count_time, self.window()));
        time + window
    }

    fn window(&self) -> f64 {
        if self.window > 0.0 {
            self.window
        } else {
            DEFAULT_WINDOW
        }
    }

    /// How long the action lasts; 0 = for good.
    fn duration(&self) -> f64 {
        self.active.as_ref().map_or(DEFAULT_DURATION, |active| active.duration)
    }
}

/// A rule reached its number of strikes: what to do.
#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    pub rule: usize,
    pub action: WatchAction,
    pub tags: Vec<String>,
    pub duration: f64,
    pub strikes: u64,
    /// The text of the line that triggered it.
    pub detail: String,
    /// The strikes it comes from, in [`TagState::counts`], and the seconds they last.
    pub counter: String,
    pub window: f64,
}

/// What a log line asks for.
#[derive(Debug, Default, PartialEq)]
pub struct EventOutcome {
    /// A `pause` or `stop`: the torrent is then left alone until it ends.
    pub trigger: Option<Trigger>,
    /// The `addtags` rules that reached their strikes: they do not keep the torrent aside.
    pub tagging: Vec<Trigger>,
    /// The state file must be rewritten.
    pub save: bool,
}

/// An action whose time is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revert {
    /// Id of the torrent (its name when its id is not known).
    pub torrent: String,
    pub action: WatchAction,
    pub tags: Vec<String>,
    /// Number of the rule, 0 when it is not known.
    pub rule: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExpireOutcome {
    pub revert: Vec<Revert>,
    pub save: bool,
}

#[derive(Debug, Default)]
pub struct WatcherState {
    /// By id of the torrent: two torrents can have the same name. By name when the id is not
    /// known (see [`Self::rename`]).
    pub tags: HashMap<String, TagState>,
}

/// `[tag] rest of the message` → (`tag`, `rest`). Brackets can be nested.
pub fn extract_bracket(message: &str) -> Option<(String, String)> {
    let start = message.find('[')?;
    let mut depth = 0_u32;
    for (offset, ch) in message[start..].char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    let tag = message[start + 1..start + offset].trim().to_string();
                    let rest = message[start + offset + 1..].trim().to_string();
                    return Some((tag, rest));
                }
            }
            _ => {}
        }
    }
    // Never closed: everything is the tag
    Some((message[start..].to_string(), String::new()))
}

/// The line without the name of the torrent: the keywords of a rule are not looked for in it.
fn without_name(message: &str, rest: &str) -> String {
    // A bracket never closed: where the name ends is not known
    if rest.is_empty() && !message.trim_end().ends_with(']') {
        return message.to_string();
    }
    let start = message.find('[').unwrap_or(0);
    format!("{}{rest}", &message[..start])
}

/// `1h05`, `3h`, `42min`.
pub fn format_duration(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, mins) => format!("{mins}min"),
        (hrs, 0) => format!("{hrs}h"),
        (hrs, mins) => format!("{hrs}h{mins:02}"),
    }
}

/// Time since midnight of `timestamp`, as [`format_duration`] writes it.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn time_label(timestamp: f64) -> String {
    let moment = Local.timestamp_opt(timestamp as i64, 0).single().unwrap_or_else(Local::now);
    format_duration(u64::from(moment.num_seconds_from_midnight()))
}

/// Name of the tag put on a paused torrent: `Err <time since midnight>`.
pub fn err_tag(timestamp: f64) -> String {
    format!("Err {}", time_label(timestamp))
}

/// Replaces `{time}` in the tags of a rule.
pub fn resolve_tags(templates: &[String], timestamp: f64) -> Vec<String> {
    let label = time_label(timestamp);
    templates.iter().map(|tag| tag.replace("{time}", &label)).collect()
}

/// Replaces the links of an error so that the same error with another URL counts as one.
fn normalize_error(rest: &str) -> String {
    let mut out = String::with_capacity(rest.len());
    let mut remaining = rest;
    while let Some(pos) = remaining.find("http") {
        let tail = &remaining[pos..];
        let is_link = tail.starts_with("http://") || tail.starts_with("https://");
        if is_link {
            out.push_str(&remaining[..pos]);
            out.push_str("<url>");
            let end = tail.find(char::is_whitespace).unwrap_or(tail.len());
            remaining = &tail[end..];
        } else {
            out.push_str(&remaining[..pos + 4]);
            remaining = &remaining[pos + 4..];
        }
    }
    out.push_str(remaining);
    out
}

/// `R<rule>: <error>` → the number of the rule and the error.
fn split_counter(counter: &str) -> Option<(usize, &str)> {
    let (rule, error) = counter.strip_prefix('R')?.split_once(": ")?;
    Some((rule.parse().ok()?, error))
}

/// What the rules read: the torrent (when known) and the line under `log`.
fn context(
    instance: Option<Value>,
    event: &LogEvent,
    tag: &str,
    rest: &str,
    announcing: bool,
) -> Value {
    let mut data = match instance {
        Some(Value::Object(map)) => Value::Object(map),
        _ => json!({}),
    };
    data["log"] = json!({
        "level": event.level.trim().to_ascii_uppercase(),
        "message": event.message,
        "error": rest,
        "torrent": tag,
        "announcing": announcing,
    });
    data
}

fn state_of(instance: Option<&Value>) -> Option<&str> {
    instance.and_then(|i| crate::rules::get_path(i, "stats.state")).and_then(Value::as_str)
}

impl WatcherState {
    /// `log.announcing` for a rule: an announce opened by its `announce_on` words is running.
    fn announcing(state: &TagState, params: &Params, rule: &WatchRule, now: f64) -> bool {
        if !params.info_capable {
            return true;
        }
        state.announces.get(&rule.number).is_some_and(|start| now - start <= rule.announce)
    }

    fn end_announce(state: &mut TagState, rule: usize) {
        state.announces.remove(&rule);
        state.announcing_time = state.announces.values().copied().fold(0.0, f64::max);
    }

    /// Takes one log line into account. `instance` gives the torrent the line is about, when
    /// it is known (a paused or stopped torrent is left alone).
    #[allow(clippy::too_many_arguments)]
    pub fn on_event(
        &mut self,
        event: &LogEvent,
        instance: &dyn Fn(&str) -> Option<Value>,
        rules: &[WatchRule],
        params: &Params,
        now: f64,
    ) -> EventOutcome {
        let Some((tag, rest)) = extract_bracket(&event.message) else {
            return EventOutcome::default();
        };
        if tag.is_empty() {
            return EventOutcome::default();
        }
        let torrent = instance(&tag);
        if matches!(state_of(torrent.as_ref()), Some("Paused" | "Stopping" | "Stopped")) {
            return EventOutcome::default();
        }
        let key = event.instance_id.clone().unwrap_or_else(|| tag.clone());
        if self.tags.get(&key).is_some_and(|state| state.action > 0.0) {
            return EventOutcome::default();
        }

        let state = self.tags.entry(key.clone()).or_default();
        state.name.clone_from(&tag);
        let lower = without_name(&event.message, &rest).to_lowercase();
        let is_info = event.level.to_lowercase().contains("info");

        let mut ctx_data = context(torrent, event, &tag, &rest, false);
        let defaults = json!({});
        let mut cache = RandomCache::default();
        let error = normalize_error(&rest);

        let mut outcome = EventOutcome::default();
        for rule in rules {
            // The keywords of the rule: an INFO line opens an announce or forgets the strikes
            if is_info && rule.starts_announce(&lower) {
                state.announces.insert(rule.number, now);
                state.announcing_time = now;
                continue;
            }
            if is_info && rule.resets(&lower) {
                let prefix = format!("R{}: ", rule.number);
                let before = state.counts.len();
                state.counts.retain(|key, _| !key.starts_with(&prefix));
                outcome.save |= state.counts.len() != before;
                Self::end_announce(state, rule.number);
                continue;
            }

            // Its tags are on: the rule waits for them to be removed
            if rule.action == WatchAction::AddTags
                && state.tagged.iter().any(|tagged| tagged.rule == rule.number)
            {
                continue;
            }

            ctx_data["log"]["announcing"] = json!(Self::announcing(state, params, rule, now));
            let ctx = EvalContext { instance: &ctx_data, defaults: &defaults };
            if !rule.expr.eval(&ctx, &mut cache, &mut Vec::new()) {
                continue;
            }
            let counter = format!("R{}: {error}", rule.number);
            let count = {
                let count = state.counts.entry(counter.clone()).or_insert(0);
                *count += 1;
                *count
            };
            state.last_count_time = now;
            state.window = rule.window;
            state.matches.insert(rule.number, (now, rule.window));
            outcome.save = true;
            // An error ends the announce it belongs to
            Self::end_announce(state, rule.number);

            let strikes = rule.strikes.max(1);
            if rule.action == WatchAction::AddTags {
                if count >= strikes {
                    let tags = resolve_tags(&rule.tag_templates(), now);
                    // Strikes start again; nothing is kept aside
                    let prefix = format!("R{}: ", rule.number);
                    state.counts.retain(|key, _| !key.starts_with(&prefix));
                    if rule.duration > 0.0 {
                        state.tagged.push(Tagged {
                            rule: rule.number,
                            time: now,
                            tags: tags.clone(),
                            duration: rule.duration,
                        });
                    }
                    outcome.tagging.push(Trigger {
                        rule: rule.number,
                        action: rule.action,
                        tags,
                        duration: rule.duration,
                        strikes,
                        detail: rest.clone(),
                        counter,
                        window: rule.window,
                    });
                }
            } else if outcome.trigger.is_none() && count >= strikes {
                let duration = rule.duration;
                let tags = resolve_tags(&rule.tag_templates(), now);
                state.action = now;
                state.active = Some(Active {
                    action: rule.action,
                    tags: tags.clone(),
                    duration,
                    rule: rule.number,
                });
                outcome.trigger = Some(Trigger {
                    rule: rule.number,
                    action: rule.action,
                    tags,
                    duration,
                    strikes,
                    detail: rest.clone(),
                    counter,
                    window: rule.window,
                });
            }
        }
        let forgotten = state.action == 0.0
            && state.counts.is_empty()
            && state.announces.is_empty()
            && state.tagged.is_empty();
        // Nothing to undo: the torrent is watched again right away
        let for_good = outcome.trigger.as_ref().is_some_and(|trigger| trigger.duration <= 0.0);
        if for_good && !state.tagged.is_empty() {
            state.end_action();
        } else if forgotten || for_good {
            self.tags.remove(&key);
        }
        outcome
    }

    /// Ends the strikes and the actions that are old enough. `known` are the ids of the
    /// torrents that exist.
    #[allow(clippy::float_cmp)]
    pub fn expire(&mut self, known: &HashSet<String>, params: &Params, now: f64) -> ExpireOutcome {
        let mut outcome = ExpireOutcome::default();
        let mut removed = Vec::new();

        for (tag, state) in &mut self.tags {
            let had_data = state.is_persistent();
            let announce_recent = state.announcing_time > 0.0
                && now - state.announcing_time <= params.announce_timeout;

            if !known.contains(tag) {
                // Torrent gone: keep it only while an announce is still fresh
                if !announce_recent {
                    removed.push(tag.clone());
                    outcome.save |= had_data;
                }
                continue;
            }

            if state.announcing_time > 0.0 && !announce_recent {
                state.announcing_time = 0.0;
                state.announces.clear();
            }

            if state.action == 0.0 && state.last_count_time > 0.0 {
                // Each rule has its own window
                let over: Vec<String> = state
                    .counts
                    .keys()
                    .filter(|counter| now > state.strikes_end(counter))
                    .cloned()
                    .collect();
                for counter in &over {
                    state.counts.remove(counter);
                }
                let last_over = now - state.last_count_time > state.window();
                if state.counts.is_empty() && (last_over || !over.is_empty()) {
                    state.last_count_time = 0.0;
                    state.window = 0.0;
                    state.matches.clear();
                    outcome.save = true;
                }
                outcome.save |= !over.is_empty();
            }

            let before = state.tagged.len();
            state.tagged.retain(|tagged| {
                let over = now - tagged.time > tagged.duration;
                if over {
                    outcome.revert.push(Revert {
                        torrent: tag.clone(),
                        action: WatchAction::AddTags,
                        tags: tagged.tags.clone(),
                        rule: tagged.rule,
                    });
                }
                !over
            });
            outcome.save |= state.tagged.len() != before;

            let duration = state.duration();
            if state.action > 0.0 && duration > 0.0 && now - state.action > duration {
                let revert = state.active.as_ref().map_or_else(
                    || Revert {
                        torrent: tag.clone(),
                        action: WatchAction::Pause,
                        tags: vec![err_tag(state.action)],
                        rule: 0,
                    },
                    |active| Revert {
                        torrent: tag.clone(),
                        action: active.action,
                        tags: active.tags.clone(),
                        rule: active.rule,
                    },
                );
                outcome.revert.push(revert);
                if state.tagged.is_empty() {
                    removed.push(tag.clone());
                } else {
                    state.end_action();
                }
                outcome.save |= had_data;
                continue;
            }

            let empty = state.action == 0.0
                && state.tagged.is_empty()
                && state.announcing_time == 0.0
                && state.counts.values().all(|count| *count == 0);
            if empty {
                removed.push(tag.clone());
                outcome.save |= had_data;
            }
        }

        for tag in removed {
            self.tags.remove(&tag);
        }
        outcome
    }

    /// What a rule asked could not be done: the torrent is watched as before, with its strikes, and
    /// the next error tries again.
    pub fn action_failed(&mut self, key: &str, name: &str, trigger: &Trigger, now: f64) {
        let state = self.tags.entry(key.to_string()).or_default();
        state.name = name.to_string();
        if trigger.action == WatchAction::AddTags {
            state.tagged.retain(|tagged| tagged.rule != trigger.rule);
        } else {
            state.action = 0.0;
            state.active = None;
        }
        state.counts.insert(trigger.counter.clone(), trigger.strikes);
        state.last_count_time = now;
        state.window = trigger.window;
        state.matches.insert(trigger.rule, (now, trigger.window));
    }

    /// An action could not be undone (the app did not answer): it goes on for [`REVERT_RETRY`],
    /// then [`Self::expire`] asks for it again.
    pub fn revert_failed(&mut self, revert: Revert, name: &str, now: f64) {
        let Revert { torrent, action, tags, rule } = revert;
        let state = self.tags.entry(torrent).or_default();
        state.name = name.to_string();
        if action == WatchAction::AddTags {
            state.tagged.push(Tagged { rule, time: now, tags, duration: REVERT_RETRY });
        } else if state.action == 0.0 {
            state.action = now;
            state.active = Some(Active { action, tags, duration: REVERT_RETRY, rule });
        }
    }

    /// The rules changed place: what is kept under the number of a rule follows it. `moved` gives
    /// the new number of each rule that still exists; the strikes of the others are forgotten,
    /// what they did is still undone in time. `true` when something changed.
    pub fn renumber(&mut self, moved: &BTreeMap<usize, usize>) -> bool {
        let mut changed = false;
        for state in self.tags.values_mut() {
            let before = state.clone();
            let counts = std::mem::take(&mut state.counts);
            state.counts = counts
                .into_iter()
                .filter_map(|(counter, count)| {
                    // Not one of ours (an earlier version): kept as it is
                    let Some((rule, error)) = split_counter(&counter) else {
                        return Some((counter, count));
                    };
                    Some((format!("R{}: {error}", moved.get(&rule)?), count))
                })
                .collect();
            state.matches = std::mem::take(&mut state.matches)
                .into_iter()
                .filter_map(|(rule, last)| Some((*moved.get(&rule)?, last)))
                .collect();
            state.announces = std::mem::take(&mut state.announces)
                .into_iter()
                .filter_map(|(rule, start)| Some((*moved.get(&rule)?, start)))
                .collect();
            let rules = state.tagged.iter_mut().map(|tagged| &mut tagged.rule);
            for rule in rules.chain(state.active.as_mut().map(|active| &mut active.rule)) {
                *rule = moved.get(rule).copied().unwrap_or(0);
            }
            changed |= *state != before;
        }
        changed
    }

    /// Files under its id what was kept under the name of a torrent (state of an earlier version).
    pub fn rename(&mut self, name: &str, id: &str) {
        if let Some(mut state) = self.tags.remove(name) {
            state.name = name.to_string();
            self.tags.entry(id.to_string()).or_insert(state);
        }
    }

    /// Forgets a torrent's strikes. Returns what the watcher had done to it, if anything.
    pub fn clear(&mut self, tag: &str) -> Option<TagState> {
        self.tags.remove(tag)
    }

    /// What the Daemon view shows.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn snapshot(&self, params: &Params, now: f64) -> Value {
        let left = |end: f64| (end - now).max(0.0) as u64;
        let mut tags = serde_json::Map::new();
        for (tag, state) in &self.tags {
            let action = state.active.as_ref().map_or(WatchAction::Pause, |a| a.action);
            let (status, time_left) = if state.action > 0.0 {
                let status = match action {
                    WatchAction::Pause => "paused",
                    WatchAction::Stop => "stopped",
                    WatchAction::AddTags => "tagged",
                };
                (status, left(state.action + state.duration()))
            } else if let Some(end) =
                state.tagged.iter().map(|tagged| tagged.time + tagged.duration).reduce(f64::min)
            {
                ("tagged", left(end))
            } else if state.announcing_time > 0.0 {
                ("announce", left(state.announcing_time + params.announce_timeout))
            } else if state.last_count_time > 0.0 {
                let last = state.last_count_time + state.window();
                let ends = state.counts.keys().map(|counter| state.strikes_end(counter));
                ("observing", left(ends.reduce(f64::max).unwrap_or(last)))
            } else {
                ("observing", 0)
            };
            tags.insert(
                tag.clone(),
                json!({
                    "name": if state.name.is_empty() { tag } else { &state.name },
                    "errors": state.counts,
                    "total_strikes": state.counts.values().sum::<u64>(),
                    "status": status,
                    "time_left": time_left,
                    "announce_ts": state.announcing_time,
                    "rule": state.active.as_ref().map(|a| a.rule)
                        .or_else(|| state.tagged.first().map(|t| t.rule)),
                    "action_tags": state.active.as_ref().map(|a| a.tags.clone())
                        .or_else(|| state.tagged.first().map(|t| t.tags.clone())),
                }),
            );
        }
        json!({ "state": tags })
    }

    /// The content of the state file.
    pub fn to_json(&self) -> Value {
        let tags: serde_json::Map<String, Value> = self
            .tags
            .iter()
            .filter(|(_, state)| state.is_persistent())
            .map(|(tag, state)| {
                let mut data = json!({
                    "name": state.name,
                    "counts": state.counts,
                    "action": state.action,
                    "last_count_time": state.last_count_time,
                    "window": state.window,
                });
                if !state.matches.is_empty() {
                    data["matches"] = json!(state.matches);
                }
                if !state.tagged.is_empty() {
                    data["tagged"] = json!(state
                        .tagged
                        .iter()
                        .map(|t| json!({
                            "rule": t.rule, "time": t.time, "tags": t.tags, "duration": t.duration
                        }))
                        .collect::<Vec<_>>());
                }
                if let Some(active) = &state.active {
                    data["active"] = json!({
                        "action": active.action.as_str(),
                        "tags": active.tags,
                        "duration": active.duration,
                        "rule": active.rule,
                    });
                }
                (tag.clone(), data)
            })
            .collect();
        Value::Object(tags)
    }

    pub fn from_json(value: &Value) -> Self {
        let mut tags = HashMap::new();
        for (tag, data) in value.as_object().into_iter().flatten() {
            let counts = data.get("counts").and_then(Value::as_object).map_or_default(|map| {
                map.iter().filter_map(|(k, v)| v.as_u64().map(|n| (k.clone(), n))).collect()
            });
            let number = |key: &str| data.get(key).and_then(Value::as_f64).unwrap_or(0.0);
            let active = data.get("active").and_then(|active| {
                Some(Active {
                    action: WatchAction::parse(active.get("action")?.as_str()?)?,
                    tags: active.get("tags").and_then(Value::as_array).map_or_default(|items| {
                        items.iter().filter_map(Value::as_str).map(str::to_string).collect()
                    }),
                    duration: active.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                    rule: active
                        .get("rule")
                        .and_then(Value::as_u64)
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(0),
                })
            });
            let tagged = data.get("tagged").and_then(Value::as_array).map_or_default(|items| {
                items
                    .iter()
                    .map(|item| Tagged {
                        rule: item
                            .get("rule")
                            .and_then(Value::as_u64)
                            .and_then(|n| usize::try_from(n).ok())
                            .unwrap_or(0),
                        time: item.get("time").and_then(Value::as_f64).unwrap_or(0.0),
                        tags: item.get("tags").and_then(Value::as_array).map_or_default(|tags| {
                            tags.iter().filter_map(Value::as_str).map(str::to_string).collect()
                        }),
                        duration: item.get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                    })
                    .collect()
            });
            tags.insert(
                tag.clone(),
                TagState {
                    name: data.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                    counts,
                    action: number("action"),
                    last_count_time: number("last_count_time"),
                    announcing_time: 0.0,
                    announces: BTreeMap::new(),
                    window: number("window"),
                    matches: data
                        .get("matches")
                        .and_then(|matches| BTreeMap::deserialize(matches).ok())
                        .unwrap_or_default(),
                    active,
                    tagged,
                },
            );
        }
        Self { tags }
    }

    /// Loads the state file; a missing or broken file gives an empty state.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map_or_default(|value| Self::from_json(&value))
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_json().to_string())
    }
}

#[cfg(test)]
mod tests;
