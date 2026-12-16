use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::constants::HIDDEN_NAME_PREFIX;
use crate::output_naming::{is_video_name_bytes, split_srt_name_bytes};

/// SAFE-13: the folders the app may read and write, by real location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedArea {
    roots: Vec<PathBuf>,
}

impl AllowedArea {
    /// Roots that do not exist are left out, so nothing is allowed there.
    pub fn new(roots: impl IntoIterator<Item = PathBuf>) -> Self {
        let roots = roots
            .into_iter()
            .filter_map(|root| fs::canonicalize(root).ok())
            .collect();
        Self { roots }
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// The real location of `path`, when it lies inside the area.
    pub fn real_location(&self, path: &Path) -> Result<PathBuf, SkipReason> {
        let real = fs::canonicalize(path).map_err(|error| SkipReason::Unreadable(error.kind()))?;
        if !self.roots.iter().any(|root| real.starts_with(root)) {
            return Err(SkipReason::OutsideAllowedArea);
        }
        Ok(real)
    }
}

/// A file ready to be added to the file list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedFile {
    pub path: PathBuf,
    /// NAME-08: the added folder's name and any sub-folders, used in an output folder.
    pub relative_folder: PathBuf,
}

/// VIDEO-01: a chosen file is a subtitle file to list, or a video whose subtitles are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChosenFile {
    Subtitles(ListedFile),
    Video(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    /// SAFE-12.
    SymbolicLink,
    /// SAFE-11.
    NotRegularFile,
    /// NAME-01.
    NotSrt,
    /// SAFE-13.
    OutsideAllowedArea,
    NotAFolder,
    Unreadable(io::ErrorKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedPath {
    pub path: PathBuf,
    pub reason: SkipReason,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Scan {
    pub files: Vec<ListedFile>,
    pub skipped: Vec<SkippedPath>,
    /// LIMIT-03: the scan stopped because the file list is full.
    pub limit_reached: bool,
    /// VIDEO-01: videos found, which folder adds never read.
    pub videos: usize,
}

/// SAFE-11 to SAFE-13, NAME-01 and VIDEO-01, for a file chosen directly or opened from the file
/// manager: an `.srt` file, or a `.mkv` or `.mks` video.
pub fn check_chosen_file(path: &Path, area: &AllowedArea) -> Result<ChosenFile, SkipReason> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| SkipReason::Unreadable(error.kind()))?;
    if metadata.file_type().is_symlink() {
        return Err(SkipReason::SymbolicLink);
    }
    if !metadata.is_file() {
        return Err(SkipReason::NotRegularFile);
    }
    let name = path.file_name().ok_or(SkipReason::NotRegularFile)?;
    let is_video = is_video_name_bytes(name.as_bytes());
    if !is_video {
        check_srt_name(name)?;
    }
    let folder = path.parent().ok_or(SkipReason::NotRegularFile)?;
    let real_path = area.real_location(folder)?.join(name);
    if is_video {
        return Ok(ChosenFile::Video(real_path));
    }
    Ok(ChosenFile::Subtitles(ListedFile {
        path: real_path,
        relative_folder: PathBuf::new(),
    }))
}

/// SAFE-12 to SAFE-14 and LIMIT-03: lists a folder's `.srt` files in name order, skipping
/// hidden entries and never entering linked folders, and counts its videos (VIDEO-01). `limit` is
/// the room left in the list.
pub fn scan_folder(
    folder: &Path,
    include_subfolders: bool,
    area: &AllowedArea,
    limit: usize,
) -> Result<Scan, SkipReason> {
    let real_folder = area.real_location(folder)?;
    if !real_folder.is_dir() {
        return Err(SkipReason::NotAFolder);
    }
    let top_name = real_folder
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut scan = Scan::default();
    visit(
        &real_folder,
        &top_name,
        include_subfolders,
        limit,
        &mut scan,
    )
    .map_err(|error| SkipReason::Unreadable(error.kind()))?;
    Ok(scan)
}

fn visit(
    folder: &Path,
    relative_folder: &Path,
    include_subfolders: bool,
    limit: usize,
    scan: &mut Scan,
) -> io::Result<()> {
    let mut entries: Vec<DirEntry> = fs::read_dir(folder)?.collect::<io::Result<_>>()?;
    entries.sort_by_key(DirEntry::file_name);
    for entry in entries {
        if scan.files.len() >= limit {
            scan.limit_reached = true;
            return Ok(());
        }
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(HIDDEN_NAME_PREFIX) {
            continue;
        }
        let file_type = entry.file_type()?;
        let path = entry.path();
        if file_type.is_dir() && include_subfolders {
            visit(
                &path,
                &relative_folder.join(&name),
                include_subfolders,
                limit,
                scan,
            )?;
            continue;
        }
        if file_type.is_file() && is_video_name_bytes(name.as_bytes()) {
            scan.videos += 1;
            continue;
        }
        let Err(reason) = check_scanned_file(&name, file_type) else {
            scan.files.push(ListedFile {
                path,
                relative_folder: relative_folder.to_path_buf(),
            });
            continue;
        };
        if reason != SkipReason::NotSrt && reason != SkipReason::NotAFolder {
            scan.skipped.push(SkippedPath { path, reason });
        }
    }
    Ok(())
}

/// Folders, and files that are not `.srt`, are left out of a scan without a report.
fn check_scanned_file(name: &OsStr, file_type: fs::FileType) -> Result<(), SkipReason> {
    if file_type.is_dir() {
        return Err(SkipReason::NotAFolder);
    }
    check_srt_name(name)?;
    if file_type.is_symlink() {
        return Err(SkipReason::SymbolicLink);
    }
    if !file_type.is_file() {
        return Err(SkipReason::NotRegularFile);
    }
    Ok(())
}

/// NAME-01, in any encoding: a name that is not UTF-8 is read later, with the file (NAME-11).
fn check_srt_name(name: &OsStr) -> Result<(), SkipReason> {
    split_srt_name_bytes(name.as_bytes())
        .map(drop)
        .ok_or(SkipReason::NotSrt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::process::Command;

    const NO_LIMIT: usize = usize::MAX;

    fn create(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "1\n").unwrap();
    }

    fn whole_system() -> AllowedArea {
        AllowedArea::new([PathBuf::from("/")])
    }

    fn listed(scan: &Scan) -> Vec<(String, String)> {
        scan.files
            .iter()
            .map(|file| {
                (
                    file.path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    file.relative_folder.to_string_lossy().into_owned(),
                )
            })
            .collect()
    }

    fn pair(name: &str, folder: &str) -> (String, String) {
        (String::from(name), String::from(folder))
    }

    /// SAFE-14 and NAME-08.
    #[test]
    fn folders_list_srt_files_in_name_order() {
        let root = tempfile::tempdir().unwrap();
        let show = root.path().join("Show");
        for name in [
            "b.srt",
            "a.SRT",
            "c.txt",
            ".hidden.srt",
            "._a.srt",
            "S01/e1.srt",
        ] {
            create(&show.join(name));
        }
        create(&show.join(".hidden/e2.srt"));
        let flat = scan_folder(&show, false, &whole_system(), NO_LIMIT).unwrap();
        assert_eq!(
            listed(&flat),
            [pair("a.SRT", "Show"), pair("b.srt", "Show")]
        );
        let deep = scan_folder(&show, true, &whole_system(), NO_LIMIT).unwrap();
        assert_eq!(
            listed(&deep),
            [
                pair("e1.srt", "Show/S01"),
                pair("a.SRT", "Show"),
                pair("b.srt", "Show")
            ]
        );
        assert!(deep.skipped.is_empty() && !deep.limit_reached);
    }

    /// SAFE-12.
    #[test]
    fn symlinks_are_not_followed() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path().join("outside");
        create(&outside.join("secret.srt"));
        let inside = root.path().join("inside");
        create(&inside.join("real.srt"));
        symlink(outside.join("secret.srt"), inside.join("link.srt")).unwrap();
        symlink(&outside, inside.join("linked-folder")).unwrap();
        let scan = scan_folder(&inside, true, &whole_system(), NO_LIMIT).unwrap();
        assert_eq!(listed(&scan), [pair("real.srt", "inside")]);
        assert_eq!(
            scan.skipped,
            [SkippedPath {
                path: fs::canonicalize(&inside).unwrap().join("link.srt"),
                reason: SkipReason::SymbolicLink
            }]
        );
        assert_eq!(
            check_chosen_file(&inside.join("link.srt"), &whole_system()),
            Err(SkipReason::SymbolicLink)
        );
    }

    /// SAFE-13.
    #[test]
    fn browse_cannot_leave_allowed_folder() {
        let root = tempfile::tempdir().unwrap();
        let allowed = root.path().join("data");
        let outside = root.path().join("other");
        create(&allowed.join("in.srt"));
        create(&outside.join("out.srt"));
        symlink(&outside, allowed.join("escape")).unwrap();
        let area = AllowedArea::new([allowed.clone()]);
        assert!(scan_folder(&allowed, true, &area, NO_LIMIT).is_ok());
        for folder in [outside.clone(), allowed.join("escape"), allowed.join("..")] {
            assert_eq!(
                scan_folder(&folder, false, &area, NO_LIMIT),
                Err(SkipReason::OutsideAllowedArea),
                "{}",
                folder.display()
            );
        }
        assert_eq!(
            check_chosen_file(&outside.join("out.srt"), &area),
            Err(SkipReason::OutsideAllowedArea)
        );
        assert_eq!(
            check_chosen_file(&allowed.join("escape/out.srt"), &area),
            Err(SkipReason::OutsideAllowedArea)
        );
        assert!(check_chosen_file(&allowed.join("in.srt"), &area).is_ok());
    }

    /// SAFE-11 and NAME-01.
    #[test]
    fn chosen_files_must_be_regular_srt_files() {
        let root = tempfile::tempdir().unwrap();
        let pipe = root.path().join("pipe.srt");
        assert!(
            Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .unwrap()
                .success()
        );
        create(&root.path().join("notes.txt"));
        let area = whole_system();
        assert_eq!(
            check_chosen_file(&pipe, &area),
            Err(SkipReason::NotRegularFile)
        );
        assert_eq!(
            check_chosen_file(&root.path().join("notes.txt"), &area),
            Err(SkipReason::NotSrt)
        );
        assert_eq!(
            check_chosen_file(&root.path().join("missing.srt"), &area),
            Err(SkipReason::Unreadable(io::ErrorKind::NotFound))
        );
        let scan = scan_folder(root.path(), false, &area, NO_LIMIT).unwrap();
        assert_eq!(scan.skipped[0].reason, SkipReason::NotRegularFile);
    }

    /// NAME-11: Linux allows any bytes in names; a `.srt` name that is not UTF-8 is listed, and
    /// read later in the file's own encoding.
    #[test]
    fn names_that_are_not_utf8_are_listed() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(OsStr::from_bytes(b"Fat\xe3.srt"));
        create(&path);
        create(&root.path().join(OsStr::from_bytes(b"Not\xe3.txt")));
        let scan = scan_folder(root.path(), false, &whole_system(), NO_LIMIT).unwrap();
        let real = fs::canonicalize(root.path()).unwrap();
        let paths: Vec<&Path> = scan.files.iter().map(|file| file.path.as_path()).collect();
        assert_eq!(paths, [real.join(OsStr::from_bytes(b"Fat\xe3.srt"))]);
        assert!(scan.skipped.is_empty());
        assert!(check_chosen_file(&path, &whole_system()).is_ok());
    }

    /// VIDEO-01: a video can be chosen, while a folder scan only counts its videos, links not
    /// included.
    #[test]
    fn videos_are_read_when_chosen_and_counted_in_folders() {
        let root = tempfile::tempdir().unwrap();
        let names = [
            "Film.mkv",
            "Signs.MKS",
            "a.srt",
            "clip.mp4",
            "notes.txt",
            ".hidden.mkv",
        ];
        for name in names {
            create(&root.path().join(name));
        }
        symlink(root.path().join("Film.mkv"), root.path().join("link.mkv")).unwrap();
        let area = whole_system();
        let real = fs::canonicalize(root.path()).unwrap();
        for video in ["Film.mkv", "clip.mp4"] {
            assert_eq!(
                check_chosen_file(&root.path().join(video), &area),
                Ok(ChosenFile::Video(real.join(video)))
            );
        }
        assert!(matches!(
            check_chosen_file(&root.path().join("a.srt"), &area),
            Ok(ChosenFile::Subtitles(_))
        ));
        assert_eq!(
            check_chosen_file(&root.path().join("notes.txt"), &area),
            Err(SkipReason::NotSrt)
        );
        let scan = scan_folder(root.path(), false, &area, NO_LIMIT).unwrap();
        assert_eq!(listed(&scan).len(), 1);
        assert_eq!(scan.videos, 3);
    }

    /// LIMIT-03.
    #[test]
    fn scan_stops_when_the_list_is_full() {
        let root = tempfile::tempdir().unwrap();
        for name in ["a.srt", "b.srt", "c.srt"] {
            create(&root.path().join(name));
        }
        let scan = scan_folder(root.path(), false, &whole_system(), 2).unwrap();
        assert_eq!(scan.files.len(), 2);
        assert!(scan.limit_reached);
    }
}
