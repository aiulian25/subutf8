use std::ops::RangeInclusive;

const MEBIBYTE: u64 = 1024 * 1024;

/// LIMIT-01.
pub const MAXIMUM_FILE_BYTES: u64 = 16 * MEBIBYTE;

/// LIMIT-05.
pub(crate) const MINIMUM_DETECTION_EVIDENCE_BYTES: usize = 24;

pub(crate) const HUNDRED_PERCENT: usize = 100;
pub(crate) const UTF16_CODE_UNIT_BYTES: usize = 2;
pub(crate) const UTF8_MAXIMUM_CHARACTER_BYTES: usize = 4;

/// ENC-11: control characters that only appear when a file is decoded with the wrong encoding.
pub(crate) const C1_CONTROL_CHARACTERS: RangeInclusive<char> = '\u{80}'..='\u{9F}';

/// ENC-14: every output starts with it, which is how MKVToolNix, Windows and many players
/// recognise UTF-8.
pub const UTF8_BYTE_ORDER_MARK: &str = "\u{FEFF}";
/// ENC-21: a mixed reading is named `UTF-8 + windows-1250`.
pub(crate) const MIXED_READING_SEPARATOR: &str = " + ";
/// ENC-22: a repaired reading is named `windows-1250 (repaired)`.
pub(crate) const REPAIRED_READING_SUFFIX: &str = " (repaired)";
/// ENC-22: text read one byte per character, as ISO-8859-1 defines it.
pub(crate) const LATIN1_NAME: &str = "Latin-1";
/// ENC-23: the cedilla letters that windows-1250 and ISO-8859-2 give, each with the comma
/// letter Romanian writes.
pub(crate) const ROMANIAN_COMMA_LETTERS: [(char, char); 4] =
    [('ş', 'ș'), ('ţ', 'ț'), ('Ş', 'Ș'), ('Ţ', 'Ț')];
/// ENC-23: Romanian's language subtag, with or without a region.
pub(crate) const ROMANIAN_LANGUAGE: &str = "ro";

/// NAME-01.
pub(crate) const SRT_EXTENSION: &str = ".srt";
/// NAME-02.
pub(crate) const LANGUAGE_TAG_SEPARATOR: char = '.';
/// NAME-03 and NAME-06.
pub(crate) const FIRST_OUTPUT_NUMBER: u32 = 1;
/// NAME-07: browsers may send a path in either style.
pub(crate) const DROPPED_NAME_PATH_SEPARATORS: [char; 2] = ['/', '\\'];
/// LIMIT-04: the Linux file-name limit.
pub const MAXIMUM_NAME_BYTES: usize = 255;
/// NAME-12: what separates a video's name from each part after it.
pub(crate) const NAME_PART_SEPARATOR: char = LANGUAGE_TAG_SEPARATOR;
/// NAME-12: the name parts of a forced track and of one for the deaf and hard of hearing.
pub(crate) const FORCED_NAME_PART: &str = "forced";
pub(crate) const HEARING_IMPAIRED_NAME_PART: &str = "sdh";

/// VIDEO-01: the videos whose subtitles MKVToolNix reads: Matroska, including files that hold
/// only subtitles, 3D and WebM; MP4 and QuickTime; MPEG transport streams; Ogg; and AVI.
pub(crate) const VIDEO_EXTENSIONS: [&str; 15] = [
    ".mkv", ".mks", ".mk3d", ".webm", ".mp4", ".m4v", ".mov", ".3gp", ".3g2", ".m2ts", ".mts",
    ".ts", ".ogm", ".ogv", ".avi",
];
/// VIDEO-03: the codecs of the text subtitles SubUTF8 reads: SubRip, and those it turns into
/// SubRip (VIDEO-07). WebM's own WebVTT, `D_WEBVTT/SUBTITLES`, is not here: `mkvextract`
/// cannot take it out.
pub(crate) const SUBRIP_CODEC_ID: &str = "S_TEXT/UTF8";
pub(crate) const ASS_CODEC_ID: &str = "S_TEXT/ASS";
pub(crate) const SSA_CODEC_ID: &str = "S_TEXT/SSA";
pub(crate) const WEBVTT_CODEC_ID: &str = "S_TEXT/WEBVTT";

/// VIDEO-07: an ASS or SSA event as `mkvextract` writes it, in the Matroska layout of ten
/// fields whatever the file's `Format` line says: the start and end are the second and third,
/// and the text, which may hold commas, is the last.
pub(crate) const ASS_DIALOGUE_PREFIX: &str = "Dialogue:";
pub(crate) const ASS_FIELD_COUNT: usize = 10;
pub(crate) const ASS_START_FIELD: usize = 1;
pub(crate) const ASS_END_FIELD: usize = 2;
pub(crate) const ASS_TEXT_FIELD: usize = 9;
pub(crate) const ASS_FIELD_SEPARATOR: char = ',';
/// VIDEO-07: ASS clock fields, `0:00:01.50`, with hundredths after the point.
pub(crate) const ASS_FRACTION_SEPARATOR: char = '.';
/// VIDEO-07: ASS text: override blocks `{\i1}`, and the escapes for a line break and a space
/// that does not break.
pub(crate) const ASS_OVERRIDE_START: char = '{';
pub(crate) const ASS_OVERRIDE_END: char = '}';
pub(crate) const ASS_TAG_START: char = '\\';
pub(crate) const ASS_LINE_BREAKS: [&str; 2] = ["\\N", "\\n"];
pub(crate) const ASS_HARD_SPACE: &str = "\\h";
pub(crate) const NO_BREAK_SPACE: char = '\u{a0}';
/// VIDEO-07: the override tags kept: italic, bold and underline; drawings (`\p1`), which are not
/// text; and the reset.
pub(crate) const ASS_ITALIC_TAG: &str = "i";
pub(crate) const ASS_BOLD_TAG: &str = "b";
pub(crate) const ASS_UNDERLINE_TAG: &str = "u";
pub(crate) const ASS_DRAWING_TAG: &str = "p";
pub(crate) const ASS_RESET_TAG: &str = "r";
pub(crate) const ASS_ON_VALUE: &str = "1";
/// VIDEO-07: `\b` also takes a font weight, such as 700; from this one it is bold.
pub(crate) const ASS_BOLD_WEIGHT: u32 = 600;
/// VIDEO-07: WebVTT's blocks that are not cues, and its cue text: tags, the ruby text that
/// is dropped, and the character references kept as characters.
pub(crate) const WEBVTT_OTHER_BLOCKS: [&str; 4] = ["WEBVTT", "NOTE", "STYLE", "REGION"];
pub(crate) const WEBVTT_TAG_START: char = '<';
pub(crate) const WEBVTT_TAG_END: char = '>';
pub(crate) const WEBVTT_CLOSING_TAG: char = '/';
pub(crate) const WEBVTT_TAG_NAME_ENDS: [char; 2] = ['.', ' '];
pub(crate) const WEBVTT_RUBY_TEXT_TAG: &str = "rt";
pub(crate) const WEBVTT_RUBY_TEXT_END: &str = "</rt>";
pub(crate) const WEBVTT_REFERENCES: [(&str, &str); 6] = [
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&nbsp;", "\u{a0}"),
    ("&lrm;", "\u{200e}"),
    ("&rlm;", "\u{200f}"),
    ("&amp;", "&"),
];
/// VIDEO-07: the SubRip tags kept from both formats.
pub(crate) const SUBRIP_ITALIC_TAG: &str = "i";
pub(crate) const SUBRIP_BOLD_TAG: &str = "b";
pub(crate) const SUBRIP_UNDERLINE_TAG: &str = "u";
pub(crate) const KEPT_TAGS: [&str; 3] = [SUBRIP_ITALIC_TAG, SUBRIP_BOLD_TAG, SUBRIP_UNDERLINE_TAG];
/// VIDEO-08: subtitles made of pictures: Blu-ray's PGS and DVD's VobSub.
pub(crate) const PGS_CODEC_ID: &str = "S_HDMV/PGS";
pub(crate) const VOBSUB_CODEC_ID: &str = "S_VOBSUB";
/// VIDEO-08: PGS segments: `PG`, the time on a 90 kHz clock, the decoding time, the kind and the
/// size, then that many bytes.
pub(crate) const PGS_MAGIC: &[u8] = b"PG";
pub(crate) const PGS_PALETTE_SEGMENT: u8 = 0x14;
pub(crate) const PGS_OBJECT_SEGMENT: u8 = 0x15;
pub(crate) const PGS_COMPOSITION_SEGMENT: u8 = 0x16;
pub(crate) const PGS_END_SEGMENT: u8 = 0x80;
pub(crate) const PGS_FIRST_FRAGMENT: u8 = 0x80;
pub(crate) const PGS_COMPOSITION_HEADER_BYTES: usize = 9;
pub(crate) const PGS_CROPPED_OBJECT: u8 = 0x40;
pub(crate) const PGS_CROP_BYTES: usize = 8;
pub(crate) const PGS_PALETTE_ENTRY_BYTES: usize = 5;
pub(crate) const PGS_LONG_RUN: u8 = 0x40;
pub(crate) const PGS_COLORED_RUN: u8 = 0x80;
pub(crate) const PGS_RUN_LENGTH_BITS: u8 = 0x3F;
pub(crate) const PALETTE_ENTRIES: usize = 256;
pub(crate) const CLOCK_TICKS_PER_MILLISECOND: u64 = 90;
/// VIDEO-08: VobSub's index names its 16 colours and, for each subtitle, its time and where its
/// packets start in the `.sub` file, made of MPEG program stream packs.
pub(crate) const VOBSUB_PALETTE_KEY: &str = "palette:";
pub(crate) const VOBSUB_TIMESTAMP_KEY: &str = "timestamp:";
pub(crate) const VOBSUB_FILE_POSITION_KEY: &str = "filepos:";
pub(crate) const VOBSUB_COLOURS: usize = 16;
pub(crate) const VOBSUB_LIST_SEPARATOR: char = ',';
pub(crate) const HEXADECIMAL: u32 = 16;
pub(crate) const START_CODE_PREFIX: [u8; 3] = [0, 0, 1];
pub(crate) const PACK_STREAM: u8 = 0xBA;
pub(crate) const PRIVATE_STREAM: u8 = 0xBD;
pub(crate) const PACK_HEADER_REST_BYTES: usize = 10;
pub(crate) const PACK_STUFFING_BITS: u8 = 0x07;
/// VIDEO-08: a subpicture's commands, which come with a delay in units of 1024/90000 of a
/// second; the others are not needed to read its text.
pub(crate) const SPU_FORCED_START: u8 = 0x00;
pub(crate) const SPU_START: u8 = 0x01;
pub(crate) const SPU_STOP: u8 = 0x02;
pub(crate) const SPU_COLOURS: u8 = 0x03;
pub(crate) const SPU_ALPHAS: u8 = 0x04;
pub(crate) const SPU_AREA: u8 = 0x05;
pub(crate) const SPU_FIELDS: u8 = 0x06;
pub(crate) const SPU_END: u8 = 0xFF;
pub(crate) const SPU_DELAY_TICKS: u64 = 1024;
pub(crate) const MAXIMUM_CONTROL_SEQUENCES: usize = 64;
/// VIDEO-08: a run's code grows by a nibble while it is below each of these.
pub(crate) const SPU_RUN_THRESHOLDS: [u16; 3] = [0x4, 0x10, 0x40];
/// VIDEO-08: DVD pictures are small, so they are doubled for OCR.
pub(crate) const VOBSUB_SCALE: usize = 2;
pub(crate) const VOBSUB_ALPHA_STEP: u32 = 17;
/// VIDEO-08: no subtitle picture is larger than a 4K frame; larger ones are left out.
pub(crate) const MAXIMUM_PICTURE_PIXELS: usize = 4096 * 2304;
/// VIDEO-08: how long a last picture shows when its stream gives no end.
pub(crate) const LAST_PICTURE_MILLISECONDS: u64 = 3_000;
/// VIDEO-08: OCR reads dark text on white, with a white margin around it.
pub(crate) const PICTURE_MARGIN: usize = 16;
pub(crate) const WHITE: u8 = 255;
pub(crate) const LUMINANCE_WEIGHTS: [u32; 3] = [299, 587, 114];
pub(crate) const LUMINANCE_SCALE: u32 = 1000;
/// VIDEO-07: subtitle timings in milliseconds.
pub(crate) const MILLISECONDS_PER_SECOND: u64 = 1_000;
pub(crate) const MILLISECONDS_PER_MINUTE: u64 = 60 * MILLISECONDS_PER_SECOND;
pub(crate) const MILLISECONDS_PER_HOUR: u64 = 60 * MILLISECONDS_PER_MINUTE;
/// VIDEO-05: ISO 639-2 codes that name no single language: undetermined, several, not coded,
/// and no language at all.
pub(crate) const NO_LANGUAGE_CODES: [&str; 4] = ["und", "mul", "mis", "zxx"];

/// LIMIT-03.
pub const MAXIMUM_LISTED_FILES: usize = 10_000;
/// SAFE-14: hidden files and folders, such as the `._` files macOS leaves on drives.
pub const HIDDEN_NAME_PREFIX: char = '.';

/// SAFE-06 and SAFE-08: leftovers after a crash are recognisable and safe to delete.
pub(crate) const TEMPORARY_FILE_PREFIX: &str = ".subutf8-";
pub(crate) const TEMPORARY_FILE_SUFFIX: &str = ".tmp";
/// SAFE-09: read and write for owner, group and others; never execute or special bits.
pub(crate) const READ_WRITE_PERMISSION_BITS: u32 = 0o666;
/// SAFE-09: outputs of dropped files, which have no original.
pub(crate) const NEW_FILE_PERMISSIONS: u32 = 0o644;

/// NAME-05: a language subtag and a region subtag, as in `pt-BR`.
pub(crate) const SUBTAG_SEPARATOR: char = '-';
/// NAME-05.
pub(crate) const LANGUAGE_SUBTAG_LETTERS: RangeInclusive<usize> = 2..=3;
/// NAME-05.
pub(crate) const REGION_SUBTAG_LETTERS: usize = 2;
/// VIDEO-08: an ISO 639-2 code.
pub(crate) const THREE_LETTER_CODE_LENGTH: usize = 3;
/// NAME-05.
pub(crate) const REGION_SUBTAG_DIGITS: usize = 3;

/// ENC-15: subtitle files mix all three line endings.
pub(crate) const LINE_TERMINATORS: [char; 2] = ['\r', '\n'];
pub(crate) const CRLF: &str = "\r\n";
/// UI-14: line breaks in a file's bytes, before decoding.
pub(crate) const LINE_FEED: u8 = b'\n';
pub(crate) const CARRIAGE_RETURN: u8 = b'\r';
pub(crate) const UTF16_LINE_FEED: u16 = 0x000A;
pub(crate) const UTF16_CARRIAGE_RETURN: u16 = 0x000D;
pub(crate) const FIRST_LINE_NUMBER: usize = 1;

/// ENC-19.
pub(crate) const TIMING_ARROW: &str = "-->";
/// ENC-19.
pub(crate) const CLOCK_SEPARATOR: char = ':';
/// ENC-19.
pub(crate) const MILLISECONDS_SEPARATOR: char = ',';
/// ENC-19: WebVTT writes `00:00:01.000`, and most players accept it in SRT too.
pub(crate) const WEBVTT_MILLISECONDS_SEPARATOR: char = '.';
/// ENC-19: minutes and seconds.
pub(crate) const CLOCK_FIELD_DIGITS: usize = 2;
/// ENC-19.
pub(crate) const MILLISECONDS_DIGITS: usize = 3;

/// UI-15: encodings suggested for a file that needs review.
pub(crate) const CANDIDATE_LIMIT: usize = 6;
/// UI-15: each suggestion's sample line is cut here.
pub(crate) const CANDIDATE_SAMPLE_CHARACTERS: usize = 80;

/// UI-04.
pub(crate) const PREVIEW_CUES: usize = 5;
/// UI-04: longer fields are cut, so one malformed giant line cannot flood the interface.
pub(crate) const PREVIEW_MAXIMUM_CHARACTERS: usize = 400;
pub(crate) const PREVIEW_LINE_BREAK: &str = "\n";

/// ENC-07.
pub(crate) const UTF16_MINIMUM_NUL_PERCENT: usize = 20;
/// ENC-07.
pub(crate) const UTF16_MINIMUM_SAME_PARITY_PERCENT: usize = 90;
/// ENC-08.
pub(crate) const MIXED_UTF8_MINIMUM_VALID_PERCENT: usize = 50;

/// VIDEO-09: the Matroska elements a video's index is read through, by their EBML IDs.
pub(crate) const EBML_HEADER_ID: u32 = 0x1A45_DFA3;
pub(crate) const SEGMENT_ID: u32 = 0x1853_8067;
pub(crate) const SEEK_HEAD_ID: u32 = 0x114D_9B74;
pub(crate) const SEEK_ID: u32 = 0x4DBB;
pub(crate) const SEEK_TARGET_ID: u32 = 0x53AB;
pub(crate) const SEEK_POSITION_ID: u32 = 0x53AC;
pub(crate) const INFO_ID: u32 = 0x1549_A966;
pub(crate) const TRACKS_ID: u32 = 0x1654_AE6B;
pub(crate) const TRACK_ENTRY_ID: u32 = 0xAE;
pub(crate) const TRACK_NUMBER_ID: u32 = 0xD7;
pub(crate) const TRACK_UNIQUE_ID_ID: u32 = 0x73C5;
pub(crate) const TAGS_ID: u32 = 0x1254_C367;
pub(crate) const TAG_ID: u32 = 0x7373;
pub(crate) const TARGETS_ID: u32 = 0x63C0;
pub(crate) const TAG_TRACK_UNIQUE_ID_ID: u32 = 0x63C5;
pub(crate) const SIMPLE_TAG_ID: u32 = 0x67C8;
pub(crate) const TAG_NAME_ID: u32 = 0x45A3;
pub(crate) const TAG_STRING_ID: u32 = 0x4487;
pub(crate) const CUES_ID: u32 = 0x1C53_BB6B;
pub(crate) const CUE_POINT_ID: u32 = 0xBB;
pub(crate) const CUE_TRACK_POSITIONS_ID: u32 = 0xB7;
pub(crate) const CUE_TRACK_ID: u32 = 0xF7;
pub(crate) const CUE_CLUSTER_POSITION_ID: u32 = 0xF1;
pub(crate) const CUE_RELATIVE_POSITION_ID: u32 = 0xF0;
pub(crate) const CLUSTER_ID: u32 = 0x1F43_B675;
pub(crate) const CLUSTER_TIMESTAMP_ID: u32 = 0xE7;
pub(crate) const CHECKSUM_ID: u32 = 0xBF;
pub(crate) const BLOCK_GROUP_ID: u32 = 0xA0;
pub(crate) const BLOCK_ID: u32 = 0xA1;
pub(crate) const SIMPLE_BLOCK_ID: u32 = 0xA3;
/// VIDEO-09: the elements the index route needs, which the SeekHead must place.
pub(crate) const INDEX_ROUTE_ELEMENTS: [u32; 4] = [INFO_ID, TRACKS_ID, TAGS_ID, CUES_ID];
/// VIDEO-09: the statistics tag `mkvmerge` writes with each track's number of blocks.
pub(crate) const FRAME_COUNT_TAG: &str = "NUMBER_OF_FRAMES";
/// VIDEO-09: EBML strings may be padded with these.
pub(crate) const STRING_PADDING: char = '\0';
/// VIDEO-09: an EBML ID takes up to 4 bytes, and a size or a number up to 8, each byte of a size
/// giving 7 bits to its value.
pub(crate) const MAXIMUM_ID_BYTES: usize = 4;
pub(crate) const MAXIMUM_NUMBER_BYTES: usize = 8;
pub(crate) const ELEMENT_HEADER_BYTES: usize = MAXIMUM_ID_BYTES + MAXIMUM_NUMBER_BYTES;
pub(crate) const SIZE_VALUE_BITS_PER_BYTE: u32 = 7;
/// VIDEO-09: the small file's sizes take all 8 bytes, the first holding only the length marker.
pub(crate) const LONGEST_SIZE_MARKER: u8 = 0x01;
/// VIDEO-09: how much is read at once: the file's start, a cluster's start, and a block before
/// its size is known. Blocks of one cluster closer than the gap are read together, up to the
/// longest read.
pub(crate) const FILE_START_READ_BYTES: usize = 4096;
pub(crate) const CLUSTER_START_READ_BYTES: usize = 64;
pub(crate) const BLOCK_START_READ_BYTES: u64 = 4096;
pub(crate) const MERGED_READ_GAP_BYTES: u64 = 64 * 1024;
pub(crate) const LONGEST_MERGED_READ_BYTES: u64 = MEBIBYTE;
/// VIDEO-09: past these, the video is read whole instead.
pub(crate) const MAXIMUM_INDEX_ELEMENT_BYTES: usize = (32 * MEBIBYTE) as usize;
pub(crate) const MAXIMUM_INDEXED_BLOCKS: usize = 500_000;
