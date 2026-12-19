mod common;

use std::fs;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant, SystemTime};

use common::{Box, requests};
use reforged_core::{
    Action, Cancel, Catalog, Conflicts, DuplicateFinder, Error, Keep, Mode, Organize, Organizer,
    Plan, Preview, Profiles, Rule, Settings, State, Watch, WatchService, apply, apply_with,
    collect, empty_folders, export, preview, resolve, undo,
};

fn organize(b: &Box, request: &Organize, settings: &Settings, rules: &[Rule]) -> Preview {
    preview(
        request,
        &Catalog::builtin(),
        settings,
        rules,
        &b.policy,
        &Cancel::default(),
    )
    .unwrap()
}

fn run(b: &Box, plan: &Plan) {
    let report = apply(plan, plan.hash(), &b.policy, &[], &b.journal()).unwrap();
    assert!(report.is_complete(), "{:?}", report.outcomes);
}

/// Every file under `root` with its content, sorted.
fn tree(root: &Path) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let name = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                all.push((name, fs::read_to_string(path).unwrap()));
            }
        }
    }
    all.sort();
    all
}

fn request(source: &Path, destination: &Path, auto: bool) -> Organize {
    Organize {
        source: source.into(),
        destination: destination.into(),
        auto,
    }
}

fn set_age(path: &Path, seconds: u64) {
    let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(time)
        .unwrap();
}

fn wait_for(what: impl Fn() -> bool) {
    let started = Instant::now();
    while !what() {
        assert!(started.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn catalog_has_24_categories_and_506_unique_extensions() {
    let catalog = Catalog::builtin();
    assert_eq!((catalog.categories.len(), catalog.extensions()), (24, 506));
    assert!(Catalog::parse("A = [\"x\"]\nB = [\"X\"]").is_err());
}

#[test]
fn r01_everything_that_enters_quarantine_can_be_restored() {
    let b = Box::new();
    b.file("s/a.txt", "a");
    b.file("s/deep/er/b.txt", "b");
    b.file("s/c", "c");
    let s = b.home.join("s");
    let before = tree(&s);
    let items = ["a.txt", "deep", "c"].map(|n| s.join(n));
    let pairs: Vec<_> = items
        .iter()
        .map(|p| (p.as_path(), Action::Quarantine))
        .collect();
    let plan = Plan::build(requests(&pairs), &b.policy, &[]).unwrap();
    run(&b, &plan);
    let journal = b.journal();
    assert_eq!(journal.entries().unwrap().len(), 3);
    for (_, restored) in undo(&journal, plan.hash()).unwrap() {
        restored.unwrap();
    }
    assert_eq!(tree(&s), before);
}

#[test]
fn r02_a_lost_listener_does_not_affect_the_operation() {
    let b = Box::new();
    b.file("s/a", "same");
    b.file("s/b", "same");
    let (send, receive) = channel();
    drop(receive);
    let finder = DuplicateFinder {
        progress: Some(send),
        ..Default::default()
    };
    let found = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                finder
                    .find(&b.home, &Catalog::builtin(), &Settings::default())
                    .unwrap()
            })
            .join()
            .unwrap()
    });
    assert_eq!(found.len(), 1);
}

#[test]
fn r03_copy_watcher_makes_one_copy_per_new_file() {
    let b = Box::new();
    let folder = b.home.join("inbox");
    fs::create_dir_all(&folder).unwrap();
    let destination = folder.join("_Organized");
    let settings = Settings {
        mode: Mode::Copy,
        watches: vec![Watch {
            folder: folder.clone(),
            destination: destination.clone(),
            recursive: true,
        }],
        ..Default::default()
    };
    let service = WatchService::start(
        &settings,
        Vec::new(),
        b.policy.clone(),
        &b.data,
        Duration::from_millis(200),
    )
    .unwrap();
    fs::write(folder.join("note.txt"), "hello").unwrap();
    wait_for(|| service.status().processed == 1);
    // Time enough for a loop to show itself.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(service.status().processed, 1);
    let expected = [
        ("_Organized/Documents/note.txt", "hello"),
        ("note.txt", "hello"),
    ];
    assert_eq!(
        tree(&folder),
        expected.map(|(a, b)| (a.to_string(), b.to_string()))
    );
}

#[test]
fn r04_organizing_twice_changes_nothing() {
    for (mode, separate) in [(Mode::Move, true), (Mode::Move, false), (Mode::Copy, true)] {
        let b = Box::new();
        b.file("s/a.txt", "a");
        b.file("s/sub/a.txt", "other");
        b.file("s/p.png", "p");
        let source = b.home.join("s");
        let destination = if separate {
            source.join("_Organized")
        } else {
            source.clone()
        };
        let settings = Settings {
            mode,
            ..Default::default()
        };
        let request = request(&source, &destination, false);
        run(&b, &organize(&b, &request, &settings, &[]).plan);
        let after = tree(&source);
        let again = organize(&b, &request, &settings, &[]).plan;
        assert!(again.is_empty(), "{mode:?} {:?}", again.items());
        assert_eq!(tree(&source), after);
    }
}

#[test]
fn r05_undo_keeps_a_newer_file_and_the_old_one() {
    let b = Box::new();
    let original = b.file("s/a.txt", "old");
    let source = b.home.join("s");
    let request = request(&source, &b.home.join("out"), false);
    let plan = organize(&b, &request, &Settings::default(), &[]).plan;
    run(&b, &plan);
    fs::write(&original, "new").unwrap();
    for (_, restored) in undo(&b.journal(), plan.hash()).unwrap() {
        restored.unwrap();
    }
    let expected = [("a.txt", "new"), ("a_1.txt", "old")];
    assert_eq!(
        tree(&source),
        expected.map(|(a, b)| (a.to_string(), b.to_string()))
    );

    // Overwriting keeps the replaced file, and undo brings both back.
    let out = b.file("out/Documents/a.txt", "replaced");
    let settings = Settings {
        conflicts: Conflicts::Overwrite,
        ..Default::default()
    };
    let plan = organize(&b, &request, &settings, &[]).plan;
    run(&b, &plan);
    assert_eq!(fs::read_to_string(&out).unwrap(), "new");
    for (_, restored) in undo(&b.journal(), plan.hash()).unwrap() {
        restored.unwrap();
    }
    assert_eq!(fs::read_to_string(&out).unwrap(), "replaced");
    assert_eq!(fs::read_to_string(&original).unwrap(), "new");
}

#[test]
fn r06_move_to_places_the_file_in_that_folder() {
    let b = Box::new();
    b.file("s/factura-1.pdf", "f");
    b.file("s/other.pdf", "o");
    let rule: Rule = serde_json::from_value(serde_json::json!({
        "name": "Invoices", "enabled": true,
        "when": { "name_contains": "factura" },
        "set_category": "Documents", "move_to": "Invoices/2026"
    }))
    .unwrap();
    let escaping = Rule {
        move_to: Some("../out".into()),
        ..rule.clone()
    };
    let request = request(&b.home.join("s"), &b.home.join("out"), false);
    let skipped = organize(&b, &request, &Settings::default(), &[escaping]);
    assert_eq!((skipped.plan.items().len(), skipped.skipped.len()), (1, 1));
    run(
        &b,
        &organize(&b, &request, &Settings::default(), &[rule]).plan,
    );
    assert!(b.home.join("out/Invoices/2026/factura-1.pdf").exists());
    assert!(b.home.join("out/Documents/other.pdf").exists());
}

#[test]
fn r07_moving_duplicates_needs_a_destination() {
    let b = Box::new();
    b.file("s/a", "same");
    b.file("s/b", "same");
    let found = DuplicateFinder::default()
        .find(&b.home, &Catalog::builtin(), &Settings::default())
        .unwrap();
    let settings = Settings {
        move_duplicates: true,
        ..Default::default()
    };
    assert!(matches!(
        resolve(&found, &settings, &b.policy),
        Err(Error::Unsupported(..))
    ));
    let settings = Settings {
        duplicates_folder: Some(b.home.join("dups")),
        ..settings
    };
    run(&b, &resolve(&found, &settings, &b.policy).unwrap());
    assert_eq!(fs::read_dir(b.home.join("dups")).unwrap().count(), 1);
}

#[test]
fn r09_auto_in_copy_mode_leaves_the_source_alone_and_records_everything() {
    let b = Box::new();
    b.file("s/a.txt", "same");
    b.file("s/b.txt", "same");
    b.file("s/c.txt", "c");
    let source = b.home.join("s");
    let before = tree(&source);
    let request = request(&source, &b.home.join("out"), true);
    let settings = Settings {
        mode: Mode::Copy,
        ..Default::default()
    };
    let plan = organize(&b, &request, &settings, &[]).plan;
    run(&b, &plan);
    assert_eq!(tree(&source), before);
    assert_eq!(tree(&b.home.join("out")).len(), 2);
    assert_eq!(b.journal().entries().unwrap().len(), plan.items().len());

    // Moving: the extra copy goes to quarantine and is recorded too.
    let plan = organize(
        &b,
        &self::request(&source, &b.home.join("moved"), true),
        &Settings::default(),
        &[],
    )
    .plan;
    run(&b, &plan);
    assert!(tree(&source).is_empty());
    assert_eq!(plan.items().len(), 3);
}

#[test]
fn r10_changing_the_folder_drops_the_previous_plan() {
    let b = Box::new();
    b.file("one/a.txt", "a");
    b.file("two/b.txt", "b");
    let out = b.home.join("out");
    let first = request(&b.home.join("one"), &out, false);
    let second = request(&b.home.join("two"), &out, false);
    let plan = organize(&b, &first, &Settings::default(), &[]).plan;
    let hash = plan.hash().to_string();
    let mut organizer = Organizer::default();
    organizer.hold(first.clone(), plan);
    let journal = b.journal();
    for selected in [&second, &first] {
        let result = organizer.apply(selected, &hash, &b.policy, &journal);
        assert!(matches!(result, Err(Error::Unconfirmed)));
    }
    assert!(b.home.join("one/a.txt").exists() && !out.exists());
}

#[test]
fn r11_stop_really_stops() {
    let b = Box::new();
    let files = ["s/a", "s/b", "s/c"].map(|f| b.file(f, "x"));
    let pairs: Vec<_> = files
        .iter()
        .map(|p| (p.as_path(), Action::Quarantine))
        .collect();
    let plan = b.plan(&pairs);
    let cancel = Cancel::default();
    let report = apply_with(
        &plan,
        plan.hash(),
        &b.policy,
        &[],
        &b.journal(),
        &cancel,
        &mut |_, _| {
            cancel.cancel();
            Ok(())
        },
    )
    .unwrap();
    assert!(report.cancelled && !report.is_complete());
    assert_eq!(report.outcomes.len(), 1);
    assert!(files[1].exists() && files[2].exists());

    let folder = b.home.join("inbox");
    fs::create_dir_all(&folder).unwrap();
    let settings = Settings {
        watches: vec![Watch {
            folder: folder.clone(),
            destination: folder.join("out"),
            recursive: true,
        }],
        ..Default::default()
    };
    let mut service = WatchService::start(
        &settings,
        Vec::new(),
        b.policy.clone(),
        &b.data,
        Duration::from_millis(100),
    )
    .unwrap();
    assert!(service.status().running);
    service.stop();
    assert!(!service.status().running);
    fs::write(folder.join("late.txt"), "late").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(folder.join("late.txt").exists());
}

#[test]
fn r12_reset_restores_every_initial_value() {
    let b = Box::new();
    let mut settings = Settings {
        mode: Mode::Copy,
        keep: Keep::Oldest,
        ..Default::default()
    };
    settings.large_mb.insert("Images".into(), 1);
    settings.exclusions.folders.clear();
    settings.remember(&b.home);
    let file = b.data.join("settings.json");
    settings.save(&file).unwrap();
    let mut loaded = Settings::load(&file).unwrap();
    assert_eq!(loaded, settings);
    loaded.reset();
    assert_eq!(loaded, Settings::default());

    let profiles = Profiles::new(b.data.join("profiles"));
    profiles.save("../../Work", &settings).unwrap();
    assert_eq!(profiles.list(), ["../../Work"]);
    let exported = b.data.join("work.json");
    profiles.export("../../Work", &exported).unwrap();
    profiles.delete("../../Work").unwrap();
    assert_eq!(profiles.import(&exported).unwrap(), "../../Work");
    assert_eq!(profiles.load("../../Work").unwrap(), settings);
}

#[test]
fn r13_file_names_are_text_in_reports() {
    let b = Box::new();
    // Windows forbids < and > in names, so the payload travels in the title there.
    let name = if cfg!(windows) {
        "=x&'.txt"
    } else {
        "=<img src=x onerror=alert(1)>&\".txt"
    };
    b.file(name, "x");
    let (files, _) = collect(
        &b.home,
        &Catalog::builtin(),
        &Settings::default(),
        &Cancel::default(),
    )
    .unwrap();
    let html = export::files_html("<script>alert(1)</script>", &files);
    assert!(!html.contains("<img") && !html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;"));
    let csv = export::files_csv(&files);
    assert!(csv.lines().nth(1).is_some_and(|l| l.contains("=")));
    assert!(export::history_csv(&[]).contains("Destination"));
}

#[test]
fn r14_duplicates_use_the_saved_settings() {
    let b = Box::new();
    let old = b.file("s/old", "same");
    let new = b.file("s/new", "same");
    set_age(&old, 1_000);
    set_age(&new, 2_000);
    let file = b.data.join("settings.json");
    Settings {
        keep: Keep::Oldest,
        ..Default::default()
    }
    .save(&file)
    .unwrap();
    let settings = Settings::load(&file).unwrap();
    let found = DuplicateFinder::default()
        .find(&b.home, &Catalog::builtin(), &settings)
        .unwrap();
    assert_eq!(found[0].reclaimable(), 4);
    let plan = resolve(&found, &settings, &b.policy).unwrap();
    assert_eq!(plan.items().len(), 1);
    assert!(plan.items()[0].path.ends_with("new"));
    // A keeper that changed blocks the removal of its copy.
    fs::write(&old, "diff").unwrap();
    let report = apply(&plan, plan.hash(), &b.policy, &[], &b.journal()).unwrap();
    assert!(!report.is_complete() && new.exists());
}

#[test]
fn hard_links_are_not_duplicates() {
    let b = Box::new();
    let a = b.file("s/a", "same");
    fs::hard_link(&a, b.home.join("s/b")).unwrap();
    let found = DuplicateFinder::default()
        .find(&b.home, &Catalog::builtin(), &Settings::default())
        .unwrap();
    assert!(found.is_empty());
}

#[test]
fn r15_the_watcher_outlives_the_screen_and_can_be_stopped() {
    let b = Box::new();
    let folder = b.home.join("inbox");
    fs::create_dir_all(&folder).unwrap();
    let file = b.data.join("settings.json");
    let saved = Settings {
        watches: vec![Watch {
            folder: folder.clone(),
            destination: folder.join("out"),
            recursive: false,
        }],
        ..Default::default()
    };
    saved.save(&file).unwrap();
    // The page that started it forgets its copy of the settings.
    let mut service = {
        let settings = Settings::load(&file).unwrap();
        WatchService::start(
            &settings,
            Vec::new(),
            b.policy.clone(),
            &b.data,
            Duration::from_millis(100),
        )
        .unwrap()
    };
    fs::write(folder.join("song.mp3"), "la").unwrap();
    wait_for(|| folder.join("out/Audio/song.mp3").exists());
    wait_for(|| service.status().processed == 1);
    assert!(service.status().running);
    assert_eq!(Settings::load(&file).unwrap().watches.len(), 1);
    service.stop();
    assert!(!service.status().running);
    assert_eq!(b.journal().entries().unwrap()[0].state, State::Done);
}

#[test]
fn empty_folders_are_removed_only_when_empty() {
    let b = Box::new();
    b.file("s/full/file", "x");
    fs::create_dir_all(b.home.join("s/empty")).unwrap();
    let plan = empty_folders(&b.home.join("s"), &Settings::default(), &b.policy).unwrap();
    assert_eq!(plan.items().len(), 1);
    run(&b, &plan);
    assert!(!b.home.join("s/empty").exists() && b.home.join("s/full/file").exists());
}
