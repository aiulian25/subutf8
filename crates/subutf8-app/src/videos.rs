use std::env;
use std::ffi::OsStr;
use std::fs::{self, File, Permissions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread;

use serde::Deserialize;
use serde_json::Value;
use subutf8_core::constants::{MAXIMUM_FILE_BYTES, UTF8_BYTE_ORDER_MARK};
use subutf8_core::language::SubtitleLanguage;
use subutf8_core::matroska_index::{IndexedTrack, subtitles_only};
use subutf8_core::picture_subtitles::{
    PictureSubtitle, pgs_subtitles, portable_greymap, subrip_from_ocr, vobsub_subtitles,
};
use subutf8_core::source_file::{ReadError, open_source, read_source};
use subutf8_core::text_subtitles::to_subrip;
use subutf8_core::video_track::{SubtitleTrack, TrackFormat};
use tempfile::{Builder, TempDir};

use crate::constants::{
    ERROR_LINE_PREFIX, EXECUTE_PERMISSION_BITS, FINISHED_PERCENT, GUARD_INTERVAL,
    IDENTIFICATION_FILE_NAME, IDENTIFY_AS_JSON_OPTION, INTERFACE_LANGUAGE,
    INTERFACE_LANGUAGE_OPTION, LAST_RUNNING_PERCENT, LOCALE_VARIABLE, MATROSKA_CONTAINER,
    MAXIMUM_PICTURE_TRACK_BYTES, MESSAGES_FILE_NAME, MKVEXTRACT_PROGRAM, MKVMERGE_PROGRAM,
    MP4_CONTAINERS, NO_AUDIO_OPTION, NO_CHAPTERS_OPTION, NO_GLOBAL_TAGS_OPTION, NO_VIDEO_OPTION,
    OCR_BATCH_SIZE, OCR_FALLBACK_LANGUAGE, OCR_LANGUAGE_OPTION, OCR_LIST_LANGUAGES_OPTION,
    OCR_PAGE_MODE, OCR_PAGE_MODE_OPTION, OCR_PAGE_SEPARATOR, OCR_PICTURE_EXTENSION,
    OCR_PICTURE_LIST_FILE_NAME, OCR_TEXT_FILE_NAME, OCR_THREAD_LIMIT, OCR_THREAD_LIMIT_VARIABLE,
    OCR_TO_STANDARD_OUTPUT, OUTPUT_OPTION, PGS_FILE_EXTENSION, PICTURE_SUBTITLE_CODECS,
    PRIVATE_FOLDER_PERMISSIONS, PROCESS_FOLDER, PROCESS_INPUT_OUTPUT_FILE_NAME, QUIET_OPTION,
    READ_CHARACTERS_PREFIX, REMUXED_CONTAINERS, REMUXED_FILE_NAME, STANDARD_INPUT_PATH,
    STARTING_PERCENT, SUBTITLE_TRACKS_OPTION, SUBTITLES_ONLY_FILE_NAME, SUBTITLES_TRACK_TYPE,
    SUCCESS_EXIT_CODE, TESSERACT_PROGRAM, TIMED_TEXT_MINIMUM_VERSION, TRACK_FILE_EXTENSION,
    TRACK_FILE_SEPARATOR, TRACK_ID_SEPARATOR, TRACKS_FOLDER_PREFIX, TRACKS_MODE, UTF8_LOCALE,
    VERSION_OPTION, VERSION_PART_SEPARATOR, VERSION_PREFIX, VOBSUB_FILE_EXTENSION,
    VOBSUB_INDEX_EXTENSION, WARNINGS_EXIT_CODE,
};
use crate::defaults::create_private_folder;
use crate::session::ReadProblem;

/// VIDEO-02 and VIDEO-08: where MKVToolNix's two programs were found at start, and Tesseract,
/// which reads subtitles made of pictures, when it is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MkvToolNix {
    pub mkvmerge: PathBuf,
    pub mkvextract: PathBuf,
    pub tesseract: Option<PathBuf>,
}

impl MkvToolNix {
    /// VIDEO-02: both programs, looked for next to SubUTF8's own program and then in the folders
    /// of `PATH`, the same on every target. Relative folders are passed over, so the search never
    /// depends on the working folder.
    pub fn find(program_folder: Option<&Path>, search_path: Option<&OsStr>) -> Option<Self> {
        let folders: Vec<PathBuf> = program_folder
            .map(Path::to_path_buf)
            .into_iter()
            .chain(search_path.into_iter().flat_map(env::split_paths))
            .filter(|folder| folder.is_absolute())
            .collect();
        let find_program = |name: &str| {
            folders
                .iter()
                .map(|folder| folder.join(name))
                .find(|candidate| is_executable(candidate))
        };
        Some(Self {
            mkvmerge: find_program(MKVMERGE_PROGRAM)?,
            mkvextract: find_program(MKVEXTRACT_PROGRAM)?,
            tesseract: find_program(TESSERACT_PROGRAM),
        })
    }
}

/// VIDEO-04: a SubRip track's text as the video stores it, without the byte-order mark that
/// `mkvextract` writes in every version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedTrack {
    pub track: SubtitleTrack,
    pub text: Arc<[u8]>,
}

/// VIDEO-09: a track to extract, with its number in the Matroska file, which the index goes by.
#[derive(Debug, Clone)]
struct WantedTrack {
    track: SubtitleTrack,
    number: Option<u64>,
}

/// VIDEO-03: a subtitle track that is not read, for the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftOutTrack {
    /// ASS, WebVTT or pictures, as its codec ID says.
    NotSubRip { id: u32, codec_id: String },
    /// LIMIT-01, by the track's statistics, so it is not extracted at all.
    TooLarge { id: u32 },
    /// VIDEO-08: pictures, without Tesseract to read them.
    NoOcr { id: u32, codec_id: String },
}

impl LeftOutTrack {
    fn id(&self) -> u32 {
        match self {
            Self::NotSubRip { id, .. } | Self::TooLarge { id } | Self::NoOcr { id, .. } => *id,
        }
    }

    /// VIDEO-03: a track of a video's copy under its ID in the video.
    fn in_video(self, video_id: impl Fn(u32) -> u32) -> Self {
        match self {
            Self::NotSubRip { id, codec_id } => Self::NotSubRip {
                id: video_id(id),
                codec_id,
            },
            Self::TooLarge { id } => Self::TooLarge { id: video_id(id) },
            Self::NoOcr { id, codec_id } => Self::NoOcr {
                id: video_id(id),
                codec_id,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoTracks {
    pub tracks: Vec<ExtractedTrack>,
    pub left_out: Vec<LeftOutTrack>,
}

/// VIDEO-10: a video's subtitle tracks that SubUTF8 can take out, before any is, and the others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackList {
    pub tracks: Vec<SubtitleTrack>,
    pub left_out: Vec<LeftOutTrack>,
}

/// VIDEO-06: why a video's subtitles were not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoProblem {
    /// MKVToolNix is not installed, or no longer where it was found.
    NoMkvToolNix,
    /// SAFE-11, SAFE-12 or ENC-01, for the video itself.
    Unreadable(ReadProblem),
    /// SET-02: the data folder cannot hold the private folder, with the system's reason.
    DataFolderNotWritable(io::ErrorKind),
    /// VIDEO-01: `mkvmerge` recognised another kind of file, or none.
    NotAVideo,
    /// VIDEO-06: an MP4 read by MKVToolNix before 75, which cannot see its subtitles; the version.
    MkvToolNixTooOld(String),
    /// LIMIT-01: a track grew past the limit while it was extracted.
    TrackTooLarge,
    /// MKVToolNix stopped with an error: its first error line, when it wrote one.
    Failed(Option<String>),
    Cancelled,
}

/// VIDEO-01 to VIDEO-04 and VIDEO-06: the SubRip tracks of a chosen video, and the subtitle
/// tracks it leaves out. `video` has passed the checks of a chosen file, the allowed area
/// included (SAFE-11 to SAFE-13). It is opened again as subtitle files are (SAFE-11, SAFE-12) and
/// handed to MKVToolNix, which writes only into a private folder in the data folder; the folder
/// is gone when this returns. It blocks until MKVToolNix finishes or is stopped. Pictures are
/// read in the track's language, else `saved_language` (VIDEO-08). `progress` follows how much of
/// the video has been read, in percent (VIDEO-06). With `chosen`, only the tracks with those IDs
/// are taken out (VIDEO-10).
pub fn read_video(
    video: &Path,
    tools: Option<&MkvToolNix>,
    data_folder: &Path,
    saved_language: Option<&SubtitleLanguage>,
    cancel: &AtomicBool,
    progress: &AtomicU8,
    chosen: Option<&[u32]>,
) -> Result<VideoTracks, VideoProblem> {
    progress.store(STARTING_PERCENT, Ordering::Relaxed);
    let tools = tools.ok_or(VideoProblem::NoMkvToolNix)?;
    let video = open_source(video).map_err(|error| VideoProblem::Unreadable(error.into()))?;
    let folder = private_folder(data_folder)?;
    let ocr = tools.tesseract.as_deref().map(|tesseract| Ocr {
        tesseract,
        saved_language,
    });
    let reading = Reading {
        tools,
        folder: folder.path(),
        ocr: ocr.as_ref(),
        cancel,
        progress,
        chosen,
    };
    let identification = identify(tools, &video, folder.path(), cancel)?;
    if identification.container.is_matroska() {
        return read_matroska(&reading, &video, identification);
    }
    if !identification.container.is_remuxed() {
        return Err(VideoProblem::NotAVideo);
    }
    read_remuxed(&reading, &video, identification)
}

/// VIDEO-10: a video's subtitle tracks as `read_video` would take them out, found by `mkvmerge
/// -J` alone, so the person can choose among them first. The video is opened and checked as for
/// reading; nothing is extracted.
pub fn list_tracks(
    video: &Path,
    tools: Option<&MkvToolNix>,
    data_folder: &Path,
    cancel: &AtomicBool,
) -> Result<TrackList, VideoProblem> {
    let tools = tools.ok_or(VideoProblem::NoMkvToolNix)?;
    let video = open_source(video).map_err(|error| VideoProblem::Unreadable(error.into()))?;
    let folder = private_folder(data_folder)?;
    let identification = identify(tools, &video, folder.path(), cancel)?;
    let can_read_pictures = tools.tesseract.is_some();
    if identification.container.is_matroska() {
        let (wanted, left_out) = pick_tracks(identification, can_read_pictures);
        let tracks = wanted.into_iter().map(|wanted| wanted.track).collect();
        return Ok(TrackList { tracks, left_out });
    }
    if !identification.container.is_remuxed() {
        return Err(VideoProblem::NotAVideo);
    }
    let is_mp4 = identification.container.is_mp4();
    let (copied, left_out) = split_subtitle_tracks(identification.tracks, can_read_pictures);
    if is_mp4 && copied.is_empty() && left_out.is_empty() {
        check_timed_text_support(tools)?;
    }
    let tracks = copied.into_iter().map(copied_track).collect();
    Ok(TrackList { tracks, left_out })
}

/// VIDEO-10: a track of another kind of video as its copy will hold it: text becomes SubRip, and
/// pictures keep their format.
fn copied_track(track: IdentifiedTrack) -> SubtitleTrack {
    let format = picture_codec_id(track.codec.as_deref())
        .and_then(TrackFormat::of_codec)
        .unwrap_or(TrackFormat::SubRip);
    track.properties.subtitle_track(track.id, format)
}

/// VIDEO-10: without a choice, every track is taken out.
fn is_chosen(chosen: Option<&[u32]>, id: u32) -> bool {
    chosen.is_none_or(|ids| ids.contains(&id))
}

/// What reading one video needs besides the video itself.
#[derive(Clone, Copy)]
struct Reading<'setup> {
    tools: &'setup MkvToolNix,
    folder: &'setup Path,
    ocr: Option<&'setup Ocr<'setup>>,
    cancel: &'setup AtomicBool,
    progress: &'setup AtomicU8,
    /// VIDEO-10: the IDs of the tracks to take out, when the person chose some.
    chosen: Option<&'setup [u32]>,
}

/// VIDEO-08: Tesseract, and the saved language for picture tracks without their own.
struct Ocr<'setup> {
    tesseract: &'setup Path,
    saved_language: Option<&'setup SubtitleLanguage>,
}

/// VIDEO-02, VIDEO-03 and VIDEO-09: a Matroska file's SubRip tracks, all taken out in one pass.
fn read_matroska(
    reading: &Reading<'_>,
    video: &File,
    identification: Identification,
) -> Result<VideoTracks, VideoProblem> {
    let (wanted, left_out) = pick_tracks(identification, reading.ocr.is_some());
    let wanted: Vec<WantedTrack> = wanted
        .into_iter()
        .filter(|wanted| is_chosen(reading.chosen, wanted.track.id))
        .collect();
    if wanted.is_empty() {
        return Ok(VideoTracks {
            tracks: Vec::new(),
            left_out,
        });
    }
    let tracks = extract_wanted(reading, video, wanted)?;
    Ok(VideoTracks { tracks, left_out })
}

/// VIDEO-02 and VIDEO-09: the wanted tracks, from a small file of their blocks when the video's
/// index places them all, else from the video itself.
fn extract_wanted(
    reading: &Reading<'_>,
    video: &File,
    wanted: Vec<WantedTrack>,
) -> Result<Vec<ExtractedTrack>, VideoProblem> {
    let copy = indexed_copy(reading, video, &wanted)?;
    if reading.cancel.load(Ordering::Relaxed) {
        return Err(VideoProblem::Cancelled);
    }
    if copy.is_none() {
        reading.progress.store(STARTING_PERCENT, Ordering::Relaxed);
    }
    extract(reading, copy.as_ref().unwrap_or(video), wanted)
}

/// VIDEO-09: the wanted tracks' blocks, read through the video's index into a small Matroska file
/// in the private folder, which is returned open; the clusters read are the progress (VIDEO-06).
/// None when a track's number is not known, the index cannot be used, or the file would pass
/// LIMIT-06, which the guard holds it to.
fn indexed_copy(
    reading: &Reading<'_>,
    video: &File,
    wanted: &[WantedTrack],
) -> Result<Option<File>, VideoProblem> {
    let tracks: Option<Vec<IndexedTrack>> = wanted
        .iter()
        .map(|wanted| {
            Some(IndexedTrack {
                number: wanted.number?,
                maximum_bytes: maximum_track_bytes(wanted.track.format),
            })
        })
        .collect();
    let read = |offset, length| read_part(reading, video, offset, length);
    let report = |done, total| report_progress(reading.progress, done, total);
    let fits = |bytes: &Vec<u8>| {
        u64::try_from(bytes.len()).is_ok_and(|length| length <= MAXIMUM_PICTURE_TRACK_BYTES)
    };
    let small_file = tracks
        .and_then(|tracks| subtitles_only(read, &tracks, report))
        .filter(fits);
    let Some(bytes) = small_file else {
        return Ok(None);
    };
    let path = reading.folder.join(SUBTITLES_ONLY_FILE_NAME);
    create_output(&path)?
        .write_all(&bytes)
        .map_err(|error| VideoProblem::DataFolderNotWritable(error.kind()))?;
    open_source(&path)
        .map(Some)
        .map_err(|_| VideoProblem::Failed(None))
}

/// VIDEO-09: up to `length` bytes of the video at `offset`, fewer at its end; None once Cancel is
/// pressed or the read fails.
fn read_part(reading: &Reading<'_>, video: &File, offset: u64, length: usize) -> Option<Vec<u8>> {
    if reading.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut part = vec![0; length];
    let mut filled = 0;
    while filled < length {
        let position = offset.checked_add(u64::try_from(filled).ok()?)?;
        let read = video.read_at(&mut part[filled..], position).ok()?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    part.truncate(filled);
    Some(part)
}

/// VIDEO-06: `done` of `total`, bytes read or clusters copied, as a percentage, which stays below
/// 100 until the reading is finished and never goes back.
fn report_progress(progress: &AtomicU8, done: u64, total: u64) {
    if total == 0 {
        return;
    }
    let percent = done.saturating_mul(u64::from(FINISHED_PERCENT)) / total;
    let running = u8::try_from(percent)
        .unwrap_or(LAST_RUNNING_PERCENT)
        .min(LAST_RUNNING_PERCENT);
    progress.fetch_max(running, Ordering::Relaxed);
}

/// VIDEO-06: how many bytes a running program has read, as the system counts them.
fn bytes_read(program_id: u32) -> Option<u64> {
    let counters = Path::new(PROCESS_FOLDER)
        .join(program_id.to_string())
        .join(PROCESS_INPUT_OUTPUT_FILE_NAME);
    let counters = fs::read_to_string(counters).ok()?;
    let count = counters
        .lines()
        .find_map(|line| line.strip_prefix(READ_CHARACTERS_PREFIX))?;
    count.trim().parse().ok()
}

/// VIDEO-02 and VIDEO-03: another kind of video has its text subtitle tracks copied into a
/// Matroska file in the private folder, which is then read as a Matroska video; its tracks keep
/// the video's IDs. Tracks made of pictures are never copied, and a video without text subtitles
/// is not copied at all. MKVToolNix before 75 cannot see MP4's subtitles, so an MP4 without any
/// says so (VIDEO-06).
fn read_remuxed(
    reading: &Reading<'_>,
    video: &File,
    identification: Identification,
) -> Result<VideoTracks, VideoProblem> {
    let is_mp4 = identification.container.is_mp4();
    let (copied, pictures) = split_subtitle_tracks(identification.tracks, reading.ocr.is_some());
    let has_no_subtitles = copied.is_empty() && pictures.is_empty();
    if is_mp4 && has_no_subtitles {
        check_timed_text_support(reading.tools)?;
    }
    let text_track_ids: Vec<u32> = copied
        .iter()
        .map(|track| track.id)
        .filter(|id| is_chosen(reading.chosen, *id))
        .collect();
    if text_track_ids.is_empty() {
        return Ok(VideoTracks {
            tracks: Vec::new(),
            left_out: pictures,
        });
    }
    let copy = remux(reading, video, &text_track_ids)?;
    let copy_identification = identify(reading.tools, &copy, reading.folder, reading.cancel)?;
    let whole_copy = Reading {
        chosen: None,
        ..*reading
    };
    let read = read_matroska(&whole_copy, &copy, copy_identification)?;
    Ok(with_video_ids(read, &text_track_ids, pictures))
}

/// VIDEO-03 and VIDEO-08: a video's subtitle tracks to copy, and those made of pictures that are
/// left out, under the Matroska codec ID the page names them by. Pictures that OCR reads are
/// copied when Tesseract is installed.
fn split_subtitle_tracks(
    tracks: Vec<IdentifiedTrack>,
    can_read_pictures: bool,
) -> (Vec<IdentifiedTrack>, Vec<LeftOutTrack>) {
    let mut copied = Vec::new();
    let mut pictures = Vec::new();
    let subtitle_tracks = tracks
        .into_iter()
        .filter(|track| track.kind == SUBTITLES_TRACK_TYPE);
    for track in subtitle_tracks {
        let Some(codec_id) = picture_codec_id(track.codec.as_deref()) else {
            copied.push(track);
            continue;
        };
        let is_readable = TrackFormat::of_codec(codec_id).is_some();
        if is_readable && can_read_pictures {
            copied.push(track);
            continue;
        }
        pictures.push(left_out_pictures(track.id, codec_id, is_readable));
    }
    (copied, pictures)
}

/// VIDEO-08: pictures OCR could read only lack Tesseract; others are not read at all.
fn left_out_pictures(id: u32, codec_id: &str, is_readable: bool) -> LeftOutTrack {
    let codec_id = String::from(codec_id);
    if is_readable {
        return LeftOutTrack::NoOcr { id, codec_id };
    }
    LeftOutTrack::NotSubRip { id, codec_id }
}

fn picture_codec_id(codec: Option<&str>) -> Option<&'static str> {
    PICTURE_SUBTITLE_CODECS
        .iter()
        .find(|(name, _)| Some(*name) == codec)
        .map(|(_, codec_id)| *codec_id)
}

/// VIDEO-03: the copy numbers its tracks from 0 in the video's order, so each takes back its ID
/// in the video; the tracks made of pictures join those left out.
fn with_video_ids(
    read: VideoTracks,
    video_track_ids: &[u32],
    pictures: Vec<LeftOutTrack>,
) -> VideoTracks {
    let video_id = |copy_id: u32| {
        usize::try_from(copy_id)
            .ok()
            .and_then(|position| video_track_ids.get(position))
            .copied()
            .unwrap_or(copy_id)
    };
    let tracks = read
        .tracks
        .into_iter()
        .map(|mut extracted| {
            extracted.track.id = video_id(extracted.track.id);
            extracted
        })
        .collect();
    let mut left_out: Vec<LeftOutTrack> = read
        .left_out
        .into_iter()
        .map(|track| track.in_video(video_id))
        .chain(pictures)
        .collect();
    left_out.sort_by_key(LeftOutTrack::id);
    VideoTracks { tracks, left_out }
}

/// VIDEO-06: MKVToolNix before 75 lists no subtitles in an MP4, so for an MP4 without any its
/// version is the reason. A version that cannot be read is taken as new enough.
fn check_timed_text_support(tools: &MkvToolNix) -> Result<(), VideoProblem> {
    let Some(version) = mkvmerge_version(tools) else {
        return Ok(());
    };
    let is_too_old =
        major_version(&version).is_some_and(|major| major < TIMED_TEXT_MINIMUM_VERSION);
    if is_too_old {
        return Err(VideoProblem::MkvToolNixTooOld(version));
    }
    Ok(())
}

/// VIDEO-02: `mkvmerge --version`, run as the other commands are, gives such as `65.0.0`.
fn mkvmerge_version(tools: &MkvToolNix) -> Option<String> {
    let output = Command::new(&tools.mkvmerge)
        .arg(VERSION_OPTION)
        .env_clear()
        .env(LOCALE_VARIABLE, UTF8_LOCALE)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    version_of(&String::from_utf8_lossy(&output.stdout))
}

fn version_of(text: &str) -> Option<String> {
    text.split_whitespace()
        .filter_map(|word| word.strip_prefix(VERSION_PREFIX))
        .find(|version| version.starts_with(|character: char| character.is_ascii_digit()))
        .map(str::to_owned)
}

fn major_version(version: &str) -> Option<u32> {
    version.split(VERSION_PART_SEPARATOR).next()?.parse().ok()
}

/// VIDEO-02: private folders that a crash left in the data folder are removed at start. Files,
/// links and other folders are left alone.
pub fn remove_leftovers(data_folder: &Path) {
    let Ok(entries) = fs::read_dir(data_folder) else {
        return;
    };
    let leftovers = entries.flatten().filter(|entry| {
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        is_folder
            && entry
                .file_name()
                .as_bytes()
                .starts_with(TRACKS_FOLDER_PREFIX.as_bytes())
    });
    for leftover in leftovers {
        fs::remove_dir_all(leftover.path()).ok();
    }
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|metadata| {
        metadata.is_file() && metadata.permissions().mode() & EXECUTE_PERMISSION_BITS != 0
    })
}

/// VIDEO-02 and SAFE-19: a folder that only SubUTF8's user can open, in the data folder, which
/// is made private too when it is missing. It is removed when dropped.
fn private_folder(data_folder: &Path) -> Result<TempDir, VideoProblem> {
    let not_writable = |error: io::Error| VideoProblem::DataFolderNotWritable(error.kind());
    create_private_folder(&data_folder.join(TRACKS_FOLDER_PREFIX)).map_err(not_writable)?;
    Builder::new()
        .prefix(TRACKS_FOLDER_PREFIX)
        .permissions(Permissions::from_mode(PRIVATE_FOLDER_PERMISSIONS))
        .tempdir_in(data_folder)
        .map_err(not_writable)
}

/// VIDEO-01: what `mkvmerge -J` says about the video. Exit code 2 skips it, with MKVToolNix's
/// first error.
fn identify(
    tools: &MkvToolNix,
    video: &File,
    folder: &Path,
    cancel: &AtomicBool,
) -> Result<Identification, VideoProblem> {
    let output_path = folder.join(IDENTIFICATION_FILE_NAME);
    let mut command = Command::new(&tools.mkvmerge);
    command
        .args([
            INTERFACE_LANGUAGE_OPTION,
            INTERFACE_LANGUAGE,
            IDENTIFY_AS_JSON_OPTION,
            STANDARD_INPUT_PATH,
        ])
        .stdout(create_output(&output_path)?)
        .stderr(Stdio::null());
    let status = run_guarded(command, Some(video), folder, cancel, None)?;
    let identification = read_source(&output_path)
        .ok()
        .and_then(|json| serde_json::from_slice::<Identification>(&json).ok());
    if !succeeded(status) {
        let first_error = identification.and_then(|found| found.errors.into_iter().next());
        return Err(VideoProblem::Failed(first_error));
    }
    identification.ok_or(VideoProblem::Failed(None))
}

/// VIDEO-03 and VIDEO-08: a Matroska file's tracks to extract, and its other subtitle tracks
/// with why they are left out. A text track whose statistics already put it over LIMIT-01, or a
/// picture track over LIMIT-06, is not extracted, and pictures need Tesseract.
fn pick_tracks(
    identification: Identification,
    can_read_pictures: bool,
) -> (Vec<WantedTrack>, Vec<LeftOutTrack>) {
    let mut wanted = Vec::new();
    let mut left_out = Vec::new();
    let subtitle_tracks = identification
        .tracks
        .into_iter()
        .filter(|track| track.kind == SUBTITLES_TRACK_TYPE);
    for track in subtitle_tracks {
        let codec_id = track.properties.codec_id.clone().unwrap_or_default();
        let Some(format) = TrackFormat::of_codec(&codec_id) else {
            left_out.push(LeftOutTrack::NotSubRip {
                id: track.id,
                codec_id,
            });
            continue;
        };
        if format.is_picture() && !can_read_pictures {
            left_out.push(LeftOutTrack::NoOcr {
                id: track.id,
                codec_id,
            });
            continue;
        }
        let statistics_bytes = track.properties.statistics_bytes();
        if statistics_bytes.is_some_and(|bytes| bytes > maximum_track_bytes(format)) {
            left_out.push(LeftOutTrack::TooLarge { id: track.id });
            continue;
        }
        wanted.push(WantedTrack {
            number: track.properties.number,
            track: track.properties.subtitle_track(track.id, format),
        });
    }
    (wanted, left_out)
}

/// VIDEO-02: every wanted track in one pass of `mkvextract` over `source`, the video or a small
/// file of its blocks (VIDEO-09), each into its own file, named relative to the private folder it
/// runs in. The reading is then finished, whatever OCR still does (VIDEO-06).
fn extract(
    reading: &Reading<'_>,
    source: &File,
    wanted: Vec<WantedTrack>,
) -> Result<Vec<ExtractedTrack>, VideoProblem> {
    let track_files = wanted.iter().map(|WantedTrack { track, .. }| {
        format!(
            "{}{TRACK_FILE_SEPARATOR}{}",
            track.id,
            track_file_name(track.id, track.format)
        )
    });
    let mut command = Command::new(&reading.tools.mkvextract);
    command
        .args([
            INTERFACE_LANGUAGE_OPTION,
            INTERFACE_LANGUAGE,
            QUIET_OPTION,
            STANDARD_INPUT_PATH,
            TRACKS_MODE,
        ])
        .args(track_files);
    run_writing(command, source, reading)?;
    reading.progress.store(FINISHED_PERCENT, Ordering::Relaxed);
    wanted
        .into_iter()
        .map(|wanted| read_track(reading, wanted.track))
        .collect()
}

/// VIDEO-02: `mkvmerge` copies the video's subtitle tracks with these IDs, and nothing else, into
/// a Matroska file in the private folder, which is returned open.
fn remux(reading: &Reading<'_>, video: &File, track_ids: &[u32]) -> Result<File, VideoProblem> {
    let track_list: Vec<String> = track_ids.iter().map(u32::to_string).collect();
    let mut command = Command::new(&reading.tools.mkvmerge);
    command
        .args([
            INTERFACE_LANGUAGE_OPTION,
            INTERFACE_LANGUAGE,
            QUIET_OPTION,
            OUTPUT_OPTION,
            REMUXED_FILE_NAME,
            NO_VIDEO_OPTION,
            NO_AUDIO_OPTION,
            NO_CHAPTERS_OPTION,
            NO_GLOBAL_TAGS_OPTION,
            SUBTITLE_TRACKS_OPTION,
        ])
        .arg(track_list.join(TRACK_ID_SEPARATOR))
        .arg(STANDARD_INPUT_PATH);
    run_writing(command, video, reading)?;
    let copy = reading.folder.join(REMUXED_FILE_NAME);
    open_source(&copy).map_err(|_| VideoProblem::Failed(None))
}

/// VIDEO-02 and VIDEO-06: runs a program that reads `input` and writes into the private folder,
/// with its messages kept there and its progress followed. Exit code 2 skips the video, with
/// MKVToolNix's first error line.
fn run_writing(
    mut command: Command,
    input: &File,
    reading: &Reading<'_>,
) -> Result<(), VideoProblem> {
    let messages_path = reading.folder.join(MESSAGES_FILE_NAME);
    let messages = create_output(&messages_path)?;
    let error_messages = messages
        .try_clone()
        .map_err(|error| VideoProblem::DataFolderNotWritable(error.kind()))?;
    command.stdout(messages).stderr(error_messages);
    let status = run_guarded(
        command,
        Some(input),
        reading.folder,
        reading.cancel,
        Some(reading.progress),
    )?;
    if succeeded(status) {
        return Ok(());
    }
    let messages = read_source(&messages_path).unwrap_or_default();
    Err(VideoProblem::Failed(first_error_line(&messages)))
}

/// The file `mkvextract` writes a track to; VobSub's index goes beside its `.sub` file.
fn track_file_name(id: u32, format: TrackFormat) -> String {
    let extension = match format {
        TrackFormat::Pgs => PGS_FILE_EXTENSION,
        TrackFormat::VobSub => VOBSUB_FILE_EXTENSION,
        TrackFormat::SubRip | TrackFormat::Ass | TrackFormat::Ssa | TrackFormat::WebVtt => {
            TRACK_FILE_EXTENSION
        }
    };
    format!("{id}{extension}")
}

/// LIMIT-01 for text, LIMIT-06 for pictures.
fn maximum_track_bytes(format: TrackFormat) -> u64 {
    if format.is_picture() {
        return MAXIMUM_PICTURE_TRACK_BYTES;
    }
    MAXIMUM_FILE_BYTES
}

/// VIDEO-04 and VIDEO-07: exactly one byte-order mark is removed, as a second would be the
/// track's own. ASS, SSA and WebVTT then become SubRip; their text is UTF-8, as Matroska keeps it.
fn read_track(reading: &Reading<'_>, track: SubtitleTrack) -> Result<ExtractedTrack, VideoProblem> {
    let ocr = reading.ocr.filter(|_| track.format.is_picture());
    if let Some(ocr) = ocr {
        return read_pictures(reading, ocr, track);
    }
    let path = reading.folder.join(track_file_name(track.id, track.format));
    let bytes = read_source(&path).map_err(|error| match error {
        ReadError::TooLarge { .. } => VideoProblem::TrackTooLarge,
        ReadError::Unreadable(_) | ReadError::NotRegularFile | ReadError::SymbolicLink => {
            VideoProblem::Failed(None)
        }
    })?;
    let text = bytes
        .strip_prefix(UTF8_BYTE_ORDER_MARK.as_bytes())
        .unwrap_or(&bytes);
    if track.format == TrackFormat::SubRip {
        return Ok(ExtractedTrack {
            track,
            text: Arc::from(text),
        });
    }
    let subrip = to_subrip(track.format, &String::from_utf8_lossy(text));
    Ok(ExtractedTrack {
        track,
        text: Arc::from(subrip.into_bytes()),
    })
}

/// VIDEO-08: a picture track's text, read with OCR a batch of pictures at a time, as SubRip.
fn read_pictures(
    reading: &Reading<'_>,
    ocr: &Ocr<'_>,
    track: SubtitleTrack,
) -> Result<ExtractedTrack, VideoProblem> {
    let subtitles = decode_pictures(reading.folder, &track)?;
    let language = ocr_language(ocr, track.language.as_ref());
    let mut texts = Vec::with_capacity(subtitles.len());
    for batch in subtitles.chunks(OCR_BATCH_SIZE) {
        texts.extend(recognise(reading, ocr, batch, &language)?);
    }
    let subrip = subrip_from_ocr(&subtitles, &texts);
    Ok(ExtractedTrack {
        track,
        text: Arc::from(subrip.into_bytes()),
    })
}

fn decode_pictures(
    folder: &Path,
    track: &SubtitleTrack,
) -> Result<Vec<PictureSubtitle>, VideoProblem> {
    let data = read_picture_file(&folder.join(track_file_name(track.id, track.format)))?;
    if track.format == TrackFormat::Pgs {
        return Ok(pgs_subtitles(&data));
    }
    let index_name = format!("{}{VOBSUB_INDEX_EXTENSION}", track.id);
    let index = read_picture_file(&folder.join(index_name))?;
    Ok(vobsub_subtitles(&String::from_utf8_lossy(&index), &data))
}

/// LIMIT-06: a picture track's file in the private folder.
fn read_picture_file(path: &Path) -> Result<Vec<u8>, VideoProblem> {
    let metadata = fs::symlink_metadata(path).map_err(|_| VideoProblem::Failed(None))?;
    if !metadata.is_file() {
        return Err(VideoProblem::Failed(None));
    }
    if metadata.len() > MAXIMUM_PICTURE_TRACK_BYTES {
        return Err(VideoProblem::TrackTooLarge);
    }
    fs::read(path).map_err(|_| VideoProblem::Failed(None))
}

/// VIDEO-08: the track's language, else the saved one, as Tesseract names it, when Tesseract
/// has that language; otherwise English.
fn ocr_language(ocr: &Ocr<'_>, track_language: Option<&SubtitleLanguage>) -> String {
    let installed = installed_languages(ocr.tesseract);
    [track_language, ocr.saved_language]
        .into_iter()
        .flatten()
        .filter_map(SubtitleLanguage::terminology_code)
        .find(|code| installed.iter().any(|language| language == code))
        .map_or_else(|| String::from(OCR_FALLBACK_LANGUAGE), str::to_owned)
}

/// `tesseract --list-langs` names a language a line, after a heading; versions differ in which
/// output they use.
fn installed_languages(tesseract: &Path) -> Vec<String> {
    let Ok(output) = Command::new(tesseract)
        .arg(OCR_LIST_LANGUAGES_OPTION)
        .env_clear()
        .env(LOCALE_VARIABLE, UTF8_LOCALE)
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    [output.stdout, output.stderr]
        .iter()
        .flat_map(|stream| {
            String::from_utf8_lossy(stream)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.contains(char::is_whitespace))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// VIDEO-08: one batch through Tesseract, as greymaps in the private folder; its texts come in
/// order, a form feed after each.
fn recognise(
    reading: &Reading<'_>,
    ocr: &Ocr<'_>,
    batch: &[PictureSubtitle],
    language: &str,
) -> Result<Vec<String>, VideoProblem> {
    let not_writable = |error: io::Error| VideoProblem::DataFolderNotWritable(error.kind());
    let mut list = String::new();
    for (position, subtitle) in batch.iter().enumerate() {
        let name = format!("{position}{OCR_PICTURE_EXTENSION}");
        let greymap = portable_greymap(&subtitle.picture);
        fs::write(reading.folder.join(&name), greymap).map_err(not_writable)?;
        list.push_str(&name);
        list.push('\n');
    }
    fs::write(reading.folder.join(OCR_PICTURE_LIST_FILE_NAME), list).map_err(not_writable)?;
    let text_path = reading.folder.join(OCR_TEXT_FILE_NAME);
    let messages_path = reading.folder.join(MESSAGES_FILE_NAME);
    let mut command = Command::new(ocr.tesseract);
    command
        .args([
            OCR_PICTURE_LIST_FILE_NAME,
            OCR_TO_STANDARD_OUTPUT,
            OCR_LANGUAGE_OPTION,
            language,
            OCR_PAGE_MODE_OPTION,
            OCR_PAGE_MODE,
        ])
        .stdout(create_output(&text_path)?)
        .stderr(create_output(&messages_path)?);
    let status = run_guarded(command, None, reading.folder, reading.cancel, None)?;
    if !status.success() {
        let messages = read_source(&messages_path).unwrap_or_default();
        return Err(VideoProblem::Failed(first_error_line(&messages)));
    }
    let text = read_source(&text_path).map_err(|_| VideoProblem::Failed(None))?;
    let pages: Vec<String> = String::from_utf8_lossy(&text)
        .split(OCR_PAGE_SEPARATOR)
        .map(str::to_owned)
        .collect();
    if pages.len() < batch.len() {
        return Err(VideoProblem::Failed(None));
    }
    Ok(pages.into_iter().take(batch.len()).collect())
}

fn create_output(path: &Path) -> Result<File, VideoProblem> {
    File::create(path).map_err(|error| VideoProblem::DataFolderNotWritable(error.kind()))
}

/// VIDEO-02, VIDEO-06 and VIDEO-08: runs MKVToolNix's programs or Tesseract in the private
/// folder, with the video, if any, as standard input. No shell is involved, and the environment
/// is emptied but for the locale, so variables such as `MKVTOOLNIX_OPTIONS` cannot add options,
/// and for one thread for Tesseract, which is faster with many small pictures; MKVToolNix
/// ignores it. Every 100 ms the program is stopped if Cancel was pressed or a file in the folder
/// grew past its limit, and `progress`, when given, follows how much of its input it has read.
fn run_guarded(
    mut command: Command,
    input: Option<&File>,
    folder: &Path,
    cancel: &AtomicBool,
    progress: Option<&AtomicU8>,
) -> Result<ExitStatus, VideoProblem> {
    let input_bytes = input
        .and_then(|video| video.metadata().ok())
        .map_or(0, |metadata| metadata.len());
    let standard_input =
        match input {
            Some(video) => Stdio::from(video.try_clone().map_err(|error| {
                VideoProblem::Unreadable(ReadProblem::Unreadable(error.kind()))
            })?),
            None => Stdio::null(),
        };
    let mut program = command
        .env_clear()
        .env(LOCALE_VARIABLE, UTF8_LOCALE)
        .env(OCR_THREAD_LIMIT_VARIABLE, OCR_THREAD_LIMIT)
        .current_dir(folder)
        .stdin(standard_input)
        .spawn()
        .map_err(start_problem)?;
    loop {
        let problem = match program.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => guard_problem(folder, cancel),
            Err(error) => Some(VideoProblem::Failed(Some(error.to_string()))),
        };
        if let Some(problem) = problem {
            stop(&mut program);
            return Err(problem);
        }
        if let Some(progress) = progress {
            let done = bytes_read(program.id()).unwrap_or_default();
            report_progress(progress, done, input_bytes);
        }
        thread::sleep(GUARD_INTERVAL);
    }
}

fn guard_problem(folder: &Path, cancel: &AtomicBool) -> Option<VideoProblem> {
    if cancel.load(Ordering::Relaxed) {
        return Some(VideoProblem::Cancelled);
    }
    holds_file_past_limit(folder).then_some(VideoProblem::TrackTooLarge)
}

/// LIMIT-01 for a text track's file, and LIMIT-06 for anything else: pictures, a video's copy,
/// and the files OCR reads.
fn holds_file_past_limit(folder: &Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let is_text = entry
            .file_name()
            .as_bytes()
            .ends_with(TRACK_FILE_EXTENSION.as_bytes());
        let limit = if is_text {
            MAXIMUM_FILE_BYTES
        } else {
            MAXIMUM_PICTURE_TRACK_BYTES
        };
        entry
            .metadata()
            .is_ok_and(|metadata| metadata.len() > limit)
    })
}

fn stop(program: &mut Child) {
    program.kill().ok();
    program.wait().ok();
}

/// A program the system cannot find was removed since start.
fn start_problem(error: io::Error) -> VideoProblem {
    if error.kind() == io::ErrorKind::NotFound {
        return VideoProblem::NoMkvToolNix;
    }
    VideoProblem::Failed(Some(error.to_string()))
}

/// VIDEO-06: exit code 0, or 1 for warnings only.
fn succeeded(status: ExitStatus) -> bool {
    matches!(status.code(), Some(SUCCESS_EXIT_CODE | WARNINGS_EXIT_CODE))
}

/// VIDEO-06: MKVToolNix's first error line without its prefix, since warnings come first; else
/// its first line.
fn first_error_line(messages: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(messages);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let error = lines
        .iter()
        .find_map(|line| line.strip_prefix(ERROR_LINE_PREFIX));
    error
        .map(str::trim)
        .or(lines.first().copied())
        .map(str::to_owned)
}

/// What `mkvmerge -J` says, as far as SubUTF8 needs it. Versions differ (format 14 in 65, 20 from
/// 92), so anything but a track's ID and type may be missing.
#[derive(Deserialize)]
struct Identification {
    #[serde(default)]
    container: Container,
    #[serde(default)]
    tracks: Vec<IdentifiedTrack>,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Default, Deserialize)]
struct Container {
    #[serde(default)]
    recognized: bool,
    #[serde(rename = "type")]
    kind: Option<String>,
}

impl Container {
    fn is_matroska(&self) -> bool {
        self.is_one_of(&[MATROSKA_CONTAINER])
    }

    /// VIDEO-01: MP4, MPEG transport streams, Ogg and AVI.
    fn is_remuxed(&self) -> bool {
        self.is_one_of(&REMUXED_CONTAINERS)
    }

    fn is_mp4(&self) -> bool {
        self.is_one_of(&MP4_CONTAINERS)
    }

    fn is_one_of(&self, kinds: &[&str]) -> bool {
        self.recognized
            && self
                .kind
                .as_deref()
                .is_some_and(|kind| kinds.contains(&kind))
    }
}

#[derive(Deserialize)]
struct IdentifiedTrack {
    id: u32,
    #[serde(rename = "type")]
    kind: String,
    /// What the track holds, in words such as `Timed Text` or `HDMV PGS`, in any video; Matroska
    /// files also give the codec ID.
    #[serde(default)]
    codec: Option<String>,
    #[serde(default)]
    properties: TrackProperties,
}

#[derive(Default, Deserialize)]
struct TrackProperties {
    codec_id: Option<String>,
    /// VIDEO-09: the track's number in the Matroska file, which its index goes by.
    number: Option<u64>,
    language: Option<String>,
    language_ietf: Option<String>,
    track_name: Option<String>,
    forced_track: Option<bool>,
    flag_hearing_impaired: Option<bool>,
    /// From 92 on, when the file has statistics tags; a number, written as a string.
    tag_number_of_bytes: Option<Value>,
}

impl TrackProperties {
    fn statistics_bytes(&self) -> Option<u64> {
        match self.tag_number_of_bytes.as_ref()? {
            Value::String(text) => text.parse().ok(),
            Value::Number(number) => number.as_u64(),
            _ => None,
        }
    }

    /// VIDEO-05: the track's language, from its IETF tag or its ISO 639-2 code.
    fn subtitle_track(self, id: u32, format: TrackFormat) -> SubtitleTrack {
        SubtitleTrack {
            id,
            language: SubtitleLanguage::from_matroska(
                self.language_ietf.as_deref(),
                self.language.as_deref(),
            ),
            name: self.track_name,
            forced: self.forced_track.unwrap_or(false),
            hearing_impaired: self.flag_hearing_impaired.unwrap_or(false),
            format,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::DEFAULTS_FILE_NAME;
    use crate::test_support::{
        ASS_SUBTITLES, USF_SUBTITLES, fixture_output, fixture_source, fixture_video,
        installed_tools, mux_video,
    };
    use encoding_rs::{WINDOWS_1250, WINDOWS_1252};
    use std::ops::RangeInclusive;
    use std::os::unix::fs::symlink;
    use std::time::{Duration, Instant};

    const SHELL: &str = "/bin/sh";
    const SHELL_SCRIPT_OPTION: &str = "-c";
    /// A test's guarded program must be stopped well within this.
    const STOP_WITHIN: Duration = Duration::from_secs(10);
    const CANCEL_AFTER: Duration = Duration::from_millis(200);
    /// Enough of a Matroska file for its header, but not for its tracks.
    const TRUNCATED_BYTES: usize = 100;
    const READ_ONLY_FOLDER: u32 = 0o555;
    const WRITABLE_FOLDER: u32 = 0o755;
    const PERMISSION_BITS: u32 = 0o777;
    const EXECUTABLE: u32 = 0o755;
    const NOT_EXECUTABLE: u32 = 0o644;
    const SSA_SUBTITLES: &str = "[Script Info]\nScriptType: v4.00\n\n[Events]\nFormat: Marked, \
        Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: Marked=0,\
        0:00:03.50,0:00:05.00,Default,,0000,0000,0000,,Second\nDialogue: Marked=0,0:00:01.00,\
        0:00:02.00,Default,,0000,0000,0000,,{\\i1}First{\\i0}\n";
    const WEBVTT_SUBTITLES: &str = "WEBVTT\n\nNOTE kept out\n\none\n00:01.000 --> 00:02.000 \
        align:start\n<v Ana>Bună ziua!</v>\n";
    /// The progress test's input, of which its program reads half.
    const PROGRESS_INPUT_BYTES: usize = 1024 * 1024;
    const PROGRESS_READ_BYTES: usize = PROGRESS_INPUT_BYTES / 2;
    const PROGRESS_EXPECTED_PERCENT: RangeInclusive<u8> = 40..=60;

    fn read(video: &Path, data_folder: &Path) -> Result<VideoTracks, VideoProblem> {
        read_video(
            video,
            Some(&installed_tools()),
            data_folder,
            None,
            &AtomicBool::new(false),
            &AtomicU8::new(STARTING_PERCENT),
            None,
        )
    }

    fn text(read: &VideoTracks, position: usize) -> String {
        String::from_utf8(read.tracks[position].text.to_vec()).unwrap()
    }

    /// The fixture's text, then the blank line `mkvextract` ends every SubRip file with.
    fn extracted(fixture: &str) -> String {
        let output = fixture_output(fixture);
        let text = output.strip_prefix(UTF8_BYTE_ORDER_MARK).unwrap();
        format!("{text}\n")
    }

    fn private_folders(data_folder: &Path) -> usize {
        fs::read_dir(data_folder).map_or(0, |entries| {
            entries
                .flatten()
                .filter(|entry| {
                    entry
                        .file_name()
                        .as_bytes()
                        .starts_with(TRACKS_FOLDER_PREFIX.as_bytes())
                })
                .count()
        })
    }

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & PERMISSION_BITS
    }

    fn shell(script: &str) -> Command {
        let mut command = Command::new(SHELL);
        command.args([SHELL_SCRIPT_OPTION, script]);
        command
    }

    /// VIDEO-02 and VIDEO-04, on the video fixtures: a track keeps the text it was muxed with,
    /// without `mkvextract`'s byte-order mark: right with the right character set, garbled with a
    /// wrong one (ENC-22), and with U+FFFD for each letter muxed without one (ENC-18). A missing
    /// data folder is made private (SAFE-19), no private folder stays behind, and a legacy name
    /// does not matter.
    #[test]
    fn tracks_hold_the_text_they_were_muxed_with() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let without = folder.path().join(OsStr::from_bytes(b"Fat\xe3.mks"));
        fs::copy(fixture_video("replaced-track.mks"), &without).unwrap();
        let expected = extracted("windows-1250-romanian");
        let right = read(&fixture_video("video-tracks.mkv"), &data).unwrap();
        assert_eq!(text(&right, 0), expected);
        assert_eq!(
            right.tracks[0].track.language,
            SubtitleLanguage::parse("ro").ok()
        );
        let (legacy_bytes, _, _) = WINDOWS_1250.encode(&expected);
        let (garbled, _, _) = WINDOWS_1252.decode(&legacy_bytes);
        let wrong = read(&fixture_video("garbled-track.mks"), &data).unwrap();
        assert_eq!(text(&wrong, 0), garbled);
        let replaced = text(&read(&without, &data).unwrap(), 0);
        assert!(replaced.contains(char::REPLACEMENT_CHARACTER));
        assert_eq!(mode(&data), PRIVATE_FOLDER_PERMISSIONS);
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-03, VIDEO-05 and VIDEO-07: text tracks come with their language, name and flags, an
    /// ASS track as SubRip; a track SubUTF8 does not read is named by its codec and not extracted.
    #[test]
    fn mixed_video_gives_its_text_tracks_and_names_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let signs = folder.path().join("signs.ass");
        fs::write(&signs, ASS_SUBTITLES).unwrap();
        let other_signs = folder.path().join("signs.usf");
        fs::write(&other_signs, USF_SUBTITLES).unwrap();
        let video = folder.path().join("Film.mkv");
        let long = fixture_source("windows-1250-romanian");
        let short = fixture_source("short-romanian");
        mux_video(
            &video,
            &[
                (
                    "--sub-charset 0:windows-1250 --language 0:ro --track-name 0:Română \
                    --hearing-impaired-flag 0:1",
                    &long,
                ),
                (
                    "--sub-charset 0:windows-1250 --language 0:ro --forced-display-flag 0:1",
                    &short,
                ),
                ("--language 0:en", &signs),
                ("", &other_signs),
            ],
        );
        let read = read(&video, &folder.path().join("data")).unwrap();
        let romanian = SubtitleLanguage::parse("ro").ok();
        let tracks: Vec<&SubtitleTrack> = read
            .tracks
            .iter()
            .map(|extracted| &extracted.track)
            .collect();
        let named = SubtitleTrack {
            id: 0,
            language: romanian.clone(),
            name: Some(String::from("Română")),
            forced: false,
            hearing_impaired: true,
            format: TrackFormat::SubRip,
        };
        let forced = SubtitleTrack {
            id: 1,
            language: romanian,
            name: None,
            forced: true,
            hearing_impaired: false,
            format: TrackFormat::SubRip,
        };
        let converted = SubtitleTrack {
            id: 2,
            language: SubtitleLanguage::parse("en").ok(),
            name: None,
            forced: false,
            hearing_impaired: false,
            format: TrackFormat::Ass,
        };
        assert_eq!(tracks, [&named, &forced, &converted]);
        assert_eq!(text(&read, 1), extracted("short-romanian"));
        assert_eq!(text(&read, 2), extracted("english-signs"));
        let usf = LeftOutTrack::NotSubRip {
            id: 3,
            codec_id: String::from("S_TEXT/USF"),
        };
        assert_eq!(read.left_out, [usf]);
    }

    /// VIDEO-07: SSA and WebVTT tracks reach the list as SubRip, in the order of their timings.
    #[test]
    fn ssa_and_webvtt_tracks_become_subrip() {
        let folder = tempfile::tempdir().unwrap();
        let ssa = folder.path().join("talk.ssa");
        fs::write(&ssa, SSA_SUBTITLES).unwrap();
        let webvtt = folder.path().join("talk.vtt");
        fs::write(&webvtt, WEBVTT_SUBTITLES).unwrap();
        let video = folder.path().join("Film.mkv");
        mux_video(&video, &[("", &ssa), ("", &webvtt)]);
        let read = read(&video, &folder.path().join("data")).unwrap();
        let formats: Vec<TrackFormat> = read
            .tracks
            .iter()
            .map(|extracted| extracted.track.format)
            .collect();
        assert_eq!(formats, [TrackFormat::Ssa, TrackFormat::WebVtt]);
        let first_ssa = "1\n00:00:01,000 --> 00:00:02,000\n<i>First</i>\n\n";
        let second_ssa = "2\n00:00:03,500 --> 00:00:05,000\nSecond\n\n";
        assert_eq!(text(&read, 0), format!("{first_ssa}{second_ssa}"));
        assert_eq!(
            text(&read, 1),
            "1\n00:00:01,000 --> 00:00:02,000\nBună ziua!\n\n"
        );
    }

    /// VIDEO-01: the content decides, not the name: SRT files and unknown bytes named as videos
    /// are not videos.
    #[test]
    fn files_that_are_not_videos_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let subtitles = folder.path().join("subtitles.mkv");
        fs::copy(fixture_source("utf8-romanian"), &subtitles).unwrap();
        let subtitles_as_mp4 = folder.path().join("subtitles.mp4");
        fs::copy(fixture_source("utf8-romanian"), &subtitles_as_mp4).unwrap();
        let unknown = folder.path().join("unknown.mkv");
        fs::write(&unknown, [0x00, 0x7f, 0x13, 0x37].repeat(64)).unwrap();
        for video in [&subtitles, &subtitles_as_mp4, &unknown] {
            assert_eq!(
                read(video, &data),
                Err(VideoProblem::NotAVideo),
                "{}",
                video.display()
            );
        }
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-02 and VIDEO-03: an MP4's Timed Text tracks are copied into Matroska and read as a
    /// Matroska video's would be, keeping the MP4's track IDs and languages.
    #[test]
    fn mp4_subtitles_are_copied_out_with_the_videos_track_ids() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let read = read(&fixture_video("video-tracks.mp4"), &data).unwrap();
        let tracks: Vec<(u32, Option<SubtitleLanguage>)> = read
            .tracks
            .iter()
            .map(|extracted| (extracted.track.id, extracted.track.language.clone()))
            .collect();
        let expected = [
            (1, SubtitleLanguage::parse("ro").ok()),
            (2, SubtitleLanguage::parse("en").ok()),
        ];
        assert_eq!(tracks, expected);
        assert_eq!(text(&read, 0), extracted("windows-1250-romanian"));
        assert_eq!(text(&read, 1), extracted("ascii-only"));
        assert!(read.left_out.is_empty());
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-08: PGS and VobSub pictures are read with Tesseract in the track's language, at their
    /// own times. OCR may miss a letter, so the text is checked by words it reads reliably.
    #[test]
    fn picture_subtitles_are_read_with_ocr() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let read = read(&fixture_video("picture-tracks.mks"), &data).unwrap();
        let formats: Vec<TrackFormat> = read
            .tracks
            .iter()
            .map(|extracted| extracted.track.format)
            .collect();
        assert_eq!(formats, [TrackFormat::Pgs, TrackFormat::VobSub]);
        for position in 0..formats.len() {
            let text = text(&read, position);
            assert!(
                text.starts_with("1\n00:00:01,000 --> 00:00:03,560\n"),
                "{text}"
            );
            assert!(
                text.contains("\n\n2\n00:00:04,000 --> 00:00:06,048\n"),
                "{text}"
            );
            for word in ["Bună", "înseamnă", "noastră", "fiecare"] {
                assert!(text.contains(word), "{word}: {text}");
            }
        }
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-08: without Tesseract, tracks made of pictures are named and left out.
    #[test]
    fn pictures_need_tesseract() {
        let folder = tempfile::tempdir().unwrap();
        let tools = MkvToolNix {
            tesseract: None,
            ..installed_tools()
        };
        let read = read_video(
            &fixture_video("picture-tracks.mks"),
            Some(&tools),
            &folder.path().join("data"),
            None,
            &AtomicBool::new(false),
            &AtomicU8::new(STARTING_PERCENT),
            None,
        )
        .unwrap();
        assert!(read.tracks.is_empty());
        let pictures =
            [(0, "S_HDMV/PGS"), (1, "S_VOBSUB")].map(|(id, codec_id)| LeftOutTrack::NoOcr {
                id,
                codec_id: String::from(codec_id),
            });
        assert_eq!(read.left_out, pictures);
    }

    /// An `mkvmerge` in its own folder that answers `--version` with `version`, identifies every
    /// video as `identification`, and fails if asked to copy one.
    fn fake_mkvmerge(folder: &Path, version: &str, identification: &str) -> MkvToolNix {
        fs::create_dir(folder).unwrap();
        let program = folder.join(MKVMERGE_PROGRAM);
        let script = format!(
            r#"#!/bin/sh
if [ "$1" = {VERSION_OPTION} ]; then
    printf '%s\n' "{version}"
    exit 0
fi
for argument in "$@"; do
    if [ "$argument" = {OUTPUT_OPTION} ]; then
        printf '%s\n' 'Error: nothing is copied here'
        exit 2
    fi
done
printf '%s\n' '{identification}'
"#
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, Permissions::from_mode(EXECUTABLE)).unwrap();
        MkvToolNix {
            mkvmerge: program.clone(),
            mkvextract: program,
            tesseract: None,
        }
    }

    fn read_with(tools: &MkvToolNix, folder: &Path) -> Result<VideoTracks, VideoProblem> {
        let video = folder.join("Film.mp4");
        fs::write(&video, b"video").unwrap();
        read_video(
            &video,
            Some(tools),
            &folder.join("data"),
            None,
            &AtomicBool::new(false),
            &AtomicU8::new(STARTING_PERCENT),
            None,
        )
    }

    /// VIDEO-03 and VIDEO-08: tracks made of pictures are named by their codec ID: PGS lacks only
    /// Tesseract, while DVB is not read; a video with no other subtitles is never copied.
    #[test]
    fn picture_subtitles_are_named_and_never_copied() {
        let folder = tempfile::tempdir().unwrap();
        let identification = r#"{"container": {"recognized": true, "type": "MPEG transport stream"}, "tracks": [{"id": 0, "type": "video", "codec": "MPEG-1/2"}, {"id": 3, "type": "subtitles", "codec": "HDMV PGS"}, {"id": 4, "type": "subtitles", "codec": "DVB subtitles"}]}"#;
        let tools = fake_mkvmerge(
            &folder.path().join("tools"),
            "mkvmerge v99.0 ('Buka') 64-bit",
            identification,
        );
        let pictures = vec![
            LeftOutTrack::NoOcr {
                id: 3,
                codec_id: String::from("S_HDMV/PGS"),
            },
            LeftOutTrack::NotSubRip {
                id: 4,
                codec_id: String::from("S_DVBSUB"),
            },
        ];
        let nothing_to_convert = VideoTracks {
            tracks: Vec::new(),
            left_out: pictures,
        };
        assert_eq!(read_with(&tools, folder.path()), Ok(nothing_to_convert));
    }

    /// VIDEO-06: an MP4 without subtitles is blamed on MKVToolNix before 75, which cannot see
    /// them, and is simply without subtitles from 75 on.
    #[test]
    fn old_mkvtoolnix_is_named_for_mp4_videos() {
        let folder = tempfile::tempdir().unwrap();
        let identification = r#"{"container": {"recognized": true, "type": "QuickTime/MP4"}, "tracks": [{"id": 0, "type": "video", "codec": "VP9"}]}"#;
        let old = fake_mkvmerge(
            &folder.path().join("old"),
            "mkvmerge v74.0.0 ('You Oughta Know') 64-bit",
            identification,
        );
        let new = fake_mkvmerge(
            &folder.path().join("new"),
            "mkvmerge v75.0.0 ('Goliath') 64-bit",
            identification,
        );
        let too_old = VideoProblem::MkvToolNixTooOld(String::from("74.0.0"));
        assert_eq!(read_with(&old, folder.path()), Err(too_old));
        let nothing = VideoTracks {
            tracks: Vec::new(),
            left_out: Vec::new(),
        };
        assert_eq!(read_with(&new, folder.path()), Ok(nothing));
        assert_eq!(version_of("no version here"), None);
    }

    /// VIDEO-06: a truncated video is Matroska without tracks, and an error from `mkvextract`
    /// skips the video with its first error line.
    #[test]
    fn truncated_videos_and_errors_are_reported() {
        let folder = tempfile::tempdir().unwrap();
        let video = folder.path().join("Film.mkv");
        mux_video(
            &video,
            &[(
                "--sub-charset 0:windows-1250",
                &fixture_source("windows-1250-romanian"),
            )],
        );
        let truncated = folder.path().join("Truncated.mkv");
        fs::write(&truncated, &fs::read(&video).unwrap()[..TRUNCATED_BYTES]).unwrap();
        let nothing = VideoTracks {
            tracks: Vec::new(),
            left_out: Vec::new(),
        };
        assert_eq!(read(&truncated, &folder.path().join("data")), Ok(nothing));
        let private = tempfile::tempdir().unwrap();
        let missing = WantedTrack {
            track: SubtitleTrack {
                id: 5,
                language: None,
                name: None,
                forced: false,
                hearing_impaired: false,
                format: TrackFormat::SubRip,
            },
            number: None,
        };
        let opened = open_source(&video).unwrap();
        let cancel = AtomicBool::new(false);
        let progress = AtomicU8::new(STARTING_PERCENT);
        let tools = installed_tools();
        let reading = Reading {
            tools: &tools,
            folder: private.path(),
            ocr: None,
            cancel: &cancel,
            progress: &progress,
            chosen: None,
        };
        let failed = extract(&reading, &opened, vec![missing]);
        let Err(VideoProblem::Failed(Some(line))) = &failed else {
            panic!("{failed:?}");
        };
        assert!(
            line.contains('5') && !line.starts_with(ERROR_LINE_PREFIX),
            "{line}"
        );
    }

    /// VIDEO-06: the first error line without its prefix, after any warnings, else the first line.
    #[test]
    fn first_error_line_is_the_reason() {
        let messages = b"Warning: /proc/self/fd/0: Error in the Matroska file structure.\n\
            Warning: Resync failed.\nError: (mkvextract) Caught exception\n";
        assert_eq!(
            first_error_line(messages).as_deref(),
            Some("(mkvextract) Caught exception")
        );
        assert_eq!(
            first_error_line(b"\n  Something odd\nmore\n").as_deref(),
            Some("Something odd")
        );
        assert_eq!(first_error_line(b""), None);
    }

    /// VIDEO-02 and VIDEO-08: the programs are looked for next to SubUTF8 first, then on `PATH`, and
    /// each must be an executable file; without MKVToolNix, a video is skipped before it is opened,
    /// and Tesseract may be missing.
    #[test]
    fn tools_are_found_next_to_subutf8_then_on_the_path() {
        let own = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let program = |folder: &Path, name: &str, permissions: u32| {
            let path = folder.join(name);
            fs::write(&path, "").unwrap();
            fs::set_permissions(&path, Permissions::from_mode(permissions)).unwrap();
            path
        };
        let own_mkvmerge = program(own.path(), MKVMERGE_PROGRAM, EXECUTABLE);
        program(own.path(), MKVEXTRACT_PROGRAM, NOT_EXECUTABLE);
        program(elsewhere.path(), MKVMERGE_PROGRAM, EXECUTABLE);
        let path_mkvextract = program(elsewhere.path(), MKVEXTRACT_PROGRAM, EXECUTABLE);
        let search_path = env::join_paths([Path::new("relative"), elsewhere.path()]).unwrap();
        let found = MkvToolNix::find(Some(own.path()), Some(search_path.as_os_str())).unwrap();
        assert_eq!(found.mkvmerge, own_mkvmerge);
        assert_eq!(found.mkvextract, path_mkvextract);
        assert_eq!(found.tesseract, None);
        let path_tesseract = program(elsewhere.path(), TESSERACT_PROGRAM, EXECUTABLE);
        let found = MkvToolNix::find(Some(own.path()), Some(search_path.as_os_str())).unwrap();
        assert_eq!(found.tesseract, Some(path_tesseract));
        assert_eq!(MkvToolNix::find(Some(own.path()), None), None);
        assert_eq!(MkvToolNix::find(None, None), None);
        let missing = own.path().join("missing.mkv");
        let cancel = AtomicBool::new(false);
        let progress = AtomicU8::new(STARTING_PERCENT);
        assert_eq!(
            read_video(&missing, None, own.path(), None, &cancel, &progress, None),
            Err(VideoProblem::NoMkvToolNix)
        );
    }

    /// SET-02 and VIDEO-06: a data folder that cannot be written skips the video.
    #[test]
    fn data_folder_that_cannot_be_written_skips_the_video() {
        let folder = tempfile::tempdir().unwrap();
        let video = folder.path().join("Film.mkv");
        mux_video(&video, &[("", &fixture_source("utf8-romanian"))]);
        let data = folder.path().join("data");
        fs::create_dir(&data).unwrap();
        fs::set_permissions(&data, Permissions::from_mode(READ_ONLY_FOLDER)).unwrap();
        let result = read(&video, &data);
        fs::set_permissions(&data, Permissions::from_mode(WRITABLE_FOLDER)).unwrap();
        assert_eq!(
            result,
            Err(VideoProblem::DataFolderNotWritable(
                io::ErrorKind::PermissionDenied
            ))
        );
    }

    /// VIDEO-02 and SAFE-19: the private folder only its user can open, and it goes when dropped.
    #[test]
    fn private_folder_is_private_and_goes_away() {
        let data = tempfile::tempdir().unwrap();
        let folder = private_folder(data.path()).unwrap();
        let path = folder.path().to_path_buf();
        assert_eq!(mode(&path), PRIVATE_FOLDER_PERMISSIONS);
        drop(folder);
        assert!(!path.exists());
    }

    /// VIDEO-02: the program gets the video as its standard input, runs in the private folder,
    /// and sees no environment but the locale.
    #[test]
    fn programs_get_only_the_video_and_the_locale() {
        let folder = tempfile::tempdir().unwrap();
        let source = fixture_source("utf8-romanian");
        let video = File::open(&source).unwrap();
        let script = "PATH=/usr/bin:/bin; cat /proc/self/fd/0 > video.copy; env > environment.txt";
        let cancel = AtomicBool::new(false);
        let status =
            run_guarded(shell(script), Some(&video), folder.path(), &cancel, None).unwrap();
        assert!(status.success());
        assert_eq!(
            fs::read(folder.path().join("video.copy")).unwrap(),
            fs::read(&source).unwrap()
        );
        let environment = fs::read_to_string(folder.path().join("environment.txt")).unwrap();
        let locale = format!("{LOCALE_VARIABLE}={UTF8_LOCALE}");
        assert!(
            environment.lines().any(|line| line == locale),
            "{environment}"
        );
        assert!(!environment.contains("HOME=") && !environment.contains("CARGO"));
    }

    /// VIDEO-06 and LIMIT-01: a file growing past the limit stops the program within moments.
    #[test]
    fn output_past_the_limit_stops_the_program() {
        let folder = tempfile::tempdir().unwrap();
        let video = File::open(fixture_source("utf8-romanian")).unwrap();
        let script =
            "PATH=/usr/bin:/bin; while :; do head -c 1048576 /dev/zero; sleep 0.02; done > 2.srt";
        let started = Instant::now();
        let result = run_guarded(
            shell(script),
            Some(&video),
            folder.path(),
            &AtomicBool::new(false),
            None,
        );
        assert_eq!(result, Err(VideoProblem::TrackTooLarge));
        assert!(started.elapsed() < STOP_WITHIN);
    }

    /// LIMIT-01: a SubRip track whose statistics, written as a string, already put it over the
    /// limit is left out without being extracted.
    #[test]
    fn tracks_over_the_limit_by_their_statistics_are_left_out() {
        let over_limit = MAXIMUM_FILE_BYTES + 1;
        let json = format!(
            r#"{{"container": {{"recognized": true, "type": "Matroska"}}, "tracks": [
                {{"id": 1, "type": "subtitles",
                  "properties": {{"codec_id": "S_TEXT/UTF8", "tag_number_of_bytes": "{over_limit}"}}}},
                {{"id": 2, "type": "subtitles",
                  "properties": {{"codec_id": "S_TEXT/UTF8", "tag_number_of_bytes": "415"}}}},
                {{"id": 3, "type": "audio", "properties": {{"codec_id": "A_AAC"}}}}]}}"#
        );
        let identification: Identification = serde_json::from_str(&json).unwrap();
        let (wanted, left_out) = pick_tracks(identification, true);
        let wanted: Vec<u32> = wanted.iter().map(|wanted| wanted.track.id).collect();
        assert_eq!(wanted, [2]);
        assert_eq!(left_out, [LeftOutTrack::TooLarge { id: 1 }]);
    }

    /// VIDEO-06: Cancel stops a running program within moments.
    #[test]
    fn cancel_stops_the_program() {
        let folder = tempfile::tempdir().unwrap();
        let video = File::open(fixture_source("utf8-romanian")).unwrap();
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(CANCEL_AFTER);
                cancel.store(true, Ordering::Relaxed);
            });
            let script = "PATH=/usr/bin:/bin; exec sleep 60";
            run_guarded(shell(script), Some(&video), folder.path(), &cancel, None)
        });
        assert_eq!(result, Err(VideoProblem::Cancelled));
        assert!(started.elapsed() < STOP_WITHIN);
    }

    /// VIDEO-02: at start, private folders a crash left are removed; files, links and other
    /// folders are not, nor what a link leads to.
    #[test]
    fn leftovers_are_removed_at_start() {
        let data = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let leftover = data.path().join(format!("{TRACKS_FOLDER_PREFIX}crash"));
        fs::create_dir(&leftover).unwrap();
        fs::write(leftover.join("2.srt"), "text").unwrap();
        let same_named_file = data.path().join(format!("{TRACKS_FOLDER_PREFIX}file"));
        fs::write(&same_named_file, "kept").unwrap();
        let link = data.path().join(format!("{TRACKS_FOLDER_PREFIX}link"));
        symlink(outside.path(), &link).unwrap();
        fs::write(outside.path().join("kept.srt"), "kept").unwrap();
        let settings = data.path().join(DEFAULTS_FILE_NAME);
        fs::write(&settings, "{}").unwrap();
        remove_leftovers(data.path());
        assert!(!leftover.exists());
        assert!(same_named_file.is_file());
        assert!(fs::symlink_metadata(&link).is_ok());
        assert!(outside.path().join("kept.srt").is_file());
        assert!(settings.is_file());
    }

    /// Runs `check` with a Reading in its own private folder, the opened video, and the tracks
    /// it would extract.
    fn with_reading<T>(
        video: &Path,
        check: impl FnOnce(&Reading<'_>, &File, Vec<WantedTrack>) -> T,
    ) -> T {
        let private = tempfile::tempdir().unwrap();
        let tools = installed_tools();
        let cancel = AtomicBool::new(false);
        let progress = AtomicU8::new(STARTING_PERCENT);
        let ocr = tools.tesseract.as_deref().map(|tesseract| Ocr {
            tesseract,
            saved_language: None,
        });
        let reading = Reading {
            tools: &tools,
            folder: private.path(),
            ocr: ocr.as_ref(),
            cancel: &cancel,
            progress: &progress,
            chosen: None,
        };
        let opened = open_source(video).unwrap();
        let identification = identify(&tools, &opened, private.path(), &cancel).unwrap();
        let (wanted, _) = pick_tracks(identification, reading.ocr.is_some());
        check(&reading, &opened, wanted)
    }

    /// A video with a track of each text format: SubRip, ASS, SSA and WebVTT.
    fn text_formats_video(folder: &Path) -> PathBuf {
        let ass = folder.join("signs.ass");
        fs::write(&ass, ASS_SUBTITLES).unwrap();
        let ssa = folder.join("talk.ssa");
        fs::write(&ssa, SSA_SUBTITLES).unwrap();
        let webvtt = folder.join("talk.vtt");
        fs::write(&webvtt, WEBVTT_SUBTITLES).unwrap();
        let video = folder.join("Formats.mkv");
        let subrip = fixture_source("windows-1250-romanian");
        mux_video(
            &video,
            &[
                ("--sub-charset 0:windows-1250", &subrip),
                ("", &ass),
                ("", &ssa),
                ("", &webvtt),
            ],
        );
        video
    }

    /// VIDEO-09: the fixtures and a video of every text format are read through their index, and
    /// give the tracks a whole read gives, pictures read with OCR included. The reading then
    /// counts as finished (VIDEO-06).
    #[test]
    fn the_index_gives_what_a_whole_read_gives() {
        let folder = tempfile::tempdir().unwrap();
        let videos = [
            fixture_video("video-tracks.mkv"),
            fixture_video("picture-tracks.mks"),
            fixture_video("garbled-track.mks"),
            text_formats_video(folder.path()),
        ];
        for video in &videos {
            with_reading(video, |reading, opened, wanted| {
                let Some(copy) = indexed_copy(reading, opened, &wanted).unwrap() else {
                    panic!("{}: the index was not used", video.display());
                };
                let whole = extract(reading, opened, wanted.clone()).unwrap();
                let indexed = extract(reading, &copy, wanted).unwrap();
                assert_eq!(indexed, whole, "{}", video.display());
                assert_eq!(reading.progress.load(Ordering::Relaxed), FINISHED_PERCENT);
            });
        }
    }

    /// VIDEO-09: a video whose subtitles are not indexed, or have no statistics to check the
    /// index by, is read whole, with the same text.
    #[test]
    fn videos_without_a_usable_index_are_read_whole() {
        let folder = tempfile::tempdir().unwrap();
        let source = fixture_source("windows-1250-romanian");
        let unindexed = folder.path().join("Unindexed.mkv");
        mux_video(
            &unindexed,
            &[("--sub-charset 0:windows-1250 --cues 0:none", &source)],
        );
        let uncounted = folder.path().join("Uncounted.mkv");
        mux_video(
            &uncounted,
            &[(
                "--disable-track-statistics-tags --sub-charset 0:windows-1250",
                &source,
            )],
        );
        for video in [&unindexed, &uncounted] {
            let copy = with_reading(video, |reading, opened, wanted| {
                indexed_copy(reading, opened, &wanted).unwrap()
            });
            assert!(copy.is_none(), "{}", video.display());
            let read = read(video, &folder.path().join("data")).unwrap();
            assert_eq!(text(&read, 0), extracted("windows-1250-romanian"));
        }
    }

    /// VIDEO-06: while a program runs, the progress follows how much of its input it has read, as
    /// the system counts it.
    #[test]
    fn progress_follows_what_the_program_has_read() {
        let folder = tempfile::tempdir().unwrap();
        let input = folder.path().join("input");
        fs::write(&input, vec![0; PROGRESS_INPUT_BYTES]).unwrap();
        let video = File::open(&input).unwrap();
        let script = format!(
            "PATH=/usr/bin:/bin; dd bs={PROGRESS_READ_BYTES} count=1 of=/dev/null 2>/dev/null; \
             sleep 0.5"
        );
        let cancel = AtomicBool::new(false);
        let progress = AtomicU8::new(STARTING_PERCENT);
        let status = run_guarded(
            shell(&script),
            Some(&video),
            folder.path(),
            &cancel,
            Some(&progress),
        )
        .unwrap();
        assert!(status.success());
        let percent = progress.load(Ordering::Relaxed);
        assert!(PROGRESS_EXPECTED_PERCENT.contains(&percent), "{percent}");
    }

    /// The IDs of a reading's tracks, in order.
    fn track_ids(read: &VideoTracks) -> Vec<u32> {
        read.tracks
            .iter()
            .map(|extracted| extracted.track.id)
            .collect()
    }

    /// VIDEO-10: only the chosen tracks are taken out, from a Matroska video and from an MP4,
    /// whose copy holds only them; their IDs stay the video's.
    #[test]
    fn only_the_chosen_tracks_are_taken_out() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let read_chosen = |video: &Path, chosen: &[u32]| {
            read_video(
                video,
                Some(&installed_tools()),
                &data,
                None,
                &AtomicBool::new(false),
                &AtomicU8::new(STARTING_PERCENT),
                Some(chosen),
            )
            .unwrap()
        };
        let matroska = read_chosen(&fixture_video("video-tracks.mkv"), &[3]);
        assert_eq!(track_ids(&matroska), [3]);
        assert_eq!(text(&matroska, 0), extracted("english-signs"));
        let two = read_chosen(&fixture_video("video-tracks.mkv"), &[1, 2]);
        assert_eq!(track_ids(&two), [1, 2]);
        let mp4 = read_chosen(&fixture_video("video-tracks.mp4"), &[2]);
        assert_eq!(track_ids(&mp4), [2]);
        assert_eq!(text(&mp4, 0), extracted("ascii-only"));
        let none = read_chosen(&fixture_video("video-tracks.mkv"), &[]);
        assert!(none.tracks.is_empty());
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-10: listing a video names the tracks reading would take out, with their language,
    /// flags and format, takes none out, and leaves no private folder behind.
    #[test]
    fn listing_names_the_tracks_without_taking_them_out() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("data");
        let tools = installed_tools();
        let cancel = AtomicBool::new(false);
        let listed = list_tracks(
            &fixture_video("video-tracks.mkv"),
            Some(&tools),
            &data,
            &cancel,
        )
        .unwrap();
        let tracks: Vec<(u32, Option<String>, bool, TrackFormat)> = listed
            .tracks
            .iter()
            .map(|track| {
                let language = track.language.as_ref().map(|tag| tag.tag().to_owned());
                (track.id, language, track.forced, track.format)
            })
            .collect();
        let romanian = Some(String::from("ro"));
        let expected = [
            (1, romanian.clone(), false, TrackFormat::SubRip),
            (2, romanian, true, TrackFormat::SubRip),
            (3, Some(String::from("en")), false, TrackFormat::Ass),
        ];
        assert_eq!(tracks, expected);
        assert!(listed.left_out.is_empty());
        let mp4 = list_tracks(
            &fixture_video("video-tracks.mp4"),
            Some(&tools),
            &data,
            &cancel,
        )
        .unwrap();
        let mp4_ids: Vec<u32> = mp4.tracks.iter().map(|track| track.id).collect();
        assert_eq!(mp4_ids, [1, 2]);
        let pictures = list_tracks(
            &fixture_video("picture-tracks.mks"),
            Some(&tools),
            &data,
            &cancel,
        )
        .unwrap();
        let formats: Vec<TrackFormat> = pictures.tracks.iter().map(|track| track.format).collect();
        assert_eq!(formats, [TrackFormat::Pgs, TrackFormat::VobSub]);
        assert_eq!(
            list_tracks(
                &fixture_source("utf8-romanian"),
                Some(&tools),
                &data,
                &cancel
            ),
            Err(VideoProblem::NotAVideo)
        );
        assert_eq!(
            list_tracks(&fixture_video("video-tracks.mkv"), None, &data, &cancel),
            Err(VideoProblem::NoMkvToolNix)
        );
        assert_eq!(private_folders(&data), 0);
    }

    /// VIDEO-06: the progress stays below 100 until the reading is finished, and never goes back.
    #[test]
    fn progress_stays_below_finished_and_never_goes_back() {
        let progress = AtomicU8::new(STARTING_PERCENT);
        report_progress(&progress, 3, 4);
        assert_eq!(progress.load(Ordering::Relaxed), 75);
        report_progress(&progress, 1, 4);
        assert_eq!(progress.load(Ordering::Relaxed), 75);
        report_progress(&progress, 5, 4);
        assert_eq!(progress.load(Ordering::Relaxed), LAST_RUNNING_PERCENT);
        report_progress(&progress, 1, 0);
        assert_eq!(progress.load(Ordering::Relaxed), LAST_RUNNING_PERCENT);
    }
}
