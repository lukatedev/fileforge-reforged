//! Alone in its own process, so the measurement is not polluted by other tests.

use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use memory_stats::memory_stats;
use reforged_core::{ScanOptions, scan};

#[test]
fn a08_scanning_200k_files_stays_under_300_mb() {
    let tmp = tempfile::tempdir().unwrap();
    for dir in 0..200 {
        let path = tmp.path().join(format!("folder-{dir:03}"));
        fs::create_dir(&path).unwrap();
        for file in 0..1000 {
            fs::write(
                path.join(format!("a-reasonably-long-file-name-{file:04}.dat")),
                "",
            )
            .unwrap();
        }
    }

    let done = AtomicBool::new(false);
    let peak = AtomicUsize::new(0);
    let found = thread::scope(|s| {
        s.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                let used = memory_stats().expect("memory readable").physical_mem;
                peak.fetch_max(used, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(2));
            }
        });
        let options = ScanOptions {
            largest: 100,
            ..Default::default()
        };
        let found = scan(tmp.path(), &options).unwrap();
        done.store(true, Ordering::Relaxed);
        found
    });
    let peak_mb = peak.load(Ordering::Relaxed) / 1_000_000;
    println!("peak memory: {peak_mb} MB");
    assert_eq!(found.files, 200_000);
    assert!(found.errors.is_empty());
    assert!(peak_mb > 0 && peak_mb < 300, "{peak_mb} MB");
}
