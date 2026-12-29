use crate::source::*;
use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
#[derive(Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum Appearance {
    #[default]
    Harbor,
    Obsidian,
    Light,
}

// Earlier profiles stored a boolean named "light".
fn read_appearance<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Appearance, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Named(Appearance),
        Legacy(bool),
    }
    Ok(match Saved::deserialize(d)? {
        Saved::Named(theme) => theme,
        Saved::Legacy(true) => Appearance::Light,
        Saved::Legacy(false) => Appearance::Harbor,
    })
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: String,
    pub pattern: String,
    pub block: String,
    pub require: String,
    pub boards: Vec<Board>,
    pub removed_boards: Vec<Board>,
    pub favorites: Vec<String>,
    pub interests: Vec<String>,
    pub likes: std::collections::BTreeMap<String, Vec<String>>,
    pub groups: std::collections::BTreeMap<String, String>,
    pub watches: std::collections::BTreeSet<String>,
    pub recent: Vec<String>,
    pub blacklist: String,
    pub size: u32,
    pub tile: f32,
    pub fill_tiles: bool,
    pub compact_nav: bool,
    pub restore_tabs: bool,
    pub hover_zoom: bool,
    pub infinite_scroll: bool,
    #[serde(alias = "light", deserialize_with = "read_appearance")]
    pub appearance: Appearance,
    pub workers: u32,
    pub skip: bool,
    pub paused: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: directories::UserDirs::new()
                .map(|u| {
                    u.download_dir()
                        .unwrap_or(u.home_dir())
                        .join("Framebird")
                        .display()
                        .to_string()
                })
                .unwrap_or_default(),
            pattern: "%site%/%id%.%ext%".into(),
            block: String::new(),
            require: String::new(),
            boards: crate::adapters::builtins(),
            removed_boards: vec![],
            favorites: vec![],
            interests: vec![],
            likes: Default::default(),
            groups: Default::default(),
            watches: Default::default(),
            recent: vec![],
            blacklist: String::new(),
            size: 40,
            tile: 202.,
            fill_tiles: true,
            compact_nav: false,
            restore_tabs: true,
            hover_zoom: true,
            infinite_scroll: true,
            appearance: Appearance::default(),
            workers: 3,
            skip: true,
            paused: false,
        }
    }
}
pub fn profile_dir() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("FRAMEBIRD_HOME").or_else(|| std::env::var_os("GRABBER_HOME"))
    {
        return Ok(PathBuf::from(p));
    }
    let base = directories::ProjectDirs::from("org", "", "Framebird")
        .context("Missing profile directory")?
        .data_local_dir()
        .to_owned();
    // Open an existing profile in place so pending jobs and file locks stay valid.
    if !base.join("library.sqlite").exists()
        && let Some(old) = directories::ProjectDirs::from("org", "GrabberRS", "GrabberRS")
        && old.data_local_dir().join("library.sqlite").is_file()
    {
        return Ok(old.data_local_dir().to_owned());
    }
    Ok(base)
}
pub fn database() -> Result<Connection> {
    open_profile(&profile_dir()?)
}
fn create_profile_dir(base: &Path) -> std::io::Result<()> {
    let mut dirs = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dirs.mode(0o700);
    }
    dirs.recursive(true).create(base)
}
pub fn lock_profile(base: &Path) -> Result<fs::File> {
    create_profile_dir(base)?;
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join("queue.lock"))?;
    lock.try_lock()
        .context("Another Framebird window is using this profile")?;
    Ok(lock)
}
pub fn open_profile(base: &Path) -> Result<Connection> {
    create_profile_dir(base)?;
    let db = Connection::open(base.join("library.sqlite"))?;
    db.busy_timeout(Duration::from_secs(4))?;
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS config(id INTEGER PRIMARY KEY,data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY, k TEXT NOT NULL,post TEXT NOT NULL,root TEXT NOT NULL,pattern TEXT NOT NULL,state TEXT NOT NULL,detail TEXT DEFAULT '', UNIQUE(k,root,pattern));
CREATE TABLE IF NOT EXISTS image_favorites(id INTEGER PRIMARY KEY,k TEXT UNIQUE NOT NULL,post TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS image_folders(name TEXT PRIMARY KEY NOT NULL);
CREATE TABLE IF NOT EXISTS image_members(folder TEXT NOT NULL,k TEXT NOT NULL,PRIMARY KEY(folder,k));
CREATE INDEX IF NOT EXISTS image_member_key ON image_members(k);
CREATE TABLE IF NOT EXISTS viewed(favorite TEXT,k TEXT,PRIMARY KEY(favorite,k));CREATE INDEX IF NOT EXISTS jobs_key ON jobs(k,state);CREATE INDEX IF NOT EXISTS jobs_state ON jobs(state,id);")?;
    Ok(db)
}
pub fn config(db: &Connection) -> Result<Settings> {
    let s: Option<String> = db
        .query_row("SELECT data FROM config WHERE id=1", [], |r| r.get(0))
        .optional()?;
    let mut settings: Settings = match s {
        Some(x) => serde_json::from_str(&x)?,
        None => return Ok(Settings::default()),
    };
    for mut b in crate::adapters::builtins() {
        if !settings
            .boards
            .iter()
            .chain(&settings.removed_boards)
            .any(|x| x.base == b.base)
        {
            b.enabled = false;
            settings.boards.push(b)
        }
    }
    Ok(settings)
}
pub fn save(db: &Connection, s: &Settings) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO config VALUES(1,?)",
        [serde_json::to_string(s)?],
    )?;
    Ok(())
}
fn clean(s: &str) -> String {
    let mut t: String = s
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    t = t.trim_matches([' ', '.']).to_string();
    if t.is_empty() {
        return "unknown".into();
    }
    let name = t
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if matches!(
        name.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((name.starts_with("COM") || name.starts_with("LPT")) && name.chars().count() == 4)
    {
        t.insert(0, '_')
    }
    t
}
fn token(p: &Post, raw: &str) -> Result<String> {
    let (k, options) = raw.split_once(':').unwrap_or((raw, ""));
    let position = p.position.to_string();
    let gp = p.gallery_position.to_string();
    let gc = p.gallery_count.to_string();
    let s = match k {
        "site" | "websitename" => &p.site,
        "website" => p.link.split('/').nth(2).unwrap_or_default(),
        "source" => &p.source,
        "search" => &p.query,
        name if name.starts_with("search_") => p
            .query
            .split_whitespace()
            .nth(name[7..].parse::<usize>()?.saturating_sub(1))
            .unwrap_or_default(),
        "filename" => p
            .url
            .split('?')
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default(),
        "author" => &p.author,
        "general" => &p.general,
        "url_page" => &p.link,
        "url_file" => &p.url,
        "url_thumbnail" => &p.thumb,
        "position" => &position,
        "gallery.position" => &gp,
        "gallery.count" => &gc,
        "url_sample" => &p.sample,
        "id" => &p.id,
        "md5" => &p.md5,
        "ext" => &p.ext,
        "artist" => &p.artist,
        "character" => &p.character,
        "copyright" => &p.copyright,
        "rating" => &p.rating,
        "score" => &p.score,
        "width" => &p.width,
        "height" => &p.height,
        "tags" | "all" => &p.tags,
        "" => "%",
        _ => bail!("Unknown token %{k}%"),
    };

    let mut v = s.to_string();
    for option in options.split(',').filter(|x| !x.is_empty()) {
        let (name, value) = option.split_once('=').unwrap_or((option, "true"));
        match name {
            "length" if v.bytes().all(|b| b.is_ascii_digit()) => {
                let len = value.parse::<usize>()?.min(64);
                v = format!("{v:0>len$}")
            }
            "maxlength" => v = v.chars().take(value.parse()?).collect(),
            "separator" => v = v.split_whitespace().collect::<Vec<_>>().join(value),
            "count" if value == "true" => v = v.split_whitespace().count().to_string(),
            "case" if value == "lower" => v = v.to_lowercase(),
            "case" if value == "upper" => v = v.to_uppercase(),
            "default" => {
                if v.is_empty() {
                    v = value.to_owned()
                }
            }
            _ => bail!("Unsupported token option {option}"),
        }
    }
    Ok(v)
}
fn expand(p: &Post, mut pattern: &str) -> Result<String> {
    let mut out = String::new();
    while let Some((head, rest)) = pattern.split_once('<') {
        out.push_str(head);
        let (body, tail) = rest.split_once('>').context("Missing closing >")?;
        ensure!(!body.contains('<'), "Nested conditions are unsupported");
        let (cond, branches) = body
            .split_once('?')
            .map_or((body, None), |(c, b)| (c, Some(b)));
        let mut ok = true;
        let mut printed = String::new();
        let mut text = cond;
        while let Some(start) = text.find(['"', '%']) {
            let before = &text[..start];
            let invert = before.ends_with('!');
            printed.push_str(before.strip_suffix('!').unwrap_or(before));
            let marker = char::from(text.as_bytes()[start]);
            let (key, after) = text[start + 1..]
                .split_once(marker)
                .context("Unclosed condition")?;
            let present = if marker == '%' {
                !token(p, key)?.is_empty()
            } else {
                p.tags
                    .split_whitespace()
                    .any(|t| t.eq_ignore_ascii_case(key))
            };
            ok &= invert != present;
            if !invert {
                if marker == '%' {
                    printed.push_str(&format!("%{key}%"))
                } else {
                    printed.push_str(key)
                }
            }
            text = after;
        }
        printed.push_str(text);
        if let Some(b) = branches {
            let (yes, no) = b.split_once(':').unwrap_or((b, ""));
            out.push_str(if ok { yes } else { no });
        } else if ok {
            out.push_str(&printed)
        }
        pattern = tail;
    }
    out.push_str(pattern);
    Ok(out)
}
pub fn filename(p: &Post, pattern: &str) -> Result<PathBuf> {
    let mut rel = PathBuf::new();
    ensure!(pattern.len() <= 2048, "Invalid naming pattern");
    let pattern = expand(p, pattern)?;
    ensure!(
        !pattern.split('%').step_by(2).any(|x| x.contains(':')),
        "Invalid filename"
    );
    for part in pattern.split(['/', '\\']) {
        ensure!(
            !part.trim_matches([' ', '.']).is_empty(),
            "Empty or relative folder"
        );
        let mut val = String::new();
        let mut parts = part.split('%');
        val.push_str(parts.next().unwrap_or_default());
        while let Some(k) = parts.next() {
            let tail = parts.next().context("Missing closing %")?;
            val.push_str(&clean(&token(p, k)?));
            val.push_str(tail)
        }
        let mut file = clean(&val);
        if let Some((stem, ext)) = val.rsplit_once('.')
            && ext == p.ext
        {
            file = format!("{}.{}", clean(stem), p.ext)
        }
        rel.push(file)
    }
    ensure!(
        rel.extension().and_then(|x| x.to_str()) == Some(p.ext.as_str())
            && p.ext.bytes().all(|b| b.is_ascii_alphanumeric())
            && !p.ext.is_empty(),
        "End the filename with .%ext%"
    );
    Ok(rel)
}
pub fn enqueue(db: &Connection, s: &Settings, posts: impl Iterator<Item = Post>) -> Result<usize> {
    ensure!(
        Path::new(&s.folder).is_absolute(),
        "Choose an absolute download folder"
    );
    let tx = db.unchecked_transaction()?;
    let n = enqueue_rows(&tx, s, posts)?;
    tx.commit()?;
    Ok(n)
}
pub fn enqueue_rows(
    tx: &rusqlite::Transaction<'_>,
    s: &Settings,
    posts: impl Iterator<Item = Post>,
) -> Result<usize> {
    ensure!(
        Path::new(&s.folder).is_absolute(),
        "Choose an absolute download folder"
    );
    let mut n = 0;
    let mut insert = tx.prepare_cached(
        "INSERT INTO jobs(k,post,root,pattern,state) VALUES(?,?,?,?,'Waiting')
         ON CONFLICT(k,root,pattern) DO UPDATE SET state='Waiting',post=excluded.post,detail=''
         WHERE jobs.state IN ('Failed','Cancelled') OR (jobs.state='Saved' AND ?=0)",
    )?;
    for p in posts {
        if !p.downloadable() {
            continue;
        }
        if !p.url.is_empty() {
            filename(&p, &s.pattern)?;
        }
        n += insert.execute(params![
            p.key(),
            serde_json::to_string(&p)?,
            s.folder,
            s.pattern,
            s.skip
        ])?;
    }
    Ok(n)
}
pub struct Job {
    pub id: i64,
    pub p: Post,
    pub root: String,
    pub pattern: String,
}
pub fn claim(db: &Connection) -> Result<Option<Job>> {
    let row=db.query_row("UPDATE jobs SET state='Active' WHERE id=(SELECT id FROM jobs WHERE state='Waiting' ORDER BY id LIMIT 1) RETURNING id,post,root,pattern",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).optional()?;
    if let Some((id, json, root, pattern)) = row {
        Ok(Some(Job {
            id,
            p: serde_json::from_str(&json)?,
            root,
            pattern,
        }))
    } else {
        Ok(None)
    }
}
pub fn download(c: &Client, j: &Job, cancel: &AtomicBool) -> Result<String> {
    download_progress(c, j, cancel, |_, _| {})
}
pub fn download_progress(
    c: &Client,
    j: &Job,
    cancel: &AtomicBool,
    mut notify: impl FnMut(u64, Option<u64>),
) -> Result<String> {
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    let resolved_detail;
    let p = if j.p.url.is_empty() {
        resolved_detail = crate::adapters::resolve_detail(c, &j.p)?;
        &resolved_detail
    } else {
        &j.p
    };
    filename(p, &j.pattern)?;
    let root = Path::new(&j.root);
    fs::create_dir_all(root)
        .with_context(|| format!("Cannot create download folder {}", root.display()))?;
    let root = root.canonicalize()?;
    let mut tries = 0;
    let mut response = loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        let r = c.get(&p.url).header("Referer", &p.link).send();
        if let Ok(reply) = &r
            && reply.status().as_u16() == 429
            && tries < 2
        {
            let delay = reply
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(5);
            ensure!(delay <= 60, "Rate limited. Retry later.");
            tries += 1;
            for _ in 0..delay.max(1) * 10 {
                ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
                std::thread::sleep(Duration::from_millis(100))
            }
            continue;
        }
        let r = r.and_then(|r| r.error_for_status());
        match r {
            Ok(r) => break r,
            Err(e)
                if tries < 2
                    && (e.is_timeout() || e.status().is_some_and(|s| s.is_server_error())) =>
            {
                tries += 1;
                std::thread::sleep(Duration::from_millis(400 * tries))
            }
            Err(e) => return Err(e.without_url().into()),
        }
    };
    ensure!(
        response.status().as_u16() == 200,
        "Server did not return a complete file"
    );
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .unwrap_or("");
    ensure!(
        mime.is_empty()
            || mime.starts_with("image/")
            || mime.starts_with("video/")
            || mime.starts_with("application/octet-stream"),
        "Unexpected content type"
    );
    let expected = response.content_length();
    let mut tmp = tempfile::NamedTempFile::new_in(&root)?;
    let mut hash = md5::Context::new();
    let mut buf = [0; 65536];
    let mut bytes = 0;
    let mut update = std::time::Instant::now();
    loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if update.elapsed() >= Duration::from_millis(250) {
            notify(bytes, expected);
            update = std::time::Instant::now()
        }
        hash.consume(&buf[..n]);
        tmp.write_all(&buf[..n])?
    }
    ensure!(
        bytes > 0 && expected.is_none_or(|l| l == bytes),
        "Incomplete download"
    );
    let digest = format!("{:x}", hash.compute());
    ensure!(p.md5.len() != 32 || p.md5 == digest, "MD5 mismatch");
    let mut resolved = p.clone();
    resolved.md5 = digest;
    let rel = filename(&resolved, &j.pattern)?;
    let mut folder = root.clone();
    for component in rel.parent().context("Invalid filename")?.iter() {
        folder.push(component);
        if !folder.exists() {
            fs::create_dir(&folder)
                .or_else(|e| if folder.is_dir() { Ok(()) } else { Err(e) })
                .with_context(|| format!("Cannot create {}", folder.display()))?
        }
        ensure!(
            folder.canonicalize()?.starts_with(&root),
            "Folder outside download root"
        )
    }
    let target = folder.join(rel.file_name().context("Missing filename")?);
    tmp.flush()?;
    for i in 0..1000 {
        let path = if i == 0 {
            target.clone()
        } else {
            target.with_file_name(format!(
                "{} ({i}).{}",
                target.file_stem().unwrap_or_default().to_string_lossy(),
                p.ext
            ))
        };
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        match tmp.persist_noclobber(&path) {
            Ok(_) => return Ok(path.display().to_string()),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => tmp = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    bail!("Too many filename collisions")
}

pub fn import_profile(s: &Settings, dir: &Path) -> Result<(Settings, String)> {
    let mut next = s.clone();
    let mut fields = 0;
    let mut skipped = 0;
    let read = |name: &str| -> Result<String> {
        let file = dir.join(name);
        if !file.exists() {
            return Ok(String::new());
        }
        Ok(String::from_utf8(limited(fs::File::open(file)?, 8 << 20)?)?
            .trim_start_matches('\u{feff}')
            .to_owned())
    };
    let ini = read("settings.ini")?;
    let mut group = "";
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            group = line;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let v = value.trim().trim_matches('"').replace("\\\\", "\\");
        if v.is_empty() {
            continue;
        }
        match (group, key) {
            ("[Save]", "path") if Path::new(&v).is_absolute() => next.folder = v,
            ("[Save]", "filename") => {
                if filename(
                    &Post {
                        ext: "jpg".into(),
                        ..Default::default()
                    },
                    &v,
                )
                .is_ok()
                {
                    next.pattern = v
                } else {
                    skipped += 1;
                    continue;
                }
            }
            ("[Save]", "simultaneous") => next.workers = v.parse::<u32>()?.clamp(1, 8),
            ("[General]", "limit") => next.size = v.parse::<u32>()?.clamp(1, 100),
            _ => continue,
        }
        fields += 1;
    }
    let mut fav: std::collections::HashSet<_> = next.favorites.iter().cloned().collect();
    let mut add = |q: &str| {
        let q = q.trim();
        if !q.is_empty() && fav.insert(q.into()) {
            next.favorites.push(q.into())
        }
    };
    let json = read("favorites.json")?;
    if !json.is_empty() {
        let data: serde_json::Value = serde_json::from_str(&json)?;
        for entry in data["favorites"]
            .as_array()
            .context("Invalid favorites list")?
        {
            if let Some(q) = entry["tag"].as_str() {
                add(q)
            }
        }
    }
    for q in read("viewitlater.txt")?.lines() {
        add(q)
    }
    for line in read("blacklist.txt")?
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        if line.split_whitespace().count() != 1
            || line.contains(['*', '|', '~', ':'])
            || line.starts_with(['-', '#'])
        {
            skipped += 1;
            continue;
        }
        if !next.block.split_whitespace().any(|t| t == line) {
            if !next.block.is_empty() {
                next.block.push(' ')
            }
            next.block.push_str(line);
            fields += 1
        }
    }
    let count = next.favorites.len() - s.favorites.len();
    Ok((
        next,
        format!(
            "{fields} settings or tags imported, {count} searches added, {skipped} unsupported entries skipped"
        ),
    ))
}
