use anyhow::Result;

mod config;

pub use config::{Config, DEFAULT_BASE_URL, get_config};

pub struct YMApi {
    client: reqwest::Client,
    config: Config,
}

impl YMApi {
    /// Build a client using credentials from the environment (see `.env.example`).
    pub fn new() -> Result<Self> {
        Ok(Self::with_config(Config::from_env()?))
    }

    pub fn with_config(config: Config) -> Self {
        Self {
            client: reqwest::Client::new(),
            config,
        }
    }

    pub fn build_url(&self, path: &str) -> String {
        self.config.base_url.clone() + path
    }

    pub async fn get_token_data(&self, username: &str, password: &str) -> Result<String> {
        let response = self
            .client
            .post("https://oauth.yandex.ru/token")
            .header("X-Yandex-Music-Client", "WindowsPhone/3.17")
            .header("User-Agent", "Windows 10")
            .form(&serde_json::json!({
                "grant_type": "password",
                "client_id": self.config.client_id,
                "client_secret": self.config.client_secret,
                "username": username,
                "password": password,
            }))
            .send()
            .await?;

        Ok(response.text().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_url() {
        let api = YMApi::with_config(Config::new(None, "test-id", "test-secret"));
        assert_eq!(
            api.build_url("/token"),
            "https://api.music.yandex.net:443/token"
        );
    }

    /// Live network test. Opt in with `cargo test -p ymapi -- --ignored` after
    /// setting YM_CLIENT_ID / YM_CLIENT_SECRET / YM_TEST_USERNAME / YM_TEST_PASSWORD.
    #[tokio::test]
    #[ignore = "hits the live Yandex OAuth endpoint and needs credentials"]
    async fn test_get_token_data() {
        let api = YMApi::new().expect("YM_CLIENT_ID / YM_CLIENT_SECRET must be set");

        let username = std::env::var("YM_TEST_USERNAME").expect("YM_TEST_USERNAME must be set");
        let password = std::env::var("YM_TEST_PASSWORD").expect("YM_TEST_PASSWORD must be set");

        let token_data = api
            .get_token_data(&username, &password)
            .await
            .expect("token request failed");

        assert!(!token_data.is_empty());
    }
}
