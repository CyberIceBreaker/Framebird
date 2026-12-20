use anyhow::{Context, Result, bail, ensure};
use reqwest::{Url, blocking::Client};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, io::Read, time::Duration};

pub const SOURCES: [(&str, &str, &str); 6] = [
    ("Safebooru", "https://safebooru.org", "dapi"),
    ("Danbooru", "https://danbooru.donmai.us", "dan"),
    ("Gelbooru", "https://gelbooru.com", "dapi"),
    ("Konachan", "https://konachan.net", "moe"),
    ("Yande.re", "https://yande.re", "moe"),
    ("e926", "https://e926.net", "e"),
];
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Board {
    pub name: String,
    pub base: String,
    pub kind: String,
    pub enabled: bool,
}
impl Board {
    pub fn custom(base: &str, kind: &str) -> Result<Self> {
        let u = Url::parse(base.trim()).context("Enter a full HTTPS address")?;
        ensure!(
            u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none()
                && u.path() == "/",
            "Use an HTTPS origin without a path, login or query"
        );
        ensure!(
            matches!(kind, "dan" | "moe" | "dapi" | "e")
                || crate::adapters::model_names().any(|k| k == kind),
            "Unsupported API"
        );
        Ok(Self {
            name: u.host_str().context("Missing hostname")?.to_owned(),
            base: u.origin().ascii_serialization(),
            kind: kind.into(),
            enabled: true,
        })
    }
    pub fn credential_id(&self) -> String {
        if let Some(i) = SOURCES.iter().position(|(_, base, _)| *base == self.base) {
            i.to_string()
        } else {
            format!("CUSTOM_{:x}", md5::compute(self.base.as_bytes()))
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Post {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<[u8; 3]>,
    #[serde(default)]
    pub sampled: bool,
    pub duplicate_sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<(String, String)>,
    pub identity: Value,
    pub gallery: bool,
    pub resolver: String,
    pub site: String,
    pub query: String,
    pub source: String,
    pub author: String,
    pub general: String,
    pub position: usize,
    pub id: String,
    pub url: String,
    pub thumb: String,
    pub sample: String,
    pub date: String,
    pub quality: String,
    pub match_info: String,
    pub gallery_position: usize,
    pub gallery_count: usize,
    pub link: String,
    pub tags: String,
    pub md5: String,
    pub ext: String,
    pub artist: String,
    pub character: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub meta_tags: String,
    pub copyright: String,
    pub rating: String,
    pub width: String,
    pub height: String,
    pub score: String,
}
impl Post {
    pub fn downloadable(&self) -> bool {
        !self.gallery && (!self.url.is_empty() || !self.resolver.is_empty())
    }
    fn resolution_rank(&self) -> (bool, u64) {
        let w = self.width.parse::<u64>().unwrap_or(0);
        let h = self.height.parse::<u64>().unwrap_or(0);
        (self.downloadable(), w.saturating_mul(h))
    }
    pub fn key(&self) -> String {
        if self.md5.len() == 32 && self.md5.bytes().all(|v| v.is_ascii_hexdigit()) {
            self.md5.to_ascii_lowercase()
        } else {
            format!("{}:{}", self.site, self.id)
        }
    }
}
pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!(
            "Framebird/",
            env!("CARGO_PKG_VERSION"),
            " (desktop image browser)"
        ))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .pool_max_idle_per_host(3)
        .build()?)
}
pub fn limited(r: impl Read, max: u64) -> Result<Vec<u8>> {
    let mut b = vec![];
    r.take(max + 1).read_to_end(&mut b)?;
    ensure!(b.len() as u64 <= max, "Response too large");
    Ok(b)
}
fn field(v: &Value, k: &str) -> String {
    match v.pointer(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}
fn first(v: &Value, keys: &str) -> String {
    keys.split_whitespace()
        .map(|k| field(v, k))
        .find(|x| !x.is_empty())
        .unwrap_or_default()
}
pub fn is_reduced(u: &Url) -> bool {
    let path = u.path().to_ascii_lowercase();
    ["/thumb", "/preview", "/sample", "/small/"]
        .iter()
        .any(|prefix| path.contains(prefix))
}
pub fn parse(name: &str, base: &str, kind: &str, v: Value) -> Result<Vec<Post>> {
    let root = Url::parse(base)?;
    let list = v
        .as_array()
        .or_else(|| v["post"].as_array())
        .or_else(|| v["posts"].as_array());
    if list.is_none() && (v["@attributes"]["count"] == 0 || v["@attributes"]["count"] == "0") {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let rows = list.context("Expected a JSON post list. Check source access or login.")?;
    for x in rows {
        let id = field(x, "/id");
        let resolve = |s: String| {
            if s.is_empty() {
                None
            } else {
                root.join(&s).ok().filter(|u| {
                    u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
                })
            }
        };
        let url = resolve(first(x, "/file_url /file/url"));
        let page_url = resolve(field(x, "/page_url"));
        let gallery = x["has_gallery"] == true;
        if id.is_empty() {
            continue;
        }
        let mut thumb = first(x, "/preview_file_url /preview_url /preview/url /sample_url");
        if thumb.is_empty() && kind == "dapi" {
            let image = field(x, "/image");
            if let Some((stem, _)) = image.rsplit_once('.') {
                thumb = format!(
                    "/thumbnails/{}/thumbnail_{stem}.jpg",
                    field(x, "/directory")
                )
            }
        }
        let mut ext = url
            .as_ref()
            .and_then(|u| {
                u.path()
                    .rsplit('/')
                    .next()?
                    .rsplit_once('.')
                    .map(|(_, ext)| ext.to_lowercase())
            })
            .unwrap_or_else(|| first(x, "/file_ext /file/ext /ext").to_lowercase());
        if ext.contains(':') || ext.is_empty() {
            ext = first(x, "/file_ext /file/ext /ext").to_lowercase()
        }
        let gel = kind == "Gelbooru (0.2)"
            || (kind == "dapi"
                && matches!(root.host_str(), Some("gelbooru.com" | "safebooru.org")));
        let valid = url.as_ref().is_some_and(|u| !gel || !is_reduced(u))
            && matches!(
                ext.as_str(),
                "jpg" | "jpeg" | "webp" | "png" | "gif" | "avif" | "webm" | "mp4" | "bmp" | "jxl"
            );
        if !valid {
            if page_url.is_none() && !gallery && !gel {
                continue;
            }
            ext.clear()
        }
        let path = match kind {
            "Shimmie" => format!("/post/view/{id}"),
            "E-Shuushuu" => format!("/image/{id}/"),
            "Szurubooru" => format!("/post/{id}"),
            "dapi" | "Gelbooru (0.2)" | "Gelbooru (0.1)" | "Rule34.us Gelbooru" => {
                format!("/index.php?page=post&s=view&id={id}")
            }
            "moe" => format!("/post/show/{id}"),
            _ => format!("/posts/{id}"),
        };
        let mut tags = first(x, "/tag_string /tags");
        if let Some(groups) = x["tags"].as_object() {
            tags = groups
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        }
        out.push(Post {
            sampled: false,
            palette: vec![],
            duplicate_sources: Vec::new(),
            mirrors: vec![],
            sample: resolve(first(x, "/sample_url /sample/url /large_file_url"))
                .map(|u| u.to_string())
                .unwrap_or_default(),
            date: first(x, "/created_at /date /change"),
            match_info: String::new(),
            quality: match kind {
                "Booru.io" => "Largest rendition",
                "ArtStation" => "Published asset",
                _ if !valid => "Source details",
                _ => "Source file",
            }
            .into(),
            gallery_position: 0,
            gallery_count: x["gallery_count"].as_u64().unwrap_or_default() as usize,
            identity: x["identity"].clone(),
            gallery,
            resolver: if !valid && gel && !gallery {
                "Gelbooru (0.2)".into()
            } else if !valid
                && !gallery
                && matches!(kind, "DeviantArt" | "Shimmie" | "Nijie" | "E-Hentai")
            {
                kind.into()
            } else {
                String::new()
            },
            site: name.into(),
            query: String::new(),
            source: first(x, "/source /sources"),
            author: first(x, "/author /uploader_name /owner"),
            general: first(x, "/tag_string_general /tags/general /tags"),
            position: out.len() + 1,
            id,
            url: if valid {
                url.map(|u| u.to_string()).unwrap_or_default()
            } else {
                String::new()
            },
            thumb: resolve(thumb).map(|u| u.to_string()).unwrap_or_default(),
            link: if base == "https://api.rule34.xxx" {
                format!(
                    "https://rule34.xxx/index.php?page=post&s=view&id={}",
                    field(x, "/id")
                )
            } else {
                page_url.unwrap_or(root.join(&path)?).to_string()
            },
            tags,
            md5: {
                let key = first(x, "/md5 /hash /file/md5");
                if key.len() == 32 && key.bytes().all(|v| v.is_ascii_hexdigit()) {
                    key.to_ascii_lowercase()
                } else {
                    key
                }
            },
            ext,
            artist: first(x, "/tag_string_artist /tags/artist"),
            character: first(x, "/tag_string_character /tags/character"),
            meta_tags: first(x, "/tag_string_meta /tags/meta"),
            copyright: first(x, "/tag_string_copyright /tags/copyright"),
            rating: match field(x, "/rating") {
                r if r == "s" && root.host_str().is_some_and(|h| h.ends_with(".donmai.us")) => {
                    "sensitive".into()
                }
                r => r,
            },
            width: first(x, "/image_width /width /file/width"),
            height: first(x, "/image_height /height /file/height"),
            score: first(x, "/score /score/total"),
        });
    }
    ensure!(
        rows.is_empty() || !out.is_empty(),
        "No usable file URLs. Check access rights or source format."
    );
    Ok(out)
}
#[derive(Default, Debug)]
pub struct Continuation {
    pub cursor: Option<String>,
    pub more: Option<bool>,
}
pub fn search(c: &Client, board: &Board, q: &str, page: u32, limit: u32) -> Result<Vec<Post>> {
    search_page(c, board, q, page, limit, &mut Continuation::default())
}
pub fn search_page(
    c: &Client,
    board: &Board,
    q: &str,
    page: u32,
    limit: u32,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    crate::catalog::lookup_page(c, board, q, page, limit, None, next)
}
pub(crate) fn booru(
    c: &Client,
    board: &Board,
    q: &str,
    page: u32,
    limit: u32,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    let auth = board.credentials()?;
    let (name, base, kind) = (&board.name, &board.base, board.kind.as_str());
    if base == "https://gelbooru.com"
        && kind == "dapi"
        && auth.token.is_empty()
        && auth.user.is_empty()
        && auth.key.is_empty()
    {
        return crate::gelbooru::public(c, board, q, page, limit, next);
    }
    let path = match kind {
        "dapi" => "/index.php?page=dapi&s=post&q=index&json=1",
        "moe" => "/post.json",
        _ => "/posts.json",
    };
    let mut u = Url::parse(&format!("{base}{path}"))?;
    u.query_pairs_mut()
        .append_pair("tags", q)
        .append_pair("limit", &limit.to_string())
        .append_pair(
            if kind == "dapi" { "pid" } else { "page" },
            &if kind == "dapi" { page - 1 } else { page }.to_string(),
        );
    let mut req = c.get(u).timeout(Duration::from_secs(25));
    if !auth.token.is_empty() {
        req = req.bearer_auth(auth.token)
    } else if !auth.user.is_empty() && !auth.key.is_empty() {
        let (user, key) = (auth.user, auth.key);
        req = if kind == "dapi" {
            req.query(&[("user_id", user), ("api_key", key)])
        } else {
            req.basic_auth(user, Some(key))
        }
    }
    let r = page_request(req)?;
    if matches!(r.status().as_u16(), 401 | 403) {
        bail!(
            "HTTP {}. Check Sources for account settings or site restrictions.",
            r.status().as_u16()
        )
    }
    let r = r.error_for_status().map_err(|e| e.without_url())?;
    let data = limited(r, 12 << 20)?;
    if kind == "dapi" && data.iter().all(u8::is_ascii_whitespace) {
        return Ok(vec![]);
    }
    let v: Value = serde_json::from_slice(&data).context("Source returned invalid JSON")?;
    if kind == "dapi"
        && let Ok(count) = field(&v, "/@attributes/count").parse::<u64>()
    {
        next.more = Some(u64::from(page) * u64::from(limit) < count);
    }
    let mut posts = parse(name, base, kind, v)?;
    for p in &mut posts {
        p.query = q.to_owned();
    }
    Ok(posts)
}
pub fn merge(posts: &mut Vec<Post>, batch: Vec<Post>, blocked: &str, required: &str) {
    let mut seen: HashMap<_, _> = posts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.key(), i))
        .collect();
    for mut p in batch {
        let has = |s: &str| p.tags.split_whitespace().any(|t| t.eq_ignore_ascii_case(s));
        if blocked.split_whitespace().any(has) || !required.split_whitespace().all(has) {
            continue;
        }
        let key = p.key();
        if let Some(&i) = seen.get(&key) {
            let current = &mut posts[i];
            if current.duplicate_sources.is_empty() && !current.site.is_empty() {
                current.duplicate_sources.push(current.site.clone());
            }
            let mut mirrors = std::mem::take(&mut current.mirrors);
            for row in [&*current, &p] {
                if !row.link.is_empty()
                    && !mirrors.iter().any(|(site, _)| site == &row.site)
                    && Url::parse(&row.link).is_ok_and(|u| {
                        u.scheme() == "https" && u.username().is_empty() && u.password().is_none()
                    })
                {
                    mirrors.push((row.site.clone(), row.link.clone()));
                }
            }
            let mut sources = std::mem::take(&mut current.duplicate_sources);
            if !p.site.is_empty() && !sources.contains(&p.site) {
                sources.push(p.site.clone());
            }
            for site in p.duplicate_sources.drain(..) {
                if !sources.contains(&site) {
                    sources.push(site);
                }
            }
            if p.resolution_rank() > current.resolution_rank() {
                p.position = current.position;
                *current = p;
            }
            current.duplicate_sources = sources;
            current.mirrors = mirrors;
        } else {
            seen.insert(key, posts.len());
            posts.push(p);
        }
    }
}

// Only idempotent page GETs use this path. Do not retry authentication failures.
pub fn page_request(req: reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
    for attempt in 0..=2 {
        let response = match req.try_clone().context("Request is not replayable")?.send() {
            Ok(response) => response,
            Err(err) if attempt == 0 && (err.is_connect() || err.is_timeout()) => {
                std::thread::sleep(Duration::from_millis(400));
                continue;
            }
            Err(err) => return Err(err.without_url().into()),
        };
        if !matches!(response.status().as_u16(), 429 | 502 | 503 | 504) || attempt == 2 {
            return Ok(response);
        }
        let wait = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| {
                v.parse::<u64>().ok().map(Duration::from_secs).or_else(|| {
                    httpdate::parse_http_date(v).ok().map(|d| {
                        d.duration_since(std::time::SystemTime::now())
                            .unwrap_or_default()
                    })
                })
            })
            .unwrap_or(Duration::from_secs(1 << attempt));
        if wait > Duration::from_secs(10) {
            return Ok(response);
        }
        drop(response);
        std::thread::sleep(wait.max(Duration::from_millis(250)));
    }
    unreachable!()
}

#[cfg(test)]
mod duplicate_tests {
    use super::*;
    fn post(site: &str, width: &str, height: &str) -> Post {
        Post {
            site: site.into(),
            id: "1".into(),
            md5: "ABCDEF0123456789ABCDEF0123456789".into(),
            url: "https://example.org/file.jpg".into(),
            width: width.into(),
            height: height.into(),
            ..Post::default()
        }
    }
    #[test]
    fn groups_exact_hashes_and_keeps_largest() {
        let mut posts = vec![];
        let mut larger = post("B", "200", "200");
        larger.md5.make_ascii_lowercase();
        merge(&mut posts, vec![post("A", "100", "100")], "", "");
        merge(&mut posts, vec![larger, post("B", "200", "200")], "", "");
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].site, "B");
        assert_eq!(posts[0].duplicate_sources, vec!["A", "B"]);
    }
    #[test]
    fn invalid_hashes_do_not_group_across_boards() {
        let mut a = post("A", "1", "1");
        let mut b = post("B", "1", "1");
        a.md5 = "unknown".into();
        b.md5 = "unknown".into();
        let mut posts = vec![];
        merge(&mut posts, vec![a, b], "", "");
        assert_eq!(posts.len(), 2);
    }
}
