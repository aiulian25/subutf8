import {
  BROWSE_MODES,
  BROWSE_RAW_KEY_PREFIX,
  DESTINATIONS,
  DOWNLOAD_ADDRESS_LIFETIME_MILLISECONDS,
  MODES,
  PATH_SEPARATOR,
  PERCENT,
  PICTURE_FORMATS,
  PLACEHOLDER_PATTERN,
  SHORT_PATH_PARTS,
  REASONS,
  REASON_MESSAGES,
  STATUSES,
  STATUS_LABELS,
  TEXT,
  TRACK_FORMATS,
  VIDEO_EXTENSIONS,
  WARNING_MESSAGES,
} from "./constants.js";

// UI-03: every file name and subtitle line goes through textContent, never through markup.

export const elements = {
  notice: document.getElementById("notice"),
  searchButton: document.getElementById("search-button"),
  settingsButton: document.getElementById("settings-button"),
  quitButton: document.getElementById("quit-button"),
  addFilesButton: document.getElementById("add-files-button"),
  addFolderButton: document.getElementById("add-folder-button"),
  dropZone: document.getElementById("drop-zone"),
  dropTitle: document.getElementById("drop-title"),
  dropHint: document.getElementById("drop-hint"),
  browseButton: document.getElementById("browse-button"),
  extractButton: document.getElementById("extract-button"),
  clearButton: document.getElementById("clear-button"),
  listMessage: document.getElementById("list-message"),
  writeSkippedButton: document.getElementById("write-skipped-button"),
  fileRows: document.getElementById("file-rows"),
  emptyList: document.getElementById("empty-list"),
  guideFilesText: document.getElementById("guide-files-text"),
  guideVideosText: document.getElementById("guide-videos-text"),
  previewBody: document.getElementById("preview-body"),
  progress: document.getElementById("progress"),
  summary: document.getElementById("summary"),
  cancelButton: document.getElementById("cancel-button"),
  downloadAllButton: document.getElementById("download-all-button"),
  convertButton: document.getElementById("convert-button"),
  browseDialog: document.getElementById("browse-dialog"),
  browseTitle: document.getElementById("browse-title"),
  browseIntro: document.getElementById("browse-intro"),
  browseUp: document.getElementById("browse-up"),
  browsePath: document.getElementById("browse-path"),
  browseCrumbs: document.getElementById("browse-crumbs"),
  browseShortcuts: document.getElementById("browse-shortcuts"),
  browseFilter: document.getElementById("browse-filter"),
  browseTrayText: document.getElementById("browse-tray-text"),
  browseClearSelection: document.getElementById("browse-clear-selection"),
  browseEntries: document.getElementById("browse-entries"),
  browseMessage: document.getElementById("browse-message"),
  subfoldersLabel: document.getElementById("subfolders-label"),
  subfoldersCheckbox: document.getElementById("subfolders-checkbox"),
  browseCancel: document.getElementById("browse-cancel"),
  browseAddFolder: document.getElementById("browse-add-folder"),
  browseConfirm: document.getElementById("browse-confirm"),
};

export function fill(template, values) {
  return template.replace(PLACEHOLDER_PATTERN, (_, key) => String(values[key] ?? ""));
}

export function problemText(problem) {
  if (!problem) {
    return "";
  }
  const template = REASON_MESSAGES[problem.reason] ?? REASON_MESSAGES[REASONS.internal];
  return fill(template, {
    line: problem.line,
    system: problem.systemReason,
    name: problem.relatedName,
    count: problem.count,
    encoding: problem.encoding,
    misreadAs: problem.misreadAs,
  });
}

// ENC-19: one line per kind of warning, counting the others of its kind.
function warningText(warning) {
  const more = warning.count > 1 ? fill(TEXT.moreLines, { count: warning.count - 1 }) : "";
  return fill(WARNING_MESSAGES[warning.warning] ?? "", { line: warning.line, more });
}

// Long paths are shown by their last parts; the full path is in the tooltip.
export function shortPath(path) {
  const parts = path.split(PATH_SEPARATOR).filter(Boolean);
  if (parts.length <= SHORT_PATH_PARTS) {
    return path;
  }
  return TEXT.pathEllipsis + parts.slice(-SHORT_PATH_PARTS).join(PATH_SEPARATOR);
}

function pathLabel(className, path, shown = shortPath(path)) {
  const label = create("div", className, shown);
  label.title = path;
  return label;
}

export function fileName(path) {
  return path.split(PATH_SEPARATOR).pop();
}

// VIDEO-01: a video by its name, in any letter case.
export function isVideoName(name) {
  const lowerCaseName = name.toLowerCase();
  return VIDEO_EXTENSIONS.some((extension) => lowerCaseName.endsWith(extension));
}

// VIDEO-03 and VIDEO-07: which track of its video a row is, as "Track 2 · Română · forced", and
// the format it was converted from.
export function trackText(track) {
  const parts = [
    fill(TEXT.trackLabel, { id: track.id }),
    track.name,
    track.forced ? TEXT.trackForced : "",
    track.hearingImpaired ? TEXT.trackHearingImpaired : "",
    track.from ? fill(TEXT.trackFrom, { format: TRACK_FORMATS[track.from] }) : "",
  ];
  return parts.filter(Boolean).join(TEXT.trackPartSeparator);
}

// UI-17: saves a file the page fetched, under the given name, from an address that lives only
// in this page.
export function saveFile(blob, name) {
  const address = URL.createObjectURL(blob);
  const link = create("a");
  link.href = address;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(address), DOWNLOAD_ADDRESS_LIFETIME_MILLISECONDS);
}

export function joinPath(folder, name) {
  return folder.endsWith(PATH_SEPARATOR) ? folder + name : folder + PATH_SEPARATOR + name;
}

export function create(tag, className, text) {
  const element = document.createElement(tag);
  if (className) {
    element.className = className;
  }
  if (text !== undefined) {
    element.textContent = text;
  }
  return element;
}

export function fillSelect(select, options) {
  select.replaceChildren(
    ...options.map(([value, label]) => {
      const option = create("option", "", label);
      option.value = value;
      return option;
    }),
  );
}

export function showNotice(message) {
  elements.notice.textContent = message;
  elements.notice.hidden = !message;
}

// Once the app has stopped, nothing on the page can work any more.
export function disableControls() {
  for (const control of document.querySelectorAll("button, input, select")) {
    control.disabled = true;
  }
}

// UI-20: a message that starts with what a video gave carries the video mark.
export function showListMessage(message, isExtraction = false) {
  elements.listMessage.textContent = message;
  elements.listMessage.hidden = !message;
  elements.listMessage.classList.toggle("extract-message", isExtraction);
}

// UI-11: in the app's own window, closing the window quits, so Quit shows only in a browser.
// Files dropped onto the window keep their folders; a browser only hands over their contents,
// which is why only the window takes videos (VIDEO-01). The window opens the system's file
// picker; a browser uses the app's own Browse view. The wording follows the page's own place, so
// a browser tab beside the open window does not offer to take dropped videos (UI-20).
export function renderMode(mode, windowOpen, hasNativePicker) {
  elements.quitButton.hidden = mode !== MODES.desktop || windowOpen;
  elements.dropTitle.textContent = hasNativePicker ? TEXT.dropTitleWindow : TEXT.dropTitleBrowser;
  elements.dropHint.textContent = hasNativePicker ? TEXT.dropHintWindow : TEXT.dropHintBrowser;
  elements.guideFilesText.textContent = hasNativePicker
    ? TEXT.guideFilesWindow
    : TEXT.guideFilesBrowser;
  elements.guideVideosText.textContent = hasNativePicker
    ? TEXT.guideVideosWindow
    : TEXT.guideVideosBrowser;
  elements.addFilesButton.hidden = !hasNativePicker;
  elements.addFolderButton.hidden = !hasNativePicker;
  elements.browseButton.hidden = hasNativePicker;
}

export function statusBadge(status) {
  return create("span", `status status-${status}`, STATUS_LABELS[status] ?? status);
}

function fileRow(file, isSelected, isFocused, isBusy) {
  const row = create("tr", "file-row");
  row.dataset.id = String(file.id);
  row.tabIndex = isFocused ? 0 : -1;
  row.setAttribute("aria-selected", String(isSelected));

  const nameCell = create("td");
  const name = create("div", "file-name", file.name);
  // UI-16: a file with its own subtitle language shows it.
  if (file.language) {
    name.append(create("span", "language-badge", file.language));
  }
  nameCell.append(name);
  // UI-20: a video's track carries the video mark, so it never reads as the video itself.
  if (file.track) {
    const track = create("div", "file-track from-video");
    track.append(videoIcon(), trackText(file.track));
    nameCell.append(track);
  }
  if (file.folder) {
    nameCell.append(pathLabel("file-folder", file.folder));
  }

  const encodingCell = create("td", "file-encoding", file.reading ?? TEXT.noEncoding);

  const statusCell = create("td");
  statusCell.append(statusBadge(file.status));
  if (file.problem) {
    statusCell.append(create("div", "file-reason", problemText(file.problem)));
  }

  const outputCell = create("td");
  outputCell.append(
    file.output
      ? pathLabel("file-output", file.output, fileName(file.output))
      : create("div", "file-output", TEXT.noOutput),
  );

  const removeCell = create("td");
  const removeButton = create("button", "quiet-button remove-button", TEXT.removeSymbol);
  removeButton.type = "button";
  removeButton.tabIndex = -1;
  removeButton.dataset.remove = String(file.id);
  removeButton.disabled = isBusy;
  removeButton.setAttribute("aria-label", fill(TEXT.removeLabel, { name: file.name }));
  removeCell.append(removeButton);

  row.append(nameCell, encodingCell, statusCell, outputCell, removeCell);
  return row;
}

const renderedRows = new Map();

// Rows are rebuilt only when their file or selection changed, so a long list stays fast
// while the progress updates several times a second.
export function renderFiles(files, selection, isBusy) {
  const hadFocus = elements.fileRows.contains(document.activeElement);
  const rows = files.map((file) => {
    const isSelected = selection.has(file.id);
    const isFocused = selection.focus === file.id;
    const signature = JSON.stringify([file, isSelected, isFocused, isBusy]);
    const cached = renderedRows.get(file.id);
    if (cached?.signature === signature) {
      return cached.row;
    }
    const row = fileRow(file, isSelected, isFocused, isBusy);
    renderedRows.set(file.id, { row, signature });
    return row;
  });
  const listedIds = new Set(files.map((file) => file.id));
  for (const id of renderedRows.keys()) {
    if (!listedIds.has(id)) {
      renderedRows.delete(id);
    }
  }
  const current = [...elements.fileRows.children];
  const isSame =
    current.length === rows.length && rows.every((row, index) => row === current[index]);
  if (!isSame) {
    elements.fileRows.replaceChildren(...rows);
  }
  elements.emptyList.hidden = files.length > 0;
  if (hadFocus) {
    focusFileRow(selection.focus);
  }
}

export function focusFileRow(id) {
  const row = renderedRows.get(id)?.row;
  row?.focus();
  row?.scrollIntoView({ block: "nearest" });
}

// UI-21: brings a row into view without moving the focus.
export function showFileRow(id) {
  renderedRows.get(id)?.row.scrollIntoView({ block: "nearest" });
}

function countBy(files) {
  const counts = new Map();
  for (const file of files) {
    counts.set(file.status, (counts.get(file.status) ?? 0) + 1);
  }
  return counts;
}

// UI-05 to UI-07: Convert includes Ready files and those skipped or failed before.
// VIDEO-06: while chosen videos are read, the bar says which one, and Convert and Clear wait.
// UI-17: `canDownload` is false in the desktop window, which cannot save downloads.
export function renderProgress(files, conversion, videoRead, canDownload) {
  const counts = countBy(files);
  const pendingCount = files.filter((file) => file.isPending).length;
  const isBusy = conversion !== null || videoRead !== null;
  const convertedCount = counts.get(STATUSES.converted) ?? 0;
  elements.progress.hidden = !isBusy;
  elements.cancelButton.hidden = !isBusy;
  elements.downloadAllButton.hidden = isBusy || !canDownload || convertedCount === 0;
  elements.downloadAllButton.textContent = fill(TEXT.downloadAll, { count: convertedCount });
  elements.convertButton.disabled = isBusy || pendingCount === 0;
  elements.clearButton.disabled = isBusy || files.length === 0;
  if (videoRead) {
    showVideoRead(videoRead);
    return;
  }
  if (conversion) {
    showProgress(conversion.finished, conversion.total, fill(TEXT.converting, conversion));
    return;
  }
  const parts = [
    [STATUSES.ready, TEXT.summaryParts.ready],
    [STATUSES.converted, TEXT.summaryParts.converted],
    [STATUSES.needsReview, TEXT.summaryParts.review],
    [STATUSES.skipped, TEXT.summaryParts.skipped],
    [STATUSES.failed, TEXT.summaryParts.failed],
  ]
    .filter(([status]) => counts.has(status))
    .map(([status, template]) => fill(template, { count: counts.get(status) }));
  elements.summary.textContent = parts.join(TEXT.summarySeparator);
}

function showProgress(done, total, text) {
  elements.progress.max = Math.max(total, 1);
  elements.progress.value = done;
  elements.summary.textContent = text;
}

// VIDEO-06: the bar moves through the video being read once its progress is known. At 100 its
// tracks are out, and only OCR may still be reading pictures. Before that, the chosen videos
// are asked which tracks they hold (VIDEO-10).
function showVideoRead(videoRead) {
  if (videoRead.isListing) {
    const listing = videoRead.total > 1 ? TEXT.listingTracksMany : TEXT.listingTracks;
    showProgress(0, videoRead.total, fill(listing, videoRead));
    return;
  }
  const isMeasured = videoRead.percent > 0 && videoRead.percent < PERCENT;
  const template = isMeasured ? TEXT.readingVideoPercent : TEXT.readingVideo;
  const share = isMeasured ? videoRead.percent / PERCENT : 0;
  showProgress(videoRead.current - 1 + share, videoRead.total, fill(template, videoRead));
}

// UI-18: browsed files skipped because their folder is read-only can go to the output folder;
// dropped files go there already, so they do not count.
export function renderWriteSkipped(files, defaults, isBusy) {
  const count = files.filter(
    (file) => file.folder && file.problem?.reason === REASONS.folderNotWritable,
  ).length;
  const button = elements.writeSkippedButton;
  const writesBeside = defaults.destination === DESTINATIONS.besideOriginals;
  button.hidden = isBusy || count === 0 || !writesBeside;
  if (button.hidden) {
    return;
  }
  const template =
    count > 1 ? TEXT.writeSkippedToOutputFolder : TEXT.writeSkippedFileToOutputFolder;
  button.textContent = fill(template, { count, folder: shortPath(defaults.outputFolder) });
  button.title = defaults.outputFolder;
}

export function renderEmptyPreview(message) {
  elements.previewBody.replaceChildren(create("p", "muted", message));
}

// UI-04: numbers, timings and text of up to five cues, decoded with the current encoding.
// `choice` is what choosing an encoding, a language or a repair offers: the encodings, the
// message about the last choice, how many selected files each applies to, the saved language,
// the suggestions (UI-15), how many files share this one's folder agreement (ENC-20), and
// whether a converted file can be downloaded (UI-17).
export function renderPreview(file, preview, choice) {
  const parts = [create("p", "preview-title", file.name)];
  if (file.track) {
    parts.push(create("p", "muted", trackText(file.track)));
  }
  // VIDEO-08: OCR's text is a reading, so the preview says to check it.
  if (PICTURE_FORMATS.includes(file.track?.from)) {
    parts.push(create("p", "ocr-note", TEXT.readFromPictures));
  }

  const statusLine = create("p");
  statusLine.append(statusBadge(file.status));
  parts.push(statusLine);
  if (file.problem) {
    parts.push(create("p", `problem problem-${file.status}`, problemText(file.problem)));
  }
  if (file.track && !file.output) {
    parts.push(extractedNote(file, choice.destination));
  }
  if (file.output) {
    parts.push(create("p", "path", fill(TEXT.writtenTo, { path: file.output })));
  }
  if (file.status === STATUSES.converted && choice.canDownload) {
    const download = create("button", "primary-button download-button", TEXT.download);
    download.type = "button";
    download.id = "download-file";
    parts.push(download);
  }
  if (file.warnings.length > 0) {
    const list = create("ul", "warnings");
    list.append(...file.warnings.map((warning) => create("li", "", warningText(warning))));
    parts.push(list);
  }

  parts.push(encodingControl(file, choice.encodings, choice.targets));
  if (file.canRepair && preview.repair) {
    parts.push(...repairChoice(file, preview.repair, choice.repairTargets));
  }
  if (file.isPending || file.status === STATUSES.needsReview) {
    parts.push(languageControl(file, choice));
  }
  if (choice.message) {
    parts.push(create("p", "problem", choice.message));
  }
  if (choice.agreeingCount > 1) {
    parts.push(useForAllAgreeingButton(file, choice.agreeingCount));
  }
  if (choice.candidates.length > 0) {
    const { candidates } = choice;
    parts.push(create("p", "muted", TEXT.suggestionsTitle), suggestionList(file, candidates));
  }

  if (preview.problem) {
    parts.push(create("p", "problem", problemText(preview.problem)));
  }
  // UI-14.
  if (preview.brokenLine) {
    parts.push(create("p", "muted", fill(TEXT.brokenLine, { line: preview.brokenLine.line })));
    const block = create("div", "cue broken-line");
    block.append(create("pre", "cue-text", preview.brokenLine.text));
    parts.push(block);
  }
  for (const cue of preview.cues) {
    parts.push(cueBlock(cue));
  }
  if (preview.cues.length === 0 && !preview.problem) {
    parts.push(create("p", "muted", TEXT.nothingToPreview));
  }
  elements.previewBody.replaceChildren(...parts);
}

// UI-20: the video a track comes from, the file Convert will write, and that the video stays.
function extractedNote(file, destination) {
  const template =
    destination === DESTINATIONS.outputFolder
      ? TEXT.extractedNoteToOutput
      : TEXT.extractedNoteBeside;
  const note = create("p", "extract-note");
  note.append(
    videoIcon(),
    create("span", "", fill(template, { video: file.name, output: file.track.plannedOutput })),
  );
  return note;
}

export function videoIcon() {
  const icon = create("span", "icon icon-video");
  icon.setAttribute("aria-hidden", "true");
  return icon;
}

// UI-16: the file's own subtitle language; left empty, the file follows Settings.
function languageControl(file, choice) {
  const label = create("label", "preview-encoding");
  const count = choice.languageTargets;
  const text = count > 1 ? fill(TEXT.fileLanguageForSelected, { count }) : TEXT.fileLanguage;
  const input = create("input", "file-language");
  input.id = "file-language-input";
  input.setAttribute("list", "language-list");
  input.autocomplete = "off";
  input.spellcheck = false;
  input.value = file.language ?? "";
  const savedLanguage = choice.savedLanguage ?? TEXT.noLanguage;
  input.placeholder = fill(TEXT.languageFromSettings, { language: savedLanguage });
  label.append(create("span", "muted", text), input);
  return label;
}

// ENC-20: one click gives every file its folder agrees on the same encoding.
function useForAllAgreeingButton(file, count) {
  const encoding = file.problem.encoding;
  const button = create(
    "button",
    "primary-button",
    fill(TEXT.useForAllAgreeing, { encoding, count }),
  );
  button.type = "button";
  button.id = "use-for-all-agreeing";
  return button;
}

// ENC-22: the first accented line as it is and repaired, then the choice, which applies to
// every selected garbled file. The choice made is shown pressed.
function repairChoice(file, sample, count) {
  const asIs = create("div", "cue garbled-line");
  asIs.append(create("pre", "cue-text", fill(TEXT.repairAsIs, { sample: sample.asIs })));
  const repaired = create("div", "cue");
  repaired.append(
    create("pre", "cue-text", fill(TEXT.repairRepaired, { sample: sample.repaired })),
  );
  const isChosen = file.status !== STATUSES.needsReview;
  const buttons = create("div", "repair-choice");
  buttons.append(
    pressableButton({
      id: "repair-yes",
      className: "primary-button",
      text: count > 1 ? fill(TEXT.repairSelected, { count }) : TEXT.repair,
      isPressed: isChosen && file.isRepaired,
    }),
    pressableButton({
      id: "repair-no",
      className: "",
      text: count > 1 ? fill(TEXT.keepSelected, { count }) : TEXT.keepAsIs,
      isPressed: isChosen && !file.isRepaired,
    }),
  );
  return [asIs, repaired, buttons];
}

function pressableButton({ id, className, text, isPressed }) {
  const button = create("button", className, text);
  button.type = "button";
  button.id = id;
  button.setAttribute("aria-pressed", String(isPressed));
  return button;
}

// UI-15: each suggestion shows the file's first accented line in that encoding.
function suggestionList(file, candidates) {
  const list = create("ul", "suggestions");
  for (const { encoding, sample } of candidates) {
    const button = create(
      "button",
      "quiet-button",
      fill(TEXT.suggestionLabel, { encoding, sample }),
    );
    button.type = "button";
    button.dataset.candidate = encoding;
    button.setAttribute("aria-pressed", String(encoding === file.encoding));
    const item = create("li");
    item.append(button);
    list.append(item);
  }
  return list;
}

function encodingControl(file, encodings, encodingTargets) {
  const container = create("div", "preview-encoding");
  if (!file.canChooseEncoding) {
    container.append(
      create("span", "muted", TEXT.encodingLabel),
      create("span", "", file.reading ?? TEXT.noEncoding),
    );
    return container;
  }
  const labelText =
    encodingTargets > 1
      ? fill(TEXT.encodingForSelected, { count: encodingTargets })
      : TEXT.encodingLabel;
  const label = create("label", "preview-encoding");
  label.append(create("span", "muted", labelText));
  const select = create("select");
  select.id = "encoding-select";
  for (const name of encodings) {
    const option = create("option", "", name);
    option.value = name;
    select.append(option);
  }
  select.value = file.encoding ?? "";
  label.append(select);
  container.append(label);
  // ENC-21: a damaged or mixed file keeps its lines that are already UTF-8.
  if (file.canKeepUtf8Lines) {
    const keep = create("label", "checkbox-label");
    const checkbox = create("input");
    checkbox.type = "checkbox";
    checkbox.id = "keep-utf8-lines";
    checkbox.checked = file.keepsUtf8Lines;
    keep.append(checkbox, TEXT.keepUtf8Lines);
    container.append(keep);
  }
  if (file.status === STATUSES.needsReview) {
    const confirm = create("button", "primary-button", TEXT.useEncoding);
    confirm.type = "button";
    confirm.id = "encoding-confirm";
    container.append(confirm);
  }
  return container;
}

function cueBlock(cue) {
  const block = create("div", "cue");
  const meta = [cue.number, cue.timing].filter(Boolean).join("  ");
  if (meta) {
    block.append(create("div", "cue-meta", meta));
  }
  block.append(create("pre", "cue-text", cue.text));
  if (cue.isClipped) {
    block.append(create("div", "cue-clipped", TEXT.clipped));
  }
  return block;
}

export function setDragging(isDragging) {
  elements.dropZone.classList.toggle("is-dragging", isDragging);
}

// The Browse view. In "files" mode it adds files and folders; in "folder" mode it picks the
// output folder. Entries are keyed by their full path.
const browseRows = new Map();

function isInside(path, roots) {
  return roots.some((root) => path === root || path.startsWith(joinPath(root, "")));
}

// Breadcrumbs, as in a file manager; folders outside the allowed area are shown but inactive.
function renderCrumbs(path, roots) {
  const parts = path.split(PATH_SEPARATOR).filter(Boolean);
  const crumbs = [{ label: TEXT.crumbRoot, path: PATH_SEPARATOR }];
  for (const part of parts) {
    crumbs.push({ label: part, path: joinPath(crumbs.at(-1).path, part) });
  }
  const items = crumbs.flatMap(({ label, path: crumbPath }, index) => {
    const button = create("button", "quiet-button", label);
    button.type = "button";
    button.dataset.path = crumbPath;
    button.disabled = !isInside(crumbPath, roots);
    const separator = create("span", "browse-crumb-separator", TEXT.crumbSeparator);
    return index === 0 ? [button] : [separator, button];
  });
  elements.browseCrumbs.replaceChildren(...items);
}

const BROWSE_TITLES = {
  [BROWSE_MODES.files]: TEXT.browseFilesTitle,
  [BROWSE_MODES.videos]: TEXT.browseVideosTitle,
  [BROWSE_MODES.folder]: TEXT.browseFolderTitle,
};

// Browse picks files in "files" mode, only videos in "videos" mode (UI-20), and one folder in
// "folder" mode.
function picksFiles(mode) {
  return mode !== BROWSE_MODES.folder;
}

// The entries Browse shows for its mode, matching the filter: folders, files, and files whose
// names are not UTF-8 (NAME-11). The videos mode shows only videos among the files (UI-20).
export function shownEntries(listing, mode, filter) {
  const shown = (name) => name.toLowerCase().includes(filter.toLowerCase());
  const fitsMode = (name) => mode !== BROWSE_MODES.videos || isVideoName(name);
  const isPicked = (name) => picksFiles(mode) && fitsMode(name) && shown(name);
  return {
    folders: (listing?.folders ?? []).filter(shown),
    files: (listing?.files ?? []).filter(isPicked),
    rawFiles: (listing?.rawFiles ?? []).filter(({ display }) => isPicked(display)),
  };
}

export function renderBrowse(listing, mode, selection, shortcuts, message, filter, roots) {
  const isFileMode = mode === BROWSE_MODES.files;
  const isVideoMode = mode === BROWSE_MODES.videos;
  elements.browseTitle.textContent = BROWSE_TITLES[mode];
  elements.browseIntro.textContent = TEXT.browseVideosIntro;
  elements.browseIntro.hidden = !isVideoMode;
  elements.browseAddFolder.hidden = !isFileMode;
  elements.subfoldersLabel.hidden = !isFileMode;
  elements.browseEntries.setAttribute("aria-multiselectable", String(picksFiles(mode)));
  showBrowsePath(listing?.path ?? "");
  elements.browseEntries.dataset.path = listing?.path ?? "";
  elements.browseUp.disabled = !listing?.parent;
  elements.browseAddFolder.disabled = !listing;
  if (document.activeElement !== elements.browseFilter) {
    elements.browseFilter.value = filter;
  }
  renderCrumbs(listing?.path ?? PATH_SEPARATOR, roots);

  elements.browseShortcuts.replaceChildren(
    ...shortcuts.map(({ label, path }) => {
      const button = create("button", "quiet-button", label);
      button.type = "button";
      button.dataset.path = path;
      return button;
    }),
  );

  // NAME-11: names that are not UTF-8 show as far as they read, and are added by their bytes.
  const { folders, files, rawFiles } = shownEntries(listing, mode, filter);
  browseRows.clear();
  elements.browseEntries.replaceChildren(
    ...folders.map((name) => browseEntry(name, joinPath(listing.path, name), true)),
    ...files.map((name) => browseEntry(name, joinPath(listing.path, name), false)),
    ...rawFiles.map(({ display, hex }) => browseEntry(display, BROWSE_RAW_KEY_PREFIX + hex, false)),
  );

  const isEmpty = listing && folders.length + files.length + rawFiles.length === 0;
  const emptyNote = isVideoMode ? TEXT.emptyVideoFolder : TEXT.emptyFolder;
  const notes = [
    message,
    isEmpty ? emptyNote : "",
    listing?.isTruncated ? TEXT.truncatedFolder : "",
  ];
  elements.browseMessage.textContent = notes.filter(Boolean).join(" ");
  renderBrowseSelection(mode, selection);
}

function browseEntry(name, path, isFolder) {
  const item = create("li", `browse-entry ${browseKind(name, isFolder)}`);
  item.setAttribute("role", "option");
  item.dataset.key = path;
  item.append(create("span", "browse-name", name));
  if (isFolder) {
    item.setAttribute("aria-label", fill(TEXT.folderLabel, { name }));
  }
  browseRows.set(path, item);
  return item;
}

// VIDEO-01: videos show their own icon, and are selected and added like any file.
function browseKind(name, isFolder) {
  if (isFolder) {
    return "browse-folder";
  }
  return isVideoName(name) ? "browse-video" : "browse-file";
}

// Selection changes only touch the rows' state, so large folders stay quick.
export function renderBrowseSelection(mode, selection) {
  const focusKey = selection.focus ?? browseRows.keys().next().value;
  for (const [path, row] of browseRows) {
    row.setAttribute("aria-selected", String(selection.has(path)));
    row.tabIndex = path === focusKey ? 0 : -1;
  }
  const count = selection.size;
  elements.browseConfirm.textContent = confirmText(mode, count);
  elements.browseConfirm.disabled = picksFiles(mode) && count === 0;
  elements.browseTrayText.textContent =
    count > 0 ? fill(TEXT.selectedCount, { count }) : TEXT.nothingSelected;
  elements.browseClearSelection.hidden = !picksFiles(mode) || count === 0;
}

function confirmText(mode, count) {
  if (mode === BROWSE_MODES.folder) {
    return TEXT.useThisFolder;
  }
  if (mode === BROWSE_MODES.files) {
    return fill(count > 0 ? TEXT.addSelectedCount : TEXT.addSelected, { count });
  }
  if (count === 0) {
    return TEXT.extractSelected;
  }
  return count === 1 ? TEXT.extractOneSelected : fill(TEXT.extractSelectedCount, { count });
}

// A folder being typed is never overwritten by a listing that arrives meanwhile.
export function showBrowsePath(path) {
  if (document.activeElement !== elements.browsePath) {
    elements.browsePath.value = path;
  }
}

export function focusBrowseEntry(path) {
  const row = browseRows.get(path) ?? browseRows.values().next().value;
  row?.focus();
  row?.scrollIntoView({ block: "nearest" });
}
