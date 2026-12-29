//! Registry and routing shared by desktop searches, galleries, health checks and the CLI.
use crate::{models::HOSTS, source::*};
use anyhow::{Result, bail, ensure};
use reqwest::blocking::Client;

pub fn builtins() -> Vec<Board> {
    let mut boards: Vec<_> = SOURCES
        .iter()
        .enumerate()
        .map(|(i, (n, b, k))| Board {
            name: n.to_string(),
            base: b.to_string(),
            kind: k.to_string(),
            enabled: i == 0,
        })
        .collect();
    for &(host, kind) in HOSTS {
        let base = format!("https://{host}");
        if boards.iter().any(|b| b.base == base) {
            continue;
        }
        let name = match host {
            "konachan.com" => "Konachan.com",
            "e621.net" => "e621",
            "api.rule34.xxx" => "Rule34.xxx",
            "www.newgrounds.com/art" => "Newgrounds Art",
            "derpibooru.org" => "Derpibooru",
            "www.pixiv.net" => "Pixiv",
            "api.twitter.com" => "Twitter / X",
            "www.reddit.com" => "Reddit",
            "wallhaven.cc" => "Wallhaven",
            "www.artstation.com" => "ArtStation",
            "www.deviantart.com" => "DeviantArt",
            "www.zerochan.net" => "Zerochan",
            "www.furaffinity.net" => "FurAffinity",
            _ => host,
        };
        boards.push(Board {
            name: name.into(),
            base,
            kind: kind.into(),
            enabled: false,
        });
    }
    for (name, host) in crate::wordpress::SITES {
        boards.push(Board {
            name: name.into(),
            base: format!("https://{host}"),
            kind: "WordPress gallery".into(),
            enabled: false,
        });
    }
    boards
}
pub fn is_builtin(b: &Board) -> bool {
    crate::wordpress::SITES
        .iter()
        .any(|(_, host)| b.base.strip_prefix("https://") == Some(*host))
        || SOURCES.iter().any(|(_, base, _)| *base == b.base)
        || HOSTS
            .iter()
            .any(|(host, _)| b.base.strip_prefix("https://") == Some(*host))
}
pub fn lookup(
    c: &Client,
    b: &Board,
    q: &str,
    page: u32,
    limit: u32,
    gallery: Option<&Post>,
) -> Result<Vec<Post>> {
    lookup_page(c, b, q, page, limit, gallery, &mut Continuation::default())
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
    ensure!(
        page > 0 && (1..=100).contains(&limit),
        "Invalid page or limit"
    );
    next.more = None;
    match b.provider() {
        Provider::Gallery => crate::wordpress::lookup(c, b, q, page, limit, gallery, next),
        Provider::Adapter => crate::adapters::lookup_page(c, b, q, page, limit, gallery, next),
        Provider::Booru if gallery.is_none() => crate::source::booru(c, b, q, page, limit, next),
        Provider::Booru => bail!("This source has no gallery endpoint"),
        Provider::Unknown => bail!("Unsupported source format"),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Provider {
    Booru,
    Gallery,
    Adapter,
    Unknown,
}

impl Board {
    pub fn provider(&self) -> Provider {
        match self.kind.as_str() {
            "dapi" | "dan" | "moe" | "e" => Provider::Booru,
            "WordPress gallery" => Provider::Gallery,
            kind if crate::adapters::model_names().any(|name| name == kind) => Provider::Adapter,
            _ => Provider::Unknown,
        }
    }
    pub fn sequential(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "E-Hentai" | "Reddit" | "Mastodon" | "Sankaku"
        )
    }
    pub fn account_required(&self) -> bool {
        matches!(self.kind.as_str(), "Pixiv" | "Twitter" | "Tumblr")
    }
}
pub fn supports_rating(board: &Board, rating: &str) -> bool {
    if rating.contains(',') {
        return rating.split(',').any(|r| supports_rating(board, r));
    }
    if !rating.is_empty() && board.provider() == Provider::Gallery {
        return false;
    }
    rating != "explicit"
        || !matches!(
            board.base.as_str(),
            "https://safebooru.org" | "https://e926.net" | "https://konachan.net"
        )
}
// Keep board-specific syntax out of the visible query and search history.
pub fn query_for(board: &Board, term: &str, rating: &str) -> String {
    // A combined selection is a union. Fetch one page and filter locally,
    // preserving each provider's cursor and avoiding parallel duplicate searches.
    if rating.is_empty()
        || rating.contains(',')
        || rating == "unrated"
        || term.split_whitespace().any(|v| {
            v.trim_start_matches('-')
                .to_ascii_lowercase()
                .starts_with("rating:")
        })
    {
        return term.into();
    }
    let supported = match board.kind.as_str() {
        "dapi" if board.base == "https://gelbooru.com" => matches!(
            rating,
            "general" | "sensitive" | "questionable" | "explicit"
        ),
        "dan" | "Danbooru (2.0)" => {
            term.split_whitespace().count() < 2
                && matches!(
                    rating,
                    "general" | "sensitive" | "questionable" | "explicit"
                )
        }
        "moe" | "Moebooru" | "e" | "E621" | "dapi" | "Gelbooru (0.2)" => {
            matches!(rating, "safe" | "questionable" | "explicit")
        }
        _ => false,
    };
    if supported {
        format!("{term} rating:{rating}").trim_start().to_owned()
    } else {
        term.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_sources_route_and_unknown_formats_fail_closed() {
        let boards = builtins();
        for b in &boards {
            assert_ne!(b.provider(), Provider::Unknown, "{}", b.name);
        }
        let mut bad = boards[0].clone();
        bad.kind = "unregistered".into();
        assert_eq!(bad.provider(), Provider::Unknown);
        assert!(
            search(&client().unwrap(), &bad, "", 1, 2)
                .unwrap_err()
                .to_string()
                .contains("Unsupported")
        );
    }
}
