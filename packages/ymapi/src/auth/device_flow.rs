use std::time::Duration;

use serde::Deserialize;

use super::{DeviceGrant, GrantStatus, TokenSource};
use crate::config::Config;
use crate::error::ApiError;
use crate::token::AccessToken;

const DEVICE_CODE_URL: &str = "https://oauth.yandex.ru/device/code";
const TOKEN_URL: &str = "https://oauth.yandex.ru/token";

/// Used when the service does not supply an interval. Polling faster than the
/// server asks for is how a client gets rate-limited.
const FALLBACK_INTERVAL: Duration = Duration::from_secs(5);

/// The OAuth Device Authorization Grant against `oauth.yandex.ru`.
///
/// The user confirms in Yandex's own web UI, which is what makes this survive a
/// second-factor challenge: the challenge happens there, not here.
pub struct DeviceFlow {
    http: reqwest::Client,
    config: Config,
    device_id: String,
}

impl DeviceFlow {
    pub fn new(config: Config) -> Self {
        Self::with_client(reqwest::Client::new(), config)
    }

    pub fn with_client(http: reqwest::Client, config: Config) -> Self {
        Self {
            http,
            config,
            device_id: random_device_id(),
        }
    }

    /// Stable for the lifetime of this flow, which is what the service expects
    /// across the `device/code` call and every subsequent poll.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }
}

impl TokenSource for DeviceFlow {
    /// Dispatched onto this crate's network runtime, so the returned future is
    /// safe to await on GPUI's executor.
    async fn begin(&self) -> Result<DeviceGrant, ApiError> {
        let http = self.http.clone();
        let client_id = self.config.client_id.clone();
        let device_id = self.device_id.clone();
        let device_name = self.config.device_name.clone();

        crate::runtime::run(async move {
            request_device_code(http, client_id, device_id, device_name).await
        })
        .await?
    }

    async fn poll_once(&self, grant: &DeviceGrant) -> Result<GrantStatus, ApiError> {
        let http = self.http.clone();
        let device_code = grant.device_code().to_string();
        let client_id = self.config.client_id.clone();
        let client_secret = self.config.expose_client_secret().to_string();

        crate::runtime::run(async move {
            request_token(http, device_code, client_id, client_secret).await
        })
        .await?
    }
}

async fn request_device_code(
    http: reqwest::Client,
    client_id: String,
    device_id: String,
    device_name: String,
) -> Result<DeviceGrant, ApiError> {
    let response = http
        .post(DEVICE_CODE_URL)
        .form(&[
            ("client_id", client_id.as_str()),
            ("device_id", device_id.as_str()),
            ("device_name", device_name.as_str()),
        ])
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(oauth_error(response).await);
    }

    let body: DeviceCodeResponse = response.json().await?;

    Ok(DeviceGrant {
        device_code: body.device_code,
        user_code: body.user_code,
        verification_url: body.verification_url,
        interval: body.interval.map_or(FALLBACK_INTERVAL, Duration::from_secs),
        expires_in: Duration::from_secs(body.expires_in.unwrap_or(600)),
    })
}

async fn request_token(
    http: reqwest::Client,
    device_code: String,
    client_id: String,
    client_secret: String,
) -> Result<GrantStatus, ApiError> {
    let response = http
        .post(TOKEN_URL)
        .form(&[
            ("grant_type", "device_code"),
            ("code", device_code.as_str()),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
        ])
        .send()
        .await?;

    if response.status().is_success() {
        let body: TokenResponse = response.json().await?;
        return Ok(GrantStatus::Granted(AccessToken::new(body.access_token)));
    }

    match oauth_error(response).await {
        // Not an error: the user simply has not confirmed yet.
        ApiError::Service(name) if name == "authorization_pending" => Ok(GrantStatus::Pending),
        // The service asking us to back off is still "keep waiting". The
        // caller already paces itself by the server-supplied interval.
        ApiError::Service(name) if name == "slow_down" => Ok(GrantStatus::Pending),
        other => Err(other),
    }
}

/// Read an OAuth error body and map it onto our taxonomy.
///
/// Unrecognised errors come back as [`ApiError::Service`] carrying the raw
/// `error` name, which is what lets `poll_once` match on the two names that mean
/// "keep waiting".
async fn oauth_error(response: reqwest::Response) -> ApiError {
    let status = response.status();

    let Ok(body) = response.json::<OAuthErrorResponse>().await else {
        return ApiError::Service(status.to_string());
    };

    match body.error.as_str() {
        "authorization_expired" | "expired_token" => ApiError::AuthorizationExpired,
        "access_denied" => ApiError::Denied,
        "invalid_grant" => ApiError::BadCredentials,
        "invalid_client" | "unauthorized_client" => ApiError::Configuration(
            "the OAuth client was rejected — check YM_CLIENT_ID and YM_CLIENT_SECRET".to_string(),
        ),
        other => ApiError::Service(other.to_string()),
    }
}

/// 128 bits of entropy without a `rand` dependency.
///
/// `RandomState` seeds each hasher from the OS, so two freshly built hashers
/// yield independent values. This only needs to be unguessable and unique per
/// sign-in attempt, not cryptographically strong.
fn random_device_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher as _, Hasher as _};

    let high = RandomState::new().build_hasher().finish();
    let low = RandomState::new().build_hasher().finish();

    format!("{high:016x}{low:016x}")
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_url: String,
    interval: Option<u64>,
    expires_in: Option<u64>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct OAuthErrorResponse {
    error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_are_unique_and_the_right_shape() {
        let a = random_device_id();
        let b = random_device_id();

        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
        // Yandex accepts 6-50 characters for device_id.
        assert!((6..=50).contains(&a.len()));
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn the_grant_debug_does_not_leak_the_device_code() {
        let grant = DeviceGrant {
            device_code: "super-secret-device-code".to_string(),
            user_code: "abcd-efgh".to_string(),
            verification_url: "https://ya.ru/device".to_string(),
            interval: Duration::from_secs(5),
            expires_in: Duration::from_secs(300),
        };

        let rendered = format!("{grant:?}");

        assert!(!rendered.contains("super-secret-device-code"));
        // The user code is not a secret — it is meant to be displayed.
        assert!(rendered.contains("abcd-efgh"));
    }

    /// The polling loop must stop at the grant's expiry rather than spinning
    /// forever, and must report expiry distinctly from a rejection.
    #[tokio::test]
    async fn polling_stops_at_expiry() {
        struct NeverConfirms;

        impl TokenSource for NeverConfirms {
            async fn begin(&self) -> Result<DeviceGrant, ApiError> {
                unreachable!("not exercised by this test")
            }

            async fn poll_once(&self, _: &DeviceGrant) -> Result<GrantStatus, ApiError> {
                Ok(GrantStatus::Pending)
            }
        }

        let grant = DeviceGrant {
            device_code: String::new(),
            user_code: String::new(),
            verification_url: String::new(),
            interval: Duration::from_secs(5),
            expires_in: Duration::from_secs(15),
        };

        let waits = std::cell::RefCell::new(Vec::new());
        let result = NeverConfirms
            .poll_until_granted(&grant, |d| {
                waits.borrow_mut().push(d);
                std::future::ready(())
            })
            .await;

        assert!(matches!(result, Err(ApiError::AuthorizationExpired)));
        // Three polls at the server-supplied interval, then expiry — never
        // faster than the interval, and never past the deadline.
        assert_eq!(waits.borrow().len(), 3);
        assert!(
            waits.borrow().iter().all(|d| *d == grant.interval),
            "polled at an interval the server did not ask for"
        );
    }

    #[tokio::test]
    async fn a_confirmed_grant_yields_a_token() {
        struct ConfirmsOnThirdPoll {
            polls: std::cell::Cell<u32>,
        }

        impl TokenSource for ConfirmsOnThirdPoll {
            async fn begin(&self) -> Result<DeviceGrant, ApiError> {
                unreachable!("not exercised by this test")
            }

            async fn poll_once(&self, _: &DeviceGrant) -> Result<GrantStatus, ApiError> {
                self.polls.set(self.polls.get() + 1);

                if self.polls.get() < 3 {
                    Ok(GrantStatus::Pending)
                } else {
                    Ok(GrantStatus::Granted(AccessToken::new("granted-token")))
                }
            }
        }

        let grant = DeviceGrant {
            device_code: String::new(),
            user_code: String::new(),
            verification_url: String::new(),
            interval: Duration::from_secs(1),
            expires_in: Duration::from_secs(600),
        };

        let source = ConfirmsOnThirdPoll {
            polls: std::cell::Cell::new(0),
        };
        let token = source
            .poll_until_granted(&grant, |_| std::future::ready(()))
            .await
            .expect("the grant was confirmed");

        assert_eq!(token.expose(), "granted-token");
    }
}
