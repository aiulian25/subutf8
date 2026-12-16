use crate::constants::{
    ASS_CODEC_ID, PGS_CODEC_ID, SSA_CODEC_ID, SUBRIP_CODEC_ID, VOBSUB_CODEC_ID, WEBVTT_CODEC_ID,
};
use crate::language::SubtitleLanguage;

/// VIDEO-03: a text subtitle track of a video, as `mkvmerge -J` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    /// The track ID that `mkvextract` takes.
    pub id: u32,
    /// VIDEO-05: the row's own language to start with (UI-16).
    pub language: Option<SubtitleLanguage>,
    /// The track's title inside the video, such as "Română".
    pub name: Option<String>,
    pub forced: bool,
    /// For the deaf and hard of hearing.
    pub hearing_impaired: bool,
    pub format: TrackFormat,
}

/// VIDEO-03, VIDEO-07 and VIDEO-08: the subtitle formats SubUTF8 reads. SubRip is taken as it
/// is; the other text formats become SubRip first, and pictures are read with OCR. Other formats
/// are not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackFormat {
    SubRip,
    Ass,
    Ssa,
    WebVtt,
    Pgs,
    VobSub,
}

impl TrackFormat {
    /// The format of a Matroska codec ID, when SubUTF8 reads it.
    pub fn of_codec(codec_id: &str) -> Option<Self> {
        [
            (SUBRIP_CODEC_ID, Self::SubRip),
            (ASS_CODEC_ID, Self::Ass),
            (SSA_CODEC_ID, Self::Ssa),
            (WEBVTT_CODEC_ID, Self::WebVtt),
            (PGS_CODEC_ID, Self::Pgs),
            (VOBSUB_CODEC_ID, Self::VobSub),
        ]
        .into_iter()
        .find(|(known, _)| *known == codec_id)
        .map(|(_, format)| format)
    }

    /// VIDEO-08: subtitles made of pictures, read with OCR.
    pub fn is_picture(self) -> bool {
        matches!(self, Self::Pgs | Self::VobSub)
    }
}
