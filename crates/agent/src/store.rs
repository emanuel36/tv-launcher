//! Asks Steam's servers for names and images. Only ids and names of games are sent.

use std::time::Duration;

use serde_json::{Value, json};
use ureq::tls::{TlsConfig, TlsProvider};

const ASSETS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1";
const SEARCH: &str = "https://store.steampowered.com/api/storesearch/";
const IMAGES: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";
const TIMEOUT: Duration = Duration::from_secs(15);
const LARGEST: u64 = 20 << 20;

/// The server did not answer, or not as expected. It is worth asking again later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreachable;

pub type Answer<T> = Result<T, Unreachable>;

/// Addresses of the images of a game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assets {
    pub cover: Option<String>,
    pub hero: Option<String>,
}

/// Where names and images come from.
pub trait Store: Send {
    /// The images of a game in Steam, by its id there.
    fn assets(&self, app: u32) -> Answer<Assets>;
    /// Games with a similar name, as ids and names.
    fn search(&self, term: &str) -> Answer<Vec<(u32, String)>>;
    /// The content of an address, or `None` if there is nothing there.
    fn download(&self, url: &str) -> Answer<Option<Vec<u8>>>;
}

/// Never reaches anything.
pub struct Offline;

impl Store for Offline {
    fn assets(&self, _: u32) -> Answer<Assets> {
        Err(Unreachable)
    }

    fn search(&self, _: &str) -> Answer<Vec<(u32, String)>> {
        Err(Unreachable)
    }

    fn download(&self, _: &str) -> Answer<Option<Vec<u8>>> {
        Err(Unreachable)
    }
}

/// Steam's servers.
pub struct Online(ureq::Agent);

impl Default for Online {
    fn default() -> Self {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .https_only(true)
            // Only the servers above are ever asked.
            .max_redirects(0)
            .tls_config(tls)
            .build();
        Self(config.into())
    }
}

impl Online {
    fn json(&self, url: &str, query: &[(&str, &str)]) -> Answer<Value> {
        let request = self.0.get(url).query_pairs(query.iter().copied());
        let mut answer = request.call().map_err(|_| Unreachable)?;
        let text = answer.body_mut().with_config().limit(LARGEST).read_to_vec();
        serde_json::from_slice(&text.map_err(|_| Unreachable)?).map_err(|_| Unreachable)
    }
}

impl Store for Online {
    fn assets(&self, app: u32) -> Answer<Assets> {
        let question = json!({
            "ids": [{ "appid": app }],
            "context": { "language": "english", "country_code": "US" },
            "data_request": { "include_assets": true },
        });
        let answer = self.json(ASSETS, &[("input_json", &question.to_string())])?;
        Ok(read_assets(&answer["response"]["store_items"][0]["assets"]))
    }

    fn search(&self, term: &str) -> Answer<Vec<(u32, String)>> {
        let answer = self.json(SEARCH, &[("term", term), ("cc", "US"), ("l", "english")])?;
        let items = answer["items"].as_array().ok_or(Unreachable)?;
        Ok(items
            .iter()
            .filter_map(|item| {
                let id = item["id"].as_u64()?.try_into().ok()?;
                Some((id, item["name"].as_str()?.to_owned()))
            })
            .collect())
    }

    fn download(&self, url: &str) -> Answer<Option<Vec<u8>>> {
        let mut answer = match self.0.get(url).call() {
            Ok(answer) => answer,
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(_) => return Err(Unreachable),
        };
        let data = answer.body_mut().with_config().limit(LARGEST).read_to_vec();
        data.map(Some).map_err(|_| Unreachable)
    }
}

/// Picks the largest version of each image.
fn read_assets(assets: &Value) -> Assets {
    let address = |names: [&str; 2]| {
        let file = names.iter().find_map(|name| assets[name].as_str())?;
        let place = assets["asset_url_format"]
            .as_str()?
            .replace("${FILENAME}", file);
        Some(format!("{IMAGES}{place}"))
    };
    Assets {
        cover: address(["library_capsule_2x", "library_capsule"]),
        hero: address(["library_hero_2x", "library_hero"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_largest_images() {
        let assets = json!({
            "asset_url_format": "steam/apps/7/${FILENAME}?t=1",
            "library_capsule": "small.jpg",
            "library_capsule_2x": "abc/large.jpg",
            "library_hero": "hero.jpg",
        });
        let found = read_assets(&assets);
        assert_eq!(
            found.cover,
            Some(format!("{IMAGES}steam/apps/7/abc/large.jpg?t=1"))
        );
        assert_eq!(
            found.hero,
            Some(format!("{IMAGES}steam/apps/7/hero.jpg?t=1"))
        );
        assert_eq!(read_assets(&Value::Null), Assets::default());
    }
}
