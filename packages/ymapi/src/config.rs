use anyhow::{Context, Result};
use std::env;

/// Public API host. Not a secret, so it keeps a compiled-in default.
pub const DEFAULT_BASE_URL: &str = "https://api.music.yandex.net:443";

pub struct Config {
    pub base_url: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Config {
    /// Build a config from explicit values. Prefer [`Config::from_env`] in app code.
    pub fn new(base_url: Option<&str>, client_id: &str, client_secret: &str) -> Self {
        Self {
            base_url: base_url.unwrap_or(DEFAULT_BASE_URL).to_string(),
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
        }
    }

    /// Read credentials from the environment, loading `.env` first if one exists.
    ///
    /// `YM_CLIENT_ID` and `YM_CLIENT_SECRET` are required; `YM_BASE_URL` is optional.
    /// Nothing is compiled into the binary — see `.env.example`.
    pub fn from_env() -> Result<Self> {
        // Missing .env is fine: the vars may come from the real environment.
        let _ = dotenvy::dotenv();

        Ok(Self {
            base_url: env::var("YM_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.to_string()),
            client_id: require("YM_CLIENT_ID")?,
            client_secret: require("YM_CLIENT_SECRET")?,
        })
    }
}

fn require(key: &str) -> Result<String> {
    env::var(key).with_context(|| format!("{key} is not set - copy .env.example to .env"))
}

pub fn get_config() -> Result<Config> {
    Config::from_env()
}
