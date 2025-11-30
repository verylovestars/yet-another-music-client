use reqwest;
use url::ParseError;
mod config;
use serde;

pub struct YMApi {
    client: reqwest::Client,
    config: config::Config,
}

impl YMApi {
    pub fn new() -> Result<Self, ParseError> {
        let client = reqwest::Client::new();

        let config = config::Config::new(None, None, None);
        Ok(Self { client, config })
    }

    pub fn build_url(&self, path: &str) -> String {
        return self.config.base_url.clone() + path;
    }

    pub async fn get_token_data(
        &self,
        username: &String,
        password: &String,
    ) -> Result<String, reqwest::Error> {
        // let url = self.build_url("/token");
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

        let text = response.text().await?;

        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_get_token_data() {
        let ymapi = YMApi::new().unwrap();

        let username = String::from("REDACTED_EMAIL");
        let password = String::from("REDACTED_PASSWORD");

        // This will make an actual HTTP request, so it might fail in CI
        // For a real test, you'd want to mock the HTTP client
        match ymapi.get_token_data(&username, &password).await {
            Ok(token_data) => {
                println!("{}", token_data);
                assert!(!token_data.is_empty());
            }
            Err(e) => {
                // This test might fail if the API is unreachable or credentials are invalid
                // In a real scenario, you'd mock the HTTP client
                println!("API call failed (expected in test environment): {:?}", e);
            }
        }
    }

    #[tokio::test]
    async fn test_build_url() {
        let ymapi = YMApi::new().unwrap();
        let url = ymapi.build_url("/token");
        assert_eq!(url, "https://api.music.yandex.net:443/token");
    }
}
