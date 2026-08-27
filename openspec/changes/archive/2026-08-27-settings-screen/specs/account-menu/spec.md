## REMOVED Requirements

### Requirement: Language and Appearance are stubs in this change

**Reason**: The requirement held Language and Appearance non-functional for the duration of the `guest-mode-and-auth` change: activating either "SHALL NOT change the application's locale or theme", and the UI had to indicate that the setting was not applied. Appearance is now functional — this change wires the Settings control to the theme command defined by `design-tokens-and-theme`, so choosing a mode changes the theme immediately and the choice persists. `stub_picker.rs` and its `"Not applied yet."` footer are deleted, so there is no longer a stub to mark as provisional.

**Migration**: The Settings screen carries the real behaviour, specified in the `settings` capability by `### Requirement: Theme selection is wired to the real theme command`, `### Requirement: The language row states the app's one language and changes nothing` and `### Requirement: The provisional pickers are removed`. The account popover's own version of these entries — live trailing values and routing to the Settings controls — is specified by `account-menu-redesign`, which archives after this change. Nothing that the removed requirement guaranteed is lost: the honesty rule it existed to enforce (never accept a selection that is not applied) is restated in both places.
