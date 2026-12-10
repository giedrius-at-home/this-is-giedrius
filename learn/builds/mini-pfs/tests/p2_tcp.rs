//! Part two, optional: the same servers and client over TCP on 127.0.0.1.
//! `cargo test --test p2_tcp`. Where the machine does not let a test
//! listen on a port, the test fails saying so; with `PFS_ALLOW_NO_SOCKET=1`
//! it prints that line and passes instead.

mod common;

use std::collections::BTreeMap;
use std::io::{Cursor, ErrorKind};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use mini_pfs::tcp::{call, read_frame, run, serve};
use mini_pfs::wire::MAX_BODY;
use mini_pfs::{Addr, Answer, Client, Disk, DiskConfig, LayoutSpec, Mds, Msg, Op, Storage, Time};

#[test]
fn a_frame_too_large_is_refused_before_its_body() {
    // Only the header: reading on would be an unexpected end instead.
    let mut header = (MAX_BODY + 1).to_be_bytes().to_vec();
    header.extend_from_slice(&[0; 4]);
    let error = read_frame(&mut Cursor::new(header)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
}

#[test]
fn a_file_over_real_sockets() {
    // A watchdog: a server that never sees the end of its connection, or a
    // read that waits for bytes never sent, fails instead of hanging.
    let (done, finished) = mpsc::channel();
    let body = thread::spawn(move || {
        over_sockets();
        let _ = done.send(());
    });
    match finished.recv_timeout(Duration::from_secs(20)) {
        Ok(()) => body.join().expect("the test's thread"),
        Err(RecvTimeoutError::Timeout) => {
            panic!("no end after 20 s: does a server stop when its client closes the connection?")
        }
        Err(RecvTimeoutError::Disconnected) => {
            if let Err(panic) = body.join() {
                std::panic::resume_unwind(panic);
            }
        }
    }
}

fn over_sockets() {
    let listeners: Vec<TcpListener> =
        match (0..5).map(|_| TcpListener::bind("127.0.0.1:0")).collect() {
            Ok(listeners) => listeners,
            Err(e) => {
                println!("p2_tcp: cannot listen on 127.0.0.1 ({e})");
                assert!(
                    std::env::var("PFS_ALLOW_NO_SOCKET").as_deref() == Ok("1"),
                    "cannot listen on 127.0.0.1 ({e}); set PFS_ALLOW_NO_SOCKET=1 to skip"
                );
                return;
            }
        };
    let ports: Vec<u16> = listeners
        .iter()
        .map(|l| l.local_addr().unwrap().port())
        .collect();
    let mut servers = Vec::new();
    for (i, listener) in listeners.into_iter().enumerate() {
        servers.push(thread::spawn(move || {
            let (stream, _) = listener.accept().expect("a connection");
            if i == 0 {
                let mut mds = Mds::new(4);
                serve(stream, &mut |msg| mds.handle(msg))
            } else {
                let mut storage = Storage::new(i as u16 - 1);
                let mut disk = Disk::new(DiskConfig::default());
                serve(stream, &mut |msg| {
                    storage.handle(msg, Time::ZERO, &mut disk).0
                })
            }
        }));
    }
    let connect = |i: usize| TcpStream::connect(("127.0.0.1", ports[i])).expect("connect");
    let mut connections = BTreeMap::new();
    connections.insert(Addr::Mds, connect(0));
    for t in 0..4u16 {
        connections.insert(Addr::Storage(t), connect(usize::from(t) + 1));
    }

    // One request by hand, then whole operations through the client.
    let mds = connections.get_mut(&Addr::Mds).unwrap();
    assert!(matches!(
        call(
            mds,
            &Msg::Mkdir {
                path: "/net".into()
            }
        )
        .unwrap(),
        Msg::Attr(_)
    ));
    let mut client = Client::new(0);
    let attr = match run(
        &mut client,
        Op::Create("/net/f".into(), LayoutSpec::mirrored(1 << 20, 2)),
        &mut connections,
    ) {
        Ok(Answer::Attr(attr)) => attr,
        other => panic!("create: {other:?}"),
    };
    let bytes = common::data(3 << 20, 1);
    let write = Op::Write {
        inode: attr.inode,
        offset: 0,
        data: bytes.clone(),
    };
    assert_eq!(run(&mut client, write, &mut connections), Ok(Answer::Done));
    let read = Op::Read {
        inode: attr.inode,
        offset: 0,
        len: 3 << 20,
    };
    assert_eq!(
        run(&mut client, read, &mut connections),
        Ok(Answer::Data(bytes))
    );
    assert_eq!(
        run(
            &mut client,
            Op::Close { inode: attr.inode },
            &mut connections
        ),
        Ok(Answer::Done)
    );
    assert_eq!(
        run(&mut client, Op::Readdir("/net".into()), &mut connections),
        Ok(Answer::Names(vec!["f".into()]))
    );

    // Closing the connections ends every server cleanly.
    drop(connections);
    for server in servers {
        server.join().expect("a server thread").expect("a server");
    }
}
