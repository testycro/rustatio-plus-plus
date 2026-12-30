//! What a tracker really receives: a local one records every announce.

use super::*;
use std::sync::Mutex as StdMutex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// `<event> <client code>` of each announce, such as `started qB`.
#[derive(Clone, Default)]
pub struct Recorder(Arc<StdMutex<Vec<Announce>>>);

#[derive(Debug, Clone)]
pub struct Announce {
    pub event: String,
    pub peer_id: String,
    pub uploaded: u64,
    pub tracker_id: String,
    pub user_agent: String,
}

impl Recorder {
    /// Starts a tracker that answers after `delay`; returns it with its announce URL.
    pub async fn start(delay: Duration) -> (Self, String) {
        let recorder = Self::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/announce", listener.local_addr().unwrap());
        let log = recorder.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let log = log.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&buf[..n]).to_string();
                    log.record(&request);
                    tokio::time::sleep(delay).await;
                    let body = "d8:completei5e10:incompletei5e8:intervali1800e5:peers0:\
10:tracker id3:olde";
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                });
            }
        });
        (recorder, url)
    }

    fn record(&self, request: &str) {
        let line = request.lines().next().unwrap_or_default();
        if !line.contains("/announce") {
            return;
        }
        let get = |name: &str| {
            line.split(['?', '&', ' '])
                .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
                .unwrap_or_default()
                .to_string()
        };
        let user_agent = request
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("user-agent:"))
            .and_then(|line| line.split_once(": "))
            .map(|(_, value)| value.to_string());
        self.0.lock().unwrap().push(Announce {
            event: get("event"),
            peer_id: get("peer_id"),
            uploaded: get("uploaded").parse().unwrap_or_default(),
            tracker_id: get("trackerid"),
            user_agent: user_agent.unwrap_or_default(),
        });
    }

    pub fn announces(&self) -> Vec<Announce> {
        self.0.lock().unwrap().clone()
    }

    /// `started qB`, ` TR` for a regular announce...
    pub fn events(&self) -> Vec<String> {
        self.announces().iter().map(|a| format!("{} {}", a.event, &a.peer_id[1..3])).collect()
    }

    /// Waits for `count` announces, then a little more: one too many is seen.
    pub async fn wait_for(&self, count: usize) -> Vec<String> {
        for _ in 0..400 {
            if self.events().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
        self.events()
    }
}

pub fn client(id: &str, version: Option<&str>) -> FakerConfig {
    FakerConfig {
        client_type: ClientType::new(id),
        client_version: version.map(ToString::to_string),
        ..FakerConfig::default()
    }
}

pub fn faker_for(url: &str, config: FakerConfig) -> RatioFaker {
    let torrent = TorrentInfo {
        info_hash: [21; 20],
        announce: url.to_string(),
        name: "recorded".to_string(),
        total_size: 1 << 30,
        piece_length: 256,
        num_pieces: 4,
        ..TorrentInfo::default()
    };
    RatioFaker::new(Arc::new(torrent), config, None).unwrap()
}

async fn running(delay: Duration) -> (RatioFakerHandle, Recorder) {
    let (tracker, url) = Recorder::start(delay).await;
    let handle = RatioFakerHandle::new(faker_for(&url, client("qbittorrent", None)));
    handle.start().await.unwrap();
    (handle, tracker)
}

const FAST: Duration = Duration::from_millis(1);
const SLOW: Duration = Duration::from_millis(150);

#[tokio::test]
async fn a_running_client_change_stops_the_old_peer_then_starts_the_new_one() {
    let (handle, tracker) = running(FAST).await;
    {
        let mut guard = handle.inner.lock().await;
        guard.stats.uploaded = 5000;
        guard.stats.session_uploaded = 42;
        guard.stats.seeding_time = Duration::from_secs(99);
    }

    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(3).await, ["started qB", "stopped qB", "started TR"]);

    let sent = tracker.announces();
    assert_eq!(sent[0].peer_id, sent[1].peer_id, "the peer that started is the one that leaves");
    assert!(sent[1].uploaded >= 5000, "with its totals of now");
    assert_eq!(sent[1].tracker_id, "old");
    assert!(sent[1].user_agent.contains("qBittorrent"));
    assert_eq!(sent[2].tracker_id, "", "the tracker ID was given to the old client");
    assert!(sent[2].user_agent.contains("Transmission"));

    // The session goes on
    let stats = handle.stats_snapshot();
    assert_eq!(stats.state, FakerState::Running);
    assert!(stats.session_uploaded >= 42);
    assert!(stats.seeding_time >= Duration::from_secs(99));
    assert!(stats.next_announce.is_some_and(|next| next > Instant::now()));

    handle.stop().await.unwrap();
    assert_eq!(tracker.wait_for(4).await[3], "stopped TR");
}

#[tokio::test]
async fn an_update_during_the_change_does_not_start_twice() {
    let (handle, tracker) = running(SLOW).await;
    handle.update_config(client("transmission", None), None).await.unwrap();
    for _ in 0..20 {
        handle.update().await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(tracker.events(), ["started qB", "stopped qB", "started TR"]);
}

#[tokio::test]
async fn a_change_during_an_announce_still_starts_the_new_client() {
    let (handle, tracker) = running(SLOW).await;
    handle.inner.lock().await.stats.next_announce = Some(Instant::now());
    let updating = handle.clone();
    let update = tokio::spawn(async move { updating.update().await });
    tokio::time::sleep(SLOW / 3).await;
    handle.update_config(client("transmission", None), None).await.unwrap();
    update.await.unwrap().unwrap();
    assert_eq!(tracker.wait_for(4).await, ["started qB", " qB", "stopped qB", "started TR"]);
    tokio::time::sleep(SLOW).await;
    assert!(handle.stats_snapshot().last_announce.is_some());

    // The same during the first announce of the session: it must not stay "starting"
    let (tracker, url) = Recorder::start(SLOW).await;
    let handle = RatioFakerHandle::new(faker_for(&url, client("qbittorrent", None)));
    let starting = handle.clone();
    let start = tokio::spawn(async move { starting.start().await });
    tokio::time::sleep(SLOW / 3).await;
    handle.update_config(client("transmission", None), None).await.unwrap();
    start.await.unwrap().unwrap();
    assert_eq!(tracker.wait_for(3).await, ["started qB", "stopped qB", "started TR"]);
    tokio::time::sleep(SLOW).await;
    assert_eq!(handle.state(), FakerState::Running);
}

#[tokio::test]
async fn changes_in_a_row_leave_no_peer_behind() {
    let (handle, tracker) = running(SLOW).await;
    // The second one arrives before the first new client said anything
    handle.update_config(client("transmission", None), None).await.unwrap();
    handle.update_config(client("deluge", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(3).await, ["started qB", "stopped qB", "started DE"]);

    // While "started" is on its way
    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(5).await[3..], ["stopped DE", "started TR"]);
    tokio::time::sleep(SLOW).await;
    assert!(!handle.inner.lock().await.client_change_pending());
}

#[tokio::test]
async fn a_stop_or_a_pause_during_the_change_wins() {
    let (handle, tracker) = running(SLOW).await;
    handle.update_config(client("transmission", None), None).await.unwrap();
    handle.stop().await.unwrap();
    // Both peers were told to leave before the stop ends, and nothing starts again
    let mut events = tracker.wait_for(3).await;
    events.sort();
    assert_eq!(events, ["started qB", "stopped TR", "stopped qB"]);
    assert_eq!(handle.state(), FakerState::Stopped);

    let (handle, tracker) = running(SLOW).await;
    handle.update_config(client("transmission", None), None).await.unwrap();
    handle.pause_active().await.unwrap();
    assert_eq!(tracker.wait_for(2).await, ["started qB", "stopped qB"]);
    tokio::time::sleep(SLOW * 2).await;
    assert_eq!(handle.state(), FakerState::Paused);
    handle.resume_paused().await.unwrap();
    handle.update().await.unwrap();
    assert_eq!(tracker.events(), ["started qB", "stopped qB", "started TR"]);
}

#[tokio::test]
async fn a_paused_torrent_leaves_at_once_and_starts_on_resume() {
    let (handle, tracker) = running(FAST).await;
    handle.pause_active().await.unwrap();
    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(2).await, ["started qB", "stopped qB"]);
    assert_eq!(handle.state(), FakerState::Paused);

    handle.resume_paused().await.unwrap();
    handle.update().await.unwrap();
    assert_eq!(tracker.wait_for(3).await[2], "started TR");
}

#[tokio::test]
async fn a_stopped_torrent_announces_nothing() {
    let (handle, tracker) = running(FAST).await;
    handle.stop().await.unwrap();
    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(2).await, ["started qB", "stopped qB"]);

    // Nor a session restored at the start of the application that waits for its turn
    let (tracker, url) = Recorder::start(FAST).await;
    let handle = RatioFakerHandle::new(faker_for(&url, client("qbittorrent", None)));
    let mut stats = handle.stats_snapshot();
    stats.state = FakerState::Running;
    handle.restore_snapshot(stats).await;
    assert!(handle.mark_pending_start().await);
    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(0).await, [""; 0]);
    handle.start_or_restore().await.unwrap();
    assert_eq!(tracker.wait_for(1).await, ["started TR"]);
}

#[tokio::test]
async fn an_unreachable_tracker_does_not_block_the_new_client() {
    let (handle, _) = running(FAST).await;
    let torrent = Arc::clone(handle.inner.lock().await.get_torrent());
    // Another passkey on a port where nothing listens: the session goes on
    let gone = torrent.with_trackers(&["http://127.0.0.1:9/announce".to_string()]).unwrap();
    handle.set_torrent(Arc::new(gone)).await;
    handle.inner.lock().await.announced = true;
    handle.update_config(client("transmission", None), None).await.unwrap();
    for _ in 0..200 {
        if !handle.inner.lock().await.client_change_pending() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let guard = handle.inner.lock().await;
    assert!(!guard.client_change_pending());
    assert_eq!(guard.stats.state, FakerState::Running);
    assert!(guard.stats.next_announce.is_some(), "tried again later");
}

#[tokio::test]
async fn naming_the_version_in_use_is_not_a_change() {
    let version = ClientConfig::get(&ClientType::new("qbittorrent"), None).version;
    let (handle, tracker) = running(FAST).await;
    let peer_id = handle.peer_id().await;
    for same in [Some(version.as_str()), None, Some("")] {
        handle.update_config(client("qbittorrent", same), None).await.unwrap();
        assert_eq!(handle.peer_id().await, peer_id, "{same:?}");
    }
    assert_eq!(tracker.wait_for(1).await, ["started qB"]);
    let empty = ClientConfig::get(&ClientType::new("qbittorrent"), Some(String::new()));
    assert_eq!(empty.version, version);
}

#[tokio::test]
async fn the_browser_build_sends_the_same_announces() {
    let (tracker, url) = Recorder::start(FAST).await;
    let mut faker = faker_for(&url, client("qbittorrent", None));
    faker.start().await.unwrap();
    faker.update_config(client("transmission", None), None).unwrap();
    // An update before the announces of the change does not send its own
    faker.update().await.unwrap();
    faker.announce_client_change().await;
    faker.update().await.unwrap();
    assert_eq!(tracker.wait_for(3).await, ["started qB", "stopped qB", "started TR"]);
}

#[test]
fn another_proxy_keeps_the_user_agent_of_the_session() {
    let mut faker = faker_for("http://127.0.0.1:9/announce", client("qbittorrent", Some("5.1.4")));
    // As when the default version changed since the session started
    faker.config.client_version = None;
    faker.set_http_client(None).unwrap();
    assert_eq!(faker.tracker_client.client_config().version, "5.1.4");
}

/// Pauses a running torrent, then resumes it as if its last announce was `minutes` ago.
async fn resumed_after(minutes: u64) -> (RatioFakerHandle, Recorder) {
    let (handle, tracker) = running(FAST).await;
    handle.pause_active().await.unwrap();
    {
        let ago = |minutes| Instant::now().checked_sub(Duration::from_mins(minutes));
        let mut guard = handle.inner.lock().await;
        guard.stats.last_announce = ago(minutes);
        guard.stats.next_announce = ago(minutes.saturating_sub(30));
        guard.stats.session_uploaded = 42;
    }
    handle.resume_paused().await.unwrap();
    handle.update().await.unwrap();
    (handle, tracker)
}

#[tokio::test]
async fn a_long_pause_starts_again_with_the_same_peer() {
    // The tracker asks 30 min: 2.2 times it is 66 min
    let (_, tracker) = resumed_after(65).await;
    assert_eq!(tracker.wait_for(2).await, ["started qB", " qB"]);
    assert_eq!(tracker.announces()[1].tracker_id, "old");

    let (handle, tracker) = resumed_after(67).await;
    assert_eq!(tracker.wait_for(2).await, ["started qB", "started qB"]);
    let sent = tracker.announces();
    assert_eq!(sent[0].peer_id, sent[1].peer_id);
    assert_eq!(sent[1].tracker_id, "");
    let stats = handle.stats_snapshot();
    assert!(stats.session_uploaded >= 42, "the session goes on");
    assert!(stats.last_announce.is_some());
}

#[tokio::test]
async fn a_long_pause_after_a_client_change_starts_once() {
    let (handle, tracker) = running(FAST).await;
    handle.pause_active().await.unwrap();
    handle.inner.lock().await.stats.last_announce =
        Instant::now().checked_sub(Duration::from_hours(9));
    handle.update_config(client("transmission", None), None).await.unwrap();
    assert_eq!(tracker.wait_for(2).await, ["started qB", "stopped qB"]);
    handle.resume_paused().await.unwrap();
    handle.update().await.unwrap();
    handle.update().await.unwrap();
    assert_eq!(tracker.wait_for(3).await, ["started qB", "stopped qB", "started TR"]);
}
