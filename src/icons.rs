use egui::*;
use framebird::source::Board;
use std::collections::HashMap;
#[derive(Default)]
pub struct Icons(HashMap<String, TextureHandle>);
fn bytes(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "derpibooru.org" => include_bytes!("icons/derpibooru.org.ico"),
        "gelbooru.com" => include_bytes!("icons/gelbooru.com.ico"),
        "konachan.net" => include_bytes!("icons/konachan.net.ico"),
        "api.rule34.xxx" => include_bytes!("icons/rule34.xxx.ico"),
        "safebooru.org" => include_bytes!("icons/safebooru.org.ico"),
        "www.deviantart.com" => include_bytes!("icons/www.deviantart.com.ico"),
        "www.pixiv.net" => include_bytes!("icons/www.pixiv.net.ico"),
        "tumblr.com" => include_bytes!("icons/www.tumblr.com.ico"),
        "yande.re" => include_bytes!("icons/yande.re.ico"),
        "Anime pictures" => include_bytes!("icons/Anime pictures.png"),
        "ArtStation" => include_bytes!("icons/ArtStation.png"),
        "Booru.io" => include_bytes!("icons/Booru.io.png"),
        "Danbooru" => include_bytes!("icons/Danbooru.png"),
        "Danbooru (2.0)" => include_bytes!("icons/Danbooru (2.0).png"),
        "DeviantArt" => include_bytes!("icons/DeviantArt.png"),
        "E-Hentai" => include_bytes!("icons/E-Hentai.png"),
        "E-Shuushuu" => include_bytes!("icons/E-Shuushuu.png"),
        "E621" => include_bytes!("icons/E621.png"),
        "FurAffinity" => include_bytes!("icons/FurAffinity.png"),
        "Gelbooru (0.1)" => include_bytes!("icons/Gelbooru (0.1).png"),
        "Gelbooru (0.2)" => include_bytes!("icons/Gelbooru (0.2).png"),
        "Kemono" => include_bytes!("icons/Kemono.png"),
        "Mastodon" => include_bytes!("icons/Mastodon.png"),
        "Moebooru" => include_bytes!("icons/Moebooru.png"),
        "Newgrounds Art" => include_bytes!("icons/Newgrounds Art.png"),
        "NHentai" => include_bytes!("icons/NHentai.png"),
        "Nijie" => include_bytes!("icons/Nijie.png"),
        "Philomena" => include_bytes!("icons/Philomena.png"),
        "Pixiv" => include_bytes!("icons/Pixiv.png"),
        "Reddit" => include_bytes!("icons/Reddit.png"),
        "Rule34.us Gelbooru" => include_bytes!("icons/Rule34.us Gelbooru.png"),
        "Sankaku" => include_bytes!("icons/Sankaku.png"),
        "Shimmie" => include_bytes!("icons/Shimmie.png"),
        "Slushe" => include_bytes!("icons/Slushe.png"),
        "Szurubooru" => include_bytes!("icons/Szurubooru.png"),
        "Twitter" => include_bytes!("icons/Twitter.png"),
        "WallHaven" => include_bytes!("icons/WallHaven.png"),
        "Zerochan" => include_bytes!("icons/Zerochan.png"),
        _ => return None,
    })
}
impl Icons {
    pub fn load(&mut self, ctx: &Context, boards: &[Board]) {
        if !self.0.contains_key("__framebird__")
            && let Ok(img) =
                crate::media::decode(include_bytes!("../assets/framebird.png").to_vec(), 64)
        {
            self.0.insert(
                "__framebird__".into(),
                ctx.load_texture("Framebird", img, TextureOptions::LINEAR),
            );
        }
        for b in boards {
            if self.0.contains_key(&b.name) {
                continue;
            }
            let model = match b.kind.as_str() {
                "dan" => "Danbooru (2.0)",
                "dapi" => "Gelbooru (0.2)",
                "moe" => "Moebooru",
                "e" => "E621",
                k => k,
            };
            if let Some(raw) = bytes(b.base.trim_start_matches("https://")).or_else(|| bytes(model))
                && let Ok(img) = crate::media::decode(raw.to_vec(), 32)
            {
                self.0.insert(
                    b.name.clone(),
                    ctx.load_texture(b.name.clone(), img, TextureOptions::LINEAR),
                );
            }
        }
    }
    pub fn paint(&self, ui: &Ui, name: &str, r: Rect) {
        if let Some(t) = self.0.get(name) {
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(r, 4., Color32::from_gray(66));
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                name.chars().next().unwrap_or('?'),
                FontId::proportional(13.),
                Color32::WHITE,
            );
        }
    }
    pub fn show(&self, ui: &mut Ui, name: &str) {
        let (r, _) = ui.allocate_exact_size(vec2(17., 17.), Sense::hover());
        self.paint(ui, name, r);
    }
}

#[test]
fn embedded_icons_decode() {
    for name in framebird::adapters::model_names()
        .map(str::to_string)
        .chain(
            framebird::adapters::builtins()
                .iter()
                .map(|b| b.base.trim_start_matches("https://").to_string()),
        )
    {
        if let Some(data) = bytes(&name) {
            assert!(crate::media::decode(data.to_vec(), 32).is_ok(), "{name}");
        }
    }
}
