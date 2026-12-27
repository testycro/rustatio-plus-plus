use super::*;
use serde_bencode::value::Value;
use std::collections::HashMap;
use std::path::PathBuf;

fn info_hash(data: &[u8]) -> Result<[u8; 20]> {
    calculate_info_hash(data)
}

fn dict(entries: Vec<(Vec<u8>, Value)>) -> Value {
    let mut map = HashMap::new();
    for (key, value) in entries {
        map.insert(key, value);
    }
    Value::Dict(map)
}

fn bytes(value: &str) -> Value {
    Value::Bytes(value.as_bytes().to_vec())
}

fn int(value: i64) -> Value {
    Value::Int(value)
}

fn list(values: Vec<Value>) -> Value {
    Value::List(values)
}

fn pieces(count: usize) -> Value {
    let data = vec![0u8; count * 20];
    Value::Bytes(data)
}

fn sample_single_file() -> Value {
    dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("file.txt")),
                (b"piece length".to_vec(), int(16384)),
                (b"pieces".to_vec(), pieces(2)),
                (b"length".to_vec(), int(123)),
            ]),
        ),
    ])
}

fn sample_with_announce_list(announce: Option<&str>, tiers: Vec<Vec<&str>>) -> Value {
    let mut entries = vec![
        (
            b"announce-list".to_vec(),
            list(
                tiers.into_iter().map(|tier| list(tier.into_iter().map(bytes).collect())).collect(),
            ),
        ),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("file.txt")),
                (b"piece length".to_vec(), int(16384)),
                (b"pieces".to_vec(), pieces(1)),
                (b"length".to_vec(), int(123)),
            ]),
        ),
    ];
    if let Some(url) = announce {
        entries.push((b"announce".to_vec(), bytes(url)));
    }
    dict(entries)
}

fn sample_multi_file() -> Value {
    let file_a = dict(vec![
        (b"length".to_vec(), int(100)),
        (b"path".to_vec(), list(vec![bytes("dir"), bytes("a.bin")])),
    ]);
    let file_b = dict(vec![
        (b"length".to_vec(), int(50)),
        (b"path".to_vec(), list(vec![bytes("dir"), bytes("b.bin")])),
    ]);

    dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (b"announce-list".to_vec(), list(vec![list(vec![bytes("http://tracker.test/announce")])])),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("folder")),
                (b"piece length".to_vec(), int(16384)),
                (b"pieces".to_vec(), pieces(1)),
                (b"files".to_vec(), list(vec![file_a, file_b])),
            ]),
        ),
    ])
}

fn encode(value: &Value) -> Result<Vec<u8>> {
    bencode::encode(value).map_err(TorrentError::from)
}

fn temp_path(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(name);
    path
}

#[test]
fn test_info_hash_hex() {
    let info = TorrentInfo {
        info_hash: [
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc,
            0xde, 0xf0, 0x12, 0x34, 0x56, 0x78,
        ],
        announce: "http://tracker.example.com/announce".to_string(),
        announce_list: None,
        name: "test".to_string(),
        total_size: 1024,
        piece_length: 256,
        num_pieces: 4,
        creation_date: None,
        comment: None,
        created_by: None,
        is_single_file: true,
        private: None,
        file_count: 1,
        files: vec![],
    };

    assert_eq!(info.info_hash_hex(), "123456789abcdef0123456789abcdef012345678");
}

#[test]
fn test_from_bytes_single_file() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;

    assert_eq!(torrent.announce, "http://tracker.test/announce");
    assert_eq!(torrent.name, "file.txt");
    assert_eq!(torrent.total_size, 123);
    assert_eq!(torrent.piece_length, 16384);
    assert_eq!(torrent.num_pieces, 2);
    assert!(torrent.is_single_file);
    assert_eq!(torrent.file_count, 1);
    assert_eq!(torrent.files.len(), 1);
    Ok(())
}

#[test]
fn test_from_bytes_multi_file() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;

    assert_eq!(torrent.total_size, 150);
    assert_eq!(torrent.file_count, 2);
    assert!(!torrent.is_single_file);
    assert_eq!(torrent.files.len(), 2);
    assert_eq!(torrent.files[0].path, vec!["dir".to_string(), "a.bin".to_string()]);
    Ok(())
}

#[test]
fn test_from_bytes_missing_info() -> Result<()> {
    let data = encode(&dict(vec![(b"announce".to_vec(), bytes("http://tracker.test/announce"))]))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn test_from_bytes_missing_announce() -> Result<()> {
    let data = encode(&dict(vec![(
        b"info".to_vec(),
        dict(vec![
            (b"name".to_vec(), bytes("file.txt")),
            (b"piece length".to_vec(), int(1)),
            (b"pieces".to_vec(), pieces(1)),
            (b"length".to_vec(), int(1)),
        ]),
    )]))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::BencodeError(_))));
    Ok(())
}

#[test]
fn test_from_bytes_uses_first_announce_list_url() -> Result<()> {
    let tracker = "http://tracker.first/announce?passkey=fixture";

    for announce in [None, Some(""), Some(" \t\r\n")] {
        let data = encode(&sample_with_announce_list(
            announce,
            vec![vec![tracker], vec!["http://tracker.second/announce"]],
        ))?;
        let torrent = TorrentInfo::from_bytes(&data)?;
        let summary = TorrentSummary::from_bytes(&data)?;

        assert_eq!(torrent.announce, tracker);
        assert_eq!(summary.announce, tracker);
    }
    Ok(())
}

#[test]
fn test_from_bytes_announce_list_skips_blank_urls_and_empty_tiers() -> Result<()> {
    for announce in [None, Some("")] {
        let data = encode(&sample_with_announce_list(
            announce,
            vec![vec![], vec!["", " \t"], vec!["http://tracker.test/announce"]],
        ))?;

        assert_eq!(TorrentInfo::from_bytes(&data)?.announce, "http://tracker.test/announce");
        assert_eq!(TorrentSummary::from_bytes(&data)?.announce, "http://tracker.test/announce");
    }
    Ok(())
}

#[test]
fn test_from_bytes_preserves_nonblank_primary_announce() -> Result<()> {
    let tracker = "https://tracker.primary/announce?passkey=fixture";
    let data = encode(&sample_with_announce_list(
        Some(tracker),
        vec![vec!["http://tracker.fallback/announce"]],
    ))?;

    assert_eq!(TorrentInfo::from_bytes(&data)?.announce, tracker);
    assert_eq!(TorrentSummary::from_bytes(&data)?.announce, tracker);
    Ok(())
}

#[test]
fn test_from_bytes_rejects_blank_announce_without_usable_fallback() -> Result<()> {
    for tiers in [vec![], vec![vec!["", " \t"]]] {
        let data = encode(&sample_with_announce_list(Some(""), tiers))?;

        assert!(matches!(TorrentInfo::from_bytes(&data), Err(TorrentError::BencodeError(_))));
        assert!(matches!(TorrentSummary::from_bytes(&data), Err(TorrentError::BencodeError(_))));
    }
    Ok(())
}

#[test]
fn test_from_bytes_missing_length_and_files() -> Result<()> {
    let data = encode(&dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("file")),
                (b"piece length".to_vec(), int(1)),
                (b"pieces".to_vec(), pieces(1)),
            ]),
        ),
    ]))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

fn torrent_with(announce: &str, name: &str, piece_length: i64, pieces_len: usize) -> Value {
    dict(vec![
        (b"announce".to_vec(), bytes(announce)),
        (b"comment".to_vec(), bytes("line1\nline2\r\u{202E}evil\u{0007}")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes(name)),
                (b"piece length".to_vec(), int(piece_length)),
                (b"pieces".to_vec(), Value::Bytes(vec![0u8; pieces_len])),
                (b"length".to_vec(), int(10)),
            ]),
        ),
    ])
}

#[test]
fn test_text_fields_are_cleaned() -> Result<()> {
    let name = "Show\n2024-01-01 ERROR [other] forged line\u{202E}gpj.exe";
    let data = encode(&torrent_with("http://tracker.test/a", name, 16384, 20))?;
    for (got_name, comment) in [
        {
            let t = TorrentInfo::from_bytes(&data)?;
            (t.name, t.comment)
        },
        {
            let t = TorrentSummary::from_bytes(&data)?;
            (t.name, t.comment)
        },
    ] {
        assert!(!got_name.contains('\n'));
        assert!(!got_name.contains('\u{202E}'));
        assert_eq!(got_name, "Show 2024-01-01 ERROR [other] forged linegpj.exe");
        assert_eq!(comment.as_deref(), Some("line1 line2 evil"));
    }

    let long = "a".repeat(MAX_NAME_CHARS + 50);
    let data = encode(&torrent_with("http://tracker.test/a", &long, 16384, 20))?;
    assert_eq!(TorrentSummary::from_bytes(&data)?.name.chars().count(), MAX_NAME_CHARS);

    let data = encode(&torrent_with("http://tracker.test/a", "\n\t ", 16384, 20))?;
    assert_eq!(TorrentSummary::from_bytes(&data)?.name, "Unnamed torrent");
    Ok(())
}

#[test]
fn test_tracker_urls_are_validated() -> Result<()> {
    assert!(sanitize_tracker_url("http://t.test/announce?passkey=1").is_some());
    assert!(sanitize_tracker_url(" https://t.test/a ").is_some());
    assert!(sanitize_tracker_url("udp://t.test:80").is_some());
    assert!(sanitize_tracker_url("file:///etc/passwd").is_none());
    assert!(sanitize_tracker_url("javascript:alert(1)").is_none());
    assert!(sanitize_tracker_url("gopher://t.test").is_none());
    assert!(sanitize_tracker_url("http://t.test/a\r\nX-Injected: 1").is_none());
    assert!(sanitize_tracker_url("http:///nohost").is_none());
    assert!(sanitize_tracker_url("http://u@:80/").is_none());
    let long = format!("http://t.test/{}", "a".repeat(MAX_TRACKER_URL_LEN));
    assert!(sanitize_tracker_url(&long).is_none());

    // Invalid primary announce falls back to a valid announce-list entry
    let data = encode(&sample_with_announce_list(
        Some("file:///etc/passwd"),
        vec![vec!["javascript:x", "http://ok.test/announce"]],
    ))?;
    let torrent = TorrentSummary::from_bytes(&data)?;
    assert_eq!(torrent.announce, "http://ok.test/announce");
    assert_eq!(torrent.announce_list, Some(vec![vec!["http://ok.test/announce".to_string()]]));

    // Nothing usable: refused
    let data = encode(&sample_with_announce_list(Some("ftp://x"), vec![vec!["nope"]]))?;
    assert!(TorrentSummary::from_bytes(&data).is_err());
    Ok(())
}

#[test]
fn test_tracker_count_is_capped() -> Result<()> {
    let urls: Vec<String> = (0..MAX_TRACKERS + 40).map(|i| format!("http://t{i}.test/a")).collect();
    let tiers = vec![urls.iter().map(String::as_str).collect::<Vec<_>>(); 2];
    let data = encode(&sample_with_announce_list(None, tiers))?;
    let torrent = TorrentSummary::from_bytes(&data)?;
    let total: usize = torrent.announce_list.iter().flatten().map(Vec::len).sum();
    assert_eq!(total, MAX_TRACKERS);
    Ok(())
}

#[test]
fn test_piece_fields_are_checked() -> Result<()> {
    let zero = encode(&torrent_with("http://t.test/a", "n", 0, 20))?;
    assert!(TorrentInfo::from_bytes(&zero).is_err());
    assert!(TorrentSummary::from_bytes(&zero).is_err());
    let partial = encode(&torrent_with("http://t.test/a", "n", 16384, 30))?;
    assert!(TorrentInfo::from_bytes(&partial).is_err());
    assert!(TorrentSummary::from_bytes(&partial).is_err());
    Ok(())
}

#[test]
fn test_from_bytes_rejects_negative_sizes() -> Result<()> {
    let single = |piece_length: i64, length: i64| {
        encode(&dict(vec![
            (b"announce".to_vec(), bytes("http://tracker.test/announce")),
            (
                b"info".to_vec(),
                dict(vec![
                    (b"name".to_vec(), bytes("file")),
                    (b"piece length".to_vec(), int(piece_length)),
                    (b"pieces".to_vec(), pieces(1)),
                    (b"length".to_vec(), int(length)),
                ]),
            ),
        ]))
    };

    for data in [single(16384, -1)?, single(-16384, 10)?] {
        assert!(matches!(TorrentInfo::from_bytes(&data), Err(TorrentError::InvalidStructure(_))));
        assert!(matches!(
            TorrentSummary::from_bytes(&data),
            Err(TorrentError::InvalidStructure(_))
        ));
    }
    Ok(())
}

#[test]
fn test_from_bytes_rejects_total_size_overflow() -> Result<()> {
    let file = |length: i64| {
        dict(vec![(b"length".to_vec(), int(length)), (b"path".to_vec(), list(vec![bytes("a")]))])
    };
    let data = encode(&dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("folder")),
                (b"piece length".to_vec(), int(16384)),
                (b"pieces".to_vec(), pieces(1)),
                (b"files".to_vec(), list(vec![file(i64::MAX), file(i64::MAX), file(i64::MAX)])),
            ]),
        ),
    ]))?;

    assert!(matches!(TorrentInfo::from_bytes(&data), Err(TorrentError::InvalidStructure(_))));
    assert!(matches!(TorrentSummary::from_bytes(&data), Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn test_from_bytes_invalid_file_entry() -> Result<()> {
    let data = encode(&dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("folder")),
                (b"piece length".to_vec(), int(1)),
                (b"pieces".to_vec(), pieces(1)),
                (b"files".to_vec(), list(vec![bytes("bad")])),
            ]),
        ),
    ]))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn test_from_bytes_invalid_file_path() -> Result<()> {
    let bad_file = dict(vec![(b"length".to_vec(), int(1))]);
    let data = encode(&dict(vec![
        (b"announce".to_vec(), bytes("http://tracker.test/announce")),
        (
            b"info".to_vec(),
            dict(vec![
                (b"name".to_vec(), bytes("folder")),
                (b"piece length".to_vec(), int(1)),
                (b"pieces".to_vec(), pieces(1)),
                (b"files".to_vec(), list(vec![bad_file])),
            ]),
        ),
    ]))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn test_from_bytes_root_not_dict() -> Result<()> {
    let data = bencode::encode(&int(5))?;
    let res = TorrentInfo::from_bytes(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn test_from_file_and_summary() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let path = temp_path("rustatio_test.torrent");
    std::fs::write(&path, &data)?;

    let torrent = TorrentInfo::from_file(&path)?;
    let summary = TorrentInfo::from_file_summary(&path)?;

    assert_eq!(torrent.announce, summary.announce);
    std::fs::remove_file(&path)?;
    Ok(())
}

#[test]
fn test_from_bytes_summary() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let summary = TorrentInfo::from_bytes_summary(&data)?;

    assert!(summary.files.is_empty());
    assert_eq!(summary.file_count, 2);
    Ok(())
}

#[test]
fn test_get_tracker_url() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;

    assert_eq!(torrent.get_tracker_url(), "http://tracker.test/announce");
    Ok(())
}

#[test]
fn test_get_all_tracker_urls() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;
    let urls = torrent.get_all_tracker_urls();

    assert!(urls.contains(&"http://tracker.test/announce".to_string()));
    Ok(())
}

#[test]
fn test_summary_uses_files_len() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;
    let mut with_files = torrent;
    with_files.file_count = 0;
    let summary = with_files.summary();

    assert_eq!(summary.file_count, 2);
    Ok(())
}

#[test]
fn test_without_files() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let torrent = TorrentInfo::from_bytes(&data)?;
    let trimmed = torrent.without_files();

    assert!(trimmed.files.is_empty());
    assert_eq!(trimmed.file_count, 2);
    Ok(())
}

#[test]
fn test_summary_from_bytes_single_file() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let summary = TorrentSummary::from_bytes(&data)?;

    assert_eq!(summary.total_size, 123);
    assert_eq!(summary.file_count, 1);
    assert!(summary.is_single_file);
    Ok(())
}

#[test]
fn test_summary_from_bytes_multi_file() -> Result<()> {
    let data = encode(&sample_multi_file())?;
    let summary = TorrentSummary::from_bytes(&data)?;

    assert_eq!(summary.total_size, 150);
    assert_eq!(summary.file_count, 2);
    assert!(!summary.is_single_file);
    Ok(())
}

#[test]
fn test_summary_to_info() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let summary = TorrentSummary::from_bytes(&data)?;
    let info = summary.to_info();

    assert!(info.files.is_empty());
    assert_eq!(info.file_count, 1);
    Ok(())
}

#[test]
fn test_info_hash_from_bytes() -> Result<()> {
    let data = encode(&sample_single_file())?;
    let parsed = info_hash(&data)?;

    let info_dict = dict(vec![
        (b"name".to_vec(), bytes("file.txt")),
        (b"piece length".to_vec(), int(16384)),
        (b"pieces".to_vec(), pieces(2)),
        (b"length".to_vec(), int(123)),
    ]);
    let info_bytes = bencode::encode(&info_dict)?;

    let mut hasher = Sha1::new();
    hasher.update(&info_bytes);
    let result = hasher.finalize();

    let mut expected = [0u8; 20];
    expected.copy_from_slice(&result);
    assert_eq!(parsed, expected);
    Ok(())
}

#[test]
fn test_info_hash_uses_original_bytes() -> Result<()> {
    // "4:info" appears in a value before the real key; info keys are unsorted.
    let info = b"d6:lengthi3e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let unsorted = b"d4:name1:a6:lengthi3e12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
    let mut data = b"d8:announce10:http://t/a7:comment4:info4:info".to_vec();
    data.extend_from_slice(unsorted);
    data.push(b'e');

    let mut hasher = Sha1::new();
    hasher.update(unsorted);
    let mut expected = [0u8; 20];
    expected.copy_from_slice(&hasher.finalize());

    assert_eq!(info_hash(&data)?, expected);
    assert_eq!(TorrentInfo::from_bytes(&data)?.info_hash, expected);
    assert_ne!(info_hash(&data)?, {
        let mut sorted = Sha1::new();
        sorted.update(info);
        let mut out = [0u8; 20];
        out.copy_from_slice(&sorted.finalize());
        out
    });
    Ok(())
}

#[test]
fn test_info_hash_missing_info_marker() -> Result<()> {
    let data = bencode::encode(&dict(vec![(b"foo".to_vec(), bytes("bar"))]))?;
    let res = info_hash(&data);

    assert!(matches!(res, Err(TorrentError::InvalidStructure(_))));
    Ok(())
}

#[test]
fn trackers_can_be_edited_and_replaced() {
    let torrent =
        TorrentInfo { announce: "https://a.test/old/announce".into(), ..Default::default() };
    let urls = vec![" udp://b.test:80 ".to_string(), String::new(), torrent.announce.clone()];
    let edited = torrent.with_trackers(&urls).unwrap_or_default();
    assert_eq!(edited.announce, "udp://b.test:80");
    assert_eq!(edited.announce_list.as_ref().map(Vec::len), Some(2));
    assert!(torrent.with_trackers(&[]).is_err());
    assert!(torrent.with_trackers(&["ftp://x".to_string()]).is_err());

    let replaced = edited.with_tracker_replaced("old", "new").ok().flatten();
    let tiers = replaced.and_then(|t| t.announce_list).unwrap_or_default();
    assert_eq!(tiers[1], vec!["https://a.test/new/announce".to_string()]);
    assert!(matches!(edited.with_tracker_replaced("missing", "x"), Ok(None)));
    assert!(edited.with_tracker_replaced("udp://", "").is_err());
}

#[test]
fn write_trackers_only_changes_the_trackers() {
    let data = b"d8:announce8:http://a7:comment2:hi4:infod6:lengthi5e4:name1:x\
12:piece lengthi5e6:pieces20:aaaaaaaaaaaaaaaaaaaa7:privatei1ee7:unknowni1ee";
    let torrent = TorrentInfo::from_bytes(data).unwrap_or_default();
    let urls = ["http://b/1".to_string(), "http://c/2".to_string()];
    let edited = torrent.with_trackers(&urls).unwrap_or_default();

    let out = edited.write_trackers(data).unwrap_or_default();
    let read = TorrentInfo::from_bytes(&out).unwrap_or_default();
    assert_eq!(read.info_hash, torrent.info_hash);
    assert_eq!((read.announce, read.announce_list), (edited.announce, edited.announce_list));

    // Back to the first trackers: the very same file
    assert_eq!(torrent.write_trackers(&out).ok().as_deref(), Some(&data[..]));
    let other = TorrentInfo { info_hash: [1; 20], ..torrent };
    assert!(other.write_trackers(data).is_err());
    assert!(other.write_trackers(b"nope").is_err());
}

#[test]
fn extra_trackers_are_those_of_public_torrents() {
    let mut torrent = TorrentInfo {
        announce: "http://a.test/announce".into(),
        announce_list: Some(vec![
            vec!["http://a.test/announce".into(), "udp://b.test:80/announce".into()],
            vec!["http://B.test:80/announce".into(), "https://c.test/announce".into()],
        ]),
        ..Default::default()
    };
    assert_eq!(torrent.extra_trackers(), Vec::<String>::new(), "unknown");
    torrent.private = Some(true);
    assert_eq!(torrent.extra_trackers(), Vec::<String>::new());
    torrent.private = Some(false);
    assert_eq!(torrent.extra_trackers(), ["udp://b.test:80/announce", "https://c.test/announce"]);

    let data = |private: &str| {
        format!(
            "d8:announce8:http://a4:infod6:lengthi5e4:name1:x12:piece lengthi5e\
6:pieces20:aaaaaaaaaaaaaaaaaaaa{private}ee"
        )
    };
    let read = |private: &str| {
        let data = data(private);
        let info = TorrentInfo::from_bytes(data.as_bytes()).ok().and_then(|t| t.private);
        let summary = TorrentSummary::from_bytes(data.as_bytes()).ok().and_then(|t| t.private);
        assert_eq!(info, summary);
        info
    };
    assert_eq!(read("7:privatei1e"), Some(true));
    assert_eq!(read(""), Some(false));
}
