use std::fmt;

/// An OAuth access token.
///
/// `Debug` and `Display` are written by hand and redact the secret. A *derived*
/// `Debug` on a type like this is exactly how tokens end up in log files, so the
/// derive is deliberately absent and the tests below hold it that way.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken(String);

impl AccessToken {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The raw token. Named to make every call site read as a decision.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessToken(<redacted>)")
    }
}

impl fmt::Display for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "y0_AgAAAABsecretvalue";

    #[test]
    fn debug_does_not_leak_the_token() {
        let token = AccessToken::new(SECRET);
        let rendered = format!("{token:?}");

        assert!(!rendered.contains(SECRET));
        assert_eq!(rendered, "AccessToken(<redacted>)");
    }

    #[test]
    fn display_does_not_leak_the_token() {
        let token = AccessToken::new(SECRET);

        assert!(!format!("{token}").contains(SECRET));
    }

    /// A token nested inside another type must not leak either — that is the
    /// case a hand-written `Debug` on the outer type usually forgets.
    #[test]
    fn nested_debug_does_not_leak_the_token() {
        #[derive(Debug)]
        struct Session {
            // Read only through the derived `Debug`, which dead-code analysis
            // deliberately ignores — that is exactly what this test exercises.
            #[allow(dead_code)]
            token: AccessToken,
        }

        let session = Session {
            token: AccessToken::new(SECRET),
        };

        assert!(!format!("{session:?}").contains(SECRET));
    }

    #[test]
    fn blank_tokens_are_detected() {
        assert!(AccessToken::new("   ").is_blank());
        assert!(!AccessToken::new(SECRET).is_blank());
    }
}
