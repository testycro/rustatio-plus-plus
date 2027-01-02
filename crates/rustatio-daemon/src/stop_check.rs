//! Looks for rules that replace the stop conditions of the torrents, without running them.
//!
//! The rest of [`crate::rule_check`] studies the rules alone. Here they are applied to the
//! torrents of the app, with their own stop conditions, before each limit then once it is reached.
//! Everything that changes by itself (peers, rates, ratio, times...) takes every value the rules
//! tell apart, from one cycle to the next, and the torrent keeps the tags and the settings the
//! rules give it on the way. What is found can happen, not always.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{
    assignment, build_with, path_of, term_answer, terms_of, Dice, Finding, Input, Model, Severity,
    Status, Torrent, DRAWS, LIMIT, LIMIT_SETTINGS, NO_LEECHERS, NO_SEEDERS, RUNNING, STOPPED,
};
use crate::engine::{
    announce_of, assigned_default, fields_of, id_of, info_hash_hex, name_of, tags_of,
};
use crate::rules::{get_path, has_field, parse_rules, Cmp, Rule, Term};

/// Situations tried at each step; a sample is taken above.
const MAX_SITUATIONS: usize = 3_000;
/// Different states (tags and settings given by the rules) followed for one torrent.
const MAX_STATES: usize = 1_000;
/// Cycles played in all: beyond, the check stops and says so.
const MAX_CYCLES: usize = 3_000_000;
/// The same as [`MAX_STATES`] for a full check, which has no other limit than its time: it only
/// protects the memory.
const MAX_FULL_STATES: usize = 200_000;
/// A full check looks at the clock once every this many steps.
const CLOCK_STEPS: usize = 1_024;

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

/// What only grows while a torrent runs, and the limit that stops it.
const GROWING: [(&str, &str); 10] = [
    ("stats.ratio", "stop_at_ratio"),
    ("stats.session_ratio", "stop_at_ratio"),
    ("stats.uploaded", "stop_at_uploaded"),
    ("stats.session_uploaded", "stop_at_uploaded"),
    ("stats.downloaded", "stop_at_downloaded"),
    ("stats.session_downloaded", "stop_at_downloaded"),
    ("stats.seeding_time", "stop_at_seed_time"),
    ("stats.elapsed_time", "stop_at_seed_time"),
    ("stats.session_time", "stop_at_seed_time"),
    ("stats.announce_count", ""),
];

/// Given by the settings of the torrent, not by what it goes through.
const FIXED: [&str; 2] = ["stats.effective_stop_at_ratio", "stats.post_stop_action"];

/// Code, number of the rule and setting: what makes two conflicts the same.
type Problem = (&'static str, usize, String);

/// What the check found. `complete`: every situation was tried.
pub struct Checked {
    pub findings: Vec<Finding>,
    pub complete: bool,
}

/// A full check as seen from outside: how far it is, and how to stop it.
pub struct Progress {
    /// Longest duration: what is left is then checked the quick way.
    time: Duration,
    stopped: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}

impl Progress {
    pub const fn new(time: Duration) -> Self {
        Self {
            time,
            stopped: AtomicBool::new(false),
            done: AtomicUsize::new(0),
            total: AtomicUsize::new(0),
        }
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Groups of torrents already checked, and their number.
    pub fn steps(&self) -> (usize, usize) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
}

/// The settings of the "Stop conditions" panel.
pub fn stop_settings() -> impl Iterator<Item = &'static str> {
    LIMIT_SETTINGS.into_iter().chain(OTHER_SETTINGS)
}

/// A time can be written with or without its `.secs`.
fn base_of(path: &str) -> &str {
    path.strip_suffix(".secs").unwrap_or(path)
}

/// The limit of what grows, `None` for another field.
fn limit_on(path: &str) -> Option<&'static str> {
    GROWING.iter().find(|(known, _)| *known == base_of(path)).map(|(_, limit)| *limit)
}

fn value_of(torrent: &Value, path: &str) -> Value {
    let value = get_path(torrent, path).cloned().unwrap_or(Value::Null);
    // A duration is an object: its seconds are what the rules compare
    value.get("secs").cloned().unwrap_or(value)
}

fn number_of(torrent: &Value, path: &str) -> f64 {
    value_of(torrent, path).as_f64().unwrap_or_default()
}

/// The limit of this torrent. The ratio is the one drawn when it is randomized.
fn limit_of(torrent: &Value, limit: &str) -> Option<f64> {
    let config = get_path(torrent, &format!("config.{limit}"))?.as_f64()?;
    let drawn = (limit == "stop_at_ratio")
        .then(|| get_path(torrent, "stats.effective_stop_at_ratio").and_then(Value::as_f64))
        .flatten();
    Some(drawn.unwrap_or(config))
}

/// Just under the limit: the app does not stop the torrent yet.
fn just_below(limit: &str, value: f64) -> f64 {
    if limit == "stop_at_ratio" { value - 0.002 } else { value - 1.0 }.max(0.0)
}

fn is_complete(torrent: &Value) -> bool {
    number_of(torrent, "stats.left") == 0.0
}

/// Is this limit already reached?
fn is_passed(torrent: &Value, limit: &str, value: f64) -> bool {
    let path = match limit {
        "stop_at_ratio" => "stats.ratio",
        "stop_at_uploaded" => "stats.uploaded",
        "stop_at_downloaded" => "stats.downloaded",
        _ => "stats.seeding_time",
    };
    number_of(torrent, path) >= value
}

/// The limit that stops this field for this torrent.
fn bound_of(torrent: &Value, path: &str) -> Option<(&'static str, f64)> {
    let limit = limit_on(path)?;
    // The time spent downloading is not seed time
    if base_of(path) == "stats.elapsed_time" && !is_complete(torrent) {
        return None;
    }
    limit_of(torrent, limit).map(|value| (limit, value))
}

/// Where a field starts from: what belongs to the session goes back to 0.
fn start_of(torrent: &Value, path: &str) -> f64 {
    let restarts = path.starts_with("stats.session_") || path == "stats.announce_count";
    if restarts {
        0.0
    } else {
        number_of(torrent, path)
    }
}

/// The rules ready to be applied, and how to find the value of a torrent among those they tell
/// apart.
struct Study<'a> {
    model: Model,
    /// Setting changed by each rule, and its new value.
    changes: Vec<Option<(String, Value)>>,
    /// Fields read by each rule.
    reads: Vec<Vec<String>>,
    terms: Vec<Vec<&'a Term>>,
    answers: Vec<HashMap<Vec<bool>, usize>>,
    defaults: &'a Value,
    /// A threshold is drawn at random.
    draws: usize,
    /// Fields that never go down, when the rules only compare them with < and >.
    rising: Vec<bool>,
}

impl<'a> Study<'a> {
    fn new(input: &Input<'a>, rules: &[(usize, &'a Rule)], torrents: &[Value]) -> Self {
        let mut by_path: BTreeMap<String, Vec<&Term>> = BTreeMap::new();
        let mut reads = Vec::new();
        let mut draws = 1;
        for (_, rule) in rules {
            let mut terms = Vec::new();
            terms_of(&rule.expr, &mut terms);
            reads.push(terms.iter().map(|term| path_of(term).to_string()).collect());
            for term in terms {
                if matches!(term, Term::Range { .. }) {
                    draws = DRAWS.len();
                }
                by_path.entry(path_of(term).to_string()).or_default().push(term);
            }
        }

        let mut seen = BTreeMap::new();
        for path in by_path.keys() {
            let mut values = HashSet::new();
            for torrent in torrents {
                if limit_on(path).is_none() {
                    values.insert(value_of(torrent, path));
                    continue;
                }
                values.insert(json!(0.0));
                values.insert(json!(start_of(torrent, path)));
                if let Some((limit, value)) = bound_of(torrent, path) {
                    values.extend([json!(just_below(limit, value)), json!(value)]);
                }
            }
            let mut values: Vec<Value> = values.into_iter().collect();
            values.sort_by_cached_key(Value::to_string);
            seen.insert(path.clone(), values);
        }

        let model = build_with(input, rules, &seen);
        let terms: Vec<Vec<&Term>> = model
            .vars
            .iter()
            .map(|var| by_path.get(&var.path).cloned().unwrap_or_default())
            .collect();
        let mut study = Self {
            model,
            changes: rules
                .iter()
                .map(|(_, rule)| {
                    (rule.action == "update").then(|| assignment(rule, input.defaults)).flatten()
                })
                .collect(),
            reads,
            terms,
            answers: Vec::new(),
            defaults: input.defaults,
            draws,
            rising: Vec::new(),
        };
        study.rising = (0..study.model.vars.len()).map(|var| study.is_rising(var)).collect();
        study.answers = (0..study.model.vars.len())
            .map(|var| {
                let values = study.model.vars[var].values.iter().enumerate();
                values.map(|(index, value)| (study.signature(var, value), index)).collect()
            })
            .collect();
        study
    }

    fn is_rising(&self, var: usize) -> bool {
        let path = &self.model.vars[var].path;
        // What belongs to the session starts again from 0
        limit_on(path).is_some()
            && !path.contains("session")
            && path != "stats.announce_count"
            && self.terms[var].iter().all(|term| match term {
                Term::Range { .. } => true,
                Term::Number { op, .. } => !matches!(op, Cmp::Eq | Cmp::Ne),
                _ => false,
            })
    }

    /// Can this field go from one value to the other? Only a running torrent makes progress.
    fn can_move(&self, torrent: &Torrent, var: usize, to: usize) -> bool {
        let from = torrent.vars[var];
        if from == to || !self.rising[var] {
            return true;
        }
        let number = |index: usize| self.model.vars[var].values[index].as_f64();
        let moves = torrent.status.state == RUNNING || torrent.status.limit;
        moves && number(from) < number(to)
    }

    fn signature(&self, var: usize, value: &Value) -> Vec<bool> {
        let path = &self.model.vars[var].path;
        self.terms[var]
            .iter()
            .flat_map(|term| {
                (0..DRAWS.len()).map(|draw| term_answer(term, path, value, self.defaults, draw))
            })
            .collect()
    }

    /// The value the rules cannot tell from this one.
    fn index(&self, var: usize, value: &Value) -> usize {
        self.answers[var].get(&self.signature(var, value)).copied().unwrap_or(0)
    }

    fn start(&self, torrent: &Value) -> Torrent {
        let tags = tags_of(torrent);
        let hash = info_hash_hex(torrent);
        let vars = self.model.vars.iter().enumerate().map(|(var, field)| {
            match field.path.strip_prefix("torrent.info_hash = ") {
                Some(hex) => usize::from(hex == hash),
                None if limit_on(&field.path).is_some() => self.index(var, &json!(0.0)),
                None => self.index(var, &value_of(torrent, &field.path)),
            }
        });
        Torrent {
            vars: vars.collect(),
            tags: self.model.tags.iter().map(|tag| tags.contains(&tag.name)).collect(),
            status: Status { state: RUNNING, reason: 0, met: false, limit: false },
            idling: false,
        }
    }

    /// The values of a field that grows, from now until its limit.
    fn growth(&self, torrent: &Value, var: usize) -> Vec<usize> {
        let field = &self.model.vars[var];
        let first = start_of(torrent, &field.path);
        let last = bound_of(torrent, &field.path)
            .map_or(f64::INFINITY, |(limit, value)| just_below(limit, value));
        let mut list: BTreeSet<usize> = (0..field.values.len())
            .filter(|&index| {
                field.values[index].as_f64().is_some_and(|value| first <= value && value <= last)
            })
            .collect();
        list.insert(self.index(var, &json!(first)));
        if last.is_finite() && last > first {
            list.insert(self.index(var, &json!(last)));
        }
        list.into_iter().collect()
    }

    /// Settings of the torrent that the rules would replace: what follows has other limits, and
    /// the change is reported on its own.
    fn replaced(&self, torrent: &Value) -> Vec<bool> {
        self.changes
            .iter()
            .map(|change| {
                change.as_ref().is_some_and(|(key, value)| {
                    (LIMIT_SETTINGS.contains(&key.as_str()) || key == "post_stop_action")
                        && !same_value(&value_of(torrent, &format!("config.{key}")), value)
                })
            })
            .collect()
    }
}

/// What changes by itself: the values each field can take, and why the torrent can be idle.
#[derive(Clone)]
struct Around {
    fields: Vec<(usize, Vec<usize>)>,
    reasons: Vec<usize>,
}

impl Around {
    fn set(&mut self, var: usize, values: Vec<usize>) {
        if let Some(field) = self.fields.iter_mut().find(|(known, _)| *known == var) {
            field.1 = values;
        }
    }

    /// Every situation, as the value of each field then the reason. `false`: only a sample.
    fn situations(&self, most: usize) -> (impl Iterator<Item = Vec<usize>> + '_, bool) {
        let sizes: Vec<usize> = self
            .fields
            .iter()
            .map(|(_, values)| values.len())
            .chain([self.reasons.len()])
            .collect();
        let total = sizes
            .iter()
            .try_fold(1_usize, |total, size| total.checked_mul(*size))
            .filter(|total| *total <= most);
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let list = (0..total.unwrap_or(most)).map(move |mut number| {
            let mut digit = |size: usize| {
                if total.is_none() {
                    return dice.below(size);
                }
                let digit = number % size;
                number /= size;
                digit
            };
            let mut situation: Vec<usize> =
                self.fields.iter().map(|(_, values)| values[digit(values.len())]).collect();
            situation.push(self.reasons[digit(self.reasons.len())]);
            situation
        });
        (list, total.is_some())
    }
}

/// A rule that ends the torrent (or starts it again), and how it gets there.
#[derive(Clone)]
struct End {
    rule: usize,
    steps: Vec<usize>,
    /// The torrent at the last cycle, and the rules that acted in it.
    torrent: Torrent,
    acted: Vec<usize>,
}

/// The states already met. A torrent that can still make progress does all that the same one further
/// on can do: the second is not followed.
#[derive(Default)]
struct Seen(HashMap<Torrent, Vec<Torrent>>);

impl Seen {
    fn is_new(&mut self, study: &Study<'_>, torrent: &Torrent) -> bool {
        let rising = || (0..study.rising.len()).filter(|&var| study.rising[var]);
        let mut alike = torrent.clone();
        for var in rising() {
            alike.vars[var] = 0;
        }
        let known = self.0.entry(alike).or_default();
        if known
            .iter()
            .any(|other| rising().all(|var| study.can_move(other, var, torrent.vars[var])))
        {
            return false;
        }
        known.push(torrent.clone());
        true
    }
}

struct Search<'s, 'a> {
    study: &'s Study<'a>,
    replaced: &'s [bool],
    around: &'s Around,
    /// Actions looked for.
    until: &'s [&'s str],
    /// Rules that have nothing to do with the limit, or already reported: not followed.
    skipped: &'s BTreeSet<usize>,
}

/// A torrent followed by [`Search`]: where it comes from, and the rules that acted.
struct State {
    torrent: Torrent,
    steps: Vec<usize>,
    ended: bool,
}

impl Search<'_, '_> {
    /// Follows the torrents in every situation. Returns the rules that end them, and the states
    /// they can be in before that.
    fn run(&self, starts: &[Torrent], budget: &mut Budget<'_>) -> (Vec<End>, Vec<Torrent>) {
        budget.complete &= self.around.situations(budget.situations).1;
        let mut ends: BTreeMap<usize, End> = BTreeMap::new();
        let mut seen = Seen::default();
        for torrent in starts {
            seen.is_new(self.study, torrent);
        }
        let mut states: Vec<State> = starts
            .iter()
            .map(|torrent| State { torrent: torrent.clone(), steps: Vec::new(), ended: false })
            .collect();
        let mut next = 0;
        while next < states.len() {
            for situation in self.around.situations(budget.situations).0 {
                if !budget.has_time() {
                    next = states.len();
                    break;
                }
                let Some(now) = self.place(&states[next].torrent, &situation) else {
                    continue;
                };
                for draw in 0..self.study.draws {
                    if !budget.spend() {
                        next = states.len();
                        break;
                    }
                    let Some(mut state) = self.cycle(&states[next], &now, draw, &mut ends) else {
                        continue;
                    };
                    // What changes by itself is not part of the state
                    let fields = self.around.fields.iter().map(|(var, _)| *var);
                    for var in fields.filter(|&var| !self.study.rising[var]) {
                        state.torrent.vars[var] = 0;
                    }
                    if !state.torrent.status.limit {
                        state.torrent.status.reason = 0;
                        state.torrent.idling = false;
                    }
                    if !seen.is_new(self.study, &state.torrent) {
                        continue;
                    }
                    if states.len() >= budget.states {
                        budget.complete = false;
                        continue;
                    }
                    states.push(state);
                }
                if next >= states.len() {
                    break;
                }
            }
            next += 1;
        }

        let free = states.into_iter().filter(|state| !state.ended).map(|state| state.torrent);
        (ends.into_values().collect(), free.collect())
    }

    /// The torrent in this situation, `None` when the app cannot show it.
    fn place(&self, torrent: &Torrent, situation: &[usize]) -> Option<Torrent> {
        let mut now = torrent.clone();
        for ((var, _), value) in self.around.fields.iter().zip(situation) {
            if !self.study.can_move(torrent, *var, *value) {
                return None;
            }
            now.vars[*var] = *value;
        }
        let reason = situation.last().copied().unwrap_or(0);
        if now.status.state == RUNNING && !now.status.limit {
            now.status.reason = reason;
            now.idling = reason != 0;
        } else if reason != 0 {
            return None;
        }
        self.study.model.is_possible(&now).then_some(now)
    }

    /// One cycle. `None` when there is nothing to follow after it.
    fn cycle(
        &self,
        from: &State,
        now: &Torrent,
        draw: usize,
        ends: &mut BTreeMap<usize, End>,
    ) -> Option<State> {
        let mut torrent = now.clone();
        let cycle = self.study.model.cycle(&mut torrent, draw);
        let mut steps = from.steps.clone();
        let mut ended = from.ended;
        let mut acted = Vec::new();
        for (rule, changed) in cycle.acted {
            if self.replaced[rule] {
                return None;
            }
            if !changed {
                continue;
            }
            acted.push(rule);
            if !steps.contains(&rule) {
                steps.push(rule);
            }
            let action = self.study.model.rules[rule].action.as_str();
            if !self.until.contains(&action) {
                continue;
            }
            if self.skipped.contains(&rule) {
                return None;
            }
            ended = true;
            ends.entry(rule).or_insert_with(|| End {
                rule,
                steps: steps.clone(),
                torrent: now.clone(),
                acted: acted.clone(),
            });
            if matches!(action, "start" | "delete") {
                return None;
            }
        }
        Some(State { torrent, steps, ended })
    }
}

/// Stopped then deleted: only the deletion is told, with the rules before it.
fn told(study: &Study<'_>, mut ends: Vec<End>) -> Vec<End> {
    let deletes = |rule: usize| study.model.rules[rule].action == "delete";
    let on_the_way: BTreeSet<usize> = ends
        .iter()
        .filter(|end| deletes(end.rule))
        .flat_map(|end| end.steps.iter().copied())
        .collect();
    ends.retain(|end| deletes(end.rule) || !on_the_way.contains(&end.rule));
    ends
}

/// What a search may still use.
struct Budget<'p> {
    situations: usize,
    states: usize,
    /// Cycles.
    left: usize,
    /// Kept for what follows the limit.
    kept: usize,
    /// Full check: until when, first before the limit, then after it.
    clock: Option<(&'p Progress, Instant, Instant)>,
    steps: usize,
    complete: bool,
}

impl<'p> Budget<'p> {
    const fn quick(cycles: usize) -> Self {
        Self {
            situations: MAX_SITUATIONS,
            states: MAX_STATES,
            left: cycles - cycles / 2,
            kept: cycles / 2,
            clock: None,
            steps: 0,
            complete: true,
        }
    }

    fn full(progress: &'p Progress, time: Duration) -> Self {
        let now = Instant::now();
        Self {
            situations: usize::MAX,
            states: MAX_FULL_STATES,
            left: usize::MAX,
            kept: 0,
            clock: Some((progress, now + time / 2, now + time)),
            steps: 0,
            complete: true,
        }
    }

    const fn after_the_limit(&mut self) {
        self.left += self.kept;
        self.kept = 0;
        if let Some((_, until, end)) = &mut self.clock {
            *until = *end;
        }
    }

    fn has_time(&mut self) -> bool {
        let Some((progress, until, _)) = &self.clock else {
            return true;
        };
        self.steps += 1;
        if !self.steps.is_multiple_of(CLOCK_STEPS) {
            return true;
        }
        let goes_on = !progress.stopped.load(Ordering::Relaxed) && Instant::now() < *until;
        if !goes_on {
            self.complete = false;
            // The next search stops at once too
            self.steps -= 1;
        }
        goes_on
    }

    const fn spend(&mut self) -> bool {
        if self.left == 0 {
            self.complete = false;
            return false;
        }
        self.left -= 1;
        true
    }
}

/// A conflict of a torrent, shared by all those the rules cannot tell from it.
#[derive(Clone)]
struct Conflict {
    code: &'static str,
    setting: String,
    end: End,
}

fn conflicts_of(study: &Study<'_>, torrent: &Value, budget: &mut Budget<'_>) -> Vec<Conflict> {
    const ENDS: [&str; 3] = ["stop", "pause", "delete"];
    let limits: Vec<(&str, f64)> = LIMIT_SETTINGS
        .iter()
        .filter_map(|limit| limit_of(torrent, limit).map(|value| (*limit, value)))
        .collect();
    let after = value_of(torrent, "config.post_stop_action");
    let after = after.as_str().unwrap_or("idle");
    let start = study.start(torrent);
    let replaced = study.replaced(torrent);

    // Peers, rates... and what grows, which does not move at first
    let is_on = |key: &str| get_path(torrent, key) == Some(&Value::Bool(true));
    let mut still = Around { fields: Vec::new(), reasons: vec![0] };
    let mut growing = Vec::new();
    for (var, field) in study.model.vars.iter().enumerate() {
        if limit_on(&field.path).is_some() {
            still.fields.push((var, vec![start.vars[var]]));
            growing.push(var);
            continue;
        }
        let settled = is_complete(torrent)
            && matches!(field.path.as_str(), "stats.left" | "stats.torrent_completion");
        if field.path.starts_with("stats.") && !FIXED.contains(&field.path.as_str()) && !settled {
            still.fields.push((var, (0..field.values.len()).collect()));
        }
    }
    if is_on("config.idle_when_no_leechers") {
        still.reasons.push(NO_LEECHERS);
    }
    if is_on("config.idle_when_no_seeders") && !is_complete(torrent) {
        still.reasons.push(NO_SEEDERS);
    }
    let mut moving = still.clone();
    for &var in &growing {
        moving.set(var, study.growth(torrent, var));
    }

    let search = |around: &Around,
                  skipped: &BTreeSet<usize>,
                  until: &[&str],
                  starts: &[Torrent],
                  budget: &mut Budget<'_>| {
        Search { study, replaced: &replaced, around, until, skipped }.run(starts, budget)
    };

    // Ended whatever the torrent has done: the limit has nothing to do with it
    let (always, _) = search(&still, &BTreeSet::new(), &ENDS, std::slice::from_ref(&start), budget);
    let mut skipped: BTreeSet<usize> = always.iter().map(|end| end.rule).collect();

    let mut list = Vec::new();
    let passed = limits.iter().any(|(limit, value)| is_passed(torrent, limit, *value));
    let mut states = vec![start];
    if !passed {
        let (early, free) = search(&moving, &skipped, &ENDS, &states, budget);
        states = free;
        skipped.extend(early.iter().map(|end| end.rule));
        for end in told(study, early) {
            // The limit on what these rules look at, if any
            let read = |limit: &str| {
                end.steps
                    .iter()
                    .any(|&rule| study.reads[rule].iter().any(|path| limit_on(path) == Some(limit)))
            };
            let limit = limits.iter().find(|(limit, _)| read(limit)).or_else(|| limits.first());
            if let Some((limit, _)) = limit {
                list.push(Conflict { code: "stop_early", setting: (*limit).to_string(), end });
            }
        }
    }
    if after == "delete_instance" {
        return list;
    }
    budget.after_the_limit();

    // Held by the app, or stopped by it
    let stops = after == "stop_seeding";
    for state in &mut states {
        state.status = if stops {
            Status { state: STOPPED, reason: 0, met: true, limit: true }
        } else {
            Status { state: RUNNING, reason: LIMIT, met: true, limit: true }
        };
        state.idling = !stops;
    }
    let until: &[&str] = if stops { &["start", "delete"] } else { &ENDS };
    let mut ends: BTreeMap<usize, End> = BTreeMap::new();
    for (limit, value) in &limits {
        let mut reached = moving.clone();
        reached.reasons = vec![0];
        for &var in &growing {
            let path = &study.model.vars[var].path;
            if limit_on(path) == Some(limit) && !path.contains("session") {
                let now = value.max(start_of(torrent, path));
                reached.set(var, vec![study.index(var, &json!(now))]);
            }
        }
        // The torrents that differ only by what the limit sets are the same now
        let mut starts = states.clone();
        for state in &mut starts {
            for (var, values) in &reached.fields {
                if let (true, [value]) = (growing.contains(var), values.as_slice()) {
                    state.vars[*var] = *value;
                }
            }
        }
        let mut known = HashSet::new();
        starts.retain(|state| known.insert(state.clone()));
        for end in search(&reached, &skipped, until, &starts, budget).0 {
            ends.entry(end.rule).or_insert(end);
        }
    }
    for end in told(study, ends.into_values().collect()) {
        let starts = study.model.rules[end.rule].action == "start";
        let code = if starts { "stop_restarted" } else { "stop_replaced" };
        list.push(Conflict { code, setting: after.to_string(), end });
    }
    list
}

/// What makes two torrents the same for the rules.
fn key_of(study: &Study<'_>, torrent: &Value) -> String {
    let growth: Vec<_> = (0..study.model.vars.len())
        .filter(|&var| limit_on(&study.model.vars[var].path).is_some())
        .map(|var| {
            let path = &study.model.vars[var].path;
            let bound = bound_of(torrent, path)
                .map(|(_, value)| study.index(var, &json!(value.max(start_of(torrent, path)))));
            (study.growth(torrent, var), bound)
        })
        .collect();
    let limits = LIMIT_SETTINGS
        .map(|limit| limit_of(torrent, limit).map(|value| is_passed(torrent, limit, value)));
    let settings = ["post_stop_action", "idle_when_no_leechers", "idle_when_no_seeders"]
        .map(|key| value_of(torrent, &format!("config.{key}")));
    format!(
        "{:?} {growth:?} {limits:?} {settings:?} {} {:?}",
        study.start(torrent),
        is_complete(torrent),
        study.replaced(torrent)
    )
}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left.as_f64(), right.as_f64()) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

/// What the interface needs to list a torrent and open it.
fn shown(torrent: &Value) -> Value {
    json!({ "id": id_of(torrent), "name": name_of(torrent) })
}

/// The rules that set a stop condition, and the torrents that have another value.
fn settings_replaced(
    list: &[(usize, &Rule)],
    defaults: &Value,
    torrents: &[Value],
) -> Vec<Finding> {
    list.iter()
        .filter(|(_, rule)| rule.action == "update")
        .filter_map(|(number, rule)| {
            let (key, value) = assignment(rule, defaults)
                .filter(|(key, _)| stop_settings().any(|known| known == key))?;
            let others = torrents
                .iter()
                .filter(|torrent| !same_value(&value_of(torrent, &format!("config.{key}")), &value))
                .map(shown)
                .collect();
            Some(
                Finding::new("stop_setting", Severity::Warning, vec![*number])
                    .with("setting", key)
                    .with_torrents(others),
            )
        })
        .collect()
}

/// The rules that replace the stop conditions of these torrents.
///
/// `keep_last`: the daemon never stops nor deletes the last torrent of a tracker.
pub fn check(rules: &str, defaults: &Value, torrents: &[Value], keep_last: bool) -> Checked {
    check_with(rules, defaults, torrents, keep_last, None)
}

/// The same without a limit on what is tried, which can take long: see [`Progress`].
pub fn check_fully(
    rules: &str,
    defaults: &Value,
    torrents: &[Value],
    keep_last: bool,
    progress: &Progress,
) -> Checked {
    check_with(rules, defaults, torrents, keep_last, Some(progress))
}

/// The quick search, then the full one where it was not enough.
fn search_all(
    study: &Study<'_>,
    torrent: &Value,
    cycles: usize,
    full: Option<(&Progress, Duration)>,
) -> (Vec<Conflict>, bool) {
    let mut budget = Budget::quick(cycles);
    let quick = conflicts_of(study, torrent, &mut budget);
    let Some((progress, time)) = full.filter(|(_, time)| !budget.complete && !time.is_zero())
    else {
        return (quick, budget.complete);
    };
    let mut budget = Budget::full(progress, time);
    let mut list = conflicts_of(study, torrent, &mut budget);
    if !budget.complete {
        // Cut short: what the quick one saw still holds
        let known: BTreeSet<usize> = list.iter().map(|conflict| conflict.end.rule).collect();
        list.extend(quick.into_iter().filter(|conflict| !known.contains(&conflict.end.rule)));
    }
    (list, budget.complete)
}

fn check_with(
    rules: &str,
    defaults: &Value,
    torrents: &[Value],
    keep_last: bool,
    progress: Option<&Progress>,
) -> Checked {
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
    let mut findings = settings_replaced(&list, defaults, torrents);

    let mut trackers: BTreeMap<String, usize> = BTreeMap::new();
    for torrent in torrents {
        *trackers.entry(announce_of(torrent)).or_default() += 1;
    }
    let is_last = |torrent: &Value| keep_last && trackers.get(&announce_of(torrent)) == Some(&1);
    let (last, others): (Vec<&Value>, Vec<&Value>) = torrents
        .iter()
        .filter(|torrent| LIMIT_SETTINGS.iter().any(|limit| limit_of(torrent, limit).is_some()))
        .partition(|torrent| is_last(torrent));
    let kept: Vec<(usize, &Rule)> = list
        .iter()
        .filter(|(_, rule)| !matches!(rule.action.as_str(), "stop" | "delete"))
        .copied()
        .collect();

    let input = Input { rules, watch_rules: "", defaults, sample: sample.as_ref() };
    let mut complete = true;
    let mut found: BTreeMap<Problem, (Finding, Vec<Value>)> = BTreeMap::new();
    let groups: Vec<(Study<'_>, Vec<Value>)> = [(&list, others), (&kept, last)]
        .into_iter()
        .filter(|(rules, group)| !rules.is_empty() && !group.is_empty())
        .map(|(rules, group)| {
            let torrents: Vec<Value> = group.into_iter().cloned().collect();
            (Study::new(&input, rules, &torrents), torrents)
        })
        .collect();
    // One search for all the torrents the rules cannot tell apart
    let alike: Vec<BTreeMap<String, Vec<&Value>>> = groups
        .iter()
        .map(|(study, torrents)| {
            let mut alike: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
            for torrent in torrents {
                alike.entry(key_of(study, torrent)).or_default().push(torrent);
            }
            alike
        })
        .collect();
    let mut left = alike.iter().map(BTreeMap::len).sum::<usize>();
    if let Some(progress) = progress {
        progress.total.store(left, Ordering::Relaxed);
    }
    let started = Instant::now();
    for ((study, _), alike) in groups.iter().zip(alike) {
        let share = MAX_CYCLES / alike.len();
        for same in alike.into_values() {
            if progress.is_some_and(|progress| progress.stopped.load(Ordering::Relaxed)) {
                return Checked { findings, complete: false };
            }
            // The time left is shared between the torrents left
            let full = progress.map(|progress| {
                let time = progress.time.saturating_sub(started.elapsed());
                (progress, time / u32::try_from(left).unwrap_or(u32::MAX))
            });
            let (conflicts, tried) = search_all(study, same[0], share, full);
            complete &= tried;
            left -= 1;
            if let Some(progress) = progress {
                progress.done.fetch_add(1, Ordering::Relaxed);
            }
            for Conflict { code, setting, end } in &conflicts {
                let rule = &study.model.rules[end.rule];
                found
                    .entry((code, rule.number, setting.clone()))
                    .or_insert_with(|| {
                        // Started again although its limit is reached: stopped again at once
                        let restarted = *code == "stop_restarted";
                        let severity = if restarted { Severity::Error } else { Severity::Warning };
                        let mut finding = Finding::new(code, severity, vec![rule.number])
                            .with("setting", setting.as_str())
                            .with("action", rule.action.as_str());
                        finding.example = study.model.describe(&end.torrent, &end.acted);
                        finding.steps = study.model.numbers(end.steps.iter().copied());
                        (finding, Vec::new())
                    })
                    .1
                    .extend(same.iter().map(|torrent| shown(torrent)));
            }
        }
    }
    findings.extend(found.into_values().map(|(finding, torrents)| finding.with_torrents(torrents)));
    findings.sort_by_key(|finding| finding.severity);
    Checked { findings, complete }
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
                "uploaded": 0, "downloaded": 0, "left": 0, "seeding_time": { "secs": 0, "nanos": 0 },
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
            .findings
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
        assert!(check(rule, &json!({}), &[drawn], true).findings.is_empty());
        assert_eq!(found(rule, &config), one("stop_early", 1, "stop_at_ratio", "pause"));
    }

    #[test]
    fn the_other_limits_are_followed_too() {
        for (limit, field) in [
            ("stop_at_uploaded", "stats.uploaded"),
            ("stop_at_downloaded", "stats.downloaded"),
            ("stop_at_seed_time", "stats.seeding_time.secs"),
        ] {
            let torrents = [torrent("A", &json!({ limit: 100 })), torrent("B", &json!({}))];
            for (value, problems) in [(50, 1), (101, 0)] {
                let rule = format!("{field} >= {value} | pause |");
                let findings = check(&rule, &json!({}), &torrents, true).findings;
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
    fn two_limits_do_not_tell_the_same_thing_twice() {
        let config = json!({ "stop_at_ratio": 2.0, "stop_at_seed_time": 900, "upload_rate": 50.0 });
        assert_eq!(
            found(crate::DEFAULT_RULES, &config),
            one("stop_replaced", 17, "idle", "delete")
        );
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
            check(crate::DEFAULT_RULES, &json!({ "upload_rate": 50.0 }), &torrents, true).findings;
        assert_eq!(findings[0].values["count"], json!(60));
        assert_eq!(findings[0].values["torrents"].as_array().map(Vec::len), Some(50));
        assert_eq!(findings[0].values["torrents"][1], json!({ "id": "1", "name": "1" }));
    }

    #[test]
    fn situations_the_torrent_is_not_in_are_tried_too() {
        let config = json!({ "stop_at_ratio": 5.0, "idle_when_no_leechers": true });
        // It has 5 leechers now, it may have none later
        let rules = "stats.ratio >= 2 AND stats.leechers = 0 | stop |";
        assert_eq!(found(rules, &config), one("stop_early", 1, "stop_at_ratio", "stop"));
        // A tag put with few seeders, kept when they come back
        let rules = "stats.seeders < 2 | addtags | rare\n\
                     tags = rare AND stats.seeders > 50 AND stats.ratio > 3 | delete | instance";
        assert_eq!(found(rules, &config), one("stop_early", 2, "stop_at_ratio", "delete"));
        // Another field that grows with the time
        let rules = "stats.seeding_time.secs > 864000 | delete | instance";
        assert_eq!(found(rules, &config), one("stop_early", 1, "stop_at_ratio", "delete"));
        // A threshold at its high end
        let rules = "stats.ratio: 2 - 9 AND tags != x | addtags | x\n\
                     tags != x AND stats.ratio > 4 | pause |";
        assert_eq!(found(rules, &config), one("stop_early", 2, "stop_at_ratio", "pause"));
        // Never: the two parts exclude each other, or the limit comes first
        let rules = "stats.ratio >= 2 AND stats.leechers = 0 AND stats.leechers > 3 | stop |";
        assert_eq!(found(rules, &config), []);
    }

    /// More situations than the quick check tries: each rule needs one precise value.
    fn hard() -> (String, Value) {
        let fields = ["seeders", "leechers", "upload_rate", "download_rate", "peers", "eta"];
        let parts: Vec<String> = fields.iter().map(|field| format!("stats.{field} = 7")).collect();
        let steps: Vec<String> = fields
            .iter()
            .flat_map(|field| {
                [3, 5].map(|value| format!("stats.{field} = {value} AND tags = z | addtags | z"))
            })
            .collect();
        let rules =
            format!("{}\n{} AND stats.ratio > 2 | pause |", steps.join("\n"), parts.join(" AND "));
        let mut one = torrent("A", &json!({ "stop_at_ratio": 5.0 }));
        for field in fields {
            one["stats"][field] = json!(1);
        }
        (rules, one)
    }

    #[test]
    fn a_full_check_finds_what_the_quick_one_misses() {
        let (rules, one) = hard();
        let torrents = [one];
        let quick = check(&rules, &json!({}), &torrents, true);
        assert!(!quick.complete && quick.findings.is_empty());
        let progress = Progress::new(Duration::from_secs(60));
        let full = check_fully(&rules, &json!({}), &torrents, true, &progress);
        assert!(full.complete);
        assert_eq!(full.findings.len(), 1);
        assert_eq!((full.findings[0].code, progress.steps()), ("stop_early", (1, 1)));
    }

    #[test]
    fn a_full_check_ends_when_asked_or_after_its_time() {
        let (rules, one) = hard();
        let torrents = [one];
        let progress = Progress::new(Duration::from_secs(3600));
        progress.stop();
        let now = Instant::now();
        assert!(!check_fully(&rules, &json!({}), &torrents, true, &progress).complete);
        let progress = Progress::new(Duration::from_millis(1));
        assert!(!check_fully(&rules, &json!({}), &torrents, true, &progress).complete);
        assert!(now.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn the_example_explains_every_rule_of_the_cycle() {
        let rules = "stats.leechers = 0 | addtags | x\ntags = x AND stats.ratio > 2 | pause |";
        let torrents = [torrent("A", &json!({ "stop_at_ratio": 5.0 }))];
        let findings = check(rules, &json!({}), &torrents, true).findings;
        let paths: Vec<&str> = findings[0].example.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(paths, ["stats.leechers", "stats.ratio", "tags"]);
    }

    #[test]
    fn the_ratio_never_goes_down_nor_moves_once_stopped() {
        let config = json!({ "stop_at_ratio": 5.0 });
        let rules = "stats.ratio > 3 | addtags | x\n\
                     tags = x AND stats.ratio < 2 | delete | instance";
        assert_eq!(found(rules, &config), []);
        let rules = "stats.ratio > 2 AND stats.ratio < 3 | stop |\n\
                     stats.state = Stopped AND stats.ratio > 4 | delete | instance";
        assert_eq!(found(rules, &config), one("stop_early", 1, "stop_at_ratio", "stop"));
    }

    /// The same search in the plainest way, with the conditions evaluated by the daemon itself.
    /// `ratios`: those the torrent can have, in order. Returns the rules that end it, and those
    /// that led to a deletion.
    fn plain_search(
        rules: &[Rule],
        ratios: &[f64],
        skipped: &BTreeSet<usize>,
    ) -> [BTreeSet<usize>; 2] {
        use crate::rules::{EvalContext, RandomCache};
        type Place = (usize, String, BTreeSet<String>, BTreeSet<usize>);
        let defaults = json!({});
        let mut ends = [BTreeSet::new(), BTreeSet::new()];
        let mut list: Vec<Place> = vec![(0, "Running".into(), BTreeSet::new(), BTreeSet::new())];
        let mut seen: HashSet<Place> = list.iter().cloned().collect();
        while let Some((from, before, old_tags, old_steps)) = list.pop() {
            let last = if before == "Running" { ratios.len() } else { from + 1 };
            for (at, peers) in (from..last).flat_map(|at| [0, 2, 9].map(|peers| (at, peers))) {
                let (mut state, mut tags, mut steps) =
                    (before.clone(), old_tags.clone(), old_steps.clone());
                let mut cut = false;
                for (index, rule) in rules.iter().enumerate() {
                    let now = json!({
                        "stats": { "state": state, "ratio": ratios[at], "leechers": peers },
                        "tags": tags,
                    });
                    let ctx = EvalContext { instance: &now, defaults: &defaults };
                    let mut cache = RandomCache::default();
                    let allowed = crate::engine::is_action_valid(&rule.action, &state);
                    if !allowed || !rule.expr.eval(&ctx, &mut cache, &mut Vec::new()) {
                        continue;
                    }
                    let tag = rule.assign.trim().to_string();
                    let changed = match rule.action.as_str() {
                        "addtags" => tags.insert(tag),
                        "removetags" => tags.remove(&tag),
                        _ => true,
                    };
                    if !changed {
                        continue;
                    }
                    steps.insert(index);
                    match rule.action.as_str() {
                        "start" | "resume" => state = "Running".into(),
                        "stop" => state = "Stopped".into(),
                        "pause" => state = "Paused".into(),
                        "delete" => {}
                        _ => continue,
                    }
                    if matches!(rule.action.as_str(), "start" | "resume") {
                        continue;
                    }
                    cut = skipped.contains(&index);
                    if !cut {
                        ends[0].insert(index);
                    }
                    if !cut && rule.action == "delete" {
                        ends[1].extend(&steps);
                        cut = true;
                    }
                    if cut {
                        break;
                    }
                }
                let place = (at, state, tags, steps);
                if !cut && seen.insert(place.clone()) {
                    list.push(place);
                }
            }
        }
        ends
    }

    #[test]
    fn random_rules_give_the_same_conflicts_as_a_plain_search() {
        let mut dice = Dice(0x1234_5678_9abc_def1);
        let pick = |dice: &mut Dice, list: &[&str]| list[dice.below(list.len())].to_string();
        let (mut problems, mut clean) = (0, 0);
        for _ in 0..1500 {
            let lines: Vec<String> = (0..2 + dice.below(4))
                .map(|_| {
                    let parts: Vec<String> = (0..=dice.below(3))
                        .map(|_| {
                            pick(
                                &mut dice,
                                &[
                                    "stats.ratio > 1",
                                    "stats.ratio >= 3",
                                    "stats.ratio < 2",
                                    "stats.ratio > 6",
                                    "stats.leechers = 0",
                                    "stats.leechers > 5",
                                    "stats.leechers != 0",
                                    "tags = a",
                                    "tags != a",
                                    "tags = b",
                                    "tags != b",
                                    "stats.state = Running",
                                    "stats.state = Stopped",
                                ],
                            )
                        })
                        .collect();
                    let action = pick(
                        &mut dice,
                        &[
                            "addtags | a",
                            "addtags | b",
                            "removetags | a",
                            "stop |",
                            "pause |",
                            "delete | instance",
                            "start |",
                            "resume |",
                        ],
                    );
                    format!("{} | {action}", parts.join(" AND "))
                })
                .collect();
            let text = lines.join("\n");
            let (parsed, _) = parse_rules(&text);
            assert_eq!(parsed.len(), lines.len(), "{text}");

            let mut one = torrent(
                "A",
                &json!({ "stop_at_ratio": 5.0, "post_stop_action": "delete_instance" }),
            );
            one["stats"]["ratio"] = json!(0.0);
            let checked = check(&text, &json!({}), &[one], false);
            assert!(checked.complete);
            let found: BTreeSet<usize> =
                checked.findings.iter().map(|finding| finding.rules[0] - 1).collect();

            let [always, _] = plain_search(&parsed, &[0.0], &BTreeSet::new());
            let ratios = [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 4.9];
            let [ends, on_the_way] = plain_search(&parsed, &ratios, &always);
            let deletes = |rule: &usize| parsed[*rule].action == "delete";
            assert!(found.is_subset(&ends), "{text}\n{found:?} {ends:?}");
            // A stop that leads to a deletion may be told with the deletion
            for rule in ends.difference(&found) {
                assert!(
                    !deletes(rule) && (on_the_way.contains(rule) || always.iter().any(deletes)),
                    "{text}\nrule {rule} {found:?} {ends:?} {always:?}"
                );
            }
            if found.is_empty() {
                clean += 1;
            } else {
                problems += 1;
            }
        }
        assert!(problems > 200 && clean > 200, "{problems} {clean}");
    }

    #[test]
    fn the_last_torrent_of_a_tracker_is_kept() {
        let torrents = [torrent("A", &json!({ "stop_at_ratio": 5.0 }))];
        let rules = "stats.ratio >= 2 | delete | instance";
        assert!(check(rules, &json!({}), &torrents, true).findings.is_empty());
        assert_eq!(check(rules, &json!({}), &torrents, false).findings.len(), 1);
    }
}
