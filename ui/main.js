import { ApiError, api, connect } from "./api.js";
import {
  BROWSE_MODES,
  BROWSE_RAW_KEY_PREFIX,
  BUSY_POLL_MILLISECONDS,
  CODEC_KINDS,
  DESTINATIONS,
  HIDDEN_NAME_PREFIX,
  IDLE_POLL_MILLISECONDS,
  KEYS,
  MODES,
  NATIVE_PICKS,
  NETWORK_FAILURE_STATUS,
  PAYLOAD_TOO_LARGE_STATUS,
  REASON_MESSAGES,
  REASONS,
  SEARCH_KEY,
  SRT_EXTENSION,
  PICKED_CALLBACK,
  STATUSES,
  TEXT,
  TRACK_SELECTIONS,
  UNAUTHORIZED_STATUS,
  UPDATE_STEPS,
} from "./constants.js";
import {
  applyTheme,
  dialogElements,
  primaryLanguage,
  renderChosenTracks,
  renderTrackChoice,
  renderUpdateBanner,
  setUpDialogs,
  setUpLanguageList,
  trackKey,
  tracksByLanguage,
} from "./dialogs.js";
import { openSearch, setUpSearch } from "./search.js";
import { Selection } from "./selection.js";
import {
  isSettingsOpen,
  openSettings,
  refreshSettings,
  refreshUpdatePrompt,
  setUpSettingsDialog,
} from "./settings.js";
import {
  disableControls,
  elements,
  fileName,
  fill,
  focusBrowseEntry,
  focusFileRow,
  isVideoName,
  joinPath,
  problemText,
  renderBrowse,
  renderBrowseSelection,
  renderEmptyPreview,
  renderFiles,
  renderMode,
  renderPreview,
  renderProgress,
  renderWriteSkipped,
  saveFile,
  setDragging,
  showBrowsePath,
  showFileRow,
  showListMessage,
  showNotice,
  shownEntries,
} from "./view.js";

const model = {
  app: null,
  encodings: [],
  selection: new Selection(),
  previewKey: null,
  preview: null,
  candidatesKey: null,
  candidates: [],
  // What the last encoding or language choice in the preview could not do.
  choiceMessage: "",
  pollTimer: null,
  isStopped: false,
  isBannerDismissed: false,
  // What to do with the folder the desktop window's picker returns next.
  pendingFolderPick: null,
  browse: newBrowse(BROWSE_MODES.files, null),
  // VIDEO-06: the chosen videos being read, one per request: which one, of how many, and
  // whether Cancel was pressed.
  videoRead: null,
  // VIDEO-10: the choice of tracks being made: the listed videos, the keys of the ticked tracks,
  // and what to do with the answer.
  trackChoice: null,
  // VIDEO-10: the languages chosen last time in this tab, ticked again next time.
  lastTrackLanguages: new Set(),
  // ACCESS-08: a page is taking the videos opened with SubUTF8.
  isTakingVideos: false,
};

function newBrowse(mode, onFolderChosen) {
  return {
    mode,
    onFolderChosen,
    listing: null,
    folders: new Set(),
    selection: new Selection(),
    filter: "",
    message: "",
    navigation: 0,
    isTypingPath: false,
  };
}

// The desktop window lets the page open the system's own file picker.
function hasNativePicker() {
  return typeof window.ipc?.postMessage === "function";
}

// UI-17: the desktop window cannot save downloads; a browser, beside the window or instead of
// it, can.
function canDownload() {
  return !hasNativePicker();
}

function isBusy() {
  return model.app?.conversion != null || model.videoRead !== null;
}

// UPDATE-03: a download or an install is followed closely, like a conversion.
function isUpdating() {
  return [UPDATE_STEPS.downloading, UPDATE_STEPS.installing].includes(model.app?.update.step);
}

function fileIds() {
  return model.app?.files.map((file) => file.id) ?? [];
}

function focusedFile() {
  return model.app?.files.find((file) => file.id === model.selection.focus) ?? null;
}

// A choice applies to every selected file it fits, or else to the file shown.
function choiceTargets(fits) {
  const selected = (model.app?.files ?? []).filter(
    (file) => model.selection.has(file.id) && fits(file),
  );
  const focused = focusedFile();
  if (selected.length > 0 || !focused || !fits(focused)) {
    return selected;
  }
  return [focused];
}

// UI-16: a language fits every file.
function languageTargets() {
  return choiceTargets(() => true);
}

function encodingTargets() {
  return choiceTargets((file) => file.canChooseEncoding);
}

// ENC-22.
function repairTargets() {
  return choiceTargets((file) => file.canRepair);
}

function errorMessage(error) {
  if (error instanceof ApiError && error.problem) {
    return problemText(error.problem);
  }
  if (error instanceof ApiError && error.status === PAYLOAD_TOO_LARGE_STATUS) {
    return problemText({ reason: REASONS.tooLarge });
  }
  return problemText({ reason: REASONS.internal });
}

// The app stops on Quit, when idle or when its window closes; an old tab then says so.
function handleFailure(error) {
  const isGone = error instanceof ApiError && error.status === NETWORK_FAILURE_STATUS;
  const isRefused = error instanceof ApiError && error.status === UNAUTHORIZED_STATUS;
  if (!isGone && !isRefused) {
    return false;
  }
  model.isStopped = true;
  clearTimeout(model.pollTimer);
  disableControls();
  showNotice(isGone ? TEXT.stopped : TEXT.noAccess);
  return true;
}

async function refresh() {
  clearTimeout(model.pollTimer);
  if (model.isStopped) {
    return;
  }
  try {
    model.app = await api.state();
    render();
    await refreshPreview();
    if (model.app.videosToChoose > 0) {
      takeOpenedVideos();
    }
  } catch (error) {
    if (handleFailure(error)) {
      return;
    }
  }
  // ACCESS-09: an open tab checks in regularly; a conversion is followed closely.
  const delay = isBusy() || isUpdating() ? BUSY_POLL_MILLISECONDS : IDLE_POLL_MILLISECONDS;
  model.pollTimer = setTimeout(refresh, delay);
}

function render() {
  const { app, selection } = model;
  const ids = fileIds();
  selection.keep(ids);
  if (selection.focus === null && ids.length > 0) {
    selection.selectOnly(ids[0]);
  }
  renderFiles(app.files, selection, isBusy());
  renderMode(app.mode, app.windowOpen, hasNativePicker());
  const videoRead = model.videoRead && { ...model.videoRead, percent: app.videoReadPercent };
  renderProgress(app.files, app.conversion, videoRead, canDownload());
  renderWriteSkipped(app.files, app.defaults, isBusy());
  renderUpdateBanner(app.update, model.isBannerDismissed);
  if (app.mode === MODES.container && app.roots.length === 0) {
    showNotice(TEXT.noMounts);
  }
  // UI-13: while Settings is open, it shows the theme being chosen.
  if (!isSettingsOpen()) {
    applyTheme(app.defaults.theme);
  }
  refreshSettings();
  refreshUpdatePrompt();
}

async function refreshPreview() {
  const file = focusedFile();
  if (!file) {
    model.previewKey = null;
    renderEmptyPreview(TEXT.selectFile);
    return;
  }
  // ENC-23: the letters shown follow the file's language and the saved choice.
  const { language, romanianCommaLetters } = model.app.defaults;
  const key = JSON.stringify([
    file.id,
    file.status,
    file.reading,
    file.output,
    file.language,
    language,
    romanianCommaLetters,
  ]);
  if (key !== model.previewKey) {
    const preview = await api.preview(file.id);
    model.previewKey = key;
    model.preview = preview;
  }
  await refreshCandidates(file);
  // A slow answer about a file that changed or lost the focus meanwhile is not shown, and a
  // language still being typed is not thrown away.
  if (focusedFile() !== file || isTypingLanguage(file)) {
    return;
  }
  renderPreview(file, model.preview, {
    encodings: model.encodings,
    message: model.choiceMessage,
    targets: encodingTargets().length,
    languageTargets: languageTargets().length,
    savedLanguage: model.app.defaults.language,
    candidates: model.candidates,
    agreeingCount: agreeingFiles(file).length,
    repairTargets: repairTargets().length,
    canDownload: canDownload(),
    destination: model.app.defaults.destination,
  });
}

// UI-16: the language box holds text that differs from the file's language, and has the focus.
function isTypingLanguage(file) {
  const input = document.getElementById("file-language-input");
  const typed = input?.value.trim().toLowerCase() ?? "";
  return document.activeElement === input && typed !== (file.language ?? "").toLowerCase();
}

// ENC-20: the files whose folders agree on the same encoding as this file's, this one included.
function agreeingFiles(file) {
  if (file.problem?.reason !== REASONS.folderAgrees) {
    return [];
  }
  const { encoding } = file.problem;
  return model.app.files.filter(
    (other) =>
      other.problem?.reason === REASONS.folderAgrees && other.problem.encoding === encoding,
  );
}

// UI-15: suggestions for a file that needs review, asked for again only when it changes.
async function refreshCandidates(file) {
  if (!file.canChooseEncoding || file.status !== STATUSES.needsReview) {
    model.candidatesKey = null;
    model.candidates = [];
    return;
  }
  const key = JSON.stringify([file.id, file.encoding, model.app.defaults.language]);
  if (key === model.candidatesKey) {
    return;
  }
  const { candidates } = await api.candidates(file.id);
  model.candidatesKey = key;
  model.candidates = candidates;
}

async function perform(action) {
  try {
    await action();
  } catch (error) {
    if (!handleFailure(error)) {
      showListMessage(errorMessage(error));
    }
  }
  await refresh();
}

// UI-20: what each video gave comes first, so the line starts with the video mark.
function reportAdded(result, extracted = []) {
  if (!result) {
    return;
  }
  const [first] = result.skipped;
  const messages = [...extracted];
  if (first) {
    messages.push(
      fill(TEXT.addSkipped, {
        count: result.skipped.length,
        path: first.path,
        reason: problemText(first.problem),
      }),
    );
  }
  if (result.limitReached) {
    messages.push(TEXT.limitReached);
  }
  // VIDEO-01: a folder's videos are read only when chosen.
  if (result.videosInFolders > 0) {
    const template = result.videosInFolders > 1 ? TEXT.videosInFolders : TEXT.videoInFolders;
    messages.push(fill(template, { count: result.videosInFolders }));
  }
  messages.push(...leftOutMessages(result.leftOutTracks));
  if (result.added === 0 && messages.length === 0) {
    messages.push(TEXT.nothingAdded);
  }
  showListMessage(messages.join(" "), extracted.length > 0);
}

// UI-20: how many subtitle tracks each video gave, and where Convert will write them.
function extractedMessages(videoResults) {
  const toOutput = model.app.defaults.destination === DESTINATIONS.outputFolder;
  return videoResults
    .filter((result) => result.added > 0)
    .map((result) =>
      fill(extractedTemplate(result.added, toOutput), {
        name: fileName(result.video),
        count: result.added,
      }),
    );
}

function extractedTemplate(count, toOutput) {
  if (toOutput) {
    return count === 1 ? TEXT.trackExtractedToOutput : TEXT.tracksExtractedToOutput;
  }
  return count === 1 ? TEXT.trackExtractedBeside : TEXT.tracksExtractedBeside;
}

// VIDEO-03: a video's tracks that are not SRT are named by kind, once per video; a track too
// large gets its reason.
function leftOutMessages(tracks) {
  const kindsByVideo = new Map();
  const messages = [];
  for (const track of tracks) {
    const name = fileName(track.video);
    if (track.reason !== REASONS.notSubrip) {
      messages.push(fill(TEXT.trackProblem, { name, reason: problemText(track) }));
      continue;
    }
    const kinds = kindsByVideo.get(track.video) ?? [];
    kinds.push(CODEC_KINDS[track.codec] ?? track.codec);
    kindsByVideo.set(track.video, kinds);
  }
  for (const [video, kinds] of kindsByVideo) {
    const template = kinds.length > 1 ? TEXT.otherTracks : TEXT.otherTrack;
    const shownKinds = [...new Set(kinds)].join(TEXT.kindSeparator);
    messages.push(
      fill(template, { name: fileName(video), count: kinds.length, kinds: shownKinds }),
    );
  }
  return messages;
}

// What several add requests did, as one.
function mergedResults(results) {
  return {
    added: results.reduce((sum, result) => sum + result.added, 0),
    skipped: results.flatMap((result) => result.skipped),
    limitReached: results.some((result) => result.limitReached),
    videosInFolders: results.reduce((sum, result) => sum + result.videosInFolders, 0),
    leftOutTracks: results.flatMap((result) => result.leftOutTracks),
  };
}

// A chosen video is known by its name; one sent by its bytes (NAME-11) goes with the other
// files, and is read without its own progress.
function isVideoPath(path) {
  return typeof path === "string" && isVideoName(fileName(path));
}

// VIDEO-06: chosen videos are read one per request, so the bar can say which one is being read;
// Cancel stops the one being read and those after it. Each takes out its chosen tracks, or all
// when there was nothing to choose; the choice already showed what a video leaves out (VIDEO-10).
async function readVideos(choices, addition) {
  const results = [];
  const reading = { name: "", current: 0, total: choices.length, isCancelled: false };
  model.videoRead = reading;
  try {
    for (const { video, tracks } of choices) {
      if (reading.isCancelled) {
        break;
      }
      reading.current += 1;
      reading.name = fileName(video);
      await refresh();
      const result = await api.add([video], false, tracks ?? undefined, addition.last);
      noteAdded(addition, result);
      results.push({ ...result, video, leftOutTracks: tracks ? [] : result.leftOutTracks });
    }
  } finally {
    model.videoRead = null;
  }
  return results;
}

// VIDEO-10: before any track is read, the chosen videos are asked which tracks they hold. When
// one holds more than one, the person ticks the tracks to take out. Resolves to the videos to
// read, each with the IDs of its ticked tracks, or with null to take every track, as when there
// was nothing to choose; a video with nothing ticked is not read.
async function chooseTracks(videos) {
  if (videos.length === 0) {
    return [];
  }
  const listed = await listTracks(videos);
  if (!listed) {
    return [];
  }
  if (!listed.some((video) => video.tracks.length > 1)) {
    return videos.map((video) => ({ video, tracks: null }));
  }
  const chosen = await askForTracks(listed);
  if (!chosen) {
    return [];
  }
  return listed
    .map((video, index) => ({ video: video.path, tracks: chosenIds(video, index, chosen) }))
    .filter(({ tracks }) => tracks === null || tracks.length > 0);
}

// A video that offers no track is still read, so the list says why it gave none.
function chosenIds(video, index, chosen) {
  if (video.tracks.length === 0) {
    return null;
  }
  return video.tracks.filter((track) => chosen.has(trackKey(index, track.id))).map(({ id }) => id);
}

// VIDEO-10: listing is quick but reads each video's start and index, so the bar says so and
// Cancel stops it.
async function listTracks(videos) {
  const listing = {
    name: fileName(videos[0]),
    current: 1,
    total: videos.length,
    isCancelled: false,
    isListing: true,
  };
  model.videoRead = listing;
  try {
    await refresh();
    const { videos: listed } = await api.videoTracks(videos);
    return listing.isCancelled ? null : listed;
  } finally {
    model.videoRead = null;
  }
}

// VIDEO-10: the tracks in the saved subtitle language, and in the languages chosen last time,
// start ticked.
function askForTracks(listed) {
  const languages = new Set(
    [primaryLanguage(model.app.defaults.language), ...model.lastTrackLanguages].filter(Boolean),
  );
  const chosen = new Set();
  for (const [language, keys] of tracksByLanguage(listed)) {
    if (languages.has(language)) {
      keys.forEach((key) => chosen.add(key));
    }
  }
  const videos = listed.map((video) => ({ ...video, notes: videoNotes(video) }));
  return new Promise((resolve) => {
    model.trackChoice = { videos, chosen, resolve };
    renderTrackChoice(model.trackChoice);
    dialogElements.tracksDialog.showModal();
  });
}

// VIDEO-10: why a video offers no track, and what it leaves out.
function videoNotes(video) {
  if (video.problem) {
    return [problemText(video.problem)];
  }
  const notes = leftOutMessages(video.leftOutTracks);
  if (video.tracks.length === 0 && notes.length === 0) {
    return [REASON_MESSAGES[REASONS.noSubripTracks]];
  }
  return notes;
}

function finishTrackChoice(isConfirmed) {
  const choice = model.trackChoice;
  if (!choice) {
    return;
  }
  model.trackChoice = null;
  dialogElements.tracksDialog.close();
  if (isConfirmed) {
    model.lastTrackLanguages = chosenLanguages(choice);
  }
  choice.resolve(isConfirmed ? choice.chosen : null);
}

function chosenLanguages({ videos, chosen }) {
  const languages = new Set();
  for (const [language, keys] of tracksByLanguage(videos)) {
    if (language && keys.some((key) => chosen.has(key))) {
      languages.add(language);
    }
  }
  return languages;
}

// VIDEO-10: a language's button ticks all its tracks, or clears them when all are ticked.
function chooseByButton(button) {
  const choice = model.trackChoice;
  const groups = tracksByLanguage(choice.videos);
  if (button.dataset.select === TRACK_SELECTIONS.all) {
    choice.chosen = new Set([...groups.values()].flat());
    return;
  }
  if (button.dataset.select === TRACK_SELECTIONS.none) {
    choice.chosen = new Set();
    return;
  }
  const keys = groups.get(button.dataset.language) ?? [];
  const isAllChosen = keys.every((key) => choice.chosen.has(key));
  for (const key of keys) {
    if (isAllChosen) {
      choice.chosen.delete(key);
      continue;
    }
    choice.chosen.add(key);
  }
}

function bindTrackChoice() {
  const { tracksDialog, tracksList, tracksLanguageChips, tracksCancel, tracksConfirm } =
    dialogElements;
  tracksList.addEventListener("change", (event) => {
    const key = event.target.dataset.key;
    if (!key || !model.trackChoice) {
      return;
    }
    if (event.target.checked) {
      model.trackChoice.chosen.add(key);
    } else {
      model.trackChoice.chosen.delete(key);
    }
    renderChosenTracks(model.trackChoice);
  });
  tracksLanguageChips.addEventListener("click", (event) => {
    const button = event.target.closest("button");
    if (!button || !model.trackChoice) {
      return;
    }
    chooseByButton(button);
    renderChosenTracks(model.trackChoice);
  });
  tracksCancel.addEventListener("click", () => finishTrackChoice(false));
  tracksConfirm.addEventListener("click", () => finishTrackChoice(true));
  // Escape, or the dialog closing any other way, cancels the choice.
  tracksDialog.addEventListener("close", () => finishTrackChoice(false));
}

// ACCESS-08 and VIDEO-10: videos opened with SubUTF8 go through the same choice of tracks; only
// one page takes them, while it is free to ask.
async function takeOpenedVideos() {
  if (isBusy() || model.trackChoice || model.isTakingVideos) {
    return;
  }
  model.isTakingVideos = true;
  try {
    const { paths } = await api.takeVideos();
    if (paths.length > 0) {
      await addPaths(paths, false);
    }
  } catch (error) {
    handleFailure(error);
  } finally {
    model.isTakingVideos = false;
  }
}

// UI-21: the rows one addition brings, first and last. Each request of the addition goes
// below the one before, so the addition keeps its order at the top of the list.
function newAddition() {
  return { first: undefined, last: undefined };
}

function noteAdded(addition, result) {
  const ids = result.ids ?? [];
  if (ids.length === 0) {
    return;
  }
  addition.first ??= ids[0];
  addition.last = ids.at(-1);
}

// UI-21: once an addition is listed, its first row is selected and in view, at the top.
function showAdded(addition) {
  if (addition.first === undefined || !fileIds().includes(addition.first)) {
    return;
  }
  model.selection.selectOnly(addition.first);
  render();
  showFileRow(addition.first);
  refreshPreview();
}

async function addPaths(paths, includeSubfolders) {
  const videos = paths.filter(isVideoPath);
  const otherPaths = paths.filter((path) => !isVideoPath(path));
  const addition = newAddition();
  await perform(async () => {
    const results = [];
    if (otherPaths.length > 0) {
      const result = await api.add(otherPaths, includeSubfolders);
      noteAdded(addition, result);
      results.push(result);
    }
    const videoResults = await readVideos(await chooseTracks(videos), addition);
    results.push(...videoResults);
    if (results.length === 0) {
      return;
    }
    reportAdded(mergedResults(results), extractedMessages(videoResults));
  });
  showAdded(addition);
}

// Dropped into a browser, files arrive as contents only (SAFE-15): folders are walked in the
// page, hidden entries are skipped (SAFE-14), and only .srt files are sent (NAME-01). Videos
// would have to be uploaded whole, so they are refused (VIDEO-01).
function droppedEntries(transfer) {
  return [...transfer.items].map((item) => item.webkitGetAsEntry?.()).filter(Boolean);
}

function readEntries(reader) {
  return new Promise((resolve, reject) => reader.readEntries(resolve, reject));
}

async function collectFiles(entry, files) {
  if (entry.name.startsWith(HIDDEN_NAME_PREFIX)) {
    return;
  }
  if (entry.isFile) {
    files.push(await new Promise((resolve, reject) => entry.file(resolve, reject)));
    return;
  }
  if (!entry.isDirectory) {
    return;
  }
  const reader = entry.createReader();
  for (let batch = await readEntries(reader); batch.length > 0; batch = await readEntries(reader)) {
    for (const child of batch) {
      await collectFiles(child, files);
    }
  }
}

async function uploadFiles(files) {
  const srtFiles = files.filter((file) => file.name.toLowerCase().endsWith(SRT_EXTENSION));
  const videoCount = files.filter((file) => isVideoName(file.name)).length;
  const messages = [];
  if (videoCount > 0) {
    messages.push(TEXT.videosNotDropped);
  }
  const skippedCount = files.length - srtFiles.length - videoCount;
  if (skippedCount > 0) {
    messages.push(fill(TEXT.notSrtDropped, { count: skippedCount }));
  }
  const addition = newAddition();
  for (const [index, file] of srtFiles.entries()) {
    showListMessage(fill(TEXT.uploading, { current: index + 1, total: srtFiles.length }));
    try {
      noteAdded(addition, await api.upload(file, addition.last));
    } catch (error) {
      if (handleFailure(error)) {
        return;
      }
      messages.push(`${file.name}: ${errorMessage(error)}`);
      const isFull = [REASONS.tooMuchDropped, REASONS.listFull].includes(error.problem?.reason);
      if (isFull) {
        break;
      }
    }
  }
  showListMessage(messages.join(" "));
  await refresh();
  showAdded(addition);
}

// Everything the drop carries must be read before the first pause, while the browser still
// allows access to it.
async function handleDrop(event) {
  event.preventDefault();
  setDragging(false);
  if (isBusy() || model.isStopped) {
    return;
  }
  const entries = droppedEntries(event.dataTransfer);
  const plainFiles = [...event.dataTransfer.files];
  if (entries.length === 0 && plainFiles.length === 0) {
    showListMessage(TEXT.dropUnreadable);
    return;
  }
  if (entries.length === 0) {
    await uploadFiles(plainFiles);
    return;
  }
  const files = [];
  for (const entry of entries) {
    await collectFiles(entry, files);
  }
  await uploadFiles(files);
}

// A choice made in the preview applies to each target file in turn; refusals are reported
// together, with the first one's reason.
async function applyToFiles(targets, call, refusedTemplate) {
  const refusals = [];
  for (const file of targets) {
    try {
      await call(file);
    } catch (error) {
      if (handleFailure(error)) {
        return;
      }
      refusals.push({ file, error });
    }
  }
  model.choiceMessage = refusalMessage(targets, refusals, refusedTemplate);
  model.previewKey = null;
  await refresh();
}

// ENC-21: files that can keep their UTF-8 lines do so when the box is ticked.
async function chooseEncoding(encoding, targets = encodingTargets()) {
  const keep = document.getElementById("keep-utf8-lines")?.checked ?? false;
  const choose = (file) => api.chooseEncoding(file.id, encoding, keep && file.canKeepUtf8Lines);
  await applyToFiles(targets, choose, TEXT.encodingRefused);
}

// UI-16: an empty language makes the files follow Settings again.
async function chooseLanguage(text) {
  const language = text.trim() || null;
  const choose = (file) => api.setLanguage(file.id, language);
  await applyToFiles(languageTargets(), choose, TEXT.languageRefused);
}

// ENC-22: Repair, or Keep as it is.
async function chooseRepair(repair) {
  const choose = (file) => api.repair(file.id, repair);
  await applyToFiles(repairTargets(), choose, TEXT.repairRefused);
}

function refusalMessage(targets, refusals, template) {
  const [first] = refusals;
  if (!first) {
    return "";
  }
  if (targets.length === 1) {
    return errorMessage(first.error);
  }
  return fill(template, {
    count: refusals.length,
    name: first.file.name,
    reason: errorMessage(first.error),
  });
}

// Search opens a file by selecting it in the list.
function selectFile(id) {
  if (!fileIds().includes(id)) {
    return;
  }
  model.selection.selectOnly(id);
  showSelection();
}

// The main list: the preview follows the focused file, and Delete removes the selected ones.
function showSelection() {
  renderFiles(model.app.files, model.selection, isBusy());
  focusFileRow(model.selection.focus);
  model.choiceMessage = "";
  refreshPreview().catch(handleFailure);
}

async function removeFiles(ids) {
  if (ids.length === 0 || isBusy()) {
    return;
  }
  const firstIndex = fileIds().indexOf(ids[0]);
  await perform(async () => {
    for (const id of ids) {
      await api.remove(id);
    }
  });
  const remaining = fileIds();
  const next = remaining[Math.min(firstIndex, remaining.length - 1)];
  if (next !== undefined) {
    model.selection.selectOnly(next);
    showSelection();
  }
}

function bindFileTable() {
  elements.fileRows.addEventListener("click", (event) => {
    const removeId = event.target.closest("[data-remove]")?.dataset.remove;
    if (removeId) {
      removeFiles([Number(removeId)]);
      return;
    }
    const row = event.target.closest(".file-row");
    if (row) {
      model.selection.click(Number(row.dataset.id), fileIds(), event);
      showSelection();
    }
  });
  elements.fileRows.addEventListener("keydown", (event) => {
    if (event.key === KEYS.delete) {
      event.preventDefault();
      removeFiles(model.selection.inOrder(fileIds()));
      return;
    }
    if (model.selection.press(fileIds(), event)) {
      event.preventDefault();
      showSelection();
    }
  });
}

function bindPreview() {
  elements.previewBody.addEventListener("change", (event) => {
    const isEncodingChoice = ["encoding-select", "keep-utf8-lines"].includes(event.target.id);
    if (isEncodingChoice) {
      chooseEncoding(document.getElementById("encoding-select").value);
      return;
    }
    if (event.target.id === "file-language-input") {
      chooseLanguage(event.target.value);
    }
  });
  elements.previewBody.addEventListener("click", (event) => {
    if (event.target.id === "encoding-confirm") {
      chooseEncoding(document.getElementById("encoding-select").value);
      return;
    }
    if (event.target.id === "use-for-all-agreeing") {
      const file = focusedFile();
      chooseEncoding(file.problem.encoding, agreeingFiles(file));
      return;
    }
    if (event.target.id === "repair-yes" || event.target.id === "repair-no") {
      chooseRepair(event.target.id === "repair-yes");
      return;
    }
    if (event.target.id === "download-file") {
      const file = focusedFile();
      perform(() => downloadFile(file));
      return;
    }
    const suggestion = event.target.closest("[data-candidate]")?.dataset.candidate;
    if (suggestion) {
      chooseEncoding(suggestion);
    }
  });
}

// The Browse view selects like a file manager (UI-10).
function browseShortcuts() {
  const { app } = model;
  if (app.mode === MODES.container) {
    return app.roots.map((root) => ({ label: root, path: root }));
  }
  return [{ label: TEXT.homeShortcut, path: app.browseStart }];
}

// The entries shown, in order: folders, then files, matching the filter.
// The rows' keys, in the order they are shown: folders, files, then files whose names are not
// UTF-8 (NAME-11).
function browsePaths() {
  const { listing, mode, filter } = model.browse;
  if (!listing) {
    return [];
  }
  const { folders, files, rawFiles } = shownEntries(listing, mode, filter);
  const paths = [...folders, ...files].map((name) => joinPath(listing.path, name));
  const rawKeys = rawFiles.map(({ hex }) => BROWSE_RAW_KEY_PREFIX + hex);
  return [...paths, ...rawKeys];
}

// UI-20: Browse for videos opens folders but never picks them, as adding a folder never reads
// its videos (VIDEO-01).
function dropPickedFolders() {
  const { mode, selection, folders } = model.browse;
  if (mode !== BROWSE_MODES.videos) {
    return;
  }
  selection.selected = new Set([...selection.selected].filter((key) => !folders.has(key)));
}

// NAME-11: a file whose name is not UTF-8 is added by its path's bytes.
function requestedPath(key) {
  if (!key.startsWith(BROWSE_RAW_KEY_PREFIX)) {
    return key;
  }
  return { hex: key.slice(BROWSE_RAW_KEY_PREFIX.length) };
}

function renderBrowseDialog() {
  const { listing, mode, selection, message, filter } = model.browse;
  renderBrowse(listing, mode, selection, browseShortcuts(), message, filter, model.app.roots);
}

function showBrowseSelection() {
  const { mode, selection } = model.browse;
  renderBrowseSelection(mode, selection);
  focusBrowseEntry(selection.focus);
}

// Only the latest navigation counts, so a slow answer never replaces a newer folder.
async function browseTo(path) {
  const { browse } = model;
  browse.navigation += 1;
  const navigation = browse.navigation;
  let listing;
  try {
    listing = await api.browse(path);
  } catch (error) {
    if (handleFailure(error)) {
      elements.browseDialog.close();
      return;
    }
    if (navigation === browse.navigation) {
      browse.message = errorMessage(error);
      renderBrowseDialog();
    }
    return;
  }
  if (navigation !== browse.navigation) {
    return;
  }
  showListing(listing);
}

function showListing(listing) {
  const { browse } = model;
  browse.listing = listing;
  browse.folders = new Set(
    browse.listing.folders.map((name) => joinPath(browse.listing.path, name)),
  );
  browse.filter = "";
  // UI-10: files picked in several folders are added together; one output folder is one pick.
  if (browse.mode === BROWSE_MODES.folder) {
    browse.selection.clear();
  }
  browse.selection.placeFocus(browsePaths()[0] ?? null);
  browse.message = "";
  renderBrowseDialog();
  // A listing that arrives while a folder is being typed leaves the typing alone.
  if (browse.isTypingPath) {
    return;
  }
  focusBrowseEntry(browse.selection.focus);
  showBrowsePath(listing.path);
}

async function openBrowse(mode, startPath, onFolderChosen = null) {
  model.browse = newBrowse(mode, onFolderChosen);
  renderBrowseDialog();
  elements.browseDialog.showModal();
  await browseTo(startPath);
}

function goUp() {
  const parent = model.browse.listing?.parent;
  if (parent) {
    browseTo(parent);
  }
}

async function confirmBrowse() {
  const { mode, listing, selection } = model.browse;
  if (!listing) {
    return;
  }
  const selected = [...selection.selected];
  if (mode === BROWSE_MODES.folder) {
    elements.browseDialog.close();
    await model.browse.onFolderChosen(selected.length === 1 ? selected[0] : listing.path);
    return;
  }
  if (selected.length === 0) {
    return;
  }
  elements.browseDialog.close();
  await addPaths(selected.map(requestedPath), elements.subfoldersCheckbox.checked);
}

async function addCurrentFolder() {
  const { listing } = model.browse;
  if (!listing) {
    return;
  }
  elements.browseDialog.close();
  await addPaths([listing.path], elements.subfoldersCheckbox.checked);
}

// Double-click or Enter opens a folder; on a file it adds the selection, as in GTK's picker.
function activate(path) {
  const { folders, selection, mode } = model.browse;
  if (folders.has(path)) {
    // The folder was clicked to open it, not to add it.
    selection.selected.delete(path);
    browseTo(path);
    return;
  }
  if (mode !== BROWSE_MODES.folder) {
    confirmBrowse();
  }
}

// In folder mode only one folder can be picked, so modifier keys are ignored.
function selectionEvent(event) {
  if (model.browse.mode !== BROWSE_MODES.folder) {
    return event;
  }
  return { key: event.key, ctrlKey: false, metaKey: false, shiftKey: false };
}

function bindBrowseList() {
  const list = elements.browseEntries;
  list.addEventListener("click", (event) => {
    const path = event.target.closest("[data-key]")?.dataset.key;
    if (path) {
      model.browse.selection.click(path, browsePaths(), selectionEvent(event));
      dropPickedFolders();
      showBrowseSelection();
    }
  });
  list.addEventListener("dblclick", (event) => {
    const path = event.target.closest("[data-key]")?.dataset.key;
    if (path) {
      activate(path);
    }
  });
  list.addEventListener("keydown", (event) => {
    const { selection } = model.browse;
    if (event.key === KEYS.enter && selection.focus !== null) {
      event.preventDefault();
      activate(selection.focus);
      return;
    }
    if (event.key === KEYS.backspace) {
      event.preventDefault();
      goUp();
      return;
    }
    if (selection.press(browsePaths(), selectionEvent(event))) {
      event.preventDefault();
      dropPickedFolders();
      showBrowseSelection();
    }
  });
}

// The desktop window hands over what its file picker chose and what was dropped onto it, by
// their places on disk, so they are added like browsed files. Folders bring their sub-folders.
async function handlePicked(pick, paths) {
  setDragging(false);
  const onFolderChosen = model.pendingFolderPick;
  if (pick === NATIVE_PICKS.outputFolder) {
    model.pendingFolderPick = null;
  }
  if (paths.length === 0) {
    return;
  }
  // NAME-11: files come as strings, or by their bytes when their names are not UTF-8; an
  // output folder must have a UTF-8 name.
  const [folder] = paths;
  if (pick === NATIVE_PICKS.outputFolder && typeof folder === "string") {
    await onFolderChosen?.(folder);
    return;
  }
  if (pick === NATIVE_PICKS.outputFolder) {
    return;
  }
  await addPaths(paths, pick !== NATIVE_PICKS.files);
}

function bindNativePicker() {
  window[PICKED_CALLBACK] = handlePicked;
  elements.addFilesButton.addEventListener("click", () =>
    window.ipc.postMessage(NATIVE_PICKS.files),
  );
  elements.addFolderButton.addEventListener("click", () =>
    window.ipc.postMessage(NATIVE_PICKS.folders),
  );
}

// One folder, from the system's picker in the desktop window or the Browse view elsewhere.
function chooseFolder(startPath, onFolderChosen) {
  if (hasNativePicker()) {
    model.pendingFolderPick = onFolderChosen;
    window.ipc.postMessage(NATIVE_PICKS.outputFolder);
    return;
  }
  openBrowse(BROWSE_MODES.folder, startPath, onFolderChosen);
}

// UI-20: the window opens the system's picker on videos only; a browser opens Browse on them.
function extractFromVideo() {
  if (hasNativePicker()) {
    window.ipc.postMessage(NATIVE_PICKS.videos);
    return;
  }
  openBrowse(BROWSE_MODES.videos, model.app?.browseStart);
}

function bindBrowseDialog() {
  elements.browseButton.addEventListener("click", () =>
    openBrowse(BROWSE_MODES.files, model.app?.browseStart),
  );
  elements.extractButton.addEventListener("click", extractFromVideo);
  elements.browseCrumbs.addEventListener("click", (event) => {
    const path = event.target.closest("[data-path]")?.dataset.path;
    if (path) {
      browseTo(path);
    }
  });
  elements.browseFilter.addEventListener("input", () => {
    model.browse.filter = elements.browseFilter.value;
    model.browse.selection.placeFocus(browsePaths()[0] ?? null);
    renderBrowseDialog();
  });
  elements.browseClearSelection.addEventListener("click", () => {
    const { selection } = model.browse;
    selection.clear();
    selection.placeFocus(browsePaths()[0] ?? null);
    showBrowseSelection();
  });
  elements.browseUp.addEventListener("click", goUp);
  elements.browsePath.addEventListener("input", () => {
    model.browse.isTypingPath = true;
  });
  elements.browsePath.addEventListener("keydown", (event) => {
    if (event.key === KEYS.enter) {
      event.preventDefault();
      model.browse.isTypingPath = false;
      browseTo(elements.browsePath.value.trim());
    }
  });
  elements.browseShortcuts.addEventListener("click", (event) => {
    const path = event.target.closest("[data-path]")?.dataset.path;
    if (path) {
      browseTo(path);
    }
  });
  elements.browseDialog.addEventListener("keydown", (event) => {
    const wantsLocation = (event.ctrlKey || event.metaKey) && event.key === KEYS.location;
    if (wantsLocation) {
      event.preventDefault();
      elements.browsePath.select();
      return;
    }
    if (event.altKey && event.key === KEYS.arrowUp) {
      event.preventDefault();
      goUp();
    }
  });
  bindBrowseList();
  elements.browseCancel.addEventListener("click", () => elements.browseDialog.close());
  elements.browseConfirm.addEventListener("click", confirmBrowse);
  elements.browseAddFolder.addEventListener("click", addCurrentFolder);
}

function bindDragAndDrop() {
  let depth = 0;
  document.addEventListener("dragenter", (event) => {
    event.preventDefault();
    depth += 1;
    setDragging(true);
  });
  document.addEventListener("dragleave", () => {
    depth = Math.max(depth - 1, 0);
    setDragging(depth > 0);
  });
  document.addEventListener("dragover", (event) => event.preventDefault());
  document.addEventListener("drop", (event) => {
    depth = 0;
    handleDrop(event);
  });
}

// UI-17: each file is saved under its output name.
async function downloadFile(file) {
  saveFile(await api.output(file.id), fileName(file.output));
}

// UI-17: one after another, in list order.
function downloadConverted() {
  const converted = model.app.files.filter((file) => file.status === STATUSES.converted);
  return perform(async () => {
    for (const file of converted) {
      await downloadFile(file);
    }
  });
}

// UI-18: the output folder becomes where files are written, as choosing it in Settings does
// (SET-01), and the skipped files are converted again.
function writeSkippedToOutputFolder() {
  const defaults = { ...model.app.defaults, destination: DESTINATIONS.outputFolder };
  return perform(async () => {
    await api.saveDefaults(defaults);
    await api.convert();
  });
}

function bindControls() {
  elements.clearButton.addEventListener("click", () => perform(() => api.clear()));
  elements.convertButton.addEventListener("click", () => perform(() => api.convert()));
  elements.writeSkippedButton.addEventListener("click", writeSkippedToOutputFolder);
  elements.downloadAllButton.addEventListener("click", downloadConverted);
  elements.cancelButton.addEventListener("click", () => {
    if (model.videoRead) {
      model.videoRead.isCancelled = true;
    }
    return perform(() => api.cancel());
  });
  elements.quitButton.addEventListener("click", async () => {
    await api.quit().catch(() => null);
    model.isStopped = true;
    clearTimeout(model.pollTimer);
    showNotice(TEXT.stopped);
    disableControls();
  });
}

// The Settings and Search dialogs, and the update banner, which opens Settings at Updates.
function bindDialogs() {
  const context = {
    getApp: () => model.app,
    refresh,
    handleFailure,
    errorMessage,
    chooseFolder,
    openSettings,
    selectFile,
  };
  setUpDialogs();
  setUpSettingsDialog(context);
  setUpSearch(context);
  elements.searchButton.addEventListener("click", openSearch);
  elements.settingsButton.addEventListener("click", () => openSettings());
  dialogElements.updateBannerOpen.addEventListener("click", () =>
    openSettings(dialogElements.updateCard.id),
  );
  dialogElements.updateBannerDismiss.addEventListener("click", () => {
    model.isBannerDismissed = true;
    renderUpdateBanner(model.app.update, true);
  });
  document.addEventListener("keydown", (event) => {
    const wantsSearch = (event.ctrlKey || event.metaKey) && event.key.toLowerCase() === SEARCH_KEY;
    if (wantsSearch && !model.isStopped) {
      event.preventDefault();
      openSearch();
    }
  });
}

async function start() {
  connect();
  if (hasNativePicker()) {
    bindNativePicker();
  }
  bindFileTable();
  bindPreview();
  bindBrowseDialog();
  bindTrackChoice();
  bindDragAndDrop();
  // ACCESS-08: a window raised by a second launch looks for the videos it was handed at once.
  window.addEventListener("focus", () => refresh());
  bindControls();
  bindDialogs();
  try {
    const [encodings, languages] = await Promise.all([api.encodings(), api.languages()]);
    model.encodings = encodings;
    setUpLanguageList(languages.hinted);
  } catch (error) {
    if (handleFailure(error)) {
      return;
    }
  }
  await refresh();
}

start();
