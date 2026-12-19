use crate::journal::action_name;
use crate::{Entry, FileInfo, Group};

/// Quoted, and never read by a spreadsheet as a formula.
fn cell(text: &str) -> String {
    let guard = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn csv(header: &[&str], rows: impl Iterator<Item = Vec<String>>) -> String {
    let mut out = String::from("\u{feff}");
    let line = |cells: Vec<String>| cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    out += &line(header.iter().map(|h| h.to_string()).collect());
    for row in rows {
        out.push('\n');
        out += &line(row);
    }
    out.push('\n');
    out
}

fn flag(set: bool) -> String {
    if set { "yes".into() } else { String::new() }
}

pub fn files_csv(files: &[FileInfo]) -> String {
    let header = ["Path", "Category", "Size", "Screenshot", "Meme", "Large"];
    csv(
        &header,
        files.iter().map(|f| {
            vec![
                f.path.to_string_lossy().into_owned(),
                f.category.clone(),
                f.size.to_string(),
                flag(f.tags.screenshot),
                flag(f.tags.meme),
                flag(f.tags.large),
            ]
        }),
    )
}

pub fn history_csv(entries: &[Entry]) -> String {
    let header = [
        "ID",
        "Time",
        "Action",
        "State",
        "Source",
        "Destination",
        "Size",
    ];
    csv(
        &header,
        entries.iter().map(|e| {
            vec![
                e.id.to_string(),
                e.created.to_string(),
                action_name(e.action).into(),
                format!("{:?}", e.state),
                e.source.to_string_lossy().into_owned(),
                e.stored
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                e.size.to_string(),
            ]
        }),
    )
}

pub fn duplicates_csv(groups: &[Group]) -> String {
    let rows = groups.iter().enumerate().flat_map(|(n, g)| {
        g.files.iter().map(move |f| {
            vec![
                (n + 1).to_string(),
                g.size.to_string(),
                f.path.to_string_lossy().into_owned(),
            ]
        })
    });
    csv(&["Group", "Size", "Path"], rows)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// A self-contained page; the policy forbids scripts and remote content.
pub fn files_html(title: &str, files: &[FileInfo]) -> String {
    let rows: String = files
        .iter()
        .map(|f| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                escape(&f.path.to_string_lossy()),
                escape(&f.category),
                f.size
            )
        })
        .collect();
    format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
         <title>{title}</title>\n\
         <style>body{{font-family:sans-serif}}table{{border-collapse:collapse}}td{{border:1px solid #ccc;padding:4px 8px}}</style>\n\
         <h1>{title}</h1>\n<table>\n{rows}</table>\n",
        title = escape(title),
    )
}
