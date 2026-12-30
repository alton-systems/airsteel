// SPDX-License-Identifier: GPL-3.0-or-later
//! Real-time priority, asked for one thread by another.

use std::sync::mpsc::channel;

use airsteel_engine::realtime::AudioThread;

/// Whatever the system answers, what we say is what it did. CI runs this
/// once more where it is allowed, with `AIRSTEEL_EXPECT_REALTIME` set.
#[test]
fn it_says_whether_it_was_given() {
    let (tell, told) = channel();
    let (finish, finished) = channel::<()>();
    let audio = std::thread::spawn(move || {
        let id = std::fs::read_link("/proc/thread-self").unwrap();
        tell.send((AudioThread::current().unwrap(), id)).unwrap();
        let _ = finished.recv();
    });
    let (thread, id) = told.recv().unwrap();
    let given = thread.promote(256, 48_000);

    // proc(5): after the name in brackets, the policy is the 39th field.
    let stat = std::fs::read_to_string(std::path::Path::new("/proc").join(id).join("stat"));
    let stat = stat.unwrap();
    let policy = stat.rsplit(')').next().unwrap().split_whitespace().nth(38);
    const SCHED_FIFO: &str = "1";
    assert_eq!(given, policy == Some(SCHED_FIFO), "{stat}");
    if std::env::var_os("AIRSTEEL_EXPECT_REALTIME").is_some() {
        assert!(given, "refused where it should be allowed");
    }
    drop(finish);
    audio.join().unwrap();
}
