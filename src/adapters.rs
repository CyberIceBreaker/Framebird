use crate::{models::MODELS, source::*};
use anyhow::{Context as _, Result, bail, ensure};
use reqwest::{Url, blocking::Client};
use rquickjs::{CatchResultExt, Context, Function, Runtime};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
pub fn model_names() -> impl Iterator<Item = &'static str> {
    MODELS.iter().map(|m| m.0)
}
pub use crate::catalog::{builtins, is_builtin, lookup};
fn xml(text: String) -> String {
    fn convert(n: roxmltree::Node, depth: u8) -> Option<Value> {
        if depth > 48 {
            return None;
        }
        let mut obj = json!({});
        for a in n.attributes() {
            obj["@attributes"][a.name()] = json!(a.value())
        }
        let mut text = String::new();
        for child in n.children() {
            if child.is_text() {
                text.push_str(child.text().unwrap_or_default())
            }
            if !child.is_element() {
                continue;
            }
            let tag = child.tag_name();
            let key = match tag.namespace().and_then(|ns| child.lookup_prefix(ns)) {
                Some(p) => format!("{p}:{}", tag.name()),
                None => tag.name().to_string(),
            };
            let value = convert(child, depth + 1)?;
            let slot = &mut obj[&key];
            match slot {
                Value::Null => *slot = value,
                Value::Array(a) => a.push(value),
                _ => *slot = Value::Array(vec![slot.take(), value]),
            }
        }
        if !text.trim().is_empty() {
            obj["#text"] = json!(text.trim())
        }
        Some(obj)
    }
    if text.len() > 4 << 20 {
        return "null".into();
    }
    let options = roxmltree::ParsingOptions {
        nodes_limit: 120000,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(&text, options)
        .ok()
        .and_then(|d| convert(d.root(), 0))
        .unwrap_or_default()
        .to_string()
}
fn wrap_fragment(text: &str) -> String {
    if text.starts_with("<tr") {
        format!("<table><tbody>{text}</tbody></table>")
    } else if text.starts_with("<td") || text.starts_with("<th") {
        format!("<table><tbody><tr>{text}</tr></tbody></table>")
    } else {
        text.into()
    }
}
fn select(text: String, query: String) -> String {
    let Ok(selector) = scraper::Selector::parse(&query) else {
        return "[]".into();
    };
    if text.len() > 4 << 20 {
        return "[]".into();
    }
    let html = scraper::Html::parse_fragment(&wrap_fragment(&text));
    let mut size = 0;
    let mut rows = vec![];
    for node in html.select(&selector).take(1000) {
        let el = node.html();
        size += el.len();
        if size > 6 << 20 {
            break;
        }
        rows.push(el)
    }
    json!(rows).to_string()
}
fn read_node(text: String, op: String, key: String) -> String {
    let html = scraper::Html::parse_fragment(&wrap_fragment(&text));
    let Some(mut node) = html.root_element().child_elements().next() else {
        return String::new();
    };
    if text.starts_with("<tr") || text.starts_with("<td") || text.starts_with("<th") {
        let tag = if text.starts_with("<tr") {
            "tr"
        } else if text.starts_with("<td") {
            "td"
        } else {
            "th"
        };
        if let Some(row) = node.descendent_elements().find(|e| e.value().name() == tag) {
            node = row;
        }
    }
    match op.as_str() {
        "html" => node.inner_html(),
        "attr" => node.attr(&key).unwrap_or_default().into(),
        _ => node.text().collect(),
    }
}
fn decode(text: String) -> String {
    html_escape::decode_html_entities(&text).into_owned()
}
struct Run<'a> {
    kind: &'a str,
    query: Value,
    opts: Value,
    action: &'a str,
}
impl Run<'_> {
    fn eval(&self, mode: &str, raw: Option<&str>) -> Result<Value> {
        let js = MODELS
            .iter()
            .find(|m| m.0 == self.kind)
            .context("Unknown source format")?
            .1;
        let rt = Runtime::new()?;
        rt.set_memory_limit(48 * 1024 * 1024);
        rt.set_max_stack_size(512 * 1024);
        let start = Instant::now();
        rt.set_interrupt_handler(Some(Box::new(move || {
            start.elapsed() > Duration::from_secs(3)
        })));
        let ctx = Context::full(&rt)?;
        ctx.with(|cx| -> Result<Value> {
            let g = cx.globals();
            g.set("htmlDecode", Function::new(cx.clone(), decode)?)?;
            g.set("xml", Function::new(cx.clone(), xml)?)?;
            g.set("select", Function::new(cx.clone(), select)?)?;
            g.set("readNode", Function::new(cx.clone(), read_node)?)?;
            g.set("queryJson", self.query.to_string())?;
            g.set("optsJson", self.opts.to_string())?;
            g.set("mode", mode)?;
            g.set("action", self.action)?;
            g.set("raw", raw)?;
            let call = if mode.is_empty() {
                "JSON.stringify(Object.keys(source.apis).filter(k=>source.apis[k][action]))"
            } else {
                "runAdapter()"
            };
            let code = format!(
                "{}\n{}\n{}\n{}",
                include_str!("host.js"),
                include_str!("models/helper.js"),
                js,
                call
            );
            let result = cx.eval::<String, _>(code).catch(&cx).map_err(|e| {
                anyhow::anyhow!(
                    "Adapter error: {}",
                    e.to_string()
                        .lines()
                        .next()
                        .unwrap_or("parse failed")
                        .chars()
                        .take(130)
                        .collect::<String>()
                )
            })?;
            let v: Value = serde_json::from_str(&result)?;
            if let Some(err) = v["error"].as_str() {
                bail!("{}", err)
            }
            Ok(v)
        })
    }
}
// The current site exposes JSON and accepts numeric tag IDs only.
fn shuushuu(c: &Client, b: &Board, q: &str, page: u32, limit: u32) -> Result<Vec<Post>> {
    fn get(req: reqwest::blocking::RequestBuilder) -> Result<Value> {
        let response = page_request(req.timeout(Duration::from_secs(12)))?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        Ok(serde_json::from_slice(&limited(response, 8 << 20)?)?)
    }
    let mut ids = Vec::new();
    for tag in q.split_whitespace().filter(|v| *v != "*") {
        ensure!(
            ids.len() < 8,
            "E-Shuushuu supports up to eight tags per search"
        );
        if let Ok(id) = tag.parse::<u64>() {
            ids.push(id.to_string());
            continue;
        }
        let name = tag.replace('_', " ");
        let data = get(c
            .get("https://e-shuushuu.net/api/v1/tags")
            .query(&[("search", name.as_str()), ("per_page", "25")]))?;
        let Some(id) = data["tags"]
            .as_array()
            .context("Missing E-Shuushuu tags")?
            .iter()
            .filter(|t| {
                t["title"]
                    .as_str()
                    .is_some_and(|title| title.eq_ignore_ascii_case(&name))
            })
            .max_by_key(|t| t["usage_count"].as_u64().unwrap_or_default())
            .and_then(|t| t["tag_id"].as_u64())
        else {
            return Ok(vec![]);
        };
        ids.push(id.to_string());
    }
    let mut req = c
        .get("https://e-shuushuu.net/api/v1/images")
        .query(&[("page", page), ("per_page", limit)]);
    if !ids.is_empty() {
        req = req.query(&[("tags", ids.join(",")), ("tags_mode", "all".into())]);
    }
    let data = get(req)?;
    let rows=data["images"].as_array().context("Missing E-Shuushuu images")?.iter().take(limit as usize).map(|v|{
        let tags=v["tags"].as_array().into_iter().flatten().filter_map(|t|t["title"].as_str()).map(|s|s.replace(' ',"_")).collect::<Vec<_>>().join(" ");
        json!({"id":v["image_id"],"page_url":format!("/images/{}",v["image_id"]),"file_url":v["url"],"preview_url":v["thumbnail_url"],"sample_url":v["medium_url"],"tags":tags,"md5":v["md5_hash"],"width":v["width"],"height":v["height"],"created_at":v["date_added"],"source":v["source_url"]})
    }).collect::<Vec<_>>();
    let mut posts = parse(&b.name, &b.base, &b.kind, Value::Array(rows))?;
    for p in &mut posts {
        p.query = q.into();
    }
    Ok(posts)
}
#[test]
#[ignore = "Live public E-Shuushuu API and CDN"]
fn shuushuu_live() -> Result<()> {
    let c = client()?;
    let b = builtins()
        .into_iter()
        .find(|b| b.kind == "E-Shuushuu")
        .unwrap();
    for q in ["", "sky"] {
        let posts = shuushuu(&c, &b, q, 1, 2)?;
        let p = posts.first().context("No matches")?;
        ensure!(p.downloadable() && p.url.contains("/fullsize/") && p.link.contains("/images/"));
        let thumb = limited(c.get(&p.thumb).send()?.error_for_status()?, 4 << 20)?;
        ensure!(image::guess_format(&thumb).is_ok());
        let response = c.head(&p.url).send()?.error_for_status()?;
        ensure!(
            response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.starts_with("image/"))
        );
    }
    Ok(())
}
// The API returns an opaque cursor. Never treat it as a URL or attach board credentials.
fn sankaku(c: &Client, b: &Board, api: &str, q: &str, page: u32, limit: u32) -> Result<Vec<Post>> {
    use std::{collections::VecDeque, sync::Mutex};
    type Cursor = (String, u32, Option<String>);
    static CURSORS: Mutex<VecDeque<Cursor>> = Mutex::new(VecDeque::new());
    let mut url = Url::parse(api)?;
    url.query_pairs_mut()
        .append_pair("lang", "en")
        .append_pair("tags", q)
        .append_pair("limit", &limit.min(100).to_string());
    let key = url.to_string();
    if page > 1 {
        let cursor = CURSORS
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(k, n, _)| *k == key && *n == page)
            .map(|v| v.2.clone())
            .context("Load the preceding Sankaku page first")?;
        let Some(next) = cursor else {
            return Ok(vec![]);
        };
        url.query_pairs_mut().append_pair("next", &next);
    }
    let response = page_request(c.get(url).timeout(Duration::from_secs(18)))?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    let mut obj: Value = serde_json::from_slice(&limited(response, 8 << 20)?)?;
    let next = obj["meta"]["next"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096)
        .map(str::to_owned);
    let rows = obj["data"]
        .as_array_mut()
        .context("Missing Sankaku post list")?;
    for row in rows.iter_mut() {
        row["score"] = row["total_score"].take();
        row["author"] = row["author"]["name"].clone();
        if let Some(tags) = row["tags"].as_array() {
            row["tags"] = json!(
                tags.iter()
                    .filter_map(|t| t["name"].as_str())
                    .collect::<Vec<_>>()
            );
        }
        if let Some(id) = row["id"].as_str() {
            row["page_url"] = json!(format!("/posts/{id}"));
        }
    }
    let mut posts = parse(&b.name, &b.base, &b.kind, obj["data"].take())?;
    for p in &mut posts {
        p.query = q.into();
    }
    let mut cache = CURSORS.lock().unwrap();
    cache.retain(|(k, n, _)| *k != key || *n <= page);
    if cache.len() >= 128 {
        cache.pop_front();
    }
    cache.push_back((key, page.saturating_add(1), next));
    Ok(posts)
}

pub(crate) fn lookup_page(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    limit: u32,
    gallery: Option<&Post>,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    if b.base == "https://e-shuushuu.net" && b.kind == "E-Shuushuu" && gallery.is_none() {
        return shuushuu(c, b, q, page, limit);
    }
    if b.kind == "Sankaku" && gallery.is_none() {
        let api = match b.base.as_str() {
            "https://chan.sankakucomplex.com" => "https://sankakuapi.com/v2/posts/keyset",
            "https://idol.sankakucomplex.com" => "https://i.sankakuapi.com/v2/posts/keyset",
            _ => bail!("Unsupported Sankaku host"),
        };
        return sankaku(c, b, api, q, page, limit);
    }
    let auth = b.credentials()?;
    if matches!(b.kind.as_str(), "Twitter" | "Tumblr") {
        return social(c, b, q, page, limit, &auth);
    }
    let token = (!auth.token.is_empty()).then_some(auth.token);
    let key = (!auth.key.is_empty()).then_some(auth.key);
    let user = (!auth.user.is_empty()).then_some(auth.user);
    // Timeline pagination uses opaque status IDs rather than page numbers.
    type TimelineCursor = (String, u32, String);
    static CURSORS: std::sync::Mutex<std::collections::VecDeque<TimelineCursor>> =
        std::sync::Mutex::new(std::collections::VecDeque::new());
    let timeline = b.kind == "Mastodon" && gallery.is_none();
    let key_id = if timeline {
        format!("{}:{}:{}:{q}", b.base, limit, token.is_some())
    } else {
        String::new()
    };
    let mut query = json!({"search":q,"page":page});
    if timeline && page > 1 {
        let cursors = CURSORS.lock().unwrap();
        let id = cursors
            .iter()
            .rev()
            .find(|(k, n, _)| *k == key_id && *n == page)
            .context("Load the previous Mastodon page first")?;
        query["max_id"] = json!(id.2);
    }
    if let Some(p) = gallery {
        query = json!({"id":p.id,"md5":p.md5,"page":page,"identity":p.identity});
        if let Some(o) = p.identity.as_object() {
            for (k, v) in o {
                query[k] = v.clone()
            }
        }
    }
    let run = Run {
        kind: &b.kind,
        query,
        opts: json!({"baseUrl":b.base,"limit":limit,"page":page,"loggedIn":token.is_some()||key.is_some()}),
        action: if gallery.is_some() {
            "gallery"
        } else {
            "search"
        },
    };
    let modes = run.eval("", None)?;
    let modes = modes.as_array().context("Invalid model")?;
    ensure!(
        !modes.is_empty(),
        "This board has no compatible gallery endpoint"
    );
    let base = Url::parse(&b.base)?;
    let mut failures = vec![];
    for mode in modes.iter().filter_map(Value::as_str) {
        let request = match run.eval(mode, None) {
            Ok(v) => v,
            Err(e) => {
                failures.push(e.to_string());
                continue;
            }
        };
        let path = request["url"].as_str().context("Invalid request URL")?;
        let url = if b.base.ends_with("/art") && path.starts_with('/') {
            Url::parse(&format!("{}{path}", b.base))?
        } else {
            base.join(path)?
        };
        ensure!(
            url.scheme() == "https" && url.username().is_empty() && url.password().is_none(),
            "Unsupported source URL"
        );
        let mut url = url;
        if gallery.is_none() && matches!(b.kind.as_str(), "Reddit" | "E-Hentai") && page > 1 {
            let cursor = next
                .cursor
                .as_deref()
                .context("Load the preceding page first")?;
            ensure!(valid_cursor(&b.kind, cursor), "Invalid continuation");
            url.query_pairs_mut()
                .append_pair(if b.kind == "Reddit" { "after" } else { "next" }, cursor);
        }
        if b.base == "https://www.reddit.com" && token.is_some() && url.origin() == base.origin() {
            url.set_host(Some("oauth.reddit.com"))?;
        }
        let same = url.origin() == base.origin()
            || (b.base == "https://www.pixiv.net"
                && url.origin().ascii_serialization() == "https://app-api.pixiv.net")
            || (b.base == "https://www.reddit.com"
                && url.origin().ascii_serialization() == "https://oauth.reddit.com");
        let mut req = c.get(url).timeout(Duration::from_secs(18));
        if same {
            if let Some(t) = &token {
                req = req.bearer_auth(t)
            } else if b.kind == "WallHaven"
                && let Some(k) = &key
            {
                req = req.header("X-API-Key", k)
            } else if let (Some(u), Some(k)) = (&user, &key) {
                req = match b.kind.as_str() {
                    "Gelbooru (0.2)" => req.query(&[("user_id", u), ("api_key", k)]),
                    "Szurubooru" => {
                        use base64::Engine;
                        req.header(
                            "Authorization",
                            format!(
                                "Token {}",
                                base64::engine::general_purpose::STANDARD
                                    .encode(format!("{u}:{k}"))
                            ),
                        )
                    }
                    _ => req.basic_auth(u, Some(k)),
                }
            }
        }
        if let Some(v) = request["headers"]["X-Requested-With"].as_str() {
            req = req.header("X-Requested-With", v)
        }
        let response = page_request(req)?;
        let status = response.status().as_u16();
        match status {
            401 | 403 => bail!("HTTP {status} · Access denied. Check account or API permissions."),
            422 if b.kind == "Mastodon" => {
                bail!("HTTP 422. This instance may require an access token.")
            }
            429 => bail!("HTTP 429 · Rate limited. Try later."),
            200..=299 => {}
            _ => {
                failures.push(format!("{mode} HTTP {status}"));
                continue;
            }
        }
        let bytes = limited(response, 8 << 20)?;
        let text = String::from_utf8_lossy(&bytes);
        let parsed = match run.eval(mode, Some(&text)) {
            Ok(v) => v,
            Err(e) => {
                failures.push(format!("{mode} {e}"));
                continue;
            }
        };
        if gallery.is_none() {
            if b.kind == "Reddit" || b.kind == "E-Hentai" {
                let token = listing_cursor(&b.kind, &text);
                next.more = Some(token.is_some() && token != next.cursor);
                next.cursor = token;
            } else if let Some(count) = parsed["pages"].as_u64().filter(|n| *n > 0) {
                next.more = Some(u64::from(page) < count);
            }
        }
        let mut rows = parsed["images"].clone();
        if let Some(items) = rows.as_array_mut() {
            for row in items {
                let id = row["id"].as_str().unwrap_or_default();
                let md5 = row["md5"].as_str().unwrap_or_default();
                let link = match b.kind.as_str() {
                    "Nijie" => format!("/view.php?id={id}"),
                    "WallHaven" => format!("/w/{id}"),
                    "ArtStation" => format!("/artwork/{md5}"),
                    "Philomena" => format!("/images/{id}"),
                    "Pixiv" => format!("/artworks/{id}"),
                    "Zerochan" => format!("/{id}"),
                    "Reddit" => format!("/comments/{md5}"),
                    "NHentai" => format!("/g/{id}/"),
                    "E621" => format!("/posts/{id}"),
                    _ => String::new(),
                };
                if !link.is_empty() && (row["page_url"].is_null() || b.kind == "WallHaven") {
                    row["page_url"] = json!(link)
                }
                row["has_gallery"] = json!(
                    gallery.is_none() && (row["type"] == "gallery" || b.kind == "ArtStation")
                );
            }
        }
        match parse(&b.name, &b.base, &b.kind, rows) {
            Ok(results)
                if results.is_empty()
                    && mode != modes.last().and_then(Value::as_str).unwrap_or_default() =>
            {
                failures.push(format!("{mode} returned no results"));
                continue;
            }
            Ok(mut results) => {
                if timeline
                    && let Some(last) = results.last()
                    && !last.id.is_empty()
                    && last.id.len() <= 32
                    && last.id.bytes().all(|v| v.is_ascii_digit())
                {
                    let mut cache = CURSORS.lock().unwrap();
                    cache.retain(|(k, n, _)| *k != key_id || *n <= page);
                    if cache.len() >= 256 {
                        cache.pop_front();
                    }
                    cache.push_back((key_id.clone(), page.saturating_add(1), last.id.clone()));
                }
                let count = results.len();
                for p in &mut results {
                    if let Some(parent) = gallery {
                        p.gallery_position = p.position;
                        p.gallery_count = parent.gallery_count.max(count);
                        p.id = format!("{}-{}", parent.id, p.id);
                        if p.md5.len() != 32 {
                            p.md5.clear()
                        }
                    }
                    p.query = q.into()
                }
                return Ok(results);
            }
            Err(e) => failures.push(e.to_string()),
        }
    }
    bail!("{}", failures.join(" / "))
}
fn social(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    limit: u32,
    auth: &crate::accounts::Credentials,
) -> Result<Vec<Post>> {
    let tumblr = b.kind == "Tumblr";
    ensure!(
        !q.trim().is_empty(),
        "Enter a {} to search",
        if tumblr { "tag" } else { "query" }
    );
    ensure!(
        page == 1,
        "This endpoint currently supports the first page only"
    );
    let req = if tumblr {
        ensure!(
            !auth.key.is_empty(),
            "Tumblr requires an API key. Open Sources to configure it."
        );
        c.get("https://api.tumblr.com/v2/tagged").query(&[
            ("tag", q),
            ("api_key", auth.key.as_str()),
            ("limit", &limit.min(20).to_string()),
        ])
    } else {
        ensure!(
            !auth.token.is_empty(),
            "X recent search requires a bearer token and API access."
        );
        c.get("https://api.x.com/2/tweets/search/recent")
            .bearer_auth(&auth.token)
            .query(&[
                ("query", format!("({q}) has:images")),
                ("max_results", limit.clamp(10, 100).to_string()),
                ("expansions", "attachments.media_keys".into()),
                (
                    "media.fields",
                    "url,preview_image_url,type,width,height".into(),
                ),
            ])
    };
    let r = req
        .timeout(Duration::from_secs(18))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url())?;
    let v: Value = serde_json::from_slice(&limited(r, 8 << 20)?)?;
    let mut rows = vec![];
    if tumblr {
        for post in v["response"].as_array().context("Missing Tumblr results")? {
            for (i, photo) in post["photos"].as_array().into_iter().flatten().enumerate() {
                let orig = &photo["original_size"];
                let preview = photo["alt_sizes"]
                    .as_array()
                    .and_then(|a| {
                        a.iter()
                            .find(|x| x["width"].as_u64().is_some_and(|w| w <= 400))
                    })
                    .unwrap_or(orig);
                rows.push(json!({"id":format!("{}-{i}",post["id"]),"file_url":orig["url"],"preview_url":preview["url"],"page_url":post["post_url"],"tags":post["tags"],"author":post["blog_name"],"width":orig["width"],"height":orig["height"]}))
            }
        }
    } else {
        for post in v["data"].as_array().into_iter().flatten() {
            for key in post["attachments"]["media_keys"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(item) = v["includes"]["media"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|m| m["media_key"] == *key && m["type"] == "photo")
                {
                    let id = post["id"].as_str().unwrap_or_default();
                    rows.push(json!({"id":key,"page_url":format!("https://x.com/i/status/{id}"),"file_url":item["url"],"preview_url":item["url"],"width":item["width"],"height":item["height"]}));
                }
            }
        }
    }
    rows.truncate(limit as usize);
    let mut posts = parse(&b.name, &b.base, &b.kind, Value::Array(rows))?;
    for p in &mut posts {
        p.query = q.into()
    }
    Ok(posts)
}

fn original_from_html(text: &str, origin: &Url) -> Option<Url> {
    let doc = scraper::Html::parse_document(text);
    for selector in [
        "a[href]",
        "video#gelcomVideoPlayer source[src], video#image source[src], video#image[src]",
        "img#main_image[src], img#image[src], img#img[src]",
    ] {
        for node in doc.select(&scraper::Selector::parse(selector).ok()?) {
            if node.value().name() == "a" {
                let title = node.text().collect::<String>().trim().to_lowercase();
                if !matches!(
                    title.as_str(),
                    "original"
                        | "original file"
                        | "original image"
                        | "view original image"
                        | "download original"
                ) && node.attr("id") != Some("highres")
                {
                    continue;
                }
            }
            let Some(url) = node
                .attr("href")
                .or_else(|| node.attr("src"))
                .and_then(|v| origin.join(v).ok())
            else {
                continue;
            };
            if url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && !is_reduced(&url)
                && matches!(
                    url.path().rsplit('.').next()?.to_ascii_lowercase().as_str(),
                    "jpg"
                        | "jpeg"
                        | "png"
                        | "webp"
                        | "gif"
                        | "mp4"
                        | "webm"
                        | "avif"
                        | "jxl"
                        | "bmp"
                )
            {
                return Some(url);
            }
        }
    }
    None
}
pub fn resolve_detail(c: &Client, p: &Post) -> Result<Post> {
    ensure!(
        !p.resolver.is_empty() && !p.gallery,
        "Open the source page to view this result"
    );
    let origin = Url::parse(&p.link)?;
    ensure!(
        origin.scheme() == "https" && origin.username().is_empty() && origin.password().is_none(),
        "Invalid detail link"
    );
    let response = page_request(c.get(origin.clone()).timeout(Duration::from_secs(20)))?
        .error_for_status()
        .map_err(|e| e.without_url())?;
    let bytes = limited(response, 6 << 20)?;
    let text = String::from_utf8_lossy(&bytes);
    if matches!(
        p.resolver.as_str(),
        "Gelbooru (0.2)" | "Shimmie" | "E-Hentai"
    ) && let Some(url) = original_from_html(&text, &origin)
    {
        let mut out = p.clone();
        out.ext = url
            .path()
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        out.url = url.to_string();
        out.quality = "Source page file".into();
        out.resolver.clear();
        return Ok(out);
    }
    let run = Run {
        kind: &p.resolver,
        query: json!({"id":p.id,"md5":p.md5}),
        opts: json!({"baseUrl":origin.origin().ascii_serialization(),"loggedIn":false}),
        action: "details",
    };
    let mut error =
        "No original media link. Open the source page to check availability.".to_string();
    for mode in run
        .eval("", None)?
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let info = match run.eval(mode, Some(&text)) {
            Ok(v) => v,
            Err(e) => {
                error = e.to_string();
                continue;
            }
        };
        let Some(link) = info["imageUrl"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        let mut url = origin.join(&html_escape::decode_html_entities(link))?;
        if url.scheme() == "http" {
            let _ = url.set_scheme("https");
        }
        if is_reduced(&url) {
            continue;
        }
        let parsed = parse(
            &p.site,
            &p.link,
            "detail",
            json!([{"id":p.id,"file_url":url.as_str()}]),
        )?;
        if let Some(file) = parsed.first() {
            let mut out = p.clone();
            out.url = file.url.clone();
            out.ext = file.ext.clone();
            out.resolver.clear();
            if let Some(tags) = info["tags"].as_array() {
                let names = tags
                    .iter()
                    .filter_map(|tag| tag.as_str().or_else(|| tag["name"].as_str()))
                    .collect::<Vec<_>>()
                    .join(" ");
                if !names.is_empty() {
                    out.tags = names
                }
            }
            return Ok(out);
        }
    }
    bail!("{error}")
}
fn valid_cursor(kind: &str, s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && match kind {
            "Reddit" => s
                .strip_prefix("t3_")
                .is_some_and(|v| !v.is_empty() && v.bytes().all(|x| x.is_ascii_alphanumeric())),
            "E-Hentai" => {
                s.split('-').count() <= 2
                    && s.split('-')
                        .all(|v| !v.is_empty() && v.bytes().all(|x| x.is_ascii_digit()))
            }
            _ => false,
        }
}
fn listing_cursor(kind: &str, body: &str) -> Option<String> {
    let token = match kind {
        "Reddit" => serde_json::from_str::<Value>(body).ok()?["data"]["after"]
            .as_str()?
            .to_owned(),
        "E-Hentai" => {
            let doc = scraper::Html::parse_document(body);
            let href = doc
                .select(&scraper::Selector::parse("a#unext").ok()?)
                .next()?
                .attr("href")?;
            let url = Url::parse("https://e-hentai.org/").ok()?.join(href).ok()?;
            url.query_pairs().find(|(k, _)| k == "next")?.1.into_owned()
        }
        _ => return None,
    };
    valid_cursor(kind, &token).then_some(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validated_continuations() {
        assert_eq!(
            listing_cursor("Reddit", r#"{"data":{"after":"t3_ab1"}}"#).as_deref(),
            Some("t3_ab1")
        );
        assert!(listing_cursor("Reddit", r#"{"data":{"after":"https://example.org"}}"#).is_none());
        assert_eq!(
            listing_cursor(
                "E-Hentai",
                r#"<a href="/?next=120-5&amp;x=a" id="unext">next</a>"#
            )
            .as_deref(),
            Some("120-5")
        );
        let r = Run {
            kind: "E-Hentai",
            query: json!({"search":"sky","page":2}),
            opts: json!({"page":2,"limit":10,"baseUrl":"https://e-hentai.org"}),
            action: "search",
        };
        assert!(
            r.eval("html", None).unwrap()["url"]
                .as_str()
                .unwrap()
                .contains("f_search=sky")
        );
    }
    #[test]
    fn reordered_attributes_and_full_size_priority() {
        let base = Url::parse("https://example.org/post/1").unwrap();
        let html = r#"<img src="/sample/a.jpg" id="image"><a href="javascript:x.png">Original</a><a class="x" href="/full/a.png?a=3&amp;b=2"><b>Original image</b></a>"#;
        assert_eq!(
            original_from_html(html, &base).unwrap().as_str(),
            "https://example.org/full/a.png?a=3&b=2"
        );
        assert!(
            original_from_html(r#"<img src="/thumbnails/foo.jpg" id="image">"#, &base).is_none()
        );
    }
    #[test]
    fn every_model_loads() {
        for &(kind, _) in MODELS {
            let r = Run {
                kind,
                query: json!({"search":"sky","page":1}),
                opts: json!({"page":1,"limit":10,"baseUrl":"https://example.org","loggedIn":false}),
                action: "search",
            };
            let v = r.eval("", None).unwrap_or_else(|e| panic!("{kind} {e}"));
            assert!(!v.as_array().unwrap().is_empty(), "{kind}");
        }
    }
    #[test]
    fn xml_repeat() {
        let v: Value =
            serde_json::from_str(&xml("<r><p a='1'>two</p><p>3</p></r>".into())).unwrap();
        assert_eq!(v["r"]["p"][0]["@attributes"]["a"], "1");
    }

    #[test]
    fn html_table_cells() {
        let rows: Value = serde_json::from_str(&select(
            "<table><tr><td>ABC</td></tr></table>".into(),
            "tr".into(),
        ))
        .unwrap();
        let cells: Value =
            serde_json::from_str(&select(rows[0].as_str().unwrap().into(), "td".into())).unwrap();
        assert_eq!(
            read_node(
                cells[0].as_str().unwrap().into(),
                "text".into(),
                String::new()
            ),
            "ABC"
        );
    }
    #[test]
    fn artstation_minimum_and_gallery() {
        let mut r = Run {
            kind: "ArtStation",
            query: json!({"search":"","page":1}),
            opts: json!({"page":1,"limit":1}),
            action: "search",
        };
        assert!(
            r.eval("json", None).unwrap()["url"]
                .as_str()
                .unwrap()
                .ends_with("per_page=10")
        );
        r.action = "gallery";
        r.query = json!({"md5":"aBC"});
        assert_eq!(r.eval("json", None).unwrap()["url"], "/projects/aBC.json");
        let res=r.eval("json",Some(r#"{"assets":[{"id":5,"image_url":"https://cdn.example.org/large/image.png"}]}"#)).unwrap();
        assert_eq!(
            res["images"][0]["file_url"],
            "https://cdn.example.org/large/image.png"
        );
    }
    #[test]
    fn booru_multiple_sizes() {
        let r = Run {
            kind: "Booru.io",
            query: json!({"search":"","page":1}),
            opts: json!({"page":1,"limit":2}),
            action: "search",
        };
        let res=r.eval("json",Some(r#"{"data":[{"key":"abc","tags":{},"transforms":{"width=1800:image/jpeg":"large.jpg","width=300:image/jpeg":"small.jpg"}}]}"#)).unwrap();
        assert_eq!(res["images"][0]["file_url"], "/api/legacy/data/large.jpg");
        assert_eq!(
            res["images"][0]["preview_url"],
            "/api/legacy/data/small.jpg"
        );
    }

    #[test]
    fn detail_adapter_finds_original() {
        let r = Run {
            kind: "Shimmie",
            query: json!({"id":"1"}),
            opts: json!({}),
            action: "details",
        };
        let info = r
            .eval(
                "html",
                Some(r#"<img alt="test" id="main_image" src="https://example.org/file.jpg">"#),
            )
            .unwrap();
        assert_eq!(info["imageUrl"], "https://example.org/file.jpg");
    }

    #[test]
    fn mastodon_public_hashtag_and_partial_metadata() {
        let r = Run {
            kind: "Mastodon",
            query: json!({"search":"#landscape","page":1}),
            opts: json!({"limit":10,"loggedIn":false}),
            action: "search",
        };
        assert!(
            r.eval("json", None).unwrap()["url"]
                .as_str()
                .unwrap()
                .starts_with("/api/v1/timelines/tag/landscape?")
        );
        let raw = r#"[{"id":"1","account":{"username":"a"},"media_attachments":[{"type":"image","url":"https://example.org/a.jpg","meta":{}}]}]"#;
        assert_eq!(
            r.eval("json", Some(raw)).unwrap()["images"][0]["file_url"],
            "https://example.org/a.jpg"
        );
    }

    #[test]
    fn shuushuu_multiline_listing() {
        let r = Run {
            kind: "E-Shuushuu",
            query: json!({"search":"","page":1}),
            opts: json!({"limit":10}),
            action: "search",
        };
        let raw = "<div class=\"image_block\">\n<a href=\"/image/123/\">post</a>\n<a class=\"thumb_image\" href=\"https://example.org/a.jpg\"><img src=\"https://example.org/t.jpg\"></a>\n<dl><dt>Dimensions:</dt><dd>unknown</dd></dl></div>";
        assert_eq!(
            r.eval("html", Some(raw)).unwrap()["images"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn kemono_main_file_and_unique_attachments() {
        let mut r = Run {
            kind: "Kemono",
            query: json!({"search":"blue sky","page":2}),
            opts: json!({"limit":5}),
            action: "search",
        };
        assert_eq!(
            r.eval("json", None).unwrap()["url"],
            "/api/v1/posts?o=50&q=blue%20sky"
        );
        let row = json!({"service":"svc","user":"3","id":"2","file":{"path":"/a.png"},"attachments":[{"path":"/a.png"},{"path":"/b.jpg"},{"path":"/../x.jpg"}]});
        let res = r
            .eval("json", Some(&json!({"posts":[row]}).to_string()))
            .unwrap();
        assert_eq!(res["images"][0]["gallery_count"], 2);
        r.action = "gallery";
        let out = r
            .eval("json", Some(&json!({"post":row}).to_string()))
            .unwrap();
        assert_eq!(out["images"][0]["file_url"], "/data/a.png");
        assert_eq!(out["images"][1]["file_url"], "/data/b.jpg");
    }
}
