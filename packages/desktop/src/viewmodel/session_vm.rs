use std::sync::Arc;

use gpui::{App, Context, Entity, Global, Task};
use ymapi::{
    AccessToken, AuthFailure, Config, DeviceFlow, PlaybackLimit, TokenSource, TokenStore, YMApi,
};

use crate::model::{Account, PlaybackNotice, Session};

/// The session, and every command that moves it.
///
/// Read by the navbar avatar, the account menu, Collections and the player, so
/// it is an entity rather than a field on any one of them.
pub struct SessionVm {
    session: Session,
    /// Whether the token reached the keychain. Sign-in completes either way —
    /// a keychain that will not take the token costs persistence, not the
    /// session.
    persisted: bool,
    /// What the player may do with the track it is holding, once the API has
    /// been asked. `None` means no track is loaded — this change ships no
    /// content, so it is `None` throughout.
    playback_limit: Option<PlaybackLimit>,
    /// Held so the work is not cancelled: dropping a `Task` cancels it
    /// immediately. Reassigning cancels the previous attempt, which is exactly
    /// the latest-wins behaviour a second click on **Login** should have.
    task: Option<Task<()>>,
}

impl Default for SessionVm {
    fn default() -> Self {
        Self {
            session: Session::Anonymous,
            persisted: false,
            playback_limit: None,
            task: None,
        }
    }
}

impl SessionVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn is_authenticated(&self) -> bool {
        self.session.is_authenticated()
    }

    /// Whether the session will survive a restart. `false` while anonymous, and
    /// `false` when the keychain refused the token.
    pub fn is_persisted(&self) -> bool {
        self.persisted
    }

    /// The bound account's token, for a command that has to issue an
    /// account-bound request.
    ///
    /// Crate-internal by the model's own rule — `Account::token` is
    /// `pub(crate)` — and never rendered.
    pub(crate) fn account_token(&self) -> Option<AccessToken> {
        self.session
            .account()
            .map(|account| account.token().clone())
    }

    /// The initials the rail avatar draws, or `None` when there is no account to
    /// derive them from.
    pub fn account_initials(&self) -> Option<String> {
        self.session.initials()
    }

    /// The label to show in the account menu, when there is one.
    pub fn account_label(&self) -> Option<&str> {
        self.session.account().and_then(|a| a.summary().label())
    }

    /// The bound account's login, trimmed, or `None` when there is not one to
    /// use.
    ///
    /// Distinct from [`Self::account_label`], which falls back through the
    /// display name and exists to be *read*: this one is the account's
    /// identifier in a public URL, so a display name would compose an address
    /// that does not resolve. Blank is rejected here rather than at the call
    /// site because `AccountSummary` documents that the service returns `""`
    /// for an account that never named itself.
    pub fn account_login(&self) -> Option<&str> {
        self.session
            .account()
            .and_then(|account| account.summary().login.as_deref())
            .map(str::trim)
            .filter(|login| !login.is_empty())
    }

    /// Whether the bound account holds Plus, `false` in every other state.
    ///
    /// The only subscription fact the API supplies: `AccountSummary` carries
    /// `has_plus` and nothing else about the subscription — no tier, no expiry —
    /// so nothing that renders may imply more than this boolean.
    pub fn has_plus(&self) -> bool {
        self.session.has_plus()
    }

    /// What to tell the user about playback, or `None` when nothing constrains
    /// it.
    ///
    /// With a track loaded this is the limit the API reported. Without one — the
    /// case throughout this change, which ships no content — an anonymous
    /// session still gets the standing constraint, stated without a duration
    /// because no response has supplied one.
    pub fn playback_notice(&self) -> Option<PlaybackNotice> {
        match self.playback_limit {
            Some(limit) => PlaybackNotice::for_limit(limit, self.is_authenticated()),
            None => PlaybackNotice::for_session(self.is_authenticated()),
        }
    }

    // --- Commands ---------------------------------------------------------

    /// Restore a previously stored token.
    ///
    /// Deliberately does *not* enter `Authenticating`: restoration is not
    /// something the user asked for, so it must not put the UI into a signing-in
    /// state and must not raise an error if the stored token has been revoked.
    /// The main screen paints first and this settles behind it.
    pub fn restore(&mut self, cx: &mut Context<Self>) {
        self.task = Some(cx.spawn(async move |this, cx| {
            // The keychain read is blocking and may prompt, so it never runs on
            // the main thread. A background spawn gets no context at all, which
            // is why the token has to come back before anything is applied.
            let stored = cx
                .background_executor()
                .spawn(async { TokenStore::load().ok().flatten() })
                .await;

            let Some(token) = stored else {
                return;
            };

            let restored = validate(token).await;

            this.update(cx, |this, cx| {
                match restored {
                    Some(account) => {
                        this.session = Session::Authenticated(account);
                        this.persisted = true;
                    }
                    // Rejected. Discard it, settle in Anonymous, and say
                    // nothing: the user did not ask for this.
                    None => {
                        this.session = Session::Anonymous;
                        this.persisted = false;
                        cx.background_executor()
                            .spawn(async { TokenStore::clear().ok() })
                            .detach();
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Begin the device-authorization sign-in.
    ///
    /// The pending state is set and notified *before* anything awaits, so the
    /// menu can show progress immediately.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.session.begin_sign_in() else {
            // Already signing in, or already signed in. Not an error.
            return;
        };

        self.session = pending;
        cx.notify();

        let config = match Config::from_env() {
            Ok(config) => config,
            Err(error) => {
                self.settle_failure((&error).into(), cx);
                return;
            }
        };

        self.task = Some(cx.spawn(async move |this, cx| {
            // Shared rather than moved, because the same flow has to survive
            // both the opening request and every poll after it.
            let flow = Arc::new(DeviceFlow::new(config));

            let grant = match flow.begin().await {
                Ok(grant) => grant,
                Err(error) => {
                    apply_failure(&this, cx, (&error).into());
                    return;
                }
            };

            let opened = this
                .update(cx, |this, cx| {
                    if let Some(next) = this
                        .session
                        .awaiting_confirmation(&grant.user_code, &grant.verification_url)
                    {
                        this.session = next;
                        cx.notify();
                    }
                    // Take the user to the confirmation page rather than making
                    // them copy a URL out of the UI.
                    cx.open_url(&grant.verification_url);
                })
                .is_ok();

            if !opened {
                return;
            }

            // Paced by the interval the service asked for. The sleep is GPUI's
            // timer, which is why the API layer takes it as an argument.
            let polled = flow
                .poll_until_granted(&grant, |delay| {
                    let executor = cx.background_executor().clone();
                    async move { executor.timer(delay).await }
                })
                .await;

            let token = match polled {
                Ok(token) => token,
                Err(error) => {
                    apply_failure(&this, cx, (&error).into());
                    return;
                }
            };

            let Some(account) = validate(token).await else {
                apply_failure(&this, cx, AuthFailure::BadCredentials);
                return;
            };

            // Persistence is best-effort: a keychain that refuses the token
            // costs the next launch, not this session.
            let token = account.token().clone();
            let persisted = cx
                .background_executor()
                .spawn(async move { TokenStore::save(&token).is_ok() })
                .await;

            this.update(cx, |this, cx| {
                if let Some(next) = this.session.confirm(account) {
                    this.session = next;
                    this.persisted = persisted;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Sign in with a token the user pasted.
    ///
    /// The documented fallback for when the device flow will not complete. The
    /// token is validated by asking for account status — a token that cannot
    /// fetch an account is not a session.
    pub fn sign_in_with_token(&mut self, token: &str, cx: &mut Context<Self>) {
        let token = AccessToken::new(token.trim());

        if token.is_blank() {
            return;
        }

        let Some(pending) = self.session.begin_sign_in() else {
            return;
        };

        self.session = pending;
        cx.notify();

        self.task = Some(cx.spawn(async move |this, cx| {
            let Some(account) = validate(token).await else {
                apply_failure(&this, cx, AuthFailure::BadCredentials);
                return;
            };

            let token = account.token().clone();
            let persisted = cx
                .background_executor()
                .spawn(async move { TokenStore::save(&token).is_ok() })
                .await;

            this.update(cx, |this, cx| {
                if let Some(next) = this.session.confirm(account) {
                    this.session = next;
                    this.persisted = persisted;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Sign out: forget the token and revert every view to its anonymous form.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.session.sign_out() else {
            return;
        };

        self.session = next;
        self.persisted = false;
        // Whatever the API said about the old session no longer applies.
        self.playback_limit = None;
        cx.notify();

        cx.background_executor()
            .spawn(async { TokenStore::clear().ok() })
            .detach();
    }

    /// Command: record a limit another command already fetched.
    ///
    /// `PlayerVm::load_track` needs the same answer, and one activation must not
    /// call the endpoint twice, so whichever command fetched it hands it over.
    pub fn record_playback_limit(&mut self, limit: PlaybackLimit, cx: &mut Context<Self>) {
        if self.playback_limit == Some(limit) {
            return;
        }

        self.playback_limit = Some(limit);
        cx.notify();
    }

    /// Ask the API what this session may do with a track, and record it.
    ///
    /// Capability is read from response fields — never from an HTTP status and
    /// never from the absence of an error — because the service answers 200 for
    /// a restricted track and marks the restriction in the payload.
    pub fn evaluate_playback(&mut self, track_id: &str, cx: &mut Context<Self>) {
        let track_id = track_id.to_string();
        let token = self
            .session
            .account()
            .map(|account| account.token().clone());

        self.task = Some(cx.spawn(async move |this, cx| {
            let api = match &token {
                Some(token) => YMApi::authenticated(token),
                None => YMApi::anonymous(),
            };

            let Ok(api) = api else {
                return;
            };

            let Ok(limit) = api.playback_limit(&track_id).await else {
                // Unknown is not permission. Leave the previous verdict alone
                // rather than upgrading to "you may play this".
                return;
            };

            this.update(cx, |this, cx| {
                if this.playback_limit != Some(limit) {
                    this.playback_limit = Some(limit);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn settle_failure(&mut self, reason: AuthFailure, cx: &mut Context<Self>) {
        if let Some(next) = self.session.fail(reason) {
            self.session = next;
            cx.notify();
        }
    }
}

/// Exchange a token for an account, or `None` if the service rejected it.
async fn validate(token: AccessToken) -> Option<Account> {
    let checked = token.clone();

    let mut api = YMApi::authenticated(&checked).ok()?;
    let summary = api.account().await.ok()?;

    Some(Account::new(summary, token))
}

/// Apply a failure from inside a spawned task.
///
/// A failure is a *state*, never a panic: the app stays fully usable in its
/// anonymous form and the user can retry without reopening it.
fn apply_failure(this: &gpui::WeakEntity<SessionVm>, cx: &mut gpui::AsyncApp, reason: AuthFailure) {
    this.update(cx, |this, cx| this.settle_failure(reason, cx))
        .ok();
}

#[cfg(test)]
impl SessionVm {
    /// Put the session straight into `Authenticated` with no network round-trip.
    ///
    /// Test-only: the real path goes through the device flow, which a headless
    /// test has no business driving.
    pub fn authenticate_for_test(&mut self, account: Account, cx: &mut Context<Self>) {
        self.session = Session::Authenticated(account);
        self.persisted = true;
        cx.notify();
    }

    /// Notify without changing anything.
    ///
    /// This ViewModel also carries the playback limit, so it notifies for
    /// reasons that are not a change of authentication. Test-only, so a watch
    /// can be shown to ignore one.
    pub fn notify_for_test(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Whether a command left work in flight. Used to assert that a rejected
    /// input spawns nothing at all.
    pub fn has_task(&self) -> bool {
        self.task.is_some()
    }
}

/// Discovery for the session, following Zed: a global that *wraps* the entity
/// rather than holding the data.
///
/// Globals are not auto-tracked — a view reading one in `render` does not
/// re-render when it mutates. Wrapping an entity keeps the auto-tracking, while
/// the global saves every intermediate view from accepting and forwarding the
/// entity purely to pass it down.
struct GlobalSession(Entity<SessionVm>);

impl Global for GlobalSession {}

impl SessionVm {
    /// Install the session as the app-wide source of truth.
    pub fn set_global(session: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalSession(session));
    }

    /// The app-wide session. Panics if it was never installed, which would be a
    /// startup-order bug rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalSession>().0.clone()
    }
}
