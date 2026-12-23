mod providers;
use super::*;
use anyhow::{Context as _, bail, ensure};
use reqwest::{Url, blocking::multipart, redirect::Policy};
use scraper::{Html, Selector};
use serde_json::Value;
use std::{path::PathBuf, time::Duration};

fn clipboard_file(width: usize, height: usize, bytes: Vec<u8>) -> Result<Vec<u8>> {
    let size = width.checked_mul(height).and_then(|n| n.checked_mul(4));
    ensure!(
        width > 0 && height > 0 && size.is_some_and(|n| n <= 64 << 20 && n == bytes.len()),
        "Clipboard image exceeds 64 MiB or has invalid dimensions"
    );
    let rgba = image::RgbaImage::from_raw(width as u32, height as u32, bytes)
        .context("Invalid clipboard image")?;
    let img = image::DynamicImage::ImageRgba8(rgba);
    let scaled = if width > 1024 || height > 1024 {
        img.thumbnail(1024, 1024)
    } else {
        img
    };
    let mut file = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 90)
        .encode_image(&scaled.to_rgb8())?;
    Ok(file)
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Engine {
    #[default]
    Artwork,
    Scene,
    Web,
    Yandex,
    YandexWeb,
    Direct,
    Baidu,
    Anime,
    Gallery,
}
impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Artwork => "IQDB",
            Self::Scene => "trace.moe",
            Self::Direct => "Yandex Direct",
            Self::Anime => "AnimeTrace",
            Self::Baidu => "Baidu Images",
            Self::Gallery => "E-Hentai",
            Self::YandexWeb => "Yandex Images",
            Self::Yandex => "Yandex Cloud",
            Self::Web => "Google Lens via SerpApi",
        }
    }
}
#[derive(Clone)]
pub enum Input {
    Item(Box<Post>),
    File(PathBuf),
    Clipboard(std::sync::Arc<[u8]>),
}
impl Input {
    pub fn label(&self) -> String {
        match self {
            Self::Clipboard(_) => "Clipboard image".into(),
            Self::Item(p) => format!("{} #{}", p.site, p.id),
            Self::File(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }
    fn public_link(&self) -> Option<String> {
        let Self::Item(p) = self else { return None };
        media::candidates(p, true)
            .into_iter()
            .find(|v| safe_url(v).is_some_and(|u| u.query().is_none() && u.fragment().is_none()))
    }
    pub(super) fn jpeg(&self, c: &Client) -> Result<Vec<u8>> {
        let img = match self {
            Self::Clipboard(file) => {
                return Ok(file.to_vec());
            }
            Self::File(path) => {
                let f = std::fs::File::open(path).context("Cannot open the selected image")?;
                ensure!(
                    f.metadata()?.len() <= 32 << 20,
                    "Choose an image under 32 MiB"
                );
                media::scaled(limited(f, 32 << 20)?, 1024)
                    .context("Cannot read image. Try a smaller JPEG, PNG or WebP.")?
            }
            Self::Item(p) => {
                let mut list = media::candidates(p, true);
                list.sort_by_key(|s| s != &p.sample);
                let mut found = None;
                for url in list {
                    let Ok(r) = c
                        .get(url)
                        .header("Referer", &p.link)
                        .timeout(Duration::from_secs(15))
                        .send()
                    else {
                        continue;
                    };
                    if r.status().as_u16() == 429 {
                        break;
                    }
                    if !r.status().is_success() || r.content_length().is_some_and(|n| n > 32 << 20)
                    {
                        continue;
                    }
                    if let Ok(img) = limited(r, 32 << 20).and_then(|b| media::scaled(b, 1024)) {
                        found = Some(img);
                        break;
                    }
                }
                found.context("Could not load this image. Try a local file or another result.")?
            }
        };
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
            .encode_image(&img.to_rgb8())?;
        Ok(out)
    }
}
fn safe_url(text: &str) -> Option<Url> {
    let u = Url::parse(text).ok()?;
    let host = u.domain()?;
    (u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && host.contains('.')
        && !host.ends_with(".local")
        && !host.ends_with(".localhost"))
    .then_some(u)
}
fn iqdb(body: &str) -> Result<Vec<Post>> {
    let html = Html::parse_document(body);
    let tables = Selector::parse("div.pages table, #pages table, #more1 table").unwrap();
    let anchors = Selector::parse("td.image a[href]").unwrap();
    let images = Selector::parse("img[src]").unwrap();
    let base = Url::parse("https://iqdb.org/")?;
    let mut found = vec![];
    let mut seen = HashSet::new();
    ensure!(
        html.select(&tables).next().is_some() || body.contains("No relevant matches"),
        "IQDB did not return a results page. Please try again later."
    );
    for table in html.select(&tables).take(65) {
        let Some(a) = table.select(&anchors).next() else {
            continue;
        };
        let Some(img) = a.select(&images).next() else {
            continue;
        };
        let Ok(mut link) = base.join(a.attr("href").unwrap_or_default()) else {
            continue;
        };
        if link.scheme() == "http" {
            let _ = link.set_scheme("https");
        }
        let Some(link) = safe_url(link.as_str()) else {
            continue;
        };
        let host = link.domain().unwrap_or_default();
        let site = match host {
            "danbooru.donmai.us" => "Danbooru",
            "konachan.com" => "Konachan.com",
            "konachan.net" => "Konachan",
            "yande.re" => "Yande.re",
            "gelbooru.com" => "Gelbooru",
            "chan.sankakucomplex.com" | "e-shuushuu.net" | "anime-pictures.net" => host,
            "zerochan.net" | "www.zerochan.net" => "Zerochan",
            _ => continue,
        };
        let Ok(thumb) = base.join(img.attr("src").unwrap_or_default()) else {
            continue;
        };
        if thumb.origin() != base.origin()
            || !thumb.username().is_empty()
            || thumb.password().is_some()
            || !seen.insert(link.clone())
        {
            continue;
        }
        let text = table.text().collect::<Vec<_>>().join(" ");
        let (width, height) = text
            .split_whitespace()
            .find_map(|w| {
                w.split_once(['×', 'x'])
                    .filter(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
            })
            .unwrap_or_default();
        let sim = text
            .split_whitespace()
            .find_map(|w| w.strip_suffix('%')?.parse::<u8>().ok())
            .filter(|n| *n <= 100);
        let rating = match text
            .split_once('[')
            .and_then(|(_, tail)| tail.split_once(']'))
            .map(|x| x.0)
        {
            Some("Safe") => "safe",
            Some("General") => "general",
            Some("Sensitive") => "sensitive",
            Some("Ero") | Some("Questionable") => "questionable",
            Some("Explicit") => "explicit",
            _ => "",
        };
        let id = link
            .query_pairs()
            .find(|p| p.0 == "id")
            .map(|p| p.1.into_owned())
            .or_else(|| {
                link.path_segments()?
                    .rfind(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .filter(|s| s.bytes().all(|v| v.is_ascii_alphanumeric()))
            .unwrap_or_else(|| format!("{:x}", md5::compute(link.as_str())));
        let tags = img
            .attr("alt")
            .and_then(|alt| alt.split_once("Tags:"))
            .map(|(_, s)| s.trim())
            .unwrap_or_default();
        found.push(Post {
            site: site.into(),
            id,
            thumb: thumb.into(),
            link: link.into(),
            tags: tags.into(),
            rating: rating.into(),
            width: width.into(),
            height: height.into(),
            quality: "IQDB preview".into(),
            match_info: sim.map_or_else(|| "Match".into(), |n| format!("{n}% match")),
            ..Default::default()
        });
    }
    Ok(found)
}
fn trace(data: &Value) -> Result<Vec<Post>> {
    let mut posts = vec![];
    for row in data["result"]
        .as_array()
        .context("No trace.moe results received")?
        .iter()
        .take(30)
    {
        let Some(thumb) = row["image"]
            .as_str()
            .and_then(safe_url)
            .filter(|u| matches!(u.domain(), Some("api.trace.moe" | "media.trace.moe")))
        else {
            continue;
        };
        let anime = &row["anilist"];
        let Some(id) = anime["id"].as_u64().or_else(|| anime.as_u64()) else {
            continue;
        };
        let name = anime["title"]["english"]
            .as_str()
            .or_else(|| anime["title"]["romaji"].as_str())
            .or_else(|| anime["title"]["native"].as_str())
            .unwrap_or("Anime scene");
        let ep = row["episode"]
            .as_u64()
            .map(|v| v.to_string())
            .or_else(|| {
                row["episode"]
                    .as_str()
                    .map(|s| s.chars().take(24).collect())
            })
            .map(|v| format!("  Ep {v}"))
            .unwrap_or_default();
        let at = row["from"].as_f64().unwrap_or_default() as u64;
        let sim = row["similarity"].as_f64().unwrap_or_default().clamp(0., 1.) * 100.;
        posts.push(Post {
            site: name.into(),
            id: format!("{id}-{}", posts.len()),
            thumb: thumb.into(),
            link: format!("https://anilist.co/anime/{id}/"),
            quality: format!("Scene preview{ep}  {}:{:02}", at / 60, at % 60),
            match_info: format!("{sim:.1}% match"),
            ..Default::default()
        });
    }
    Ok(posts)
}
fn lens(data: &Value) -> Result<Vec<Post>> {
    ensure!(
        data["error"].is_null(),
        "SerpApi could not search this image. Check the key, quota and image URL."
    );
    let mut posts = vec![];
    let mut seen = HashSet::new();
    ensure!(
        data["visual_matches"].is_array() || data["exact_matches"].is_array(),
        "No visual matches returned"
    );
    for (exact, row) in ["exact_matches", "visual_matches"]
        .into_iter()
        .flat_map(|key| {
            data[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |r| (key == "exact_matches", r))
        })
        .take(50)
    {
        let Some(thumb) = row["thumbnail"].as_str().and_then(safe_url).filter(|u| {
            u.domain()
                .is_some_and(|d| d.ends_with(".gstatic.com") || d == "serpapi.com")
        }) else {
            continue;
        };
        let Some(link) = row["link"].as_str().and_then(safe_url) else {
            continue;
        };
        if !seen.insert(link.clone()) {
            continue;
        }
        posts.push(Post {
            site: link.domain().unwrap_or_default().into(),
            id: format!("{:x}", md5::compute(link.as_str())),
            thumb: thumb.into(),
            link: link.into(),
            quality: row["title"]
                .as_str()
                .unwrap_or("Web preview")
                .chars()
                .take(120)
                .collect(),
            match_info: if exact || row["exact_matches"] == true {
                "Exact match"
            } else {
                "Visual match"
            }
            .into(),
            ..Default::default()
        });
    }
    Ok(posts)
}
const YANDEX_API: &str = "https://searchapi.api.cloud.yandex.net/v2/image/search_by_image";

pub(super) fn yandex_browser(link: &str) -> Option<Url> {
    let public = safe_url(link)?;
    if public.query().is_some() || public.fragment().is_some() {
        return None;
    }
    let mut u = Url::parse("https://yandex.com/images/search").ok()?;
    u.query_pairs_mut()
        .append_pair("rpt", "imageview")
        .append_pair("url", public.as_str());
    Some(u)
}

fn yandex_request(
    api: &Client,
    jpeg: Vec<u8>,
    folder: &str,
    key: &str,
) -> Result<reqwest::blocking::RequestBuilder> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let folder = folder.trim();
    ensure!(
        !folder.is_empty() && folder.len() <= 50 && !key.trim().is_empty(),
        "Enter your Yandex folder ID and API key."
    );
    let data = STANDARD.encode(jpeg);
    ensure!(
        data.len() <= 3 << 20,
        "Image too large for Yandex. Try a smaller image."
    );
    let mut auth = reqwest::header::HeaderValue::from_str(&format!("Api-Key {}", key.trim()))
        .context("Invalid Yandex API key format")?;
    auth.set_sensitive(true);
    Ok(api.post(YANDEX_API).header(reqwest::header::AUTHORIZATION,auth)
        .json(&serde_json::json!({"folderId":folder,"data":data,"page":"0","familyMode":"FAMILY_MODE_MODERATE"})))
}

pub(super) fn yandex(data: &Value) -> Result<Vec<Post>> {
    ensure!(
        data["error"].is_null() && data["code"].is_null(),
        "Yandex rejected this image search. Check your credentials and quota."
    );
    if data["images"].is_null() && data["id"].is_string() {
        return Ok(vec![]);
    }
    let rows = data["images"]
        .as_array()
        .context("Unexpected Yandex image response")?;
    let mut seen = HashSet::new();
    let mut posts = Vec::new();
    for row in rows {
        let Some(thumb) = row["url"].as_str().and_then(safe_url) else {
            continue;
        };
        if !seen.insert(thumb.clone()) {
            continue;
        }
        let page = row["pageUrl"]
            .as_str()
            .and_then(safe_url)
            .unwrap_or_else(|| thumb.clone());
        let dimension = |key: &str| {
            row[key]
                .as_str()
                .and_then(|s| s.parse::<u32>().ok())
                .or_else(|| row[key].as_u64()?.try_into().ok())
                .filter(|n| *n > 0)
                .map(|n| n.to_string())
                .unwrap_or_default()
        };
        let title = row["pageTitle"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Yandex image match");
        posts.push(Post {
            site: page
                .domain()
                .unwrap_or_default()
                .trim_start_matches("www.")
                .to_owned(),
            id: format!("{:x}", md5::compute(thumb.as_str())),
            width: dimension("width"),
            height: dimension("height"),
            thumb: thumb.into(),
            link: page.into(),
            quality: title.chars().take(160).collect(),
            match_info: "Visual match".into(),
            ..Default::default()
        });
        if posts.len() == 50 {
            break;
        }
    }
    ensure!(
        rows.is_empty() || !posts.is_empty(),
        "Yandex returned no usable HTTPS images."
    );
    Ok(posts)
}

fn run(
    c: &Client,
    input: &Input,
    engine: Engine,
    key: String,
    folder: String,
) -> Result<Vec<Post>> {
    let api = Client::builder()
        .user_agent(concat!("Framebird/", env!("CARGO_PKG_VERSION")))
        .redirect(Policy::none())
        .timeout(Duration::from_secs(
            if matches!(engine, Engine::Anime | Engine::Baidu) {
                75
            } else {
                35
            },
        ))
        .build()?;
    if matches!(
        engine,
        Engine::Direct | Engine::Anime | Engine::Gallery | Engine::Baidu
    ) {
        return providers::search(&api, engine, input.jpeg(c)?);
    }
    let req = match engine {
        Engine::YandexWeb | Engine::Direct | Engine::Anime | Engine::Gallery | Engine::Baidu => {
            bail!("Unsupported provider")
        }
        Engine::Yandex => yandex_request(&api, input.jpeg(c)?, &folder, &key)?,
        Engine::Artwork => {
            let mut form = multipart::Form::new();
            for id in ["1", "2", "3", "4", "5", "6", "11", "13"] {
                form = form.text("service[]", id)
            }
            let file = multipart::Part::bytes(input.jpeg(c)?)
                .file_name("query.jpg")
                .mime_str("image/jpeg")?;
            api.post("https://iqdb.org/")
                .multipart(form.part("file", file))
        }
        Engine::Scene => api
            .post("https://api.trace.moe/search?anilistInfo")
            .header("Content-Type", "image/jpeg")
            .body(input.jpeg(c)?),
        Engine::Web => {
            let url = input
                .public_link()
                .context("Choose an image with a public URL")?;
            ensure!(!key.trim().is_empty(), "SerpApi key required");
            api.get("https://serpapi.com/search.json").query(&[
                ("engine", "google_lens"),
                ("type", "visual_matches"),
                ("url", url.as_str()),
                ("api_key", key.trim()),
            ])
        }
    };
    let response = req
        .send()
        .map_err(|_| anyhow::anyhow!("Could not reach the image search service."))?;
    match response.status().as_u16() {
        200 => {}
        429 => bail!("Search limit reached. Try again later."),
        401 | 403 if engine == Engine::Yandex => {
            bail!("Yandex denied access. Check the folder ID, API key and search permissions.")
        }
        400 if engine == Engine::Yandex => {
            bail!("Yandex rejected the request. Check the folder ID or try a different image.")
        }
        401 | 403 => {
            bail!("Provider denied this request. Check access or choose another provider.")
        }
        status => {
            bail!("Search provider returned HTTP {status}. Try a different image or provider.")
        }
    }
    let data = limited(response, 3 << 20)?;
    match engine {
        Engine::Artwork => iqdb(&String::from_utf8_lossy(&data)),
        Engine::Scene => trace(&serde_json::from_slice(&data)?),
        Engine::YandexWeb | Engine::Direct | Engine::Anime | Engine::Gallery | Engine::Baidu => {
            unreachable!()
        }
        Engine::Yandex => yandex(&serde_json::from_slice(&data)?),
        Engine::Web => lens(&serde_json::from_slice(&data)?),
    }
}

#[derive(Default)]
pub struct SearchBox {
    #[cfg(windows)]
    share_link: bool,
    pub input: Option<Input>,
    engine: Engine,
    key: String,
    yandex_key: String,
    folder: String,
    #[cfg(test)]
    pub cancel_rect: Option<Rect>,
}
impl SearchBox {
    pub fn paste(&mut self) -> Result<()> {
        let mut clipboard = arboard::Clipboard::new().context("Cannot access clipboard")?;
        let data = clipboard
            .get_image()
            .context("Clipboard does not contain an image")?;
        let file = clipboard_file(data.width, data.height, data.bytes.into_owned())?;
        self.input = Some(Input::Clipboard(std::sync::Arc::from(file)));
        if self.engine == Engine::Web {
            self.engine = Engine::Artwork;
        }
        Ok(())
    }
    pub fn choose(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Image", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
            .pick_file()
        {
            self.input = Some(Input::File(path));
            if self.engine == Engine::Web {
                self.engine = Engine::Artwork
            }
        }
    }
}
pub struct Results {
    pub engine: Engine,
    pub input: Input,
    pub error: Option<String>,
}
impl App {
    pub fn reverse_dialog(&mut self, ctx: &Context) {
        let state = &mut self.reverse;
        let Some(input) = state.input.as_ref() else {
            return;
        };
        if state.engine == Engine::Web && input.public_link().is_none() {
            state.engine = Engine::Artwork;
        }
        let mut open = true;
        let mut submit = false;
        let mut browser = None;
        let dialog=Modal::new(Id::new("reverse-dialog")).show(ctx,|ui|{
            ui.set_width(420.);
            ui.horizontal(|ui|{
                ui.heading("Search by image");
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    if ui.button("×").on_hover_text("Close").clicked(){open=false;}
                });
            });
            let ready=ScrollArea::vertical().id_salt("reverse-options").max_height((ctx.content_rect().height()-135.).max(130.)).show(ui,|ui|{
            ui.horizontal(|ui|{
                if let Input::Item(p)=input{
                    let (rect,_)=ui.allocate_exact_size(vec2(88.,64.),Sense::hover());
                    self.media.draw(ui,p,rect,false,false);
                }
                ui.add(Label::new(input.label()).truncate());
            });
            ui.separator();
            ui.radio_value(&mut state.engine,Engine::Artwork,"IQDB    ·    Artwork and illustration boards");
            ui.radio_value(&mut state.engine,Engine::Scene,"trace.moe    ·    Anime scenes and episodes");
            ui.radio_value(&mut state.engine,Engine::Anime,"AnimeTrace    ·    Characters and series");
            ui.radio_value(&mut state.engine,Engine::Gallery,"E-Hentai    ·    Matching galleries");
            ui.radio_value(&mut state.engine,Engine::Baidu,"Baidu Images    ·    Similar images");
            ui.radio_value(&mut state.engine,Engine::Direct,"Yandex Direct    ·    Native results, experimental");
            ui.radio_value(&mut state.engine,Engine::YandexWeb,if cfg!(windows){"Yandex Images    ·    Interactive search, no key"}else{"Yandex Images    ·    Open in browser"});
            ui.radio_value(&mut state.engine,Engine::Yandex,"Yandex Cloud    ·    Native grid, API key");
            let link=input.public_link();
            ui.add_enabled_ui(link.is_some(),|ui|{
                ui.radio_value(&mut state.engine,Engine::Web,"Google Lens    ·    Web matches via SerpApi");
            });
            ui.separator();
            let ready=if state.engine==Engine::YandexWeb{
                #[cfg(not(windows))]
{
 if let Some(url)=link.as_deref().and_then(yandex_browser){
 ui.label("Share this public image URL with Yandex using your default browser.");
 ui.add(Label::new(link.as_deref().unwrap()).truncate());
 if primary(ui,"Open Yandex in browser").clicked(){browser=Some(url);}
 }else{ui.label("This option needs a public image URL. Use Yandex Direct for files or clipboard images.");}
 false
}
#[cfg(windows)] {
 ui.weak("Framebird keeps Yandex cookies on this device. Yandex may still ask for verification.");
                if let Some(url)=link.as_deref().and_then(yandex_browser){
                    ui.checkbox(&mut state.share_link,"Share the public image URL instead of uploading a JPEG");
                    if state.share_link {
                        ui.add(Label::new(link.as_deref().unwrap()).truncate()).on_hover_text(link.as_deref().unwrap());
                    }
                    if ui.button("Open URL in external browser").clicked(){browser=Some(url)}
                }
                if !state.share_link || link.is_none(){
                    ui.label("Uploads a resized JPEG to Yandex without the original filename or metadata.");
                }
                true }
            }else if state.engine==Engine::Yandex{
                ui.label("In-app search sends a resized JPEG to Yandex and uses your API quota. Credentials stay in memory for this session.");
                ui.add(TextEdit::singleline(&mut state.folder).hint_text("Yandex Cloud folder ID").desired_width(f32::INFINITY));
                ui.add(TextEdit::singleline(&mut state.yandex_key).password(true).hint_text("Yandex Cloud API key").desired_width(f32::INFINITY));
                ui.hyperlink_to("Yandex API setup","https://yandex.cloud/en/docs/search-api/operations/search-images-by-pic");
                !state.folder.trim().is_empty()&&!state.yandex_key.trim().is_empty()
            }else if state.engine==Engine::Web{
                ui.label("Sends this URL to SerpApi for Google Lens. Use public images only. This uses your API quota.");
                ui.add(Label::new(link.as_deref().unwrap_or("This image has no suitable public URL.")).wrap());
                ui.add(TextEdit::singleline(&mut state.key).password(true).hint_text("SerpApi key • this session only").desired_width(f32::INFINITY));
                link.is_some()&&!state.key.trim().is_empty()
            }else{
                if matches!(state.engine,Engine::Anime|Engine::Baidu){ui.weak("Experimental. Availability depends on your network and region.");}
                ui.label(format!("Sends a resized JPEG to {}. The copy excludes the original filename and metadata.",state.engine.name()));
                true
            };
            if cfg!(windows)||state.engine!=Engine::YandexWeb{ui.weak("Matches open in a new tab. Providers can return unrelated or sensitive results.");}
            ready
            }).inner;
            ui.separator();
            ui.horizontal(|ui|{
                ui.add_enabled_ui(ready,|ui|{
                    if cfg!(windows)||state.engine!=Engine::YandexWeb{submit=primary(ui,"Search by image").clicked();}
                });
                let cancel=ui.button("Cancel");
                #[cfg(test)] { state.cancel_rect=Some(cancel.rect); }
                if cancel.clicked(){open=false;}
            });
        });
        if !open || dialog.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            state.input = None;
            ctx.request_repaint();
            return;
        }
        if let Some(url) = browser {
            if open::that(url.as_str()).is_ok() {
                state.input = None
            } else {
                self.status = "Could not open your browser".into()
            }
        } else if submit {
            let engine = state.engine;
            let (key, folder) = match engine {
                Engine::Yandex => (state.yandex_key.clone(), state.folder.clone()),
                Engine::Web => (state.key.clone(), String::new()),
                _ => Default::default(),
            };
            let input = state.input.take().unwrap();
            #[cfg(windows)]
            if engine == Engine::YandexWeb {
                let web = if state.share_link
                    && let Some(url) = input.public_link().as_deref().and_then(yandex_browser)
                {
                    yandex::Browser::new(url, ctx, self.yandex_profile.clone())
                } else {
                    yandex::Browser::upload(
                        input.clone(),
                        self.c.clone(),
                        ctx,
                        self.yandex_profile.clone(),
                    )
                };
                self.open_yandex(web, input);
                return;
            }
            self.generation += 1;
            let generation = self.generation;
            self.tabs.push(Tab {
                term: format!("{} matches", engine.name()),
                generation,
                page: 1,
                pending: 1,
                gallery_tab: true,
                reverse: Some(Results {
                    engine,
                    input: input.clone(),
                    error: None,
                }),
                ..Default::default()
            });
            self.tab = self.tabs.len() - 1;
            self.view = 0;
            self.status = format!("Searching {}", engine.name());
            let tx = self.tx.clone();
            let c = self.c.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let result = run(&c, &input, engine, key, folder);
                let _ = tx.send(Event::Reverse(generation, engine, result));
                ctx.request_repaint();
            });
        }
    }
    pub fn finish_reverse(&mut self, generation: u64, engine: Engine, result: Result<Vec<Post>>) {
        let Some(index) = self
            .tabs
            .iter()
            .position(|t| t.generation == generation && t.reverse.is_some())
        else {
            return;
        };
        let t = &mut self.tabs[index];
        t.pending = 0;
        let (msg, failed) = match result {
            Ok(posts) => {
                merge(&mut t.raw, posts, &self.s.block, &self.s.require);
                t.refresh(&self.s, &self.db);
                (
                    format!("{}  ·  {} matches", engine.name(), t.posts.len()),
                    false,
                )
            }
            Err(e) => {
                t.reverse.as_mut().unwrap().error = Some(e.to_string());
                (format!("{} search failed", engine.name()), true)
            }
        };
        if self.tab == index {
            self.status = msg.clone();
        }
        self.record(msg, failed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn lens_deduplicates_and_prioritizes_exact_results() {
        let item =
            json!({"link":"https://example.org/item","thumbnail":"https://img.gstatic.com/t.jpg"});
        let posts = lens(&json!({"visual_matches":[item],"exact_matches":[item]})).unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].match_info, "Exact match");
    }
    #[test]
    fn artwork_only_accepts_provider_previews() {
        let row = r#"<div id="pages"><table><tr><td class="image"><a href="//danbooru.donmai.us/posts/123"><img src="/danbooru/preview.jpg" alt="Rating: g Tags: sky sea"></a></td></tr><tr><td>800×600 [Safe]</td></tr><tr><td>92% similarity</td></tr></table></div>"#;
        let results = iqdb(row).unwrap();
        let p = &results[0];
        assert_eq!(p.link, "https://danbooru.donmai.us/posts/123");
        assert_eq!(p.thumb, "https://iqdb.org/danbooru/preview.jpg");
        assert_eq!(
            (&*p.id, &*p.width, &*p.rating, &*p.match_info),
            ("123", "800", "safe", "92% match")
        );
        assert!(!p.downloadable());
        assert!(
            iqdb(&row.replace("/danbooru/preview.jpg", "https://other.test/x"))
                .unwrap()
                .is_empty()
        );
        assert!(iqdb("Access denied").is_err());
    }
    #[test]
    fn scene_and_web_results() {
        let res=trace(&json!({"result":[{"image":"https://api.trace.moe/image/x","anilist":{"id":123,"title":{"english":"Example"}},"episode":2,"from":125,"similarity":0.937}]})).unwrap();
        assert_eq!(res[0].match_info, "93.7% match");
        assert!(res[0].quality.contains("2:05"));
        let res=lens(&json!({"visual_matches":[{"link":"https://example.org/photo","thumbnail":"https://encrypted-tbn0.gstatic.com/a","title":"Example"},{"link":"file:///key","thumbnail":"https://encrypted-tbn0.gstatic.com/a"}]})).unwrap();
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].site, "example.org");
        let input = Input::Item(Box::new(Post {
            thumb: "https://example.org/image.jpg?auth=x".into(),
            ..Default::default()
        }));
        assert!(input.public_link().is_none());
    }
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "Requires isolated clipboard with a 32x24 PNG"]
    fn linux_image_paste() {
        let mut search = SearchBox::default();
        search.paste().unwrap();
        let Some(Input::Clipboard(bytes)) = search.input else {
            panic!("Expected an image");
        };
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (32, 24));
    }

    #[test]
    fn clipboard_rejects_invalid_sizes() {
        assert!(clipboard_file(usize::MAX, 2, vec![]).is_err());
        assert!(clipboard_file(0, 1, vec![]).is_err());
        assert!(clipboard_file(2, 2, vec![0; 4]).is_err());
        let file = clipboard_file(1, 1, vec![255; 4]).unwrap();
        assert!(!file.is_empty());
    }
    #[test]
    fn upload_copy_is_resized() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("private.png");
        image::DynamicImage::new_rgb8(2048, 1024)
            .save(&file)
            .unwrap();
        let input = Input::File(file);
        assert!(input.public_link().is_none());
        let jpg = input.jpeg(&client().unwrap()).unwrap();
        assert_eq!(image::guess_format(&jpg).unwrap(), image::ImageFormat::Jpeg);
        let img = image::load_from_memory(&jpg).unwrap();
        assert_eq!((img.width(), img.height()), (1024, 512));
    }
    #[test]
    #[ignore = "online provider smoke test using the public trace.moe documentation example"]
    fn public_demo() {
        let c = client().unwrap();
        let demo = Input::Item(Box::new(Post {
            url: "https://images.plurk.com/32B15UXxymfSMwKGTObY5e.jpg".into(),
            ext: "jpg".into(),
            link: "https://soruly.github.io/trace.moe-api/".into(),
            ..Default::default()
        }));
        for engine in [Engine::Artwork, Engine::Scene] {
            let rows = run(&c, &demo, engine, String::new(), String::new()).unwrap();
            eprintln!("{} returned {} matches", engine.name(), rows.len());
            assert!(!rows.is_empty());
            let first = &rows[0];
            let reply = c
                .get(&first.thumb)
                .header("Referer", &first.link)
                .timeout(Duration::from_secs(12))
                .send()
                .unwrap()
                .error_for_status()
                .unwrap();
            media::decode(limited(reply, 4 << 20).unwrap(), 256).unwrap();
        }
    }

    #[test]
    fn yandex_upload_uses_a_sensitive_header_and_raw_base64() {
        let api = Client::new();
        let r = yandex_request(&api, vec![0, 1, 2, 255], " folder ", "private-key")
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(r.url().as_str(), YANDEX_API);
        assert_eq!(r.method(), reqwest::Method::POST);
        let auth = &r.headers()[reqwest::header::AUTHORIZATION];
        assert!(auth.is_sensitive());
        assert_eq!(auth, "Api-Key private-key");
        let body: Value = serde_json::from_slice(r.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["folderId"], "folder");
        assert_eq!(body["data"], "AAEC/w==");
        assert!(body.get("url").is_none() && body.get("id").is_none());
        assert!(!body.to_string().contains("private-key"));
        assert!(yandex_request(&api, vec![], "", "x").is_err());
    }
    #[test]
    fn yandex_filters_duplicates_and_unsafe_urls() {
        let item = json!({"pageUrl":"https://www.example.org/artwork","url":"https://media.example.org/image.jpg","width":"1200","height":900,"pageTitle":"Example"});
        let rows=yandex(&json!({"images":[item,item,{"url":"file:///private"},{"url":"https://127.0.0.1/a.png"},{"url":"https://images.example.org/new.png","pageUrl":"javascript:bad"}]})).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].site, "example.org");
        assert_eq!(rows[0].width, "1200");
        assert_eq!(rows[0].height, "900");
        assert_eq!(rows[1].link, rows[1].thumb);
        assert!(!rows[0].downloadable());
        assert!(yandex(&json!({"images":[]})).unwrap().is_empty());
        assert!(yandex(&json!({"code":7})).is_err());
    }
    #[test]
    fn yandex_browser_encodes_only_public_links() {
        let raw = "https://example.org/a%20b/c+d.jpg";
        let url = yandex_browser(raw).unwrap();
        assert_eq!(url.domain(), Some("yandex.com"));
        assert!(url.query_pairs().any(|(k, v)| k == "url" && v == raw));
        assert!(yandex_browser("https://example.org/private.png?token=foo").is_none());
        assert!(yandex_browser("file:///local.png").is_none());
    }
}
