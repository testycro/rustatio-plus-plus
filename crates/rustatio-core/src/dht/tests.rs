use super::*;

fn from(last: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(9, 9, 9, last), 6000)
}

fn dict(packet: &[u8]) -> Dict {
    match bencode::parse(packet) {
        Ok(Value::Dict(dict)) => dict,
        _ => Dict::new(),
    }
}

fn body(packets: &[Packet]) -> Dict {
    match dict(&packets[0].0).remove(b"r".as_ref()) {
        Some(Value::Dict(body)) => body,
        _ => Dict::new(),
    }
}

/// `ro` keeps the node from asking something back
fn request(method: &str, args: &[u8], tid: &[u8]) -> Vec<u8> {
    let mut out = b"d1:ad2:id20:abcdefghij0123456789".to_vec();
    out.extend_from_slice(args);
    out.extend_from_slice(format!("e1:q{}:{method}2:roi1e1:t", method.len()).as_bytes());
    string(&mut out, tid);
    out.extend_from_slice(b"1:y1:qe");
    out
}

#[test]
fn the_request_identifier_is_sent_back_whatever_its_length() {
    let now = Instant::now();
    let mut node = Node::new(now, false);
    for tid in [&b"a"[..], b"\x00\xff", b"abcd", b"12345678"] {
        let packets = node.handle(&request("ping", b"", tid), from(1), now);
        assert_eq!(packets.len(), 1);
        assert_eq!(bytes(&dict(&packets[0].0), b"t"), Some(tid));
        assert_eq!(id_of(&body(&packets), b"id"), Some(node.id));
    }
    let unknown = node.handle(&request("vote", b"", b"aa"), from(1), now);
    assert_eq!(bytes(&dict(&unknown[0].0), b"y"), Some(&b"e"[..]));
    assert_eq!(node.handle(b"garbage", from(1), now), Vec::new());
}

#[test]
fn announced_peers_are_given_to_the_others_until_they_expire() {
    let now = Instant::now();
    let mut node = Node::new(now, false);
    let hash = b"9:info_hash20:hhhhhhhhhhhhhhhhhhhh";
    let first = body(&node.handle(&request("get_peers", hash, b"aa"), from(1), now));
    assert!(!first.contains_key(b"values".as_ref()));
    let token = bytes(&first, b"token").unwrap_or_default().to_vec();

    let mut args = hash.to_vec();
    args.extend_from_slice(b"4:porti7000e5:token");
    string(&mut args, &token);
    let stolen = node.handle(&request("announce_peer", &args, b"aa"), from(2), now);
    assert_eq!(bytes(&dict(&stolen[0].0), b"y"), Some(&b"e"[..]));
    let stored = node.handle(&request("announce_peer", &args, b"aa"), from(1), now);
    assert_eq!(bytes(&dict(&stored[0].0), b"y"), Some(&b"r"[..]));

    let found = body(&node.handle(&request("get_peers", hash, b"aa"), from(3), now));
    let peer = Value::Bytes(vec![9, 9, 9, 1, 0x1b, 0x58]);
    assert_eq!(found.get(b"values".as_ref()), Some(&Value::List(vec![peer])));
    let later = now + PEER_LIFETIME;
    let expired = body(&node.handle(&request("get_peers", hash, b"aa"), from(3), later));
    assert!(!expired.contains_key(b"values".as_ref()));
}

#[test]
fn only_the_node_that_was_asked_can_answer() {
    let now = Instant::now();
    let mut node = Node::new(now, false);
    let own = node.id;
    let query = node.find_node(from(1), &own, now);
    assert!(query.is_some());
    let mut answer = b"d1:rd2:id20:abcdefghij0123456789e1:t2:".to_vec();
    answer.extend_from_slice(&node.next_query.to_be_bytes());
    answer.extend_from_slice(b"1:y1:re");
    node.handle(&answer, from(2), now);
    assert_eq!(node.size(), 0);
    node.handle(&answer, from(1), now);
    assert_eq!(node.size(), 1);

    // A node that stops answering is forgotten
    for step in 0..10 {
        node.tick(now + NODE_STALE + TICK * (step + 1));
    }
    assert_eq!(node.size(), 0);
}

#[test]
fn a_node_that_changed_or_answers_errors_is_not_asked_forever() {
    let now = Instant::now();
    let mut node = Node::new(now, false);
    let own = node.id;
    let answer = |node: &mut Node, start: &[u8], end: &[u8], now| {
        let tid = node.next_query.to_be_bytes();
        node.handle(&[start, b"1:t2:", &tid, end].concat(), from(1), now);
    };
    assert!(node.find_node(from(1), &own, now).is_some());
    answer(&mut node, b"d1:rd2:id20:abcdefghij0123456789e", b"1:y1:re", now);
    assert_eq!(node.size(), 1);

    // Restarted with another identifier: one node, not two
    assert!(node.find_node(from(1), &own, now).is_some());
    answer(&mut node, b"d1:rd2:id20:ABCDEFGHIJ0123456789e", b"1:y1:re", now);
    assert_eq!(node.size(), 1);

    // It only answers errors from now on
    for step in 1..5 {
        let later = now + NODE_STALE + TICK * step;
        node.tick(later);
        answer(&mut node, b"d1:eli202e5:Errore", b"1:y1:ee", later);
    }
    node.tick(now + NODE_STALE + TICK * 5);
    assert_eq!(node.size(), 0);
}

#[test]
fn requests_of_one_address_are_limited() {
    let now = Instant::now();
    let mut node = Node::new(now, false);
    let ip = *from(1).ip();
    assert!((0..REQUESTS_PER_PERIOD).all(|_| node.allow_request(ip, now)));
    assert!(!node.allow_request(ip, now));
    assert!(node.allow_request(*from(2).ip(), now));
    assert!(node.allow_request(ip, now + REQUEST_PERIOD));
}

#[test]
fn identifier_follows_the_address() {
    // Examples of BEP 42
    for (ip, seed, start) in [
        ([124, 31, 75, 21], 1, [0x5f, 0xbf, 0xb8]),
        ([21, 75, 31, 124], 86, [0x5a, 0x3c, 0xe8]),
        ([65, 23, 51, 170], 22, [0xa5, 0xd4, 0x30]),
    ] {
        let mut id = [0; 20];
        id[19] = seed;
        assert_eq!(secure_id(Ipv4Addr::from(ip), id)[..3], start);
    }

    let mut node = Node::new(Instant::now(), false);
    let address = Ipv4Addr::new(124, 31, 75, 21);
    node.vote_address(address, *from(1).ip());
    node.vote_address(address, *from(1).ip());
    node.vote_address(address, *from(2).ip());
    assert_eq!(node.address, None);
    node.vote_address(address, *from(3).ip());
    assert_eq!(node.id, secure_id(address, node.id));
    assert_eq!(node.address, Some(address));
}

#[tokio::test]
async fn nodes_find_each_other_through_a_first_one() -> std::io::Result<()> {
    let mut sockets = Vec::new();
    for _ in 0..12 {
        sockets.push(UdpSocket::bind("127.0.0.1:0").await?);
    }
    let first = sockets[0].local_addr()?;
    let tasks: Vec<_> = sockets
        .into_iter()
        .map(|socket| tokio::spawn(run(socket, vec![first.to_string()], true)))
        .collect();

    let client = UdpSocket::bind("127.0.0.1:0").await?;
    let mut buffer = [0; 2048];
    let mut known = 0;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let find = request("find_node", b"6:target20:abcdefghij0123456789", b"aa");
        client.send_to(&find, first).await?;
        let answer = tokio::time::timeout(TICK, client.recv(&mut buffer)).await??;
        let body = body(&[(buffer[..answer].to_vec(), from(1))]);
        known = bytes(&body, b"nodes").unwrap_or_default().len() / 26;
        if known == K {
            break;
        }
    }
    for task in tasks {
        task.abort();
    }
    assert_eq!(known, K);
    Ok(())
}
