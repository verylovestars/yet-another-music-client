use yandex_music::model::info::download_info::TrackDownloadInfo;
use yandex_music::model::info::file_info::{Codec, Quality};

use crate::capability::PlaybackLimit;
use crate::track::TrackSummary;

/// A playable stream, reduced to what an audio engine needs.
///
/// No token, no track id and no signature: this is the whole of what leaves this
/// crate on the way to the decoder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamSource {
    /// A direct, signed URL. Short-lived — resolve one per activation and do not
    /// cache it.
    pub url: String,
    /// What the service says it handed over: `"mp3"`, `"aac"`, `"aac-mp4"`.
    /// [`StreamSource::container_hint`] turns it into something the decoder can
    /// use.
    pub codec: String,
    pub bitrate_kbps: u32,
    /// The stream's length, when the answering endpoint stated one. Losing this
    /// costs backward seeking and MP3 duration, so it is carried even though
    /// nothing else here needs it.
    pub byte_len: Option<u64>,
    /// Whether the answering endpoint said this stream is a preview slice.
    ///
    /// `None` when it cannot say — the file-info endpoint carries no such field.
    /// The authoritative answer is [`PlaybackLimit`]; this is only the stream's
    /// own report, kept so the two can be cross-checked rather than conflated.
    pub is_preview: Option<bool>,
}

impl StreamSource {
    /// The container hint the decoder wants, or `None` for a codec name this
    /// build does not recognise — in which case the decoder probes, which works
    /// and is merely slower.
    ///
    /// The strings are Symphonia's registered extensions, not the service's
    /// codec names: `aac-mp4` is AAC inside an ISO-BMFF container, whose demuxer
    /// answers to `m4a`, and handing it `"aac-mp4"` would match nothing.
    pub fn container_hint(&self) -> Option<&'static str> {
        container_hint(&self.codec)
    }
}

/// The decoder's hint for a codec name, or `None` when this build has no
/// demuxer for it.
///
/// The strings are Symphonia's registered extensions, not the service's codec
/// names: `aac-mp4` is AAC inside an ISO-BMFF container, whose demuxer answers
/// to `m4a`, and handing it `"aac-mp4"` would match nothing.
///
/// `flac-mp4` and `he-aac` are absent deliberately — the FLAC and HE-AAC
/// decoders are not in this build, so a stream in either is not playable and
/// must not be chosen.
fn container_hint(codec: &str) -> Option<&'static str> {
    match codec {
        "mp3" => Some("mp3"),
        "aac-mp4" => Some("m4a"),
        // Bare AAC is an ADTS stream, which Symphonia registers under its own
        // extension. Playable, but it carries no seek table.
        "aac" => Some("aac"),
        _ => None,
    }
}

/// Whether this build can decode what the service is offering.
///
/// The same question `container_hint` answers, because a codec with no demuxer
/// here is exactly a codec that must not be selected. One source of truth: a
/// second list would drift, and the drift would surface as a track that
/// downloads and then faults.
pub(crate) fn is_decodable(codec: &str) -> bool {
    container_hint(codec).is_some()
}

/// Which tier to ask the service for.
///
/// Two, not three, because the application has one toggle. `"Высокое качество
/// звука"` is the whole of the user-facing vocabulary and a third value would
/// have nothing to set it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StreamQuality {
    /// What a session without Plus is offered.
    #[default]
    Standard,
    /// What the `"Высокое качество звука"` preference asks for, and only for a
    /// session entitled to it.
    High,
}

impl StreamQuality {
    /// The vendor's quality value.
    ///
    /// Chosen from what the service actually offers, not from documentation —
    /// there is none. Probed with `probe_what_the_service_offers` against a real
    /// account, asking for the codecs this build can decode:
    ///
    /// | asked | offered |
    /// | --- | --- |
    /// | `Low` | `aac` 192 kbps |
    /// | `Normal` | `aac-mp4` 192 kbps |
    /// | `Lossless` | `aac-mp4` 256 kbps |
    ///
    /// So `Low` is never asked for: it costs a worse container at the same
    /// bitrate. Bare `aac` is an ADTS stream with no seek table, and this player
    /// seeks.
    ///
    /// `Lossless` is safe despite the name because [`decodable_codecs`] excludes
    /// FLAC — the tier selects the best of the codecs asked for, and asking for
    /// none we cannot decode is what keeps the name from meaning FLAC here.
    pub(crate) fn to_vendor(self) -> Quality {
        match self {
            Self::Standard => Quality::Normal,
            Self::High => Quality::Lossless,
        }
    }

    /// Pick a stream from a download-info list, which is the fallback path's
    /// only means of expressing quality.
    ///
    /// Highest bitrate for `High`, lowest for `Standard`. Both by bitrate rather
    /// than by list order: the service does not promise an order.
    pub(crate) fn choose<'info, I, T>(self, streams: I) -> Option<T>
    where
        I: IntoIterator<Item = T>,
        T: HasBitrate + 'info,
    {
        match self {
            Self::High => streams.into_iter().max_by_key(HasBitrate::bitrate_kbps),
            Self::Standard => streams.into_iter().min_by_key(HasBitrate::bitrate_kbps),
        }
    }
}

/// What [`StreamQuality::choose`] needs to rank a candidate.
///
/// A trait so the ranking is testable without constructing the vendor's
/// `TrackDownloadInfo`, whose fields are all required and none of them
/// meaningful to a test about ordering.
pub(crate) trait HasBitrate {
    fn bitrate_kbps(&self) -> u32;
}

impl HasBitrate for TrackDownloadInfo {
    fn bitrate_kbps(&self) -> u32 {
        self.bitrate_in_kbps
    }
}

impl<T: HasBitrate> HasBitrate for &T {
    fn bitrate_kbps(&self) -> u32 {
        (*self).bitrate_kbps()
    }
}

/// The codecs this application can actually decode.
///
/// `rodio` is built here with `mp3` and `mp4`, so MP3 and AAC-in-MP4 are
/// decodable and FLAC and HE-AAC are not. Asking for the full codec set would
/// invite the service to hand back the one thing the decoder rejects, and a
/// track that plays elsewhere would fault here.
pub(crate) fn decodable_codecs() -> [Codec; 2] {
    [Codec::Mp3, Codec::AacMp4]
}

/// Everything one activation needs to know about a track.
///
/// Returned together because it all comes out of one pass: asking separately
/// meant the same endpoints answering the same questions twice per click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    pub track: TrackSummary,
    pub limit: PlaybackLimit,
    /// `None` when the limit is [`PlaybackLimit::Unavailable`], in which case no
    /// stream was requested at all, or when resolution failed.
    pub stream: Option<StreamSource>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stands in for `TrackDownloadInfo`, which cannot be constructed in a test
    /// without inventing five unrelated required fields.
    struct Candidate(u32);

    impl HasBitrate for Candidate {
        fn bitrate_kbps(&self) -> u32 {
            self.0
        }
    }

    #[test]
    fn high_takes_the_best_bitrate_and_standard_the_cheapest() {
        let offered = || [Candidate(192), Candidate(320), Candidate(128)];

        assert_eq!(
            StreamQuality::High.choose(offered()).map(|c| c.0),
            Some(320)
        );
        assert_eq!(
            StreamQuality::Standard.choose(offered()).map(|c| c.0),
            Some(128)
        );
    }

    /// An empty offer is not a panic and not a default: there is nothing to play.
    #[test]
    fn nothing_offered_chooses_nothing() {
        let empty: [Candidate; 0] = [];
        assert!(StreamQuality::High.choose(empty).is_none());
    }

    /// Ordering comes from the bitrate, never from the position in the list.
    #[test]
    fn the_list_order_does_not_decide() {
        let ascending = [Candidate(128), Candidate(320)];
        let descending = [Candidate(320), Candidate(128)];

        assert_eq!(
            StreamQuality::High.choose(ascending).map(|c| c.0),
            StreamQuality::High.choose(descending).map(|c| c.0)
        );
    }

    /// The tiers must stay distinct, or the preference has no effect. Which
    /// vendor value each maps to is recorded on `to_vendor` with the probe that
    /// produced it.
    #[test]
    fn the_two_tiers_ask_for_different_things() {
        assert_ne!(
            StreamQuality::Standard.to_vendor(),
            StreamQuality::High.to_vendor()
        );
    }

    /// The `Lossless` tier is only safe because the codec set excludes FLAC. If
    /// FLAC is ever asked for, the tier has to be re-chosen in the same commit.
    #[test]
    fn the_top_tier_cannot_resolve_to_flac() {
        assert_eq!(StreamQuality::High.to_vendor(), Quality::Lossless);
        assert!(!decodable_codecs().contains(&Codec::Flac));
    }

    /// Every codec name the service has been seen to return maps to a hint the
    /// decoder recognises. `aac-mp4` mapping to itself would match no demuxer.
    #[test]
    fn observed_codecs_map_to_decoder_hints() {
        let hint = |codec: &str| {
            StreamSource {
                url: "https://example.test/x".to_string(),
                codec: codec.to_string(),
                bitrate_kbps: 192,
                byte_len: None,
                is_preview: None,
            }
            .container_hint()
        };

        assert_eq!(hint("mp3"), Some("mp3"));
        assert_eq!(hint("aac-mp4"), Some("m4a"));
        assert_eq!(hint("aac"), Some("aac"));
        // An unknown name is not a guess: the decoder probes instead.
        assert_eq!(hint("opus-webm"), None);
    }

    #[test]
    fn only_decodable_codecs_are_requested() {
        let codecs = decodable_codecs();

        assert!(codecs.contains(&Codec::Mp3));
        assert!(!codecs.contains(&Codec::Flac));
        assert!(!codecs.contains(&Codec::HeAac));
    }

    /// A guest's default must be the cheap tier, not the one that needs Plus.
    #[test]
    fn the_default_quality_needs_no_entitlement() {
        assert_eq!(StreamQuality::default(), StreamQuality::Standard);
    }
}
