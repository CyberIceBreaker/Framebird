use super::*;

use reqwest::blocking::{RequestBuilder, Response};

// The caller disables redirects. Only follow a provider's result URL with a fresh GET.
fn send(req: RequestBuilder) -> Result<Response> {
    req.send().map_err(|e| {
        if e.is_connect() {
            return anyhow::anyhow!(
                "Provider connection failed. Check your network and DNS settings."
            );
        }
        if e.is_timeout() {
            return anyhow::anyhow!("Search timed out. Please try again later.");
        }
        anyhow::anyhow!("Unable to reach the search provider")
    })
}
fn read(r: Response) -> Result<String> {
    ensure!(
        r.status().is_success(),
        "Provider returned HTTP {}. Check access or try again later.",
        r.status().as_u16()
    );
    String::from_utf8(limited(r, 4 << 20)?).context("Invalid provider response")
}
fn service(url: &str, host: &str) -> Result<Url> {
    safe_url(url)
        .filter(|u| u.domain() == Some(host))
        .context("Unexpected provider address")
}
fn upload(data: Vec<u8>, name: &'static str) -> Result<multipart::Form> {
    let part = multipart::Part::bytes(data)
        .mime_str("image/jpeg")?
        .file_name("query.jpg");
    Ok(multipart::Form::new().part(name, part))
}
pub(super) fn search(c: &Client, engine: Engine, jpeg: Vec<u8>) -> Result<Vec<Post>> {
    match engine {
        Engine::Anime => anime(&read(send(
            c.post("https://api.animetrace.com/v1/search")
                .multipart(upload(jpeg, "file")?.text("is_multi", "1")),
        )?)?),
        Engine::Direct => {
            let r = send(
                c.post("https://yandex.com/images/search?rpt=imageview&cbir_page=sites")
                    .multipart(upload(jpeg, "upfile")?.text("prg", "1")),
            )?;
            let fallback = "Yandex needs an interactive search. Choose Yandex Images to continue.";
            let r = if r.status().is_redirection() {
                let target = r.url().join(
                    r.headers()
                        .get("location")
                        .and_then(|v| v.to_str().ok())
                        .context(fallback)?,
                )?;
                ensure!(target.path().starts_with("/images/"), "{fallback}");
                send(c.get(service(target.as_str(), "yandex.com")?))?
            } else {
                r
            };
            ensure!(r.status().is_success(), "{fallback}");
            direct(&read(r)?)
        }
        Engine::Gallery => {
            let r = send(
                c.post("https://upld.e-hentai.org/image_lookup.php")
                    .multipart(
                        upload(jpeg, "sfile")?
                            .text("fs_similar", "on")
                            .text("f_sfile", "File Search"),
                    ),
            )?;
            let r = if r.status().is_redirection() {
                let location = r
                    .headers()
                    .get("location")
                    .context("Missing gallery result URL")?
                    .to_str()?;
                send(c.get(service(location, "e-hentai.org")?))?
            } else {
                r
            };
            galleries(&read(r)?)
        }
        Engine::Baidu => {
            let body = read(send(
                c.post("https://graph.baidu.com/upload")
                    .header("Origin", "https://graph.baidu.com")
                    .header("Referer", "https://graph.baidu.com/")
                    .multipart(upload(jpeg, "image")?.text("from", "pc")),
            )?)?;
            let data: Value = serde_json::from_str(&body)?;
            ensure!(data["status"] == 0, "Baidu declined this search");
            let get = |s: &str| read(send(c.get(service(s, "graph.baidu.com")?))?);
            let html = get(data["data"]["url"]
                .as_str()
                .context("Missing Baidu result")?)?;
            let mut cards = baidu_cards(&html)?;
            drop(html);
            for card in &mut cards {
                if card["cardName"] == "simipic"
                    && let Some(url) = card["tplData"]["firstUrl"].as_str()
                {
                    if let Ok(mut v) = get(url).and_then(|s| Ok(serde_json::from_str::<Value>(&s)?))
                        && v["data"]["list"].is_array()
                    {
                        card["tplData"]["list"] = v["data"]["list"].take();
                    }
                    break;
                }
            }
            baidu(&cards)
        }
        _ => bail!("Unsupported provider"),
    }
}
fn anime(body: &str) -> Result<Vec<Post>> {
    let data: Value = serde_json::from_str(body)?;
    ensure!(data["code"] == 0, "AnimeTrace declined this search");
    let mut posts = Vec::new();
    for face in data["data"]
        .as_array()
        .context("Missing character detections")?
    {
        for row in face["character"].as_array().into_iter().flatten() {
            let (Some(name), Some(work)) = (row["character"].as_str(), row["work"].as_str()) else {
                continue;
            };
            let name: String = name.chars().take(80).collect();
            let work: String = work.chars().take(120).collect();
            posts.push(Post {
                site: "AnimeTrace".into(),
                id: format!("{:x}", md5::compute(format!("{work}/{name}"))),
                tags: format!("{name} {work}"),
                quality: format!("{name}\n{work}"),
                match_info: if face["not_confident"] == true {
                    "Possible match"
                } else {
                    "Character"
                }
                .into(),
                ..Default::default()
            });
            if posts.len() == 50 {
                return Ok(posts);
            }
        }
    }
    Ok(posts)
}
fn url(s: &str) -> Option<Url> {
    if s.len() > 4096 {
        return None;
    }
    if s.starts_with("//") {
        safe_url(&format!("https:{s}"))
    } else {
        safe_url(s)
    }
}
fn thumbnail(s: &str, domains: &[&str]) -> String {
    let https = s.replacen("http://", "https://", 1);
    url(&https)
        .filter(|u| {
            u.domain().is_some_and(|h| {
                domains
                    .iter()
                    .any(|d| h == *d || h.ends_with(&format!(".{d}")))
            })
        })
        .map(String::from)
        .unwrap_or_default()
}
fn web(link: &str, thumb: String, title: &str, kind: &str) -> Option<Post> {
    let link = url(link)?;
    Some(Post {
        site: link.domain()?.into(),
        id: format!("{:x}", md5::compute(link.as_str())),
        link: link.into(),
        thumb,
        quality: Html::parse_fragment(title)
            .root_element()
            .text()
            .collect::<String>()
            .chars()
            .take(120)
            .collect(),
        match_info: kind.into(),
        ..Default::default()
    })
}
fn direct(html: &str) -> Result<Vec<Post>> {
    let doc = Html::parse_document(html);
    let state = doc
        .select(&Selector::parse("div.Root[id^=ImagesApp-][data-state]").unwrap())
        .next()
        .and_then(|n| n.attr("data-state"))
        .context("Yandex returned no search data. Try the interactive Yandex Images option.")?;
    let data: Value = serde_json::from_str(state)?;
    let rows = data
        .pointer("/initialState/cbirSites/sites")
        .and_then(Value::as_array)
        .context("Yandex results unavailable. Try Yandex Images.")?;
    Ok(rows
        .iter()
        .filter_map(|v| {
            let thumb = thumbnail(
                v["thumb"]["url"].as_str().unwrap_or(""),
                &["yandex.net", "yandex.ru", "yandex.com", "yastatic.net"],
            );
            web(
                v["url"].as_str()?,
                thumb,
                v["title"].as_str().unwrap_or("Web result"),
                "Visual match",
            )
        })
        .take(50)
        .collect())
}
fn baidu_cards(html: &str) -> Result<Vec<Value>> {
    let (_, rhs) = html
        .split_once("window.cardData")
        .context("Baidu returned no search data")?;
    let json = rhs
        .trim_start()
        .strip_prefix('=')
        .context("Invalid Baidu response")?;
    Ok(serde_json::Deserializer::from_str(json)
        .into_iter::<Vec<Value>>()
        .next()
        .context("Missing search results")??)
}
fn baidu(cards: &[Value]) -> Result<Vec<Post>> {
    let mut posts = vec![];
    for card in cards {
        let kind = match card["cardName"].as_str() {
            Some("same") => "Exact match",
            Some("simipic") => "Similar",
            Some("noresult") => return Ok(vec![]),
            _ => continue,
        };
        for v in card["tplData"]["list"].as_array().into_iter().flatten() {
            let link = v["url"].as_str().or(v["fromUrl"].as_str()).unwrap_or("");
            let title = v["title"]
                .as_str()
                .or(v["title"][0].as_str())
                .unwrap_or(link);
            let thumb = thumbnail(
                v["image_src"]
                    .as_str()
                    .or(v["thumbUrl"].as_str())
                    .unwrap_or(""),
                &["baidu.com", "bdstatic.com"],
            );
            if let Some(p) = web(link, thumb, title, kind) {
                posts.push(p);
            }
            if posts.len() == 50 {
                return Ok(posts);
            }
        }
    }
    ensure!(!posts.is_empty(), "No readable Baidu results");
    Ok(posts)
}
fn galleries(body: &str) -> Result<Vec<Post>> {
    let doc = Html::parse_document(body);
    let items = Selector::parse(".itg tr, .itg .gl1t").unwrap();
    let anchors = Selector::parse("a[href*='/g/']").unwrap();
    let images = Selector::parse("img").unwrap();
    let titles = Selector::parse(".glink").unwrap();
    ensure!(
        doc.select(&items).next().is_some() || body.contains("No hits found"),
        "Gallery results unavailable. Check site access."
    );
    Ok(doc
        .select(&items)
        .filter_map(|item| {
            let link = service(item.select(&anchors).next()?.attr("href")?, "e-hentai.org").ok()?;
            let mut parts = link.path_segments()?;
            if parts.next()? != "g" {
                return None;
            }
            let id = parts.next()?.parse::<u64>().ok()?.to_string();
            let token = parts.next()?;
            if token.is_empty()
                || token.len() > 64
                || !token.bytes().all(|x| x.is_ascii_alphanumeric())
            {
                return None;
            }
            let thumb = item
                .select(&images)
                .find_map(|img| img.attr("data-src").or(img.attr("src")))
                .unwrap_or("");
            let title = item.select(&titles).next()?.text().collect::<String>();
            Some(Post {
                site: "e-hentai.org".into(),
                md5: format!("{id}/{token}"),
                id,
                link: link.into(),
                gallery: true,
                thumb: thumbnail(thumb, &["ehgt.org", "e-hentai.org"]),
                quality: title.chars().take(120).collect(),
                match_info: "Gallery".into(),
                ..Default::default()
            })
        })
        .take(50)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_results_and_challenges() {
        let html = r#"<div class="Root" id="ImagesApp-1" data-state='{"initialState":{"cbirSites":{"sites":[{"title":"Sky","url":"https://example.org/item","thumb":{"url":"//avatars.mds.yandex.net/abc"}},{"url":"javascript:alert(1)"}]}}}'></div>"#;
        let r = direct(html).unwrap();
        assert_eq!(r.len(), 1);
        assert!(r[0].thumb.starts_with("https://avatars."));
        assert!(direct("robot check").is_err());
        assert!(service("https://graph.baidu.com.other.org/", "graph.baidu.com").is_err());
        assert!(thumbnail("https://notbaidu.com/a.jpg", &["baidu.com"]).is_empty());
    }
    #[test]
    fn card_json_is_data_only() {
        let cards=baidu_cards(r#"<script>window.cardData = [{"cardName":"same","tplData":{"list":[{"title":["Photo ]"],"fromUrl":"https://example.com/","thumbUrl":"http://img.baidu.com/t.png"}]}}];ignored()</script>"#).unwrap();
        let rows = baidu(&cards).unwrap();
        assert_eq!(rows[0].quality, "Photo ]");
        assert_eq!(rows[0].thumb, "https://img.baidu.com/t.png");
    }
    #[test]
    fn characters_and_gallery_results() {
        let items=anime(r#"{"code":0,"data":[{"not_confident":true,"character":[{"character":"A","work":"B"}]}]}"#).unwrap();
        assert_eq!(items[0].match_info, "Possible match");
        assert!(!items[0].downloadable());
        let items=galleries(r#"<table class="itg"><tr><td><a href="https://e-hentai.org/g/15/ab12/"><div class="glink">Name</div></a></td></tr></table>"#).unwrap();
        assert!(items[0].gallery);
        assert_eq!(items[0].md5, "15/ab12");
    }
    #[test]
    #[ignore = "network diagnostic using a generated gradient"]
    fn synthetic_probe() {
        let c = client().unwrap();
        let mut bytes = vec![];
        let img = image::RgbImage::from_fn(256, 256, |x, y| image::Rgb([x as u8, y as u8, 140u8]));
        image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&img)
            .unwrap();
        let demo = Input::Clipboard(bytes.into());
        let mut failed = vec![];
        for e in [
            Engine::Direct,
            Engine::Anime,
            Engine::Baidu,
            Engine::Gallery,
            Engine::Artwork,
            Engine::Scene,
        ] {
            match run(&c, &demo, e, String::new(), String::new()) {
                Ok(rows) => {
                    let count = rows.iter().filter(|p| !p.thumb.is_empty()).count();
                    eprintln!("{}: {} results, {count} thumbnails", e.name(), rows.len());
                    if e == Engine::Direct && !rows.is_empty() && count == 0 {
                        failed.push(e.name());
                    }
                }
                Err(err) => {
                    eprintln!("{}: {err}", e.name());
                    failed.push(e.name());
                }
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }
}
