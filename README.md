# SubUTF8

**Convert subtitle files to UTF-8, safely, without touching their timing or text**

SubUTF8 converts the text encoding of `.srt` subtitle files to UTF-8 without changing subtitle content or timing, and does the same for the SRT subtitles inside videos such as `.mkv` and `.mp4`. It detects the old encoding, shows a preview before anything is written, and never writes over the originals. Every output is UTF-8 with a byte-order mark, the form MKVToolNix, media players and TVs recognise. Run it as a small Docker container on a server or NAS, **or** install it as a desktop app (`.deb` / `.rpm` / AppImage).

![License](https://img.shields.io/badge/license-MIT-blue.svg)
![Version](https://img.shields.io/badge/version-1.4.0-green.svg)
![Platform](https://img.shields.io/badge/platform-linux%2Famd64-lightgrey.svg)

---

## Screenshots

**Browse** — the folders mounted into the container, with breadcrumbs, a filter and file-manager selection:

![Browse](docs/screenshots/browse.png)

**Check before converting** — each file's detected encoding and status, with a preview of its text:

![Files and preview](docs/screenshots/files.png)

**Results** — every file converted and verified, in today's folder under `/output`, with the originals untouched:

![Results](docs/screenshots/results.png)

**Search** — Ctrl+K finds settings, files in the list and every file converted before:

![Search](docs/screenshots/search.png)

**Settings** — the defaults SubUTF8 starts with, the theme and, in Docker, folders to watch:

![Settings](docs/screenshots/settings.png)

*The files shown are SubUTF8's own sample subtitles, in ten different encodings.*

---

## Features

### Conversion
- **Encoding detection** — legacy encodings for every major language family, tuned for Romanian (windows-1250, ISO-8859-2, ISO-8859-16), plus UTF-16.
- **Correct Romanian letters** — optionally write ș ț instead of the ş ţ that old Romanian encodings give (Settings → Romanian letters, shown when the subtitle language is Romanian).
- **Mixed files** — a file that is part UTF-8 and part another encoding keeps its UTF-8 lines, and only the rest is converted.
- **Old file names** — files whose names were written in an old encoding, such as `Fată.srt` from an old archive, are read with the file's own encoding, and their outputs get proper UTF-8 names.
- **Garbled files** — a UTF-8 file that was misread before it was saved, such as "Bunã dimineaþa!", shows the line as it is and repaired ("Bună dimineaţa!"), and you choose Repair or Keep as it is.
- **Subtitles inside videos** — press **Extract from video…**, choose a video, and tick the subtitle tracks you want (`.mkv`, `.mp4`, `.m4v`, `.mov`, `.ts`, `.m2ts`, `.avi`, `.ogm`, `.webm` and more), and each subtitle track in it becomes a file in the list, with the language the video gives it. MP4's own subtitles and TV teletext count as SRT, ASS, SSA and WebVTT tracks become SRT, and Blu-ray and DVD subtitles made of pictures (PGS, VobSub) are read with OCR. It converts like any other, to `Film.ro.srt` or `Film.ro.forced.srt` beside the video, which players pair with it. The video is never changed. Most `.mkv` files index their subtitles, and SubUTF8 then reads only those, in seconds even from a NAS. Uses MKVToolNix.
- **Never guesses silently** — when detection is unsure, the file waits as *Needs review*; the preview shows its text in the encoding you pick before anything is written.
- **Exact** — cue numbers, timings, text, markup such as `<i>`, blank lines and line endings (CRLF, LF, CR, even mixed) are kept byte for byte. Only the encoding changes.
- **Recognised as UTF-8** — every output starts with a UTF-8 byte-order mark, so MKVToolNix and players identify it. Files that are already UTF-8 get the mark too.
- **Language tags** — optionally name outputs `Film.ro.srt`, which MKVToolNix and players read as the subtitle language. Set one language in Settings, and give any file its own in the preview. For languages whose old subtitles use their own encodings, such as Romanian, Russian or Greek, the language also helps detection; the suggestions mark them "helps detection".

### Safety
- **Originals are never changed** — outputs go beside them (`Film1.srt`, or `Film.ro.srt` with a language) or into an output folder you choose.
- **Download in the browser** — converted files can be downloaded one by one or all together, so subtitles dropped onto SubUTF8 on a server come back to your own machine.
- **Verified writes** — each output is written to a temporary file, read back and checked before it gets its name. A failure leaves nothing behind.
- **Existing outputs** — skip, rename or overwrite, as you choose. A file in the list is never overwritten.
- **Private** — no telemetry. The only outgoing connection is a check of GitHub for a newer release, once a day or when you click **Check for updates**; turn the daily check off in Settings, or every check with `SUBUTF8_UPDATE_CHECK=0`.

### Settings, search and automation
- **Saved defaults** — subtitle language, where to write, output folder, what to do when an output exists, and a light or dark theme, in Settings.
- **A folder for each day** — outputs can go into dated folders such as `2026-09-27`; in Docker, the mounted `/output` keeps every converted file this way.
- **Search** — one box (**Ctrl+K**) finds settings, files in the list, and every file converted before, by name, folder, encoding, language or date.
- **Watch folders (Docker)** — new subtitles in chosen folders are converted automatically with your saved defaults, once they have finished copying. Existing files are never replaced.
- **Updates** — Settings shows whether SubUTF8 is up to date, and **Check for updates** asks GitHub at once and says what it found. A notice appears when a new version is out. The desktop app downloads it, checks its SHA-256, asks whether to install it, installs it with your password and offers to restart; Docker shows the command to pull it.

### Interface
- **Newest first** — what you add goes to the top of the list, selected and in view, so you never scroll to find it.
- **File-manager selection** — click, Ctrl+click, Shift+click, Ctrl+A, the arrow keys and Delete, in the file list and in Browse.
- **Drag and drop** — files and whole folders.
- **Desktop app** — its own window with the app icon in the taskbar and menu, the system's file picker, and "Open with SubUTF8" for `.srt` files and videos.
- **Docker** — an in-app browser for the mounted folders, with breadcrumbs, a filter, a selection kept across folders and full keyboard use.

---

## Quick Start

### Docker (servers / NAS)

```bash
mkdir -p ~/subutf8 && cd ~/subutf8
wget https://raw.githubusercontent.com/aiulian25/subutf8/main/docker-compose.yml
nano docker-compose.yml # set your subtitles folder, the output folder and your time zone
docker compose up -d
```

Create the output folder before the first start, so it belongs to you (`PUID`/`PGID`). Open **http://&lt;server-ip&gt;:61880** from any machine on your network.

> **Just pull, never build.** `ghcr.io/aiulian25/subutf8:latest` is a ready-made `linux/amd64` image, about 38 MB to download.

### Desktop (deb / rpm / AppImage — x86_64)

Download the latest release from the [Releases page](https://github.com/aiulian25/subutf8/releases).

**Debian / Ubuntu:**
```bash
sudo apt install ./subutf8_1.4.0_amd64.deb
```

**Fedora / RHEL:**
```bash
sudo dnf install ./subutf8-1.4.0-1.x86_64.rpm
```

The `.deb` and `.rpm` also install MKVToolNix, which reads the subtitles inside videos, and Tesseract with English and Romanian, which reads those made of pictures. RHEL and the systems built from it have no MKVToolNix of their own: add the repository from [MKVToolNix's downloads page](https://mkvtoolnix.download/downloads.html) first.

**AppImage (any distro):**
```bash
chmod +x SubUTF8-1.4.0-x86_64.AppImage
./SubUTF8-1.4.0-x86_64.AppImage
```
The first launch adds SubUTF8 to your application menu; `./SubUTF8-1.4.0-x86_64.AppImage --remove-integration` takes it out again. To read the subtitles inside videos, the AppImage uses your system's MKVToolNix, and for those made of pictures its Tesseract: install `mkvtoolnix`, and `tesseract-ocr` with `tesseract-ocr-ron` (on Fedora, `tesseract` with `tesseract-langpack-ron`). Uninstalling leaves your settings and history in `~/.config/subutf8`; delete that folder to remove them too.

### Updating

- **Desktop** — when a new version is out, SubUTF8 says so. **Settings → Updates → Download update**, then **Install update** (your password, in the system's own dialog) and **Restart SubUTF8**. The AppImage replaces itself.
- **Docker** — `docker compose pull && docker compose up -d`. Settings and the history stay in the `subutf8-data` volume.

---

## Supported Platforms

| | |
|---|---|
| Docker image | `ghcr.io/aiulian25/subutf8`, `linux/amd64` |
| Docker | Engine 20.10 or newer, with Compose v2 (`docker compose`) |
| Desktop packages | x86_64: Ubuntu 22.04+, Debian 12+, Fedora 43+; the AppImage runs on any of them |
| Desktop window | WebKitGTK 4.1, which the `.deb` and `.rpm` install. Without it the app opens in your browser |
| Subtitles inside videos | MKVToolNix: in the Docker image; the `.deb` and `.rpm` install it; the AppImage uses the system's. MP4's subtitles need version 75 or newer, which Ubuntu 22.04 and Debian 12 do not ship |
| Subtitles made of pictures | Tesseract with English and Romanian: in the Docker image; the `.deb` and `.rpm` install them; the AppImage uses the system's |

There are no arm64 builds.

---

## Using it

1. Add files with **Add files…** or **Add folder…**, which open the system's file picker, or drag `.srt` files or whole folders onto the window. In Docker, **Browse…** shows the mounted folders. Press **Extract from video…** to choose a video, such as `.mkv` or `.mp4`, then tick the subtitle tracks you want, by language or one by one; each becomes a row, saved as its own `.srt` when you convert; adding a folder adds only its `.srt` files, and says how many videos it holds.
2. Check each file's encoding and status. Select a file to preview its text; if it reads wrongly or needs review, choose another encoding. Lists select as in a file manager: Ctrl+click, Shift+click, Ctrl+A, the arrow keys and Delete.
3. In **Settings**, optionally set the subtitle language, which adds a tag such as `Film.ro.srt`, where to write, and what to do when an output already exists. They apply at once and are kept for next time, with the theme.
4. Press **Convert to UTF-8** and read the results. Skipped or failed files are tried again on the next Convert, for example after choosing to overwrite.
5. **Search** (Ctrl+K) finds any setting, any file in the list, and any file converted before, for example by typing `today` or a file name.

In Docker, **Settings → Watch folders** adds folders whose new subtitles are converted automatically. Files that need a person, such as those whose encoding is unsure, wait in the list.

---

## Configuration (Docker)

### Environment variables

| Variable | Default | Meaning |
|---|---|---|
| `PUID` / `PGID` | `1000` | The user and group converted files belong to (`id -u`, `id -g`). Set them in a `.env` file next to `docker-compose.yml`; see [.env.example](.env.example) |
| `SUBUTF8_BROWSE_ROOTS` | — | More folders to browse besides `/media` and `/mnt`, separated by colons. Mount them too |
| `SUBUTF8_ALLOWED_HOSTS` | — | Host names to answer to besides IP addresses and `localhost`, separated by commas, for example behind a reverse proxy |
| `TZ` | UTC | Your time zone, such as `Europe/London`; it names the daily folders and the times in the history |
| `SUBUTF8_WATCH_INTERVAL` | `60` | How often watched folders are checked, in seconds |
| `SUBUTF8_UPDATE_CHECK` | on | `0` turns the daily check for a new version off |

### Volume mounts

Everything mounted under `/media` or `/mnt` shows up in Browse and can be watched. `/output` receives converted files, in a folder for each day, and `/data` keeps the settings and the history, and, for a moment, the subtitles taken out of a video. Add `:ro` to the subtitle folders to protect the originals; converted files then go to `/output`.

```yaml
volumes:
  # Settings and the history
  - subutf8-data:/data
  # Converted files, one folder per day
  - /path/to/converted:/output
  # One folder
  - /path/to/your/subtitles:/media/subtitles
  # More folders
  - /path/to/movies:/media/movies
  # A network share mounted on the host
  - /path/to/nas-share:/mnt/nas
```

### Port

`61880`. Publish it as `"127.0.0.1:61880:61880"` to keep the app on the server only.

---

## Security

- **No login.** Anyone who can reach the port can convert subtitles in the mounted folders. Use it on a trusted network, or put a reverse proxy with HTTPS and a login in front of it and add the proxy's host name to `SUBUTF8_ALLOWED_HOSTS`.
- **Other websites are kept out.** Every request needs a header a web page on another site cannot add, and requests naming any host other than an IP address, `localhost` or an allowed name are rejected.
- **Locked down.** The image holds the program, MKVToolNix and Tesseract on a minimal Alpine Linux, runs as a non-root user with a read-only file system and no Linux capabilities, and reads and writes only the mounted folders.
- **Videos** — MKVToolNix gets only the video you chose, opened and checked by SubUTF8, never its path. When the video indexes its subtitles, SubUTF8 itself reads only the index and those subtitles, checking every size and position, and gives MKVToolNix a small file of them instead. It runs without a shell and with an empty environment, writes only into a private folder in SubUTF8's data folder that is removed straight away, and is stopped by Cancel or when a track passes 16 MiB. Videos are never changed.
- **Desktop** — the app listens on `127.0.0.1` only, on a new random port at each launch, and every request carries a secret token.
- **Updates** — the check and the download talk to GitHub only, over HTTPS; a download is kept only if its size and SHA-256 match the release's, and is checked again just before installing. SubUTF8 never runs as root: the package manager installs through `pkexec`, which asks for your password. The container never updates itself.
- **Your data** — settings and the history of converted files (file names and paths, never subtitle text) stay in `~/.config/subutf8` on the desktop or `/data` in Docker, readable only by you.

---

## Troubleshooting

- **"No folders are mounted"** — mount a folder under `/media` or `/mnt` (see Volume mounts) and restart the container.
- **"The folder mounted at /output cannot be written to"** — give the server's folder to `PUID:PGID`, for example `sudo chown 1000:1000 /path/to/converted`.
- **"Settings and the list of converted files cannot be saved"** — mount `/data`, as `docker-compose.yml` shows.
- **"Folder is read-only: choose an output folder"** — the folder is mounted `:ro` or cannot be written by `PUID:PGID`. Press **Write the skipped files to …** above the list to send them to the output folder, choose another output folder in Settings, or fix the mount's permissions.
- **"The output file already exists"** — choose Rename or Overwrite under *If the output exists* and press Convert again.
- **A file shows *Needs review*** — select it, look at the preview, and pick the encoding that makes the text read correctly.
- **The desktop window does not open** — install WebKitGTK 4.1 (`libwebkit2gtk-4.1-0` on Debian and Ubuntu, `webkit2gtk4.1` on Fedora). Until then the app opens in your browser.
- **"MKVToolNix is not installed, so subtitles inside videos cannot be read"** — install the `mkvtoolnix` package, which the AppImage needs, and start SubUTF8 again.
- **"MKVToolNix 65.0.0 cannot read the subtitles in MP4 videos; version 75 or newer can."** — Ubuntu 22.04 and Debian 12 ship an older MKVToolNix. Install a newer one from [MKVToolNix's downloads page](https://mkvtoolnix.download/downloads.html), which has repositories for both, and start SubUTF8 again, or use the Docker image.
- **"Tesseract is not installed, so subtitles made of pictures cannot be read."** — the AppImage needs Tesseract from your system: see the AppImage section above, and start SubUTF8 again.
- **Text read from pictures has a wrong letter** — OCR reads pictures, so check its text in the preview before converting. For Romanian, Settings → Romanian letters → ș ț (correct) also fixes the cedilla letters ş ţ it often gives.
- **"Videos cannot be dropped into the browser; use Extract from video."** — a browser would have to upload the whole video. Choose it with **Extract from video…**, or, on the desktop, drop it onto SubUTF8's window.
- **Reading a video takes a long time** — a video whose subtitles are not indexed is read whole, which over a network takes as long as copying it; the bar shows how far it has got. If your videos live on a NAS or server that runs Docker on x86-64, run SubUTF8's image there and open its page from any browser: it then reads the videos from local disks, at disk speed.

---

## What's New

### v1.4.0

- **Videos read in seconds.** Most `.mkv` files keep an index of their subtitles, and SubUTF8 now reads only that index and the subtitles instead of the whole video: a 4.6 GB film on a NAS took 4.8 seconds instead of 44. A video without such an index is still read whole, and the bar now shows how far it has got.
- **Extract from video.** A new **Extract from video…** button picks videos alone, and while the list is empty two cards show what SubUTF8 does with subtitle files and with videos. After a video is read, a line says how many subtitle tracks it gave and where Convert saves them.
- **Choose the subtitles to extract.** A video with several subtitle tracks asks which to take out: one by one, by language, or all. Only those become files in the list, so a video with 29 tracks no longer fills it, and picture tracks you did not choose are never read with OCR.
- **Newest first.** What you add goes to the top of the list, selected and in view, so you never scroll to find it.

Settings and the history carry over. Desktop: update from **Settings → Updates**. Docker: `docker compose pull && docker compose up -d`.

### v1.3.0

- **Subtitles inside videos.** Choose a video, such as `.mkv`, `.mp4`, `.m4v`, `.mov`, `.ts`, `.m2ts` or `.avi`, and each SRT subtitle track in it becomes a file in the list, MP4's own subtitles and TV teletext included, with its language from the video, such as "Track 2 · Română · forced". It is detected, previewed, repaired when it was garbled, and converted to `Film.ro.srt` or `Film.ro.forced.srt` beside the video, which players pair with it. The video is never changed.
- **Videos are read when you choose them.** Reading a video means reading all of it, so it happens only for the videos you pick, with progress and Cancel. Adding a folder still adds its `.srt` files only, and says how many videos it holds. In a browser, choose videos in **Browse…**.
- **ASS, SSA and WebVTT become SRT**, with their timings, line breaks and italic, bold and underline; styles and positions are dropped.
- **Subtitles made of pictures, read with OCR.** Blu-ray (PGS) and DVD (VobSub) subtitles are read with Tesseract, in English or Romanian out of the box. OCR can mistake a letter, so the preview asks you to check the text.
- **MKVToolNix and Tesseract included.** The Docker image now holds both on Alpine Linux, about 38 MB to download. The `.deb` and `.rpm` install them with SubUTF8. The AppImage uses yours: install `mkvtoolnix` to read videos, and Tesseract for pictures. MP4's subtitles need MKVToolNix 75 or newer.
- **Converted copies recognised from the history.** A subtitle SubUTF8 wrote is left alone when its folder is added again, as long as it is exactly as written, also when its original was a video or a dropped file.

Settings and the history carry over. Desktop: update from **Settings → Updates**, which installs MKVToolNix and Tesseract too; on RHEL and the systems built from it, add MKVToolNix's repository first. Docker: `docker compose pull && docker compose up -d`.

### v1.2.0

- **Mixed and garbled files.** A file that is part UTF-8 and part an old encoding keeps its UTF-8 lines. A UTF-8 file that was misread before it reached you, such as "Bunã dimineaþa!", can be repaired, after you compare the line both ways.
- **Suggestions you can read, and help for short files.** A file that needs review lists the encodings that fit, each with its first accented line in that encoding, and an episode with too little text is offered the encoding the rest of its folder has.
- **A subtitle language for each file**, and a list that marks which languages help detection. With Romanian, Settings can write the correct letters ș ț.
- **Problems named by line.** "This encoding does not fit line 3" instead of a byte number, with the broken line shown; repeated warnings are summed up in one line.
- **Download in the browser.** Converted files can be downloaded one by one or all together.
- **Docker without `/output`.** The default output folder is the first mounted folder SubUTF8 can write to, and one button sends files from read-only folders there.
- **Old file names.** Subtitles whose names are in an old encoding, such as `Fată.srt` from an old archive, are listed and converted to proper UTF-8 names.
- **Settings in one place, and a clearer update check.** Every conversion setting lives in Settings; **Check for updates** says what it found, and a downloaded update asks to be installed.

Settings saved by 1.1.0 carry over. Desktop: update from **Settings → Updates**. Docker: `docker compose pull && docker compose up -d`.

### v1.1.0

- **Settings.** Save your defaults (language, where to write, output folder, existing outputs) and choose a light, dark or system theme.
- **A folder for each day.** Converted files can go into dated folders; Docker keeps them in the mounted `/output`.
- **Search.** Ctrl+K finds settings, listed files and every file converted before, by name, folder or date.
- **Watch folders (Docker).** New subtitles in chosen folders convert automatically with the saved defaults.
- **Updates.** A notice when a new version is out; the desktop app downloads, verifies, installs and restarts itself.
- **No doubled tags, no copies of copies.** `Film.ro.srt` converted with `ro` becomes `Film1.ro.srt`, not `Film.ro.ro.srt`, and SubUTF8's own outputs are left alone when their folder is added again.

### v1.0.0

The first public release.

- **Recognised as UTF-8 everywhere.** Every converted file starts with a UTF-8 byte-order mark, the form MKVToolNix and players look for. Files that were already UTF-8 get the mark too, so every subtitle you mux shows up as UTF-8.
- **Docker image and desktop packages.** Pull `ghcr.io/aiulian25/subutf8` on a server or NAS, or install the `.deb`, `.rpm` or AppImage on an x86_64 desktop.
- **Works like a file manager.** Ctrl+click, Shift+click, Ctrl+A and the keyboard in every list; drag and drop onto the window; the system's own file picker on the desktop.

---

## License

MIT — see [LICENSE](LICENSE). The licences of the included Rust crates ship inside the image and with every package. The Docker image also contains MKVToolNix, Tesseract and the Alpine Linux packages they need, under their own licences, such as the GPL and Apache-2.0. `/licenses/ALPINE-PACKAGES.txt` in the image lists each with its licence and its source, and offers the sources; `/licenses/TESSERACT-MODELS.txt` gives the source and licence of Tesseract's English and Romanian models.
