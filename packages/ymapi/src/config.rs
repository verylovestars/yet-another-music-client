pub struct Config {
    pub base_url: String,
    pub client_id: String,
    pub client_secret: String,
}

impl Config {
    pub fn new(
        base_url: Option<&String>,
        client_id: Option<&String>,
        client_secret: Option<&String>,
    ) -> Self {
        Self {
            base_url: if let Some(base_url) = base_url {
                base_url.to_string()
            } else {
                "https://api.music.yandex.net:443".to_string()
            },
            client_id: if let Some(client_id) = client_id {
                client_id.to_string()
            } else {
                "REDACTED_CLIENT_ID".to_string()
            },
            client_secret: if let Some(client_secret) = client_secret {
                client_secret.to_string()
            } else {
                "REDACTED_CLIENT_SECRET".to_string()
            },
        }
    }
}

pub fn get_config() -> Config {
    Config::new(None, None, None)
}
