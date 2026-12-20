use anyhow::{Context, Result, bail, ensure};
use framebird::{source::*, store::*};
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let op = args.next().unwrap_or_default();
    if matches!(op.as_str(), "" | "--help" | "-h" | "sources") {
        println!(
            "framebird-cli search|download --tags \"landscape sky\" [--source Safebooru,Danbooru] [--page 1] [--pages 1] [--limit 40] [--output DIR] [--filename %site%/%id%.%ext%] [--gallery ID] [--filter EXPR] [--exclude TAGS] [--require TAGS]\nsearch emits one JSON record per post. download saves files directly."
        );
        for board in &config(&database()?)?.boards {
            println!("{} {}", board.credential_id(), board.name)
        }
        return Ok(());
    }
    ensure!(
        matches!(op.as_str(), "search" | "download"),
        "Unknown command"
    );
    let db = database()?;
    let mut s = config(&db)?;
    let mut filter = framebird::filter::Filter::default();
    let mut tags = String::new();
    let mut gallery = None;
    let mut first = 1u32;
    let mut pages = 1u32;
    while let Some(k) = args.next() {
        let v = args.next().context("Missing value")?;
        match k.as_str() {
            "--gallery" => {
                gallery = Some(Post {
                    id: v.clone(),
                    md5: v,
                    ..Default::default()
                })
            }
            "--tags" | "-t" => tags = v,
            "--source" | "-s" => {
                for board in &mut s.boards {
                    board.enabled = false;
                }
                for n in v.split(',') {
                    let idx = s
                        .boards
                        .iter()
                        .position(|board| {
                            board.name.eq_ignore_ascii_case(n.trim())
                                || board
                                    .base
                                    .trim_start_matches("https://")
                                    .eq_ignore_ascii_case(n.trim())
                        })
                        .context("Unknown source")?;
                    s.boards[idx].enabled = true
                }
            }
            "--limit" | "-l" => s.size = v.parse()?,
            "--page" => first = v.parse()?,
            "--pages" => pages = v.parse()?,
            "--output" | "-o" => s.folder = std::path::absolute(v)?.display().to_string(),
            "--filename" => s.pattern = v,
            "--filter" => filter.text = v,
            "--exclude" => s.block = v,
            "--require" => s.require = v,
            _ => bail!("Unknown option {k}"),
        }
    }
    ensure!(
        first > 0
            && pages > 0
            && first.checked_add(pages).is_some()
            && (1..=100).contains(&s.size)
            && s.boards.iter().any(|b| b.enabled),
        "Invalid range or sources"
    );
    let c = client()?;
    let mut seen = std::collections::HashSet::new();
    let mut failures = 0;
    let mut progress = std::collections::HashMap::<String, Continuation>::new();
    for page in first..first + pages {
        let mut batch = vec![];
        for board in &s.boards {
            if board.enabled {
                let result = if let Some(ref p) = gallery {
                    framebird::adapters::lookup(&c, board, &tags, page, s.size, Some(p))
                } else {
                    let next = progress.entry(board.name.clone()).or_default();
                    if next.more == Some(false) {
                        continue;
                    }
                    search_page(&c, board, &tags, page, s.size, next)
                };
                match result {
                    Ok(b) => merge(&mut batch, b, &s.block, &s.require),
                    Err(e) => {
                        failures += 1;
                        eprintln!("{} {e}", board.name)
                    }
                }
            }
        }
        for p in batch {
            if !filter.accepts(&p, &s, &db) || !seen.insert(p.key()) {
                continue;
            }
            if op == "search" {
                println!("{}", serde_json::to_string(&p)?)
            } else {
                if !p.downloadable() {
                    eprintln!("{} {} requires a gallery or source page", p.site, p.id);
                    failures += 1;
                    continue;
                }
                let job = Job {
                    id: 0,
                    p,
                    root: s.folder.clone(),
                    pattern: s.pattern.clone(),
                };
                match download(&c, &job, &false.into()) {
                    Ok(path) => println!("{path}"),
                    Err(e) => {
                        failures += 1;
                        eprintln!("{} {} {e}", job.p.site, job.p.id)
                    }
                }
            }
        }
        if page + 1 < first + pages {
            std::thread::sleep(std::time::Duration::from_secs(1))
        }
    }
    ensure!(failures == 0, "{failures} request(s) failed");
    Ok(())
}
