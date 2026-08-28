/// Whether the transport is running.
///
/// The audio engine has its own paused flag; this is the application's, and the
/// two are kept in step by the commands on `PlayerVm` rather than by reading the
/// engine. Rendering the engine's flag directly would put a lock on the audio
/// thread in the middle of `render`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    #[default]
    Paused,
    Playing,
}
