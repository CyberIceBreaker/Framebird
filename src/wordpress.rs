use crate::source::*;
use anyhow::{Context, Result, bail, ensure};
use reqwest::{Url, blocking::Client};
use scraper::{Html, Selector};
use serde_json::Value;
use std::time::Duration;

pub const SITES: [(&str, &str); 4] = [
    ("PixiBB", "sexy.pixibb.com"),
    ("Xiuren", "xiuren.biz"),
    ("CosplayTele", "cosplaytele.com"),
    ("NudeCosplay", "nudecosplay.biz"),
];

fn image(base: &Url, path: &str) -> Option<Url> {
    if path.len() > 3072 {
        return None;
    }
    let url = base.join(path.trim()).ok()?;
    let host = url.domain()?;
    let ext = url.path().rsplit_once('.')?.1.to_ascii_lowercase();
    (url.scheme() == "https"
        && host.contains('.')
        && !host.ends_with(".local")
        && !host.ends_with(".localhost")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && matches!(
            ext.as_str(),
            "jpeg" | "jpg" | "png" | "webp" | "gif" | "avif"
        ))
    .then_some(url)
}
fn posts(b: &Board, q: &str, rows: &[Value], detail: bool) -> Result<Vec<Post>> {
    let base = Url::parse(&b.base)?;
    let selector = Selector::parse("img").unwrap();
    let mut out = vec![];
    for row in rows {
        let Some(id) = row["id"].as_u64() else {
            continue;
        };
        let Some(link) = row["link"]
            .as_str()
            .and_then(|v| Url::parse(v).ok())
            .filter(|u| {
                u.scheme() == "https"
                    && u.username().is_empty()
                    && u.password().is_none()
                    && (u.origin() == base.origin()
                        || (base.domain() == Some("sexy.pixibb.com")
                            && u.domain() == Some("hub.pixibb.com")))
            })
        else {
            continue;
        };
        let title = Html::parse_fragment(row["title"]["rendered"].as_str().unwrap_or(""))
            .root_element()
            .text()
            .collect::<String>();
        let gallery = Post {
            site: b.name.clone(),
            query: q.into(),
            id: id.to_string(),
            link: link.to_string(),
            gallery: !detail,
            tags: title.chars().take(300).collect(),
            date: row["date"].as_str().unwrap_or("").into(),
            ..Default::default()
        };
        let doc = Html::parse_fragment(row["content"]["rendered"].as_str().unwrap_or(""));
        let mut imgs = doc.select(&selector).filter_map(|img| {
            let src = ["data-original", "data-src", "data-lazy-src", "src"]
                .iter()
                .find_map(|k| img.attr(k).and_then(|s| image(&link, s)))?;
            let full = img
                .parent()
                .and_then(scraper::ElementRef::wrap)
                .and_then(|a| a.attr("href"))
                .and_then(|v| image(&link, v))
                .unwrap_or_else(|| src.clone());
            Some((src, full))
        });
        if !detail {
            let thumb = row
                .pointer("/_embedded/wp:featuredmedia/0/media_details/sizes/medium/source_url")
                .and_then(Value::as_str)
                .and_then(|v| image(&link, v))
                .or_else(|| imgs.next().map(|v| v.0))
                .or_else(|| {
                    row.pointer("/_embedded/wp:featuredmedia/0/source_url")
                        .and_then(Value::as_str)
                        .and_then(|v| image(&link, v))
                });
            if let Some(thumb) = thumb {
                out.push(Post {
                    thumb: thumb.into(),
                    position: out.len() + 1,
                    ..gallery
                });
            }
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        for (thumb, url) in imgs {
            if !seen.insert(url.clone()) {
                continue;
            }
            let n = out.len() + 1;
            ensure!(n <= 1000, "Gallery exceeds 1000 images");
            out.push(Post {
                id: format!("{id}-{n}"),
                ext: url.path().rsplit('.').next().unwrap().to_ascii_lowercase(),
                thumb: thumb.into(),
                url: url.into(),
                position: n,
                gallery_position: n,
                ..gallery.clone()
            });
        }
        let total = out.len();
        for p in &mut out {
            p.gallery_count = total;
        }
    }
    ensure!(
        !detail || !out.is_empty(),
        "No accessible images in gallery"
    );
    Ok(out)
}

// PixiBB publishes numbered HTML search and gallery pages on its public site.
fn pixibb(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    parent: Option<&Post>,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    let base = Url::parse(&b.base)?;
    let load = |url: Url| -> Result<Html> {
        ensure!(
            url.origin() == base.origin() && url.username().is_empty() && url.password().is_none(),
            "Unexpected gallery URL"
        );
        let r = page_request(c.get(url).timeout(Duration::from_secs(14)))?;
        ensure!(
            r.status().is_success(),
            "HTTP {}. Check PixiBB access.",
            r.status().as_u16()
        );
        let data = limited(r, 3 << 20)?;
        Ok(Html::parse_document(&String::from_utf8_lossy(&data)))
    };
    let mut out = vec![];
    if let Some(p) = parent {
        let link = Url::parse(&p.link)?;
        let images = Selector::parse(".entry-content .wp-block-image img").unwrap();
        let numbers = Selector::parse(".page-links a.post-page-numbers").unwrap();
        let mut seen = std::collections::HashSet::new();
        let start = std::time::Instant::now();
        for n in 1..=10 {
            let url = if n == 1 {
                link.clone()
            } else {
                link.join(&format!("{n}/"))?
            };
            let doc = load(url)?;
            for img in doc.select(&images) {
                let Some(src) = img
                    .attr("data-src")
                    .or(img.attr("src"))
                    .and_then(|s| image(&link, s))
                else {
                    continue;
                };
                if !seen.insert(src.clone()) {
                    continue;
                }
                let i = out.len() + 1;
                out.push(Post {
                    gallery: false,
                    id: format!("{}-{i}", p.id),
                    position: i,
                    gallery_position: i,
                    thumb: src.to_string(),
                    ext: src.path().rsplit('.').next().unwrap().to_ascii_lowercase(),
                    url: src.into(),
                    ..p.clone()
                });
                if i >= 100 {
                    break;
                }
            }
            let following = (n + 1).to_string();
            if out.len() >= 100
                || start.elapsed() > Duration::from_secs(25)
                || !doc
                    .select(&numbers)
                    .any(|a| a.text().any(|s| s.trim() == following))
            {
                break;
            }
        }
        ensure!(!out.is_empty(), "No accessible PixiBB images");
        let total = out.len();
        for p in &mut out {
            p.gallery_count = total;
        }
    } else {
        let mut url = base.clone();
        if page > 1 {
            url.set_path(&format!("/page/{page}/"));
        }
        url.query_pairs_mut().append_pair("s", q);
        let doc = load(url)?;
        let cards = Selector::parse(".featured__post-single .post-thumb a[href]").unwrap();
        let imgs = Selector::parse("img").unwrap();
        for a in doc.select(&cards).take(12) {
            let Some(link) = a.attr("href").and_then(|h| base.join(h).ok()).filter(|u| {
                u.origin() == base.origin() && u.username().is_empty() && u.password().is_none()
            }) else {
                continue;
            };
            let Some(img) = a.select(&imgs).next() else {
                continue;
            };
            let Some(thumb) = img.attr("src").and_then(|s| image(&link, s)) else {
                continue;
            };
            out.push(Post {
                gallery: true,
                site: b.name.clone(),
                id: format!("{:x}", md5::compute(link.path())),
                thumb: thumb.into(),
                query: q.into(),
                link: link.into(),
                position: out.len() + 1,
                tags: img.attr("alt").unwrap_or("").chars().take(300).collect(),
                ..Default::default()
            });
        }
        let next_path = format!("/page/{}/", page.saturating_add(1));
        next.more = Some(doc.select(&Selector::parse("a[href]").unwrap()).any(|a| {
            a.attr("href")
                .and_then(|h| base.join(h).ok())
                .is_some_and(|u| u.path() == next_path)
        }));
    }
    Ok(out)
}

pub fn lookup(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    limit: u32,
    parent: Option<&Post>,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    ensure!(
        SITES
            .iter()
            .any(|(_, host)| b.base.strip_prefix("https://") == Some(*host)),
        "Unknown gallery source"
    );
    if b.base == "https://sexy.pixibb.com" {
        return pixibb(c, b, q, page, parent, next);
    }
    let mut url = Url::parse(&format!("{}/wp-json/wp/v2/posts", b.base))?;
    if let Some(p) = parent {
        let id = p.id.parse::<u64>()?;
        url.set_path(&format!("/wp-json/wp/v2/posts/{id}"));
        url.query_pairs_mut()
            .append_pair("_fields", "id,title,link,date,content");
    } else {
        url.query_pairs_mut()
            .append_pair("page", &page.to_string())
            .append_pair("per_page", &limit.min(20).to_string())
            .append_pair("_embed", "wp:featuredmedia")
            .append_pair("_fields", "id,title,link,date,content,_links,_embedded");
        if !q.is_empty() {
            url.query_pairs_mut().append_pair("search", q);
        }
    }
    let response = page_request(c.get(url).timeout(Duration::from_secs(18)))?;
    let status = response.status().as_u16();
    if status == 400 && page > 1 {
        ensure!(
            String::from_utf8_lossy(&limited(response, 16384)?)
                .contains("rest_post_invalid_page_number"),
            "HTTP 400"
        );
        next.more = Some(false);
        return Ok(vec![]);
    }
    if status != 200 {
        bail!("HTTP {status}. Check gallery access.")
    }
    next.more = response
        .headers()
        .get("x-wp-totalpages")
        .and_then(|v| v.to_str().ok()?.parse::<u32>().ok())
        .map(|n| page < n);
    let bytes = limited(response, 6 << 20)?;
    let data: Value = serde_json::from_slice(&bytes).context("Expected a WordPress gallery")?;
    drop(bytes);
    if parent.is_some() {
        posts(b, q, &[data], true)
    } else {
        posts(
            b,
            q,
            data.as_array().context("Expected a gallery list")?,
            false,
        )
    }
}

#[test]
fn four_gallery_sources_keep_originals_and_ignore_bad_images() {
    for b in crate::adapters::builtins()
        .into_iter()
        .filter(|b| b.kind == "WordPress gallery")
    {
        let rows = [
            serde_json::json!({"id":15,"link":format!("{}/p",b.base),"title":{"rendered":"A &amp; B"},"content":{"rendered":"<a href='/full.jpg'><img data-src='/small.jpg'></a><img src='/full.jpg'><img src='http://localhost/a.png'><img src='/two.webp'>" }}),
        ];
        let list = posts(&b, "sky", &rows, false).unwrap();
        assert!(
            list[0].gallery && !list[0].downloadable() && list[0].thumb.ends_with("/small.jpg")
        );
        let items = posts(&b, "sky", &rows, true).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].url.ends_with("/full.jpg") && items[0].downloadable());
        assert_eq!(items[1].gallery_count, 2);
    }
}

#[test]
#[ignore = "public network source availability"]
fn wordpress_probe() {
    let c = client().unwrap();
    let mut failed = vec![];
    for board in crate::adapters::builtins()
        .into_iter()
        .filter(|b| b.kind == "WordPress gallery")
    {
        match search(&c, &board, "", 1, 20) {
            Ok(rows) if !rows.is_empty() => {
                let second = search(&c, &board, "", 2, 20);
                if !second.is_ok_and(|r| !r.is_empty() && r[0].id != rows[0].id) {
                    failed.push((board.name.clone(), "page two".into()));
                }
                match lookup(
                    &c,
                    &board,
                    "",
                    1,
                    100,
                    Some(&rows[0]),
                    &mut Continuation::default(),
                ) {
                    Ok(items) if !items.is_empty() && items[0].downloadable() => {
                        for (label, link) in [("cover", &rows[0].thumb), ("file", &items[0].url)] {
                            let r = c
                                .get(link)
                                .header("Referer", &rows[0].link)
                                .header("Range", "bytes=0-63")
                                .timeout(Duration::from_secs(10))
                                .send();
                            if !r.is_ok_and(|v| {
                                v.status().is_success()
                                    && v.headers()
                                        .get("content-type")
                                        .is_some_and(|h| h.as_bytes().starts_with(b"image/"))
                            }) {
                                failed.push((board.name.clone(), label.into()));
                            }
                        }
                        eprintln!(
                            "{}: {} galleries, {} links",
                            board.name,
                            rows.len(),
                            items.len()
                        )
                    }
                    Err(e) => failed.push((board.name, e.to_string())),
                    _ => failed.push((board.name, "No downloads".into())),
                }
            }
            Ok(_) => failed.push((board.name, "Empty".to_string())),
            Err(e) => failed.push((board.name, e.to_string())),
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
