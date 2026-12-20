use crate::source::*;
use anyhow::{Result, ensure};
use reqwest::{Url, blocking::Client};
use scraper::{Html, Selector};
use std::time::Duration;

// Anonymous listings use an offset, unlike authenticated DAPI page numbers.
pub fn public(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    limit: u32,
    next: &mut Continuation,
) -> Result<Vec<Post>> {
    let size = limit.min(42);
    let offset = (page - 1).saturating_mul(size);
    let response = page_request(
        c.get("https://gelbooru.com/index.php")
            .query(&[
                ("page", "post"),
                ("s", "list"),
                ("tags", q),
                ("pid", &offset.to_string()),
            ])
            .timeout(Duration::from_secs(15)),
    )?;
    ensure!(
        response.status().is_success(),
        "HTTP {}. Check Gelbooru access.",
        response.status().as_u16()
    );
    let data = limited(response, 3 << 20)?;
    let rows = parse_listing(&String::from_utf8_lossy(&data), &b.name, q, size as usize)?;
    next.more = Some(rows.len() == size as usize);
    Ok(rows)
}
fn parse_listing(body: &str, site: &str, q: &str, size: usize) -> Result<Vec<Post>> {
    let doc = Html::parse_document(body);
    let anchors = Selector::parse("article.thumbnail-preview a[id^=p]").unwrap();
    let images = Selector::parse("img").unwrap();
    let rows: Vec<_> = doc
        .select(&anchors)
        .filter_map(|a| {
            let id = a.attr("id")?.strip_prefix('p')?.parse::<u64>().ok()?;
            let img = a.select(&images).next()?;
            let thumb = Url::parse(img.attr("src")?).ok()?;
            if thumb.scheme() != "https"
                || !thumb.domain()?.ends_with(".gelbooru.com")
                || !thumb.username().is_empty()
                || thumb.password().is_some()
                || thumb.port().is_some()
            {
                return None;
            }
            let mut p = Post {
                site: site.into(),
                id: id.to_string(),
                link: format!("https://gelbooru.com/index.php?page=post&s=view&id={id}"),
                thumb: thumb.into(),
                resolver: "Gelbooru (0.2)".into(),
                query: q.into(),
                quality: "Original resolved on download".into(),
                ..Default::default()
            };
            let mut tags = vec![];
            for part in img.attr("title").unwrap_or("").split_whitespace() {
                if let Some(r) = part.strip_prefix("rating:") {
                    p.rating = r.to_ascii_lowercase()
                } else if let Some(score) = part.strip_prefix("score:") {
                    p.score = score.into()
                } else {
                    tags.push(part)
                }
            }
            p.tags = tags.join(" ");
            p.general = p.tags.clone();
            Some(p)
        })
        .take(size)
        .enumerate()
        .map(|(i, mut p)| {
            p.position = i + 1;
            p
        })
        .collect();
    ensure!(
        !rows.is_empty()
            || body.contains("Nobody here but us chickens")
            || body.contains("No results"),
        "Gelbooru public listing unavailable. Check Sources for API settings."
    );
    Ok(rows)
}
#[test]
fn listing_preserves_rating_and_never_saves_the_thumbnail() {
    let posts=parse_listing(r#"<article class="thumbnail-preview"><a id="p42"><img title="sky blue score:7 rating:Explicit" src="https://img4.gelbooru.com/thumb.jpg"></a></article>"#,"Gelbooru","sky",1).unwrap();
    let p = &posts[0];
    assert_eq!(p.rating, "explicit");
    assert_eq!(p.tags, "sky blue");
    assert!(p.downloadable() && p.url.is_empty());
}
#[test]
#[ignore = "public network, metadata only"]
fn public_pages() -> Result<()> {
    let c = client()?;
    let board = &crate::adapters::builtins()[2];
    let mut next = Continuation::default();
    let a = public(&c, board, "landscape rating:general", 1, 2, &mut next)?;
    let b = public(&c, board, "landscape rating:general", 2, 2, &mut next)?;
    ensure!(
        a.len() == 2
            && b.len() == 2
            && a.iter()
                .all(|p| p.rating == "general" && b.iter().all(|v| v.id != p.id)),
        "Unexpected page overlap or rating"
    );
    let original = crate::adapters::resolve_detail(&c, &a[0])?;
    ensure!(
        !original.url.is_empty() && original.url != a[0].thumb,
        "Missing original"
    );
    Ok(())
}
