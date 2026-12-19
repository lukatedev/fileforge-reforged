mod common;

use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::{Box, link_dir, requests};
use reforged_core::{
    Action, Error, Plan, ScanOptions, State, Status, Step, apply, apply_with, recover, restore,
    restore_with, scan,
};

#[test]
fn a01_nothing_runs_without_the_confirmed_hash() {
    let b = Box::new();
    let file = b.file("stuff/a.bin", "a");
    let plan = b.plan(&[(&file, Action::Quarantine)]);
    let journal = b.journal();
    let other = b.plan(&[(&b.file("stuff/b.bin", "b"), Action::Quarantine)]);
    for wrong in ["", "abc", other.hash()] {
        let result = apply(&plan, wrong, &b.policy, &[], &journal);
        assert!(matches!(result, Err(Error::Unconfirmed)));
    }
    // A plan edited after confirmation no longer matches its hash.
    let json = serde_json::to_string(&plan)
        .unwrap()
        .replace("a.bin", "b.bin");
    let edited: Plan = serde_json::from_str(&json).unwrap();
    let result = apply(&edited, plan.hash(), &b.policy, &[], &journal);
    assert!(matches!(result, Err(Error::Unconfirmed)));
    assert!(file.exists() && journal.entries().unwrap().is_empty());

    assert!(
        apply(&plan, plan.hash(), &b.policy, &[], &journal)
            .unwrap()
            .is_complete()
    );
    assert!(!file.exists());
}

#[test]
fn a02_links_and_mounts_do_not_lead_outside() {
    let b = Box::new();
    let outside = b.root.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("keep"), "keep").unwrap();
    b.file("cache/one", "1");
    let cache = b.home.join("cache");
    link_dir(&outside, &cache.join("escape"));

    let found = scan(
        &cache,
        &ScanOptions {
            largest: 10,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(found.largest.iter().all(|(_, p)| !p.ends_with("keep")));

    // The link itself is never a target.
    let link = cache.join("escape");
    let built = Plan::build(requests(&[(&link, Action::Delete)]), &b.policy, &[]);
    assert!(matches!(built, Err(Error::Unsupported(..))));

    // A mounted folder inside a target refuses the whole target.
    let mounted = cache.join("mnt");
    fs::create_dir_all(&mounted).unwrap();
    let built = Plan::build(
        requests(&[(&cache, Action::Delete)]),
        &b.policy,
        std::slice::from_ref(&mounted),
    );
    assert!(matches!(built, Err(Error::Protected(..))));
    let skipping = ScanOptions {
        skip: vec![cache.clone()],
        largest: 10,
        ..Default::default()
    };
    assert_eq!(scan(&b.home, &skipping).unwrap().files, 0);

    // Deleting the folder removes the link, never what it points to.
    let plan = b.plan(&[(&cache, Action::Delete)]);
    assert!(
        apply(&plan, plan.hash(), &b.policy, &[], &b.journal())
            .unwrap()
            .is_complete()
    );
    assert!(!cache.exists() && outside.join("keep").exists());

    // A parent swapped for a link after planning is skipped.
    let target = b.file("work/sub/file", "x");
    let plan = b.plan(&[(&target, Action::Quarantine)]);
    let elsewhere = b.root.join("elsewhere");
    fs::rename(b.home.join("work/sub"), &elsewhere).unwrap();
    link_dir(&elsewhere, &b.home.join("work/sub"));
    let report = apply(&plan, plan.hash(), &b.policy, &[], &b.journal()).unwrap();
    assert!(matches!(report.outcomes[0].status, Status::Skipped(_)));
    assert!(elsewhere.join("file").exists());
}

#[test]
fn a03_changed_items_are_skipped() {
    let b = Box::new();
    let grown = b.file("s/grown", "1");
    let touched = b.file("s/touched", "1");
    b.file("s/dir/old", "1");
    let dir = b.home.join("s/dir");
    let same = b.file("s/same", "1");
    let plan = b.plan(&[
        (&grown, Action::Quarantine),
        (&touched, Action::Quarantine),
        (&dir, Action::Delete),
        (&same, Action::Quarantine),
    ]);

    fs::write(&grown, "12345").unwrap();
    let later = SystemTime::now() + Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&touched)
        .unwrap()
        .set_modified(later)
        .unwrap();
    b.file("s/dir/new", "fresh");

    let report = apply(&plan, plan.hash(), &b.policy, &[], &b.journal()).unwrap();
    for outcome in &report.outcomes[..3] {
        assert!(matches!(outcome.status, Status::Skipped(_)), "{outcome:?}");
        assert!(outcome.path.exists());
    }
    assert_eq!(report.outcomes[3].status, Status::Done);
}

#[test]
fn a04_protected_paths_are_rejected_in_every_spelling() {
    let b = Box::new();
    b.file("Documents/report.txt", "r");
    b.file("project/.git/HEAD", "ref");
    b.file("keys/.ssh/id", "k");
    b.file("data/app.sqlite", "db");
    b.file("Caf\u{e9}/x", "x");
    let policy = reforged_core::Policy::new(&b.home, &[b.home.join("Caf\u{e9}")]);
    let home = |p: &str| b.home.join(p);
    let mut paths: Vec<PathBuf> = vec![
        b.home.clone(),
        b.root.clone(),
        home("Documents"),
        home("DOCUMENTS"),
        home("documents/"),
        home("Documents."),
        home("Documents/../Documents"),
        home("project/../.."),
        home("project/.git"),
        home("project/.GIT/HEAD"),
        home("keys/.SSH/id"),
        home("data/app.SQLite"),
        home("Caf\u{e9}/x"),
        home("CAFE\u{301}/x"),
        // Parents of something protected.
        home("project"),
        home("keys"),
        home("data"),
        PathBuf::from("relative/file"),
    ];
    let system: &[&str] = if cfg!(windows) {
        &[
            "C:\\",
            "C:\\Windows\\System32",
            "c:\\WINDOWS",
            "C:\\Program Files\\x",
        ]
    } else {
        &[
            "/",
            "/usr/lib",
            "/ETC/passwd",
            "/tmp/../etc/hosts",
            "/boot/vmlinuz",
            "/var/lib/x",
        ]
    };
    paths.extend(system.iter().map(PathBuf::from));

    for path in &paths {
        for action in [Action::Quarantine, Action::Delete] {
            let built = Plan::build(requests(&[(path, action)]), &policy, &[]);
            assert!(
                matches!(built, Err(Error::Protected(..))),
                "{path:?} {built:?}"
            );
        }
    }
    assert!(policy.protection(&home("Documents/report.txt")).is_none());
}

fn interrupted(step: Step) -> impl FnMut(Step, &Path) -> io::Result<()> {
    move |now, _| {
        assert!(now != step, "power cut");
        Ok(())
    }
}

#[test]
fn a05_an_interruption_at_any_journal_step_loses_nothing() {
    for step in [Step::Recorded, Step::Act, Step::Acted] {
        let b = Box::new();
        let keep = b.file("s/keep", "precious");
        let plan = b.plan(&[(&keep, Action::Quarantine)]);
        let journal = b.journal();
        let crash = catch_unwind(AssertUnwindSafe(|| {
            apply_with(
                &plan,
                plan.hash(),
                &b.policy,
                &[],
                &journal,
                &Default::default(),
                &mut interrupted(step),
            )
        }));
        assert!(crash.is_err());
        drop(journal);

        let journal = b.journal();
        let settled = recover(&journal).unwrap();
        assert_eq!(settled.len(), 1);
        if settled[0].state == State::Done {
            restore(&journal, settled[0].id, None).unwrap();
        }
        assert_eq!(fs::read_to_string(&keep).unwrap(), "precious", "{step:?}");
    }

    // The same for an interrupted restore, including between link and unlink.
    for (step, linked) in [(Step::Act, false), (Step::Act, true), (Step::Acted, false)] {
        let b = Box::new();
        let keep = b.file("s/keep", "precious");
        let plan = b.plan(&[(&keep, Action::Quarantine)]);
        let journal = b.journal();
        let report = apply(&plan, plan.hash(), &b.policy, &[], &journal).unwrap();
        let id = report.outcomes[0].entry.unwrap();
        let stored = journal.get(id).unwrap().unwrap().stored.unwrap();
        let crash = catch_unwind(AssertUnwindSafe(|| {
            restore_with(&journal, id, None, &mut |now, target| {
                if now == step {
                    if linked {
                        fs::hard_link(&stored, target).unwrap();
                    }
                    panic!("power cut");
                }
                Ok(())
            })
        }));
        assert!(crash.is_err());
        drop(journal);

        let journal = b.journal();
        recover(&journal).unwrap();
        if journal.get(id).unwrap().unwrap().state == State::Done {
            restore(&journal, id, None).unwrap();
        }
        assert_eq!(
            fs::read_to_string(&keep).unwrap(),
            "precious",
            "{step:?} {linked}"
        );
        assert!(!stored.exists());
    }
}

#[test]
fn a06_quarantine_and_restore_keep_content_dates_and_permissions() {
    let b = Box::new();
    let file = b.file("s/dir/inner/file", "content");
    let dir = b.home.join("s/dir");
    let lone = b.file("s/lone", "lone");
    let past = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for path in [&file, &lone] {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(past)
            .unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&lone, fs::Permissions::from_mode(0o741)).unwrap();
    }
    let permissions = fs::metadata(&lone).unwrap().permissions();

    let plan = b.plan(&[(&dir, Action::Quarantine), (&lone, Action::Quarantine)]);
    assert_eq!(plan.quarantined_bytes(), 11);
    assert_eq!(plan.freed_bytes(), 0);
    let journal = b.journal();
    let report = apply(&plan, plan.hash(), &b.policy, &[], &journal).unwrap();
    assert_eq!((report.quarantined, report.freed), (11, 0));
    assert!(!dir.exists() && !lone.exists());

    // Restoring never overwrites; another name works.
    let lone_id = report.outcomes[1].entry.unwrap();
    fs::write(&lone, "newer").unwrap();
    assert!(matches!(
        restore(&journal, lone_id, None),
        Err(Error::Occupied(_))
    ));
    let other = b.home.join("s/lone (restored)");
    restore(&journal, lone_id, Some(&other)).unwrap();
    assert_eq!(fs::read_to_string(&lone).unwrap(), "newer");
    assert_eq!(fs::read_to_string(&other).unwrap(), "lone");
    assert_eq!(fs::metadata(&other).unwrap().modified().unwrap(), past);
    assert_eq!(fs::metadata(&other).unwrap().permissions(), permissions);

    restore(&journal, report.outcomes[0].entry.unwrap(), None).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "content");
    assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), past);
}

#[test]
fn a07_errors_give_a_correct_partial_result() {
    let b = Box::new();
    let full = b.file("s/full", "1");
    let denied = b.file("s/denied", "22");
    let fine = b.file("s/fine", "333");
    let plan = b.plan(&[
        (&full, Action::Delete),
        (&denied, Action::Delete),
        (&fine, Action::Delete),
    ]);
    let journal = b.journal();
    let report = apply_with(
        &plan,
        plan.hash(),
        &b.policy,
        &[],
        &journal,
        &Default::default(),
        &mut |step, path| match (step, path.file_name().and_then(|n| n.to_str())) {
            (Step::Act, Some("full")) => Err(io::ErrorKind::StorageFull.into()),
            (Step::Act, Some("denied")) => Err(io::ErrorKind::PermissionDenied.into()),
            _ => Ok(()),
        },
    )
    .unwrap();
    assert!(matches!(report.outcomes[0].status, Status::Failed(_)));
    assert!(matches!(report.outcomes[1].status, Status::Failed(_)));
    assert_eq!(report.outcomes[2].status, Status::Done);
    assert_eq!(report.freed, 3);
    assert!(full.exists() && denied.exists() && !fine.exists() && !report.is_complete());
    let states: Vec<State> = journal.entries().unwrap().iter().map(|e| e.state).collect();
    assert_eq!(states, [State::Done, State::Failed, State::Failed]);

    // And the real thing: a file the system refuses to remove.
    let stuck = b.file("s/locked/stuck", "1");
    let free = b.file("s/free", "1");
    let plan = b.plan(&[(&stuck, Action::Delete), (&free, Action::Delete)]);
    #[cfg(unix)]
    let locked = {
        use std::os::unix::fs::PermissionsExt;
        let parent = stuck.parent().unwrap().to_path_buf();
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o500)).unwrap();
        parent
    };
    #[cfg(windows)]
    let handle =
        std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 0)
            .open(&stuck)
            .unwrap();
    let report = apply(&plan, plan.hash(), &b.policy, &[], &journal).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
    }
    #[cfg(windows)]
    drop(handle);
    assert_ne!(report.outcomes[0].status, Status::Done);
    assert_eq!(report.outcomes[1].status, Status::Done);
    assert!(stuck.exists() && !free.exists());
}

#[test]
fn r08_cancelling_a_large_scan_ends_quickly() {
    let b = Box::new();
    for dir in 0..100 {
        for file in 0..100 {
            b.file(&format!("big/{dir}/{file}"), "");
        }
    }
    let options = ScanOptions::default();
    options.cancel.cancel();
    let started = std::time::Instant::now();
    let found = scan(&b.home, &options).unwrap();
    assert!(found.cancelled && found.files < 10_000);
    assert!(started.elapsed() < Duration::from_secs(1));

    // Cancelled from another thread while running.
    let options = ScanOptions::default();
    let cancel = options.cancel.clone();
    let started = std::time::Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| cancel.cancel());
        scan(&b.home, &options).unwrap();
    });
    assert!(started.elapsed() < Duration::from_secs(1));
}
