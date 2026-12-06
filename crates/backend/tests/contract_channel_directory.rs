//! Backend trait contract suite for the channel directory,
//! run against the FakeBackend through the public supervisor
//! API exactly as the app uses it. Split out of the fake's
//! own test module so that file stays within its line
//! ceiling; the harness below mirrors the admin suite's.

use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

use backend::{
    spawn_backend, BackendChannels, BackendCommand, BackendConfig, BackendEvent, FakeBackend,
    LiveChannelRole,
};

fn config() -> BackendConfig {
    static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    BackendConfig {
        data_dir: std::env::temp_dir()
            .join(format!("whatNext-contract-{}-{n}", std::process::id())),
        account_id: "default".to_owned(),
        db_key: [0; 32],
    }
}

fn spawn(fake: FakeBackend) -> BackendChannels {
    spawn_backend(move || Box::new(fake.clone()), config(), Arc::new(|| {}))
}

fn collect_until(
    events: &Receiver<BackendEvent>,
    seconds: u64,
    mut done: impl FnMut(&BackendEvent) -> bool,
) -> Vec<BackendEvent> {
    let mut out = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(200)) {
            Ok(e) => {
                let stop = done(&e);
                out.push(e);
                if stop {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(e) => panic!("event channel closed: {e}"),
        }
    }
    out
}

/// The directory answers with the scripted recommendations:
/// named Guest channels with real follower counts, and a
/// directory channel can be followed like any other.
#[test]
fn channel_directory_answers_with_the_scripted_recommendations() {
    let ch = spawn(FakeBackend::auto());
    ch.commands.send(BackendCommand::ConnectQr).unwrap();
    let _ = collect_until(&ch.events, 5, |e| matches!(e, BackendEvent::Connected { .. }));
    ch.commands.send(BackendCommand::FetchChannelDirectory).unwrap();
    let listed =
        collect_until(&ch.events, 5, |e| matches!(e, BackendEvent::ChannelDirectoryListed { .. }));
    let BackendEvent::ChannelDirectoryListed { channels } = &listed[listed.len() - 1] else {
        panic!("expected the directory answer: {listed:?}");
    };
    assert_eq!(channels.len(), 3, "the three scripted recommendations: {channels:?}");
    assert!(
        channels.iter().all(|c| c.role == LiveChannelRole::Guest),
        "directory channels are not followed: {channels:?}"
    );
    assert!(
        channels.iter().all(|c| !c.name.is_empty() && c.followers > 0),
        "every directory channel carries its name and count: {channels:?}"
    );
    let trains =
        channels.iter().find(|c| c.name.starts_with("Night Trains")).expect("trains listed");
    assert_eq!(trains.followers, 27_410);
    let trains_jid = trains.jid.clone();

    ch.commands.send(BackendCommand::FollowChannel { jid: trains_jid.clone() }).unwrap();
    let followed =
        collect_until(&ch.events, 5, |e| matches!(e, BackendEvent::ChannelFollowed { .. }));
    let BackendEvent::ChannelFollowed { channel } = &followed[followed.len() - 1] else {
        panic!("expected the follow answer: {followed:?}");
    };
    assert_eq!(channel.jid, trains_jid);
    assert_eq!(channel.role, LiveChannelRole::Follower);
    assert_eq!(channel.followers, 27_411);
    ch.commands.send(BackendCommand::Shutdown).unwrap();
}
