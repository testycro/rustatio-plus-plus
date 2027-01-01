//! Announces the running torrents to every tracker of their list, not only to the first one, so
//! that the peer exchange brings the peers of all of them together. The first tracker, its
//! statistics and its errors stay with the faker: nothing here changes them.

use crate::faker::{is_forgotten, Identity};
use crate::peer_listener::PeerLookup;
use crate::peer_sharing::PeerSharing;
use crate::protocol::{AnnounceResponse, TrackerEvent};
use crate::{log_debug, log_info, ExtraTracker, FakerState, RatioFaker, RatioFakerHandle};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinSet;

const TICK: Duration = Duration::from_secs(5);
/// The first announces of the torrents are spread over this time
const START_SPREAD_MS: u64 = 15_000;
const MIN_INTERVAL: Duration = Duration::from_mins(5);
const MAX_INTERVAL: Duration = Duration::from_hours(2);
const RETRY: Duration = Duration::from_mins(5);
const MAX_RETRY: Duration = Duration::from_hours(1);
/// Time left to the trackers for the last "stopped", when the app exits
const CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

/// A torrent and one of its trackers
type Key = ([u8; 20], String);

struct Extra {
    faker: Arc<RatioFakerHandle>,
    next: Instant,
    failures: u32,
    /// The client the tracker knows, once it answered: the session is started there
    started: Option<Identity>,
    /// Its last answer, and the interval it asked
    answered: Option<(Instant, Duration)>,
    busy: bool,
    /// Busy with the "stopped" of the client before a change
    leaving: bool,
    /// Paused torrent: no announce until it runs again
    paused: bool,
    /// What the interface shows
    shown: ExtraTracker,
}

struct Done {
    key: Key,
    faker: Arc<RatioFakerHandle>,
    /// The client that made this announce
    identity: Identity,
    stopping: bool,
    result: Result<AnnounceResponse, String>,
}

/// The time of an announce made after `wait`, for the interface
fn at_ms(wait: Duration) -> u64 {
    let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
    RatioFaker::current_timestamp_millis().saturating_add(wait)
}

#[derive(Default)]
struct Extras {
    trackers: HashMap<Key, Extra>,
    running: JoinSet<Done>,
}

impl Extras {
    /// `identity`: the client the tracker knows, or `None` for a session it does not know yet.
    fn send(
        &mut self,
        key: Key,
        faker: Arc<RatioFakerHandle>,
        identity: Option<Identity>,
        event: TrackerEvent,
    ) {
        let stopping = matches!(event, TrackerEvent::Stopped);
        self.running.spawn(async move {
            let identity = match identity {
                Some(identity) => identity,
                None => faker.identity().await,
            };
            let result =
                faker.announce_as(&identity, &key.1, event).await.map_err(|e| e.to_string());
            Done { key, faker, identity, stopping, result }
        });
    }

    /// The client of a torrent was changed: the old one says it leaves, then the new one starts.
    async fn follow_clients(&mut self) {
        let mut left = Vec::new();
        for (key, extra) in &mut self.trackers {
            let Some(known) = extra.started.as_ref().filter(|_| !extra.busy) else { continue };
            if *known != extra.faker.identity().await {
                // Until the answer, the new one waits
                extra.busy = true;
                extra.leaving = true;
                left.push((key.clone(), Arc::clone(&extra.faker), extra.started.take()));
            }
        }
        for (key, faker, identity) in left {
            self.send(key, faker, identity, TrackerEvent::Stopped);
        }
    }

    /// Follows the torrents that run and their lists of trackers
    fn follow(&mut self, wanted: HashMap<Key, Arc<RatioFakerHandle>>, now: Instant) {
        self.follow_with(wanted, now, |faker| faker.state() == FakerState::Paused);
    }

    fn follow_with(
        &mut self,
        wanted: HashMap<Key, Arc<RatioFakerHandle>>,
        now: Instant,
        is_paused: impl Fn(&RatioFakerHandle) -> bool,
    ) {
        let gone: Vec<Key> = self
            .trackers
            .iter()
            .filter(|(key, extra)| {
                !wanted.get(*key).is_some_and(|faker| Arc::ptr_eq(faker, &extra.faker))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in gone {
            if let Some(extra) = self.trackers.remove(&key) {
                // An announce on its way is ended when it comes back
                if extra.started.is_some() && !extra.busy {
                    self.send(key, extra.faker, extra.started, TrackerEvent::Stopped);
                }
            }
        }
        for (key, faker) in wanted {
            let paused = is_paused(&faker);
            let wait = Duration::from_millis(rand::random::<u64>() % START_SPREAD_MS);
            let url = key.1.clone();
            let extra = self.trackers.entry(key).or_insert_with(|| Extra {
                shown: ExtraTracker { url, next_announce_at_ms: at_ms(wait), ..Default::default() },
                faker,
                next: now + wait,
                failures: 0,
                started: None,
                answered: None,
                busy: false,
                leaving: false,
                paused,
            });
            let resumed = extra.paused && !paused;
            extra.paused = paused;
            // As for the first tracker (see `RatioFaker::resume`)
            let forgotten =
                |(at, interval)| is_forgotten(now.saturating_duration_since(at), interval);
            if resumed && !extra.busy && extra.answered.is_some_and(forgotten) {
                extra.started = None;
                extra.answered = None;
                extra.next = now;
            }
        }
    }

    fn announce_due(&mut self, now: Instant) {
        let mut due = Vec::new();
        for (key, extra) in &mut self.trackers {
            if !extra.busy && !extra.paused && now >= extra.next {
                extra.busy = true;
                // Down for long: as after a long pause
                if extra.answered.is_some_and(|(at, interval)| {
                    is_forgotten(now.saturating_duration_since(at), interval)
                }) {
                    extra.started = None;
                    extra.answered = None;
                }
                let event = if extra.started.is_some() {
                    TrackerEvent::None
                } else {
                    TrackerEvent::Started
                };
                due.push((key.clone(), Arc::clone(&extra.faker), extra.started.clone(), event));
            }
        }
        for (key, faker, identity, event) in due {
            self.send(key, faker, identity, event);
        }
    }

    /// Also after a start of the faker or a change of its list: what is shown already costs nothing
    async fn show(&self) {
        for extra in self.trackers.values() {
            extra.faker.set_extra_tracker(&extra.shown).await;
        }
    }

    async fn finish(&mut self, done: Done, now: Instant) {
        let host = crate::primary_tracker_host(&done.key.1).unwrap_or_default();
        let extra =
            self.trackers.get_mut(&done.key).filter(|extra| Arc::ptr_eq(&extra.faker, &done.faker));
        if done.stopping {
            // Still followed: this was the client before a change (see `follow_clients`)
            if let Some(extra) = extra.filter(|extra| extra.leaving) {
                extra.leaving = false;
                extra.busy = false;
                extra.next = now;
            }
            return;
        }
        let Some(extra) = extra else {
            // The torrent stopped meanwhile
            self.send(done.key, done.faker, Some(done.identity), TrackerEvent::Stopped);
            return;
        };
        extra.busy = false;
        let name = done.faker.torrent_name().await;
        match done.result {
            Ok(response) => {
                log_debug!("Extra tracker {} for {}: {} peers", host, name, response.peers.len());
                extra.failures = 0;
                extra.started = Some(done.identity);
                let interval = Duration::from_secs(u64::try_from(response.interval).unwrap_or(0))
                    .clamp(MIN_INTERVAL, MAX_INTERVAL);
                extra.answered = Some((now, interval));
                extra.next = now + interval;
                extra.shown.peers = Some(response.peers.len());
                extra.shown.error = None;
                extra.shown.next_announce_at_ms = at_ms(interval);
                done.faker.set_extra_peers(&done.key.1, response.peers).await;
            }
            Err(e) => {
                log_debug!("Extra tracker {} for {}: {}", host, name, e);
                let wait = (RETRY * 2u32.pow(extra.failures.min(4))).min(MAX_RETRY);
                extra.next = now + wait;
                extra.failures += 1;
                extra.shown.peers = None;
                extra.shown.error = Some(e);
                extra.shown.next_announce_at_ms = at_ms(wait);
            }
        }
        extra.faker.set_extra_tracker(&extra.shown).await;
    }
}

async fn wanted(lookup: &dyn PeerLookup) -> HashMap<Key, Arc<RatioFakerHandle>> {
    let mut out = HashMap::new();
    for (hash, faker) in lookup.snapshot().await {
        let Ok(faker) = faker else { continue };
        let urls = faker.extra_trackers().await;
        faker.keep_extra_peers(&urls).await;
        out.extend(urls.into_iter().map(|url| ((hash, url), Arc::clone(&faker))));
    }
    out
}

/// Runs until `closing` becomes true, then tells the trackers that the session ends.
pub async fn run(
    lookup: Arc<dyn PeerLookup>,
    mut sharing: watch::Receiver<PeerSharing>,
    mut closing: watch::Receiver<bool>,
) {
    let mut extras = Extras::default();
    let mut timer = tokio::time::interval(TICK);
    let mut enabled = false;
    sharing.mark_changed();
    loop {
        tokio::select! {
            // Nothing at all runs while it is disabled
            _ = timer.tick(), if enabled || !extras.trackers.is_empty() => {}
            changed = sharing.changed() => if changed.is_err() { break },
            // Also when the service is dropped
            () = async { let _ = closing.wait_for(|closing| *closing).await; } => break,
            Some(done) = extras.running.join_next() => {
                if let Ok(done) = done {
                    extras.finish(done, Instant::now()).await;
                }
                continue;
            }
        }
        let wanted_now = sharing.borrow().announces_to_all();
        if wanted_now != enabled {
            enabled = wanted_now;
            log_info!(
                "Announces to every tracker {}",
                if enabled { "enabled" } else { "disabled" }
            );
            if !enabled {
                for faker in lookup.snapshot().await.into_values().flatten() {
                    faker.keep_extra_peers(&[]).await;
                }
            }
        }
        if enabled || !extras.trackers.is_empty() {
            let now = Instant::now();
            let wanted = if enabled { wanted(lookup.as_ref()).await } else { HashMap::new() };
            extras.follow(wanted, now);
            extras.follow_clients().await;
            extras.announce_due(now);
            extras.show().await;
        }
    }
    extras.follow(HashMap::new(), Instant::now());
    let _ = tokio::time::timeout(CLOSE_TIMEOUT, async {
        while extras.running.join_next().await.is_some() {}
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faker::tracker_tests::{client, Recorder};
    use crate::{RatioFaker, TorrentInfo};

    fn handle() -> Arc<RatioFakerHandle> {
        let torrent = TorrentInfo {
            info_hash: [7; 20],
            announce: "http://127.0.0.1:9/announce".into(),
            total_size: 1024,
            piece_length: 256,
            num_pieces: 4,
            ..Default::default()
        };
        let faker = RatioFaker::new(Arc::new(torrent), client("qbittorrent", None), None).unwrap();
        Arc::new(RatioFakerHandle::new(faker))
    }

    #[tokio::test]
    async fn a_paused_torrent_keeps_its_extra_trackers_without_announcing() {
        let faker = handle();
        let key: Key = ([7; 20], "http://127.0.0.1:9/extra".into());
        let wanted = || HashMap::from([(key.clone(), Arc::clone(&faker))]);
        let mut extras = Extras::default();
        let now = Instant::now();
        let later = now + Duration::from_hours(3);

        extras.follow_with(wanted(), now, |_| true);
        extras.trackers.get_mut(&key).unwrap().started = Some(faker.identity().await);
        extras.announce_due(later);
        assert!(extras.running.is_empty(), "no announce while paused");

        // Still paused at the next look: the tracker is kept, nothing tells it the session ended
        extras.follow_with(wanted(), later, |_| true);
        assert!(extras.trackers.contains_key(&key));
        assert!(extras.running.is_empty(), "no stopped while paused");

        // Running again: the announces start again
        extras.follow_with(wanted(), later, |_| false);
        extras.announce_due(later);
        assert_eq!(extras.running.len(), 1);
        assert!(extras.trackers[&key].busy);
    }

    #[tokio::test]
    async fn the_state_of_the_extra_trackers_is_shown() {
        let (_tracker, url) = Recorder::start(Duration::from_millis(1)).await;
        let down = "http://127.0.0.1:9/extra".to_string();
        let faker = handle();
        let wanted = [&url, &down].map(|url| (([7; 20], url.clone()), Arc::clone(&faker)));
        let shown = |url: &str| {
            let trackers = faker.stats_snapshot().extra_trackers;
            trackers.into_iter().find(|tracker| tracker.url == url).unwrap()
        };
        let mut extras = Extras::default();
        let now = Instant::now();

        extras.follow_with(HashMap::from(wanted), now, |_| false);
        extras.show().await;
        assert_eq!((shown(&url).peers, shown(&url).error), (None, None));

        extras.announce_due(now + Duration::from_mins(1));
        while let Some(done) = extras.running.join_next().await {
            extras.finish(done.unwrap(), now).await;
        }
        assert!(shown(&url).peers.is_some() && shown(&url).error.is_none());
        assert!(shown(&down).peers.is_none() && shown(&down).error.is_some());

        // Nothing else is published: an announce may be on its way
        faker.change_unpublished(42).await;
        faker.set_extra_tracker(&ExtraTracker { url: down.clone(), ..Default::default() }).await;
        assert_eq!((shown(&down).error, faker.stats_snapshot().uploaded), (None, 0));

        // Option disabled, or torrent stopped: nothing is left
        faker.keep_extra_peers(&[]).await;
        assert_eq!(faker.stats_snapshot().extra_trackers, []);
        let json = serde_json::to_string(&faker.stats_snapshot()).unwrap();
        assert!(!json.contains("extra_trackers"));
    }

    #[tokio::test]
    async fn another_client_leaves_and_starts_on_the_extra_trackers_too() {
        let (tracker, url) = Recorder::start(Duration::from_millis(1)).await;
        let faker = handle();
        let key: Key = ([7; 20], url);
        let wanted = || HashMap::from([(key.clone(), Arc::clone(&faker))]);
        let mut extras = Extras::default();
        let mut now = Instant::now();
        let mut turn = async |extras: &mut Extras| {
            now += Duration::from_hours(1);
            extras.follow_with(wanted(), now, |_| false);
            extras.follow_clients().await;
            extras.announce_due(now);
            while let Some(done) = extras.running.join_next().await {
                extras.finish(done.unwrap(), now).await;
            }
        };

        // Followed first, announced at the next turn: the first announces are spread
        turn(&mut extras).await;
        turn(&mut extras).await;
        faker.update_config(client("transmission", None), None).await.unwrap();
        turn(&mut extras).await;
        turn(&mut extras).await;
        turn(&mut extras).await;
        assert_eq!(tracker.events(), ["started qB", "stopped qB", "started TR", " TR"]);

        // The torrent stops: the client the tracker knows leaves
        faker.update_config(client("qbittorrent", None), None).await.unwrap();
        extras.follow_with(HashMap::new(), Instant::now(), |_| false);
        while extras.running.join_next().await.is_some() {}
        assert_eq!(tracker.events()[4..], ["stopped TR"]);
    }

    #[tokio::test]
    async fn an_extra_tracker_down_for_long_gets_started_again() {
        let (tracker, url) = Recorder::start(Duration::from_millis(1)).await;
        let faker = handle();
        let key: Key = ([7; 20], url);
        let mut extras = Extras::default();
        let mut now = Instant::now();
        extras.follow_with(HashMap::from([(key, faker)]), now, |_| false);
        // The next announces of a tracker that is down are the retries: here after 65, 67 min
        for minutes in [1, 65, 67] {
            now += Duration::from_mins(minutes);
            extras.announce_due(now);
            while let Some(done) = extras.running.join_next().await {
                extras.finish(done.unwrap(), now).await;
            }
        }
        assert_eq!(tracker.events(), ["started qB", " qB", "started qB"]);
    }

    #[tokio::test]
    async fn a_long_pause_starts_again_on_the_extra_trackers() {
        let (tracker, url) = Recorder::start(Duration::from_millis(1)).await;
        let faker = handle();
        let key: Key = ([7; 20], url);
        let wanted = || HashMap::from([(key.clone(), Arc::clone(&faker))]);
        let mut extras = Extras::default();
        let mut now = Instant::now();
        extras.follow_with(wanted(), now, |_| false);
        now += Duration::from_mins(1);
        // The tracker asks 30 min: 2.2 times it is 66 min
        for pause in [0, 65, 67] {
            extras.follow_with(wanted(), now, |_| true);
            now += Duration::from_mins(pause);
            extras.follow_with(wanted(), now, |_| false);
            extras.announce_due(now);
            while let Some(done) = extras.running.join_next().await {
                extras.finish(done.unwrap(), now).await;
            }
        }
        assert_eq!(tracker.events(), ["started qB", " qB", "started qB"]);
    }
}
