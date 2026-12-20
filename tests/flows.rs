use framebird::{source::*, store::*};
use serde_json::json;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    thread,
};
use tempfile::tempdir;
fn post() -> Post {
    Post {
        site: "Demo".into(),
        id: "42".into(),
        ext: "png".into(),
        url: "https://example.org/42.png".into(),
        link: "https://example.org".into(),
        tags: "sky cloud".into(),
        ..Default::default()
    }
}
#[test]
fn dapi_relative_links() {
    let a=parse("Demo","https://example.org","dapi",json!({"post":[{"id":1,"file_url":"/a.jpg","preview_url":"//cdn.example.org/a.jpg","tags":"sky cloud"}]})).unwrap();
    assert_eq!(a[0].thumb, "https://cdn.example.org/a.jpg");
    assert_eq!(a[0].url, "https://example.org/a.jpg");
}
#[test]
fn nested_tags() {
    let a=parse("Demo","https://example.org","e",json!({"posts":[{"id":3,"file":{"url":"https://example.org/foo.webp","width":22},"tags":{"artist":["abc"],"general":["sky"]}}]})).unwrap();
    assert_eq!(a[0].artist, "abc");
    assert_eq!(a[0].width, "22");
    assert!(a[0].tags.contains("sky"));
}
#[test]
fn invalid_urls_and_types() {
    for u in [
        "file:///a.png",
        "javascript:a.jpg",
        "https://example.org/a.exe",
    ] {
        assert!(
            parse(
                "Demo",
                "https://example.org",
                "dan",
                json!([{"id":1,"file_url":u}])
            )
            .is_err()
        )
    }
}
#[test]
fn dedup_and_filters() {
    let mut out = vec![];
    let p = post();
    let mut q = p.clone();
    q.id = "23".into();
    q.tags = "sky sea".into();
    merge(&mut out, vec![p.clone(), q, p], "sea", "Sky");
    assert_eq!(out.len(), 1);
}
#[test]
fn safe_names() {
    let mut p = post();
    p.artist = "../bad\\name".into();
    assert_eq!(
        filename(&p, "%artist%/CON.%ext%").unwrap(),
        Path::new("_bad_name/_CON.png")
    );
    for f in [
        "../a.png",
        "%bad%.png",
        "a.exe",
        "C:/bad.png",
        "/absolute.png",
        "%id.png",
    ] {
        assert!(filename(&p, f).is_err(), "{f}")
    }
}
#[test]
fn queue_reopens() {
    let d = tempdir().unwrap();
    let db = open_profile(d.path()).unwrap();
    let s = Settings {
        folder: d.path().display().to_string(),
        ..Default::default()
    };
    save(&db, &s).unwrap();
    assert_eq!(enqueue(&db, &s, [post(), post()].into_iter()).unwrap(), 1);
    drop(db);
    let db = open_profile(d.path()).unwrap();
    assert_eq!(config(&db).unwrap().folder, s.folder);
    assert_eq!(claim(&db).unwrap().unwrap().p.id, "42");
    assert!(claim(&db).unwrap().is_none());
}
fn server(data: &'static str, len: usize) -> String {
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test", tcp.local_addr().unwrap());
    thread::spawn(move || {
        let (mut stream, _) = tcp.accept().unwrap();
        let mut buf = [0; 4096];
        let _ = stream.read(&mut buf).unwrap();
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{data}").unwrap()
    });
    url
}
fn job(d: &Path) -> Job {
    Job {
        id: 123,
        p: post(),
        root: d.display().to_string(),
        pattern: "%id%.%ext%".into(),
    }
}
#[test]
fn stream_collision() {
    let d = tempdir().unwrap();
    let mut j = job(d.path());
    j.p.url = server("abc", 3);
    j.p.md5 = format!("{:x}", md5::compute("abc"));
    fs::write(d.path().join("42.png"), "original").unwrap();
    let file = download(&client().unwrap(), &j, &false.into()).unwrap();
    assert_eq!(fs::read(file).unwrap(), b"abc");
    assert_eq!(fs::read(d.path().join("42.png")).unwrap(), b"original");
}
#[test]
fn corrupt_downloads_clean_up() {
    let d = tempdir().unwrap();
    let mut j = job(d.path());
    j.p.md5 = "a".repeat(32);
    for len in [3, 50] {
        j.p.url = server("abc", len);
        assert!(download(&client().unwrap(), &j, &false.into()).is_err());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0)
    }
}
#[test]
fn cancel_before_connect() {
    let d = tempdir().unwrap();
    let j = job(d.path());
    assert_eq!(
        download(&client().unwrap(), &j, &true.into())
            .unwrap_err()
            .to_string(),
        "Cancelled"
    );
}

#[test]
fn exclusive_profile_lock_is_released() {
    let d = tempdir().unwrap();
    let lock = lock_profile(d.path()).unwrap();
    assert!(lock_profile(d.path()).is_err());
    drop(lock);
    assert!(lock_profile(d.path()).is_ok());
}
#[test]
fn compatible_source_validation() {
    for url in [
        "http://example.org",
        "https://user:secret@example.org",
        "https://example.org/a",
        "https://example.org/?token=123",
    ] {
        assert!(Board::custom(url, "dan").is_err())
    }
    assert_eq!(
        Board::custom("https://example.org/", "dan").unwrap().base,
        "https://example.org"
    );
}
#[test]
fn token_options_and_tags() {
    let mut p = post();
    p.query = "clouds mountains".into();
    assert_eq!(
        filename(
            &p,
            r#"<"sky"?day:night>/<%artist% - >%search_2:maxlength=4%-%id%.%ext%"#
        )
        .unwrap(),
        Path::new("day/moun-42.png")
    );
    p.artist = "Test".into();
    assert_eq!(
        filename(&p, "<%artist% - >%tags:separator=_%-%id%.%ext%").unwrap(),
        Path::new("Test - sky_cloud-42.png")
    );
}
#[test]
fn generated_md5_used_for_name() {
    let d = tempdir().unwrap();
    let mut j = job(d.path());
    j.p.url = server("abc", 3);
    j.pattern = "%md5%.%ext%".into();
    let file = download(&client().unwrap(), &j, &false.into()).unwrap();
    assert!(file.ends_with("900150983cd24fb0d6963f7d28e17f72.png"));
}
#[test]
fn queue_transaction_rolls_back() {
    let d = tempdir().unwrap();
    let db = open_profile(d.path()).unwrap();
    let s = Settings {
        folder: d.path().display().to_string(),
        pattern: "%id%.png".into(),
        ..Default::default()
    };
    let mut invalid = post();
    invalid.ext = "webp".into();
    assert!(enqueue(&db, &s, [post(), invalid].into_iter()).is_err());
    assert!(claim(&db).unwrap().is_none());
}
#[test]
fn queue_scales_to_large_batch() {
    let d = tempdir().unwrap();
    let db = open_profile(d.path()).unwrap();
    let s = Settings {
        folder: d.path().display().to_string(),
        ..Default::default()
    };
    let posts = (0..100_000).map(|i| Post {
        id: i.to_string(),
        ..post()
    });
    assert_eq!(enqueue(&db, &s, posts).unwrap(), 100_000);
    assert_eq!(claim(&db).unwrap().unwrap().p.id, "0");
}

#[test]
fn legacy_profile_merges_without_modifying_original() {
    let d = tempdir().unwrap();
    let profile = d.path().join("settings.ini");
    let ini = "[General]\nlimit=58\n[Save]\nsimultaneous=12\nfilename=%artist%/%id%.%ext%\n";
    fs::write(&profile, ini).unwrap();
    fs::write(
        d.path().join("favorites.json"),
        r#"{"favorites":[{"tag":"blue sky"}]}"#,
    )
    .unwrap();
    fs::write(d.path().join("viewitlater.txt"), "blue sky\r\nclouds").unwrap();
    fs::write(d.path().join("blacklist.txt"), "rain\nsnow wind").unwrap();
    let (s, _) = import_profile(&Settings::default(), d.path()).unwrap();
    assert_eq!(s.size, 58);
    assert_eq!(s.workers, 8);
    assert_eq!(s.block, "rain");
    assert_eq!(s.favorites, ["blue sky", "clouds"]);
    assert_eq!(fs::read_to_string(profile).unwrap(), ini);
}
#[test]
fn malformed_import_is_rejected() {
    let d = tempdir().unwrap();
    fs::write(d.path().join("favorites.json"), "{").unwrap();
    assert!(import_profile(&Settings::default(), d.path()).is_err())
}

#[test]
fn upgrade_preserves_existing_boards_and_keeps_new_sites_disabled() {
    let dir = tempdir().unwrap();
    let db = open_profile(dir.path()).unwrap();
    let mut settings = Settings::default();
    settings.boards.truncate(6);
    settings.boards[0].enabled = false;
    settings.boards[1].enabled = true;
    settings
        .boards
        .push(Board::custom("https://example.org", "dan").unwrap());
    save(&db, &settings).unwrap();
    let migrated = config(&db).unwrap();
    assert_eq!(migrated.boards.len(), 61);
    assert_eq!(migrated.boards.iter().filter(|b| b.enabled).count(), 2);
    assert_eq!(migrated.boards[6].base, "https://example.org");
    save(&db, &migrated).unwrap();
    assert_eq!(config(&db).unwrap().boards.len(), 61);
}
#[test]
fn gallery_references_are_never_downloaded_as_thumbnails() {
    let rows=parse("ArtStation","https://www.artstation.com","ArtStation",json!([{"id":77,"md5":"aBCd","preview_url":"/thumb.jpg","page_url":"/artwork/aBCd","has_gallery":true}])).unwrap();
    assert_eq!(rows[0].md5, "aBCd");
    assert!(rows[0].gallery && rows[0].url.is_empty());
    let d = tempdir().unwrap();
    let db = open_profile(d.path()).unwrap();
    let s = Settings {
        folder: d.path().display().to_string(),
        ..Default::default()
    };
    assert_eq!(enqueue(&db, &s, rows.into_iter()).unwrap(), 0);
}
#[test]
fn catalog_has_unique_hosts_and_credential_scopes() {
    let boards = framebird::adapters::builtins();
    let mut origins = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    for b in boards {
        assert!(origins.insert(b.base.clone()));
        assert!(ids.insert(b.credential_id()));
    }
    assert_eq!(origins.len(), 60);
}

#[test]
fn combined_post_filters_and_blacklist() {
    use framebird::filter::Filter;
    let d = tempdir().unwrap();
    let db = open_profile(d.path()).unwrap();
    let mut s = Settings::default();
    let mut p = post();
    p.width = "1200".into();
    p.height = "720".into();
    p.score = "16".into();
    p.rating = "s".into();
    p.date = "2026-03-01T02:00:00Z".into();
    let f = Filter {
        text:
            "Sky -rain width:1200..1600 score:>=16 date:>=2026-01-01 rating:safe site:demo ext:png"
                .into(),
        hide_saved: true,
        ..Default::default()
    };
    assert!(f.accepts(&p, &s, &db));
    s.blacklist = "sky rain\ncloud width:>900".into();
    assert!(!f.accepts(&p, &s, &db));
    s.blacklist = "sky rain".into();
    assert!(f.accepts(&p, &s, &db));
    enqueue(&db, &s, [p.clone()].into_iter()).unwrap();
    db.execute("UPDATE jobs SET state='Saved'", []).unwrap();
    assert!(!f.accepts(&p, &s, &db));
}

#[test]
fn reduced_file_requires_detail_lookup() {
    let rows = parse(
        "Demo",
        "https://example.org",
        "Gelbooru (0.2)",
        json!([{"id":8,"file_url":"/samples/a.png","preview_url":"/thumb.jpg"}]),
    )
    .unwrap();
    assert!(rows[0].url.is_empty());
    assert_eq!(rows[0].resolver, "Gelbooru (0.2)");
    assert!(rows[0].link.ends_with("id=8"));
}
fn statuses(sequence: &'static [(u16, u32)]) -> String {
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test", tcp.local_addr().unwrap());
    thread::spawn(move || {
        for (code, delay) in sequence {
            let (mut stream, _) = tcp.accept().unwrap();
            let mut buf = [0; 4096];
            let _ = stream.read(&mut buf).unwrap();
            write!(stream,"HTTP/1.1 {code} Test\r\nRetry-After: {delay}\r\nContent-Type: image/png\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndata").unwrap();
        }
    });
    url
}
#[test]
fn page_retry_is_limited_and_respects_retry_after() {
    let c = client().unwrap();
    for (seq, want) in [
        (&[(429, 0), (503, 0), (200, 0)][..], 200),
        (&[(429, 90)][..], 429),
        (&[(401, 0)][..], 401),
        (&[(403, 0)][..], 403),
        (&[(502, 0), (502, 0), (502, 0)][..], 502),
    ] {
        assert_eq!(
            page_request(c.get(statuses(seq)))
                .unwrap()
                .status()
                .as_u16(),
            want
        );
    }
}
#[test]
fn partial_content_does_not_become_a_saved_image() {
    let d = tempdir().unwrap();
    let mut j = job(d.path());
    j.p.url = statuses(&[(206, 0)]);
    assert!(download(&client().unwrap(), &j, &false.into()).is_err());
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}
#[test]
fn gallery_filename_keeps_position_and_count() {
    let mut p = post();
    p.gallery_position = 2;
    p.gallery_count = 11;
    assert_eq!(
        filename(&p, "%gallery.position%_of_%gallery.count%.%ext%").unwrap(),
        Path::new("2_of_11.png")
    );
}
