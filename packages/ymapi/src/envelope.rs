use serde::Deserialize;
use yandex_music::error::{ClientError, YandexMusicError};

use crate::error::ApiError;

/// The `{ result, error }` envelope every Music API endpoint answers in.
///
/// Modelled rather than assumed, and modelled **once**: the service reports an
/// unusable token as `{"error": {"name": "session-expired"}}` rather than with a
/// distinct HTTP status, so an endpoint that dropped the envelope would turn an
/// expired session into a generic "could not load" with a retry that can never
/// succeed. Two endpoints in this crate read `landing3` and two more read the
/// detail bodies; a second hand-written copy of this shape is a second place to
/// get that mapping wrong.
///
/// Generic over the payload rather than over the reduction: the envelope's job
/// ends at handing back a `result`, and what a `result` reduces to differs per
/// endpoint.
#[derive(Debug, Deserialize)]
pub(crate) struct Envelope<T> {
    #[serde(default = "Option::default")]
    result: Option<T>,
    #[serde(default = "Option::default")]
    error: Option<YandexMusicError>,
}

impl<T> Envelope<T> {
    /// The payload, or the failure the service reported.
    ///
    /// An `error` wins over a `result`, and is converted through the vendor's own
    /// [`ClientError`] so the `session-expired` and `not-authorized` mappings stay
    /// written exactly once, in `From<ClientError> for ApiError`
    /// (`error.rs:63-81`). Rebuilding that match here would be a second place to
    /// update when the service renames an error.
    ///
    /// A 200 carrying neither a result nor an error is not something to guess
    /// about. The vendor's client calls this `MissingResult`
    /// (`yandex-music-0.7.0/src/client/request.rs:171-177`) and so does this;
    /// `subject` only names which request it was, so the message a user's retry
    /// button sits under says something.
    /// An envelope built by hand, for the reduction tests that drive the wire
    /// structs directly rather than through a captured body.
    #[cfg(test)]
    pub(crate) fn for_test(result: Option<T>, error: Option<YandexMusicError>) -> Self {
        Self { result, error }
    }

    pub(crate) fn into_result(self, subject: &str) -> Result<T, ApiError> {
        if let Some(error) = self.error {
            return Err(ApiError::from(ClientError::YandexMusicError { error }));
        }

        self.result
            .ok_or_else(|| ApiError::Service(format!("{subject} answered with no result")))
    }
}

/// The trimmed value, or `None` when there is nothing left of it.
///
/// One helper for every id, title, subtitle and cover path this crate reduces,
/// because the service expresses "absent" as an omitted key, as `null` and as
/// `""` interchangeably, and only the first two reach a caller as `None`.
pub(crate) fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Payload;

    #[test]
    fn a_reported_error_wins_over_a_result() {
        let envelope: Envelope<Payload> = Envelope {
            result: Some(Payload),
            error: Some(YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        };

        assert!(matches!(
            envelope.into_result("the feed"),
            Err(ApiError::Expired)
        ));
    }

    /// Guessing emptiness would silently replace real content with a fallback
    /// rendering that looks deliberate.
    #[test]
    fn an_envelope_with_nothing_in_it_is_a_service_error() {
        let envelope: Envelope<Payload> = Envelope {
            result: None,
            error: None,
        };

        let error = envelope.into_result("the landing feed").unwrap_err();
        assert!(matches!(&error, ApiError::Service(message) if message.contains("landing feed")));
    }

    #[test]
    fn blankness_is_absence_however_the_service_spells_it() {
        assert_eq!(non_blank(None), None);
        assert_eq!(non_blank(Some("")), None);
        assert_eq!(non_blank(Some("  \n ")), None);
        assert_eq!(non_blank(Some("  Дежавю ")).as_deref(), Some("Дежавю"));
    }
}
