//! Token acquisition.
//!
//! Kept behind [`TokenSource`] so the mechanism can be replaced without touching
//! any caller. Today that mechanism is the OAuth Device Authorization Grant
//! (RFC 8628), chosen because the password grant cannot answer a second factor
//! and is captcha-gated, and because the device flow means this process never
//! receives the account password at all.
//!
//! # Verification status
//!
//! The request and response shapes here come from a reference implementation,
//! not from a live run against this client id. Two things are **unverified**
//! until someone exercises them against a real account:
//!
//! - Whether the `refresh_token` the token endpoint returns actually works for
//!   this client, and what `expires_in` really is. If refresh does not work,
//!   sign-in becomes periodic rather than durable. Nothing here refreshes yet,
//!   so the failure mode today is an expired token discarded at restore.
//! - Whether a signed-in free-tier account receives full tracks or previews.
//!   [`crate::PlaybackLimit`] reads the response fields either way, so this does
//!   not change the code — only what a constraint notice should say.

mod device_flow;

pub use device_flow::DeviceFlow;

use std::fmt;
use std::future::Future;
use std::time::Duration;

use crate::error::ApiError;
use crate::token::AccessToken;

/// What the user must be shown, plus how to poll for their confirmation.
#[derive(Clone)]
pub struct DeviceGrant {
    /// Identifies this sign-in attempt to the service. Not shown to the user.
    device_code: String,
    /// The short code the user types into the verification page.
    pub user_code: String,
    /// Where the user confirms the request.
    pub verification_url: String,
    /// The minimum gap between polls, as dictated by the server.
    pub interval: Duration,
    /// How long the request stays confirmable.
    pub expires_in: Duration,
}

impl DeviceGrant {
    pub fn device_code(&self) -> &str {
        &self.device_code
    }
}

/// Redacts the device code: it is a bearer-equivalent for the pending grant.
impl fmt::Debug for DeviceGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceGrant")
            .field("device_code", &"<redacted>")
            .field("user_code", &self.user_code)
            .field("verification_url", &self.verification_url)
            .field("interval", &self.interval)
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

/// The outcome of a single poll.
#[derive(Debug, Clone)]
pub enum GrantStatus {
    /// The user has not confirmed yet. This is not an error.
    Pending,
    Granted(AccessToken),
}

/// How a token is obtained.
pub trait TokenSource {
    /// Start sign-in.
    fn begin(&self) -> impl Future<Output = Result<DeviceGrant, ApiError>>;

    /// Ask once whether the user has confirmed. A pending confirmation comes
    /// back as [`GrantStatus::Pending`] rather than as an error, because waiting
    /// is the expected case for most of this flow's duration.
    fn poll_once(&self, grant: &DeviceGrant)
    -> impl Future<Output = Result<GrantStatus, ApiError>>;

    /// Poll until the user confirms, the grant expires, or the request fails.
    ///
    /// `sleep` is supplied by the caller so this crate stays executor-agnostic —
    /// GPUI's timer in the app, tokio's in tests. The wait is always the
    /// server-supplied [`DeviceGrant::interval`]; nothing here polls faster.
    fn poll_until_granted<S, F>(
        &self,
        grant: &DeviceGrant,
        sleep: S,
    ) -> impl Future<Output = Result<AccessToken, ApiError>>
    where
        S: Fn(Duration) -> F,
        F: Future<Output = ()>,
    {
        async move {
            let mut waited = Duration::ZERO;

            loop {
                sleep(grant.interval).await;
                waited += grant.interval;

                match self.poll_once(grant).await? {
                    GrantStatus::Granted(token) => return Ok(token),
                    // Expiry is its own outcome, distinct from a rejection, so
                    // the UI can offer "start again" rather than "wrong login".
                    GrantStatus::Pending if waited >= grant.expires_in => {
                        return Err(ApiError::AuthorizationExpired);
                    }
                    GrantStatus::Pending => {}
                }
            }
        }
    }
}
