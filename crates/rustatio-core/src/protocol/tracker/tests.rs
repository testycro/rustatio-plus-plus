use super::*;
use crate::torrent::ClientType;
use serde_bencode::value::Value;
use std::collections::HashMap;

fn client() -> Result<TrackerClient<ReqwestHttpClient>> {
    let cfg = ClientConfig::get(&ClientType::new("qbittorrent"), None);
    TrackerClient::new(cfg, None)
}

fn hash() -> [u8; 20] {
    let mut hash = [0u8; 20];
    for (idx, item) in hash.iter_mut().enumerate() {
        *item = idx as u8;
    }
    hash
}

fn encode_hash(hash: [u8; 20]) -> String {
    let mut out = String::new();
    for byte in hash {
        let _ = write!(out, "%{byte:02X}");
    }
    out
}

fn req(hash: [u8; 20]) -> AnnounceRequest {
    AnnounceRequest {
        info_hash: hash,
        peer_id: "peerid12345678901234".to_string(),
        port: 6881,
        uploaded: 123,
        downloaded: 456,
        left: 789,
        compact: true,
        no_peer_id: true,
        event: TrackerEvent::Started,
        ip: Some("1.2.3.4".to_string()),
        numwant: Some(50),
        key: Some("abc".to_string()),
        tracker_id: Some("id".to_string()),
    }
}

fn client_with_http(http: MockHttpClient) -> TrackerClient<MockHttpClient> {
    let config = ClientConfig::get(&ClientType::new("qbittorrent"), None);
    TrackerClient { http, client_config: config }
}

fn mock_http(status: StatusCode, body: Vec<u8>) -> MockHttpClient {
    let mut mock = MockHttpClient::new();
    mock.expect_get().returning(move |_, _| {
        let body = body.clone();
        Box::pin(async move { Ok(HttpResponse { status, body }) })
    });
    mock
}

#[test]
fn test_tracker_event_as_str() {
    assert_eq!(TrackerEvent::Started.as_str(), Some("started"));
    assert_eq!(TrackerEvent::Stopped.as_str(), Some("stopped"));
    assert_eq!(TrackerEvent::Completed.as_str(), Some("completed"));
    assert_eq!(TrackerEvent::None.as_str(), None);
}

#[test]
fn test_build_announce_url_params() -> Result<()> {
    let client = client()?;
    let hash = hash();
    let req = req(hash);
    let url = client.build_announce_url("https://tracker.test/announce", &req);
    let expect = encode_hash(hash);

    assert!(url.contains(&format!("info_hash={expect}")));
    assert!(url.contains("peer_id=peerid12345678901234"));
    assert!(url.contains("port=6881"));
    assert!(url.contains("uploaded=123"));
    assert!(url.contains("downloaded=456"));
    assert!(url.contains("left=789"));
    assert!(url.contains("compact=1"));
    assert!(url.contains("no_peer_id=1"));
    assert!(url.contains("event=started"));
    assert!(url.contains("ip=1.2.3.4"));
    assert!(url.contains("numwant=50"));
    assert!(url.contains("key=abc"));
    assert!(url.contains("trackerid=id"));
    assert!(url.contains("supportcrypto=1"));
    Ok(())
}

#[test]
fn test_build_announce_url_query_separator() -> Result<()> {
    let client = client()?;
    let hash = hash();
    let req = req(hash);
    let url = client.build_announce_url("https://tracker.test/announce?foo=1", &req);
    let expect = encode_hash(hash);

    assert!(url.contains(&format!("?foo=1&info_hash={expect}")));
    Ok(())
}

#[test]
fn only_the_path_of_the_announce_becomes_the_scrape_url() {
    for (tracker, scrape) in [
        ("https://t.test/key/announce", Some("https://t.test/key/scrape")),
        ("https://t.test/announce.php?u=/announce", Some("https://t.test/scrape.php?u=/announce")),
        ("https://t.test/announce/key", Some("https://t.test/scrape/key")),
        ("https://t.test/announced/announce", Some("https://t.test/announced/scrape")),
        ("https://t.test/tracker?next=/announce", None),
        ("https://t.test/", None),
        // A host named "announce" is not the path
        ("https://announce.test/other", None),
        (
            "https://announce.test/announce.php?pid=1",
            Some("https://announce.test/scrape.php?pid=1"),
        ),
        ("https://announce.test", None),
        ("tracker/x?u=http://announce.test/announce", None),
    ] {
        assert_eq!(scrape_url_of(tracker).as_deref(), scrape, "{tracker}");
    }
    assert!(supports_scrape("udp://t.test:80"));
}

#[test]
fn test_build_scrape_url_query_separator() -> Result<()> {
    let client = client()?;
    let hash = hash();
    let url =
        client.build_scrape_url("https://tracker.test/announce?pass=1", &hash).unwrap_or_default();
    let expect = encode_hash(hash);

    assert!(url.starts_with("https://tracker.test/scrape?pass=1&info_hash="));
    assert!(url.ends_with(&expect));
    Ok(())
}

#[test]
fn test_parse_announce_response_without_peer_counts() -> Result<()> {
    let client = client()?;
    // Format of the TBDev and xbtit trackers: the counts only come in scrapes
    let data = b"d8:intervali1800e12:min intervali900e5:peers6:\x01\x02\x03\x04\x1a\xe1e";
    let res = client.parse_announce_response(data)?;

    assert_eq!(res.interval, 1800);
    assert_eq!(res.complete, None);
    assert_eq!(res.incomplete, None);
    Ok(())
}

#[test]
fn test_parse_announce_response_ok() -> Result<()> {
    let client = client()?;
    let data = b"d8:completei5e10:incompletei3e8:intervali1800e12:min intervali900e10:tracker id6:abc12315:warning message7:be caree";
    let res = client.parse_announce_response(data)?;

    assert_eq!(res.interval, 1800);
    assert_eq!(res.min_interval, Some(900));
    assert_eq!(res.tracker_id.as_deref(), Some("abc123"));
    assert_eq!(res.complete, Some(5));
    assert_eq!(res.incomplete, Some(3));
    assert_eq!(res.warning.as_deref(), Some("be care"));
    Ok(())
}

#[test]
fn test_parse_announce_response_failure() -> Result<()> {
    let client = client()?;
    let data = b"d14:failure reason11:bad passkeye";
    let res = client.parse_announce_response(data);

    assert!(matches!(&res, Err(TrackerError::TrackerFailure(_))));
    if let Err(TrackerError::TrackerFailure(reason)) = res {
        assert_eq!(reason, "bad passkey");
    }
    Ok(())
}

#[test]
fn test_parse_announce_response_invalid() -> Result<()> {
    let client = client()?;
    let res = client.parse_announce_response(b"i42e");

    assert!(matches!(res, Err(TrackerError::InvalidResponse(_))));
    Ok(())
}

#[test]
fn test_parse_scrape_response_ok() -> Result<()> {
    let client = client()?;
    let hash = hash();

    let mut stats = HashMap::new();
    stats.insert(b"complete".to_vec(), Value::Int(10));
    stats.insert(b"incomplete".to_vec(), Value::Int(2));
    stats.insert(b"downloaded".to_vec(), Value::Int(7));
    stats.insert(b"name".to_vec(), Value::Bytes(b"test".to_vec()));

    let mut files = HashMap::new();
    files.insert(hash.to_vec(), Value::Dict(stats));

    let mut root = HashMap::new();
    root.insert(b"files".to_vec(), Value::Dict(files));

    let data = bencode::encode(&Value::Dict(root))?;
    let res = client.parse_scrape_response(&data, &hash)?;

    assert_eq!(res.complete, 10);
    assert_eq!(res.incomplete, 2);
    assert_eq!(res.downloaded, 7);
    assert_eq!(res.name.as_deref(), Some("test"));
    Ok(())
}

#[test]
fn test_parse_scrape_response_without_downloaded() -> Result<()> {
    let client = client()?;
    let hash = hash();
    let mut data = b"d5:filesd20:".to_vec();
    data.extend_from_slice(&hash);
    data.extend_from_slice(b"d8:completei5e10:incompletei3eeee");

    let res = client.parse_scrape_response(&data, &hash)?;
    assert_eq!((res.complete, res.incomplete, res.downloaded), (5, 3, 0));
    Ok(())
}

#[test]
fn test_parse_scrape_response_missing_files() -> Result<()> {
    let client = client()?;
    let hash = hash();

    let data = bencode::encode(&Value::Dict(HashMap::new()))?;
    let res = client.parse_scrape_response(&data, &hash);

    assert!(matches!(res, Err(TrackerError::InvalidResponse(_))));
    Ok(())
}

#[test]
fn test_parse_scrape_response_missing_torrent() -> Result<()> {
    let client = client()?;
    let hash = hash();
    let other = [9u8; 20];

    let mut stats = HashMap::new();
    stats.insert(b"complete".to_vec(), Value::Int(1));
    stats.insert(b"incomplete".to_vec(), Value::Int(1));
    stats.insert(b"downloaded".to_vec(), Value::Int(1));

    let mut files = HashMap::new();
    files.insert(other.to_vec(), Value::Dict(stats));

    let mut root = HashMap::new();
    root.insert(b"files".to_vec(), Value::Dict(files));

    let data = bencode::encode(&Value::Dict(root))?;
    let res = client.parse_scrape_response(&data, &hash);

    assert!(matches!(res, Err(TrackerError::InvalidResponse(_))));
    Ok(())
}

#[test]
fn test_format_response_preview_html() -> Result<()> {
    let client = client()?;
    let data = b"<!DOCTYPE html><title>Denied</title>";
    let msg = client.format_response_preview(data);

    assert_eq!(msg, "Received HTML page with title: \"Denied\"");
    Ok(())
}

#[test]
fn test_format_response_preview_gzip() -> Result<()> {
    let client = client()?;
    let data = [0x1f, 0x8b, 0x08, 0x00];
    let msg = client.format_response_preview(&data);

    assert_eq!(
        msg,
        "Received gzip-compressed response (tracker may require Accept-Encoding header)"
    );
    Ok(())
}

#[tokio::test]
async fn test_announce_ok() -> Result<()> {
    let mut dict = HashMap::new();
    dict.insert(b"interval".to_vec(), Value::Int(1800));
    dict.insert(b"complete".to_vec(), Value::Int(5));
    dict.insert(b"incomplete".to_vec(), Value::Int(2));
    let body = bencode::encode(&Value::Dict(dict))?;

    let http = mock_http(StatusCode::OK, body);
    let client = client_with_http(http);
    let res = client.announce("https://tracker.test/announce", &req(hash())).await?;

    assert_eq!(res.interval, 1800);
    assert_eq!(res.complete, Some(5));
    assert_eq!(res.incomplete, Some(2));
    Ok(())
}

#[tokio::test]
async fn test_announce_http_error_status() -> Result<()> {
    let http = mock_http(StatusCode::INTERNAL_SERVER_ERROR, Vec::new());
    let client = client_with_http(http);
    let res = client.announce("https://tracker.test/announce", &req(hash())).await;

    assert!(matches!(&res, Err(TrackerError::HttpError(_))));
    if let Err(TrackerError::HttpError(msg)) = res {
        assert!(msg.contains("500"));
    }
    Ok(())
}

#[tokio::test]
async fn test_announce_invalid_bencode() -> Result<()> {
    let http = mock_http(StatusCode::OK, b"i42e".to_vec());
    let client = client_with_http(http);
    let res = client.announce("https://tracker.test/announce", &req(hash())).await;

    assert!(matches!(res, Err(TrackerError::InvalidResponse(_))));
    Ok(())
}

#[tokio::test]
async fn test_scrape_ok() -> Result<()> {
    let hash = hash();
    let mut stats = HashMap::new();
    stats.insert(b"complete".to_vec(), Value::Int(2));
    stats.insert(b"incomplete".to_vec(), Value::Int(1));
    stats.insert(b"downloaded".to_vec(), Value::Int(3));

    let mut files = HashMap::new();
    files.insert(hash.to_vec(), Value::Dict(stats));

    let mut root = HashMap::new();
    root.insert(b"files".to_vec(), Value::Dict(files));

    let body = bencode::encode(&Value::Dict(root))?;
    let http = mock_http(StatusCode::OK, body);
    let client = client_with_http(http);
    let res = client.scrape("https://tracker.test/announce", &hash).await?;

    assert_eq!(res.complete, 2);
    assert_eq!(res.incomplete, 1);
    assert_eq!(res.downloaded, 3);
    Ok(())
}

#[tokio::test]
async fn test_scrape_http_error_status() -> Result<()> {
    let http = mock_http(StatusCode::FORBIDDEN, Vec::new());
    let client = client_with_http(http);
    let res = client.scrape("https://tracker.test/announce", &hash()).await;

    assert!(res.is_err_and(|e| e.is_scrape_refusal() && e.to_string().contains("403")));
    for status in [StatusCode::TOO_MANY_REQUESTS, StatusCode::BAD_GATEWAY] {
        let client = client_with_http(mock_http(status, Vec::new()));
        let res = client.scrape("https://tracker.test/announce", &hash()).await;
        assert!(res.is_err_and(|e| !e.is_scrape_refusal()));
    }
    Ok(())
}

#[tokio::test]
async fn test_scrape_invalid_bencode() -> Result<()> {
    let http = mock_http(StatusCode::OK, b"i42e".to_vec());
    let client = client_with_http(http);
    let res = client.scrape("https://tracker.test/announce", &hash()).await;

    assert!(matches!(res, Err(TrackerError::InvalidResponse(_))));
    Ok(())
}

#[test]
fn peers_are_read_in_every_format() {
    let read = |data: &[u8]| match bencode::parse(data) {
        Ok(serde_bencode::value::Value::Dict(dict)) => {
            parse_peers(&dict).iter().map(ToString::to_string).collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    // The second address is private: other peers cannot reach it
    assert_eq!(
        read(b"d5:peers12:\x01\x02\x03\x04\x1a\xe1\x0a\x00\x00\x01\x1a\xe1e"),
        ["1.2.3.4:6881"]
    );
    assert_eq!(read(b"d5:peersld2:ip7:1.2.3.44:porti80eeee"), ["1.2.3.4:80"]);
    assert_eq!(
        read(b"d6:peers618:\x20\x01\x0d\xb8\0\0\0\0\0\0\0\0\0\0\0\x01\x00\x50e"),
        ["[2001:db8::1]:80"]
    );
    assert_eq!(read(b"de"), Vec::<String>::new());
}

#[test]
fn the_tracker_id_is_encoded() -> Result<()> {
    let client = client()?;
    let mut req = req(hash());
    req.tracker_id = Some("a&b=c d+/".to_string());
    let url = client.build_announce_url("https://tracker.test/announce", &req);
    assert!(url.contains("&trackerid=a%26b%3Dc%20d%2B%2F"), "{url}");
    Ok(())
}
