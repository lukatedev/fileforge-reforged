/// Placeholder users that fixtures and docs may mention.
const GENERIC_USERS: [&str; 4] = ["user", "alex", "runner", "you"];
const PUBLIC_EMAIL_HOSTS: [&str; 4] = [
    "users.noreply.github.com",
    "example.com",
    "example.org",
    "example.net",
];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._-+".contains(c)
}

fn has_token(line: &str, prefix: &str, min_tail: usize) -> bool {
    line.match_indices(prefix).any(|(i, _)| {
        let tail = line[i + prefix.len()..].chars();
        tail.take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count()
            >= min_tail
    })
}

fn has_home_path(line: &str) -> bool {
    ["/home/", "/Users/", "\\Users\\"].iter().any(|marker| {
        line.match_indices(marker).any(|(i, _)| {
            let name: String = line[i + marker.len()..]
                .chars()
                .take_while(|c| is_word(*c))
                .collect();
            !name.is_empty() && !GENERIC_USERS.contains(&name.as_str())
        })
    })
}

fn has_private_email(line: &str) -> bool {
    line.match_indices('@').any(|(i, _)| {
        let local = line[..i].chars().rev().take_while(|c| is_word(*c)).count();
        let host: String = line[i + 1..].chars().take_while(|c| is_word(*c)).collect();
        let host = host.trim_end_matches('.');
        let is_domain = host
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()));
        // `icon@2x.png` is a file name, not an address.
        let public = PUBLIC_EMAIL_HOSTS.contains(&host)
            || host.ends_with(".png")
            || line[..i].ends_with("noreply");
        local > 0 && is_domain && !public
    })
}

fn finding(line: &str) -> Option<&'static str> {
    let tokens = [
        ("ghp_", 30),
        ("gho_", 30),
        ("github_pat_", 30),
        ("sk-ant-", 30),
        ("sk-proj-", 30),
        ("AKIA", 16),
    ];
    if tokens.iter().any(|(p, n)| has_token(line, p, *n)) {
        return Some("token");
    }
    if line.contains(concat!("-----", "BEGIN")) && line.contains(concat!("PRIVATE", " KEY-----")) {
        return Some("private key");
    }
    if has_home_path(line) {
        return Some("home path");
    }
    if has_private_email(line) {
        return Some("email");
    }
    None
}

/// Scans the working tree (tracked and new files) and every commit's content and authorship.
pub fn check() -> Result<(), String> {
    let mut hits = Vec::new();
    let files = crate::output(
        "git",
        &["ls-files", "--cached", "--others", "--exclude-standard"],
    )?;
    for file in files.lines().filter(|f| !is_lockfile(f) && *f != "LICENSE") {
        let Ok(text) = std::fs::read_to_string(crate::root().join(file)) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            if let Some(kind) = finding(line) {
                hits.push(format!("{file}:{} {kind}", n + 1));
            }
        }
    }
    let history = [
        "log",
        "--all",
        "-p",
        "--format=%H %ae %ce%n%B",
        "--",
        ".",
        ":(exclude)Cargo.lock",
        ":(exclude)**/pnpm-lock.yaml",
        ":(exclude)LICENSE",
    ];
    // A repository without commits has no history to scan.
    if crate::output("git", &["rev-parse", "--verify", "HEAD"]).is_ok() {
        for line in crate::output("git", &history)?.lines() {
            if let Some(kind) = finding(line) {
                hits.push(format!("history: {kind}"));
                break;
            }
        }
    }
    if hits.is_empty() {
        Ok(())
    } else {
        Err(hits.join(", "))
    }
}

fn is_lockfile(path: &str) -> bool {
    path.ends_with("Cargo.lock") || path.ends_with("pnpm-lock.yaml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_secrets_without_matching_placeholders() {
        // Built at run time so this file does not trip its own scan.
        let home = format!("/{}/someone/x", "home");
        let mail = format!("person{}mail.dev", '@');
        let token = format!("ghp{}{}", '_', "a".repeat(36));
        for bad in [&home, &mail, &token] {
            assert!(finding(bad).is_some(), "{bad}");
        }
        for fine in [
            "/home/user/x",
            "1+a@users.noreply.github.com",
            "noreply@whosqu.com",
            "actions/checkout@v7.0.1",
            "ghp_ prefix",
        ] {
            assert_eq!(finding(fine), None, "{fine}");
        }
    }
}
