use std::env;
use std::fmt;

use crate::error::ApiError;

/// The name shown to the user on Yandex's device-confirmation page.
pub const DEFAULT_DEVICE_NAME: &str = "Music (desktop)";

/// OAuth client configuration.
///
/// The `client_id`/`client_secret` pair the device flow needs is the public
/// Yandex Music client pair that every third-party client in this ecosystem
/// reuses. It is not a secret — but it is not compiled in either, because Yandex
/// can rotate it and a rotation should be a `.env` edit rather than a release.
///
/// The user's account password is a different matter: with the device flow this
/// process never receives it at all.
///
/// There is no API host setting. `yandex-music` compiles its own host in, so an
/// override here would be configuration nothing could honour.
#[derive(Clone)]
pub struct Config {
    pub client_id: String,
    client_secret: String,
    pub device_name: String,
}

impl Config {
    /// Build a config from explicit values. Prefer [`Config::from_env`] in app code.
    pub fn new(client_id: &str, client_secret: &str) -> Self {
        Self {
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            device_name: DEFAULT_DEVICE_NAME.to_string(),
        }
    }

    /// Read configuration from the environment, loading `.env` first if present.
    ///
    /// `YM_CLIENT_ID` and `YM_CLIENT_SECRET` are required; `YM_DEVICE_NAME` is
    /// optional. Nothing is compiled into the binary — see `.env.example`.
    pub fn from_env() -> Result<Self, ApiError> {
        // A missing .env is fine: the vars may come from the real environment.
        let _ = dotenvy::dotenv();

        Ok(Self {
            client_id: require("YM_CLIENT_ID")?,
            client_secret: require("YM_CLIENT_SECRET")?,
            device_name: env::var("YM_DEVICE_NAME")
                .unwrap_or_else(|_| DEFAULT_DEVICE_NAME.to_string()),
        })
    }

    /// The OAuth client secret. Named so each call site reads as a decision, and
    /// kept private so it cannot be reached by a struct literal.
    pub fn expose_client_secret(&self) -> &str {
        &self.client_secret
    }
}

/// Hand-written so the secret is redacted. A derive here would print it.
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("device_name", &self.device_name)
            .finish()
    }
}

fn require(key: &str) -> Result<String, ApiError> {
    env::var(key).map_err(|_| {
        ApiError::Configuration(format!("{key} is not set — copy .env.example to .env"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_config_uses_the_default_device_name() {
        let config = Config::new("id", "secret");

        assert_eq!(config.device_name, DEFAULT_DEVICE_NAME);
        assert_eq!(config.client_id, "id");
    }

    #[test]
    fn debug_does_not_leak_the_client_secret() {
        let config = Config::new("id", "s3cr3t-client-secret");

        assert!(!format!("{config:?}").contains("s3cr3t-client-secret"));
    }
}
