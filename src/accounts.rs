use crate::source::Board;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
#[derive(Default, Serialize, Deserialize)]
pub struct Credentials {
    pub user: String,
    pub key: String,
    pub token: String,
}
impl Board {
    fn entry(&self) -> Result<keyring::Entry> {
        Ok(keyring::Entry::new("Framebird", &self.credential_id())?)
    }
    // Read credentials saved by earlier installations without copying secrets.
    #[cfg(windows)]
    fn legacy_entry(&self) -> Result<keyring::Entry> {
        Ok(keyring::Entry::new("Grabber RS", &self.credential_id())?)
    }
    pub fn credentials(&self) -> Result<Credentials> {
        let id = self.credential_id();
        let mut a: Credentials = match self.entry()?.get_password() {
            Ok(s) => serde_json::from_str(&s)?,
            // A Linux desktop may not have a Secret Service provider (e.g. a
            // minimal window manager). Anonymous and environment-based searches
            // must still work. Saving and deleting always report keyring errors.
            #[cfg(target_os = "linux")]
            Err(
                keyring::Error::NoEntry
                | keyring::Error::PlatformFailure(_)
                | keyring::Error::NoStorageAccess(_),
            ) => Credentials::default(),
            #[cfg(windows)]
            Err(keyring::Error::NoEntry) => match self.legacy_entry()?.get_password() {
                Ok(s) => serde_json::from_str(&s)?,
                Err(keyring::Error::NoEntry) => Credentials::default(),
                Err(e) => return Err(e.into()),
            },
            Err(e) => return Err(e.into()),
        };
        for (name, v) in [
            ("USER", &mut a.user),
            ("KEY", &mut a.key),
            ("TOKEN", &mut a.token),
        ] {
            if let Ok(s) = std::env::var(format!("FRAMEBIRD_{name}_{id}"))
                .or_else(|_| std::env::var(format!("GRABBER_{name}_{id}")))
            {
                *v = s
            }
        }
        Ok(a)
    }
    pub fn save_account(&self, a: &Credentials) -> Result<()> {
        ensure!(
            !a.key.trim().is_empty() || !a.token.trim().is_empty(),
            "Enter an API key or access token"
        );
        self.entry()?.set_password(&serde_json::to_string(a)?)?;
        Ok(())
    }
    pub fn forget(&self) -> Result<()> {
        let entries = [
            #[cfg(windows)]
            self.legacy_entry()?,
            self.entry()?,
        ];
        for entry in entries {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    pub fn hint(&self) -> &'static str {
        match self.kind.as_str() {
            "dapi" | "Gelbooru (0.2)" => "Use your numeric user ID and API key.",
            "e" | "E621" | "dan" | "Danbooru (2.0)" => "Use your username and API key if required.",
            "Mastodon" => {
                "Use a read access token to search. Some servers allow a blank public feed."
            }
            "Pixiv" | "Twitter" => "Requires an authorized API access token.",
            "Tumblr" => "Use an API key and search for a single tag.",
            "WallHaven" => "Optional API key. Try landscape rating:safe.",
            "ArtStation" => "Leave search blank for recent projects, or enter user:artist.",
            "Reddit" => "Try subreddit:EarthPorn. OAuth access may be required.",
            "Szurubooru" => "Use a personal access token with your username.",
            _ => "Availability depends on the site's public API and session requirements.",
        }
    }
}
