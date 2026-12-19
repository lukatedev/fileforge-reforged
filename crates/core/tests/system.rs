mod common;

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::Box;
use reforged_core::programs::{self, parse_pacman, parse_table, split_command};
use reforged_core::system::{self, Host, RealHost, SystemAction, digest, find, parse_targets};
use reforged_core::{
    CleanupRule, Detection, Env, Error, Finding, Level, Os, Plan, Policy, State, Status, apply,
    cleanup_rules, command_texts, startup,
};

/// Records what would run and answers with saved outputs. Nothing real is executed.
#[derive(Default)]
struct Fake {
    answers: Vec<(&'static str, String)>,
    calls: RefCell<Vec<String>>,
}

impl Fake {
    fn with(answers: &[(&'static str, &str)]) -> Self {
        let answers = answers.iter().map(|(k, v)| (*k, v.to_string())).collect();
        Self {
            answers,
            ..Default::default()
        }
    }
}

impl Host for Fake {
    fn exists(&self, path: &str) -> bool {
        self.answers.iter().any(|(k, _)| k.starts_with(path))
    }

    fn output(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let call = format!("{program} {}", args.join(" "));
        self.calls.borrow_mut().push(call.clone());
        let answer = self.answers.iter().find(|(k, _)| call.starts_with(k));
        Ok(answer.map(|(_, v)| v.clone()).unwrap_or_default())
    }

    fn elevate(&self, id: &str, expected: &str) -> io::Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("elevate {id} {expected}"));
        Ok(())
    }

    fn remove_old(&self, folder: &str, days: u64) -> io::Result<()> {
        self.calls
            .borrow_mut()
            .push(format!("remove_old {folder} {days}"));
        Ok(())
    }
}

/// A fake computer holding one rule's example or counterexample.
struct Sandbox {
    b: Box,
    env: Env,
    policy: Policy,
}

impl Sandbox {
    fn new() -> Self {
        let b = Box::new();
        let env = Env::under(&b.root);
        fs::create_dir_all(&env.home).unwrap();
        let policy = Policy::new(&env.home, &[]).with_processes(Vec::new);
        Self { b, env, policy }
    }

    fn put(&self, rule: &CleanupRule, path: &str) {
        let target = self.env.expand(path).unwrap();
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        if rule.id.ends_with("broken-links") {
            let real = self.b.root.join("real-tool");
            fs::write(&real, "x").unwrap();
            let gone = path == rule.example;
            let points_to = if gone {
                self.b.root.join("missing")
            } else {
                real
            };
            #[cfg(unix)]
            std::os::unix::fs::symlink(points_to, &target).unwrap();
            #[cfg(windows)]
            {
                let _ = points_to;
                fs::write(&target, "x").unwrap();
            }
            return;
        }
        fs::write(&target, "x").unwrap();
        // The marker sits next to the searched folder, in the example only.
        if let (Some(name), Some(marker), true) = (&rule.find, &rule.marker, path == rule.example) {
            let found = target.ancestors().find(|a| a.ends_with(name)).unwrap();
            fs::write(found.with_file_name(marker), "{}").unwrap();
        }
        if let Some(days) = rule.older_than_days {
            let old = SystemTime::now() - Duration::from_secs((days + 1) * 86_400);
            let mut current: &Path = &target;
            while current != self.b.root {
                if current.is_file() {
                    fs::File::options()
                        .write(true)
                        .open(current)
                        .unwrap()
                        .set_modified(old)
                        .unwrap();
                } else {
                    set_folder_time(current, old);
                }
                current = current.parent().unwrap();
            }
        }
    }

    fn detect(&self, rule: &CleanupRule) -> Vec<Finding> {
        let installed = ["bash".to_string()];
        Detection {
            env: &self.env,
            policy: &self.policy,
            mounts: &[],
            installed: &installed,
        }
        .run(std::slice::from_ref(rule))
    }
}

fn set_folder_time(path: &Path, time: SystemTime) {
    let mut options = fs::File::options();
    #[cfg(unix)]
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options.write(true).custom_flags(BACKUP_SEMANTICS);
    }
    options.open(path).unwrap().set_modified(time).unwrap();
}

#[test]
fn a09_every_rule_matches_its_example_only_and_speaks_both_languages() {
    let mut ids = std::collections::HashSet::new();
    for os in Os::ALL {
        for rule in cleanup_rules(os) {
            assert!(ids.insert(rule.id.clone()), "duplicate {}", rule.id);
            for text in [&rule.en, &rule.es] {
                assert!(
                    !text.title.is_empty() && !text.explain.is_empty(),
                    "{}",
                    rule.id
                );
                assert!(!text.regenerate.is_empty(), "{}", rule.id);
            }
            // Windows cannot create the dangling symlink without privileges.
            if cfg!(windows) && rule.id.ends_with("broken-links") {
                continue;
            }
            let positive = Sandbox::new();
            positive.put(&rule, &rule.example);
            let found = positive.detect(&rule);
            assert_eq!(found.len(), 1, "{} {found:?}", rule.id);
            assert!(
                positive
                    .env
                    .expand(&rule.example)
                    .unwrap()
                    .starts_with(&found[0].path)
            );
            assert_eq!(
                found[0].level,
                rule.level(),
                "{} {:?}",
                rule.id,
                found[0].reason
            );
            // A finding can always be planned, with the action its level allows.
            let request = found[0].request().unwrap();
            Plan::build(vec![request], &positive.policy, &[]).unwrap();

            let negative = Sandbox::new();
            negative.put(&rule, &rule.counter);
            let found = negative.detect(&rule);
            assert!(found.is_empty(), "{} {found:?}", rule.id);
        }
    }
    let texts = command_texts();
    for action in system::ACTIONS {
        let text = &texts[action.id];
        for t in [&text.en, &text.es] {
            assert!(
                !t.title.is_empty() && !t.explain.is_empty(),
                "{}",
                action.id
            );
        }
    }
    assert_eq!(
        texts.len(),
        system::ACTIONS
            .iter()
            .map(|a| a.id)
            .collect::<std::collections::HashSet<_>>()
            .len()
    );
}

#[test]
fn packages_and_projects_are_never_marked_safe() {
    for os in Os::ALL {
        for rule in cleanup_rules(os) {
            if ["residue", "trash"].contains(&rule.area.as_str()) || rule.find.is_some() {
                assert_eq!(rule.level(), Level::Review, "{}", rule.id);
            }
        }
    }
    for id in [
        "pacman-orphans",
        "apt-orphans",
        "dnf-orphans",
        "docker-prune",
    ] {
        assert_eq!(
            find(Os::Linux, id).map(|a: &SystemAction| a.level),
            Some(Level::Review)
        );
    }
}

#[test]
fn a10_the_helper_rejects_anything_but_listed_actions() {
    let host = Fake::with(&[("/usr/bin/pacman -Qtdq", "tree\n--overwrite\n/etc/passwd\n")]);
    let good = digest(&["tree".to_string()]);
    let call = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        system::helper(&args, Os::Linux, &host)
    };
    let bad: [&[&str]; 12] = [
        &[],
        &["pacman-orphans"],
        &["pacman-orphans", "--expect"],
        &["pacman-orphans", "--expect", &good, "extra"],
        &["PACMAN-ORPHANS", "--expect", &good],
        &["pacman-orphans ", "--expect", &good],
        &["pacman-orphans;id", "--expect", &good],
        &["/usr/bin/pacman", "--expect", &good],
        &["../pacman-orphans", "--expect", &good],
        // Listed, but not an administrator action.
        &["docker-prune", "--expect", &good],
        &["pacman-orphans", "--expect", "../../etc"],
        &["pacman-orphans", "--root", &good],
    ];
    for args in bad {
        assert!(call(args).is_err(), "{args:?}");
    }
    assert!(host.calls.borrow().is_empty(), "{:?}", host.calls.borrow());
    // A list that changed since the person saw it is refused.
    assert!(
        call(&[
            "pacman-orphans",
            "--expect",
            &digest(&["other".to_string()])
        ])
        .is_err()
    );
    assert!(!host.calls.borrow().iter().any(|c| c.contains("-Rns")));

    call(&["pacman-orphans", "--expect", &good]).unwrap();
    let last = host.calls.borrow().last().cloned().unwrap();
    assert_eq!(last, "/usr/bin/pacman -Rns --noconfirm -- tree");
}

#[test]
fn a11_package_manager_outputs_are_read_correctly() {
    let orphans = include_str!("fixtures/pacman-orphans.txt");
    assert_eq!(parse_targets("pacman-orphans", orphans), ["tree"]);
    assert_eq!(
        parse_targets("apt-orphans", include_str!("fixtures/apt-autoremove.txt")),
        ["tree"]
    );
    assert_eq!(
        parse_targets("dnf-orphans", include_str!("fixtures/dnf-unneeded.txt")),
        ["tree"]
    );
    let snaps = "Name  Version  Rev  Tracking  Publisher  Notes\n\
                 core22 20240111 1122 latest/stable canonical base,disabled\n\
                 core22 20240408 1380 latest/stable canonical base\n";
    assert_eq!(parse_targets("snap-revisions", snaps), ["core22:1122"]);
    assert!(
        parse_pacman(include_str!("fixtures/pacman-installed.txt"))
            .iter()
            .any(|p| p.name == "base")
    );
    for (fixture, unit) in [
        (include_str!("fixtures/dpkg-installed.txt"), 1024),
        (include_str!("fixtures/rpm-installed.txt"), 1),
    ] {
        let found = parse_table(fixture, unit, "remove");
        assert!(
            found.len() > 10 && found.iter().all(|p| p.size.is_some()),
            "{found:?}"
        );
    }

    // Inside the CI containers the same readers run against the real manager.
    if std::env::var_os("FILEFORGE_CONTAINER").is_some() {
        let id = ["pacman-orphans", "apt-orphans", "dnf-orphans"]
            .into_iter()
            .find(|id| RealHost.exists(find(Os::Linux, id).unwrap().program[0]))
            .expect("a package manager");
        let listed = system::targets(find(Os::Linux, id).unwrap(), &RealHost).unwrap();
        assert!(listed.contains(&"tree".to_string()), "{id}: {listed:?}");
        let env = Env::system(Path::new("/root"));
        assert!(programs::installed_names(Os::Linux, &env, &RealHost).len() > 20);
    }
}

#[test]
fn a12_startup_entries_come_back_exactly_as_they_were() {
    for (os, folder, name) in [
        (Os::Linux, "home/user/.config/autostart", "app.desktop"),
        (
            Os::Mac,
            "home/user/Library/LaunchAgents",
            "com.example.app.plist",
        ),
        (
            Os::Windows,
            "home/user/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup",
            "app.lnk",
        ),
    ] {
        let b = Box::new();
        let env = Env::under(&b.root);
        let path = b.root.join(folder).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "exact\r\ncontent").unwrap();
        let before = fs::metadata(&path).unwrap().modified().unwrap();

        let listed = startup::file_entries(&env, os);
        assert_eq!(listed.len(), 1);
        startup::set_file_enabled(&env, os, &listed[0].id, false).unwrap();
        assert!(!path.exists());
        let off = startup::file_entries(&env, os);
        assert_eq!(
            (off.len(), off[0].enabled, &off[0].id),
            (1, false, &listed[0].id)
        );
        startup::set_file_enabled(&env, os, &listed[0].id, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"exact\r\ncontent");
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), before);
        assert_eq!(startup::file_entries(&env, os), listed);
        assert!(startup::set_file_enabled(&env, os, "autostart/../../x", false).is_err());
    }

    let json = r#"[{"TaskName":"Updater","TaskPath":"\\","State":3}]"#;
    let host = Fake::with(&[(
        "C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe",
        json,
    )]);
    startup::set_task_enabled(&host, "\\Updater", false).unwrap();
    let last = host.calls.borrow().last().cloned().unwrap();
    assert!(
        last.ends_with("Disable-ScheduledTask -TaskPath '\\' -TaskName 'Updater'"),
        "{last}"
    );
    assert!(startup::set_task_enabled(&host, "\\Other", false).is_err());

    #[cfg(windows)]
    {
        use startup::registry::{Keys, entries, set_enabled};
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        // A private key, so the real startup list is never touched.
        let base = format!(r"Software\FileForgeReforgedTest\{}", std::process::id());
        let [run, approved, backup] = ["run", "approved", "backup"].map(|k| format!(r"{base}\{k}"));
        let keys = Keys {
            run: &run,
            approved: &approved,
            backup: &backup,
        };
        let user = RegKey::predef(HKEY_CURRENT_USER);
        user.create_subkey(&run)
            .unwrap()
            .0
            .set_value("App", &"app.exe")
            .unwrap();
        set_enabled(&keys, "App", false).unwrap();
        assert!(!entries(&keys).unwrap()[0].enabled);
        set_enabled(&keys, "App", true).unwrap();
        assert!(entries(&keys).unwrap()[0].enabled);
        assert!(
            user.open_subkey(&approved)
                .unwrap()
                .get_raw_value("App")
                .is_err()
        );
        user.delete_subkey_all(&base).unwrap();
    }
}

#[test]
fn a13_an_open_application_keeps_its_cache() {
    let sandbox = Sandbox::new();
    let rule = cleanup_rules(Os::Linux)
        .into_iter()
        .find(|r| r.id == "linux-firefox-cache")
        .unwrap();
    sandbox.put(&rule, &rule.example);
    let closed = sandbox.detect(&rule);
    let plan = Plan::build(vec![closed[0].request().unwrap()], &sandbox.policy, &[]).unwrap();

    // It was opened after the plan was made.
    let open = sandbox
        .policy
        .clone()
        .with_processes(|| vec!["Firefox.exe".into()]);
    let report = apply(&plan, plan.hash(), &open, &[], &sandbox.b.journal()).unwrap();
    assert!(matches!(&report.outcomes[0].status, Status::Skipped(why) if why.contains("close")));
    assert!(closed[0].path.exists());

    let found = Detection {
        env: &sandbox.env,
        policy: &open,
        mounts: &[],
        installed: &[],
    }
    .run(std::slice::from_ref(&rule));
    assert_eq!(found[0].blocked_by.as_deref(), Some("firefox"));
    let built = Plan::build(vec![found[0].request().unwrap()], &open, &[]);
    assert!(matches!(built, Err(Error::AppOpen(_))));
}

#[test]
fn commands_need_confirmation_and_go_through_the_helper_when_privileged() {
    let b = Box::new();
    let host = Fake::with(&[
        ("/usr/bin/pacman -Qtdq", "tree\n"),
        ("/usr/bin/docker system", ""),
    ]);
    let commands = system::available(Os::Linux, &host);
    let ids: Vec<_> = commands.iter().map(|c| c.id.as_str()).collect();
    assert!(
        ids.contains(&"pacman-orphans") && ids.contains(&"docker-prune"),
        "{ids:?}"
    );
    let chosen: Vec<_> = commands
        .into_iter()
        .filter(|c| c.id == "pacman-orphans" || c.id == "docker-prune")
        .collect();
    let plan = Plan::build(Vec::new(), &b.policy, &[])
        .unwrap()
        .with_commands(chosen);
    let journal = b.journal();
    let wrong = system::run_commands(&plan, "no", Os::Linux, &host, &journal);
    assert!(matches!(wrong, Err(Error::Unconfirmed)));
    let report = system::run_commands(&plan, plan.hash(), Os::Linux, &host, &journal).unwrap();
    assert!(report.is_complete(), "{:?}", report.outcomes);
    let calls = host.calls.borrow();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("elevate pacman-orphans "))
    );
    assert!(
        calls
            .iter()
            .any(|c| c == "/usr/bin/docker system prune --force")
    );
    assert!(!calls.iter().any(|c| c.contains("-Rns")));
    assert!(
        journal
            .entries()
            .unwrap()
            .iter()
            .all(|e| e.state == State::Done)
    );
}

#[test]
fn old_files_are_removed_without_following_links() {
    let b = Box::new();
    let old = b.file("dumps/old", "x");
    let outside = b.file("outside/keep", "x");
    common::link_dir(&b.home.join("outside"), &b.home.join("dumps/link"));
    let time = SystemTime::now() - Duration::from_secs(20 * 86_400);
    for file in [&old, &outside] {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }
    system::remove_older(&b.home.join("dumps"), Duration::from_secs(14 * 86_400)).unwrap();
    assert!(!old.exists() && outside.exists());
}

#[test]
fn uninstall_commands_are_split_without_a_shell() {
    assert_eq!(
        split_command(r#""C:\a b\u.exe" /S"#),
        Some((r"C:\a b\u.exe", "/S"))
    );
    assert_eq!(
        split_command("MsiExec.exe /X{1}"),
        Some(("MsiExec.exe", "/X{1}"))
    );
    assert_eq!(split_command("nothing"), None);
}

#[test]
fn quarantine_is_emptied_only_on_request_after_30_days() {
    let b = Box::new();
    let file = b.file("s/a", "12345");
    let plan = b.plan(&[(&file, reforged_core::Action::Quarantine)]);
    let journal = b.journal();
    let report = apply(&plan, plan.hash(), &b.policy, &[], &journal).unwrap();
    let id = report.outcomes[0].entry.unwrap();
    let now = SystemTime::now();
    assert!(reforged_core::expired(&journal, now).unwrap().is_empty());
    let later = now + Duration::from_secs(31 * 86_400);
    assert_eq!(reforged_core::expired(&journal, later).unwrap().len(), 1);
    assert_eq!(reforged_core::purge(&journal, &[id]).unwrap(), 5);
    assert_eq!(journal.get(id).unwrap().unwrap().state, State::Purged);
    assert!(reforged_core::purge(&journal, &[id]).is_err());
}
