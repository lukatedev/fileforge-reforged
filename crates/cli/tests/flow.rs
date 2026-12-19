use std::fs;
use std::path::Path;
use std::process::Command;

fn fileforge(data: &Path, args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_fileforge"))
        .env("FILEFORGE_DATA", data)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn scan_plan_apply_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let work = tmp.path().join("work");
    fs::create_dir_all(work.join("old")).unwrap();
    fs::write(work.join("old/file"), "12345").unwrap();
    let plan = tmp.path().join("plan.json");

    let out = fileforge(&data, &["scan".as_ref(), work.as_os_str()]);
    assert!(out.starts_with("1 files, 5 bytes"));
    let target = work.join("old");
    let out = fileforge(
        &data,
        &[
            "plan".as_ref(),
            target.as_os_str(),
            "--out".as_ref(),
            plan.as_os_str(),
        ],
    );
    let hash = out.lines().find_map(|l| l.strip_prefix("Hash: ")).unwrap();
    assert!(target.exists());
    fileforge(
        &data,
        &[
            "apply".as_ref(),
            plan.as_os_str(),
            "--confirm".as_ref(),
            hash.as_ref(),
        ],
    );
    assert!(!target.exists());
    let listed = fileforge(&data, &["restore".as_ref()]);
    let id = listed.split_whitespace().next().unwrap();
    fileforge(&data, &["restore".as_ref(), id.as_ref()]);
    assert_eq!(fs::read_to_string(target.join("file")).unwrap(), "12345");
}
