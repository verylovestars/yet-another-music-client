# account-session Specification

## Purpose
TBD - created by archiving change guest-mode-and-auth. Update Purpose after archive.
## Requirements
### Requirement: Session state is explicit and app-wide

The application SHALL model the user session as an explicit state with exactly these variants: `Anonymous`, `Authenticating`, `Authenticated`, and `Failed`. The session SHALL be owned at the application root and readable by any view without that view performing its own auth check or network call. No view may infer authentication status from the presence of data.

#### Scenario: Every view reads one source of truth

- **WHEN** any view needs to know whether a user is signed in
- **THEN** it reads the app-wide session state
- **AND** it does not call the API or inspect stored tokens to decide

#### Scenario: State transitions are total

- **WHEN** the session moves between states
- **THEN** the only permitted transitions are `Anonymous → Authenticating`, `Authenticating → Authenticated`, `Authenticating → Failed`, `Failed → Authenticating`, `Authenticated → Anonymous`
- **AND** any other transition is unrepresentable in the type system

### Requirement: App launches anonymous without blocking

On launch the application SHALL render the main screen immediately in the `Anonymous` state. Startup SHALL NOT block on a network request, a sign-in wall, or a modal dialog.

#### Scenario: First ever launch

- **WHEN** a user opens the app with no stored token
- **THEN** the main screen renders in the `Anonymous` state
- **AND** no sign-in dialog is shown automatically

#### Scenario: Launch while offline

- **WHEN** the app launches with no network connectivity
- **THEN** the main screen still renders
- **AND** the session settles in `Anonymous` or `Failed` rather than hanging in `Authenticating`

### Requirement: Session is restored from persisted token

When a token was previously persisted, the application SHALL attempt to restore the session on launch and move to `Authenticated` on success. Restoration SHALL run without blocking first paint.

#### Scenario: Valid stored token

- **WHEN** the app launches and a valid token is present in secure storage
- **THEN** the main screen renders first
- **AND** the session transitions to `Authenticated` once restoration completes
- **AND** views observing the session re-render to their authenticated form

#### Scenario: Expired or rejected stored token

- **WHEN** restoration is attempted and the API rejects the token
- **THEN** the stored token is discarded
- **AND** the session settles in `Anonymous`
- **AND** the user is not shown an error dialog for a failure they did not initiate

### Requirement: Token is stored in the OS keychain

The access token SHALL be persisted to the operating system keychain. The token SHALL NOT be written to a file inside the repository, to a plaintext config file, or to any location tracked by version control.

#### Scenario: Token persisted after successful sign-in

- **WHEN** sign-in succeeds
- **THEN** the token is written to the OS keychain under an app-specific service name
- **AND** no token value appears anywhere in the working tree

#### Scenario: Keychain unavailable

- **WHEN** the keychain cannot be written to
- **THEN** sign-in still completes for the current run
- **AND** the user is told the session will not persist across restarts

### Requirement: Tokens are never logged or displayed

The application SHALL NOT write a token, password, or authorization header value to stdout, stderr, a log file, or any user-visible surface. Debug and error formatting for credential-bearing types SHALL redact the secret.

#### Scenario: Error path formatting

- **WHEN** a request carrying an authorization header fails and the error is logged
- **THEN** the logged output contains no token value
- **AND** the credential field renders as a redaction placeholder

### Requirement: Sign-out clears the session

Signing out SHALL delete the persisted token and return the session to `Anonymous` without restarting the application.

#### Scenario: User signs out

- **WHEN** the user chooses sign-out
- **THEN** the token is removed from the keychain
- **AND** the session becomes `Anonymous`
- **AND** every view observing the session re-renders to its anonymous form
- **AND** the avatar returns to the placeholder image

### Requirement: Failed sign-in keeps the app usable

A failed sign-in SHALL leave the application fully usable in its anonymous form. The failure SHALL be reported with a reason the user can act on, distinguishing at minimum: bad credentials, second-factor required, network unreachable, and service error.

#### Scenario: Wrong credentials

- **WHEN** sign-in fails because the credentials were rejected
- **THEN** the session becomes `Failed` with a credentials reason
- **AND** the sign-in surface shows an actionable message
- **AND** the user can retry without reopening the app

#### Scenario: Network unreachable during sign-in

- **WHEN** sign-in fails because the network is unreachable
- **THEN** the reported reason is a connectivity failure, not a credentials failure
- **AND** the main screen remains browsable in its anonymous form

