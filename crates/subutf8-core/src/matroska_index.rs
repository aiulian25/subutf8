use std::collections::{BTreeMap, BTreeSet};

use crate::constants::{
    BLOCK_GROUP_ID, BLOCK_ID, BLOCK_START_READ_BYTES, CHECKSUM_ID, CLUSTER_ID,
    CLUSTER_START_READ_BYTES, CLUSTER_TIMESTAMP_ID, CUE_CLUSTER_POSITION_ID, CUE_POINT_ID,
    CUE_RELATIVE_POSITION_ID, CUE_TRACK_ID, CUE_TRACK_POSITIONS_ID, CUES_ID, EBML_HEADER_ID,
    ELEMENT_HEADER_BYTES, FILE_START_READ_BYTES, FRAME_COUNT_TAG, INDEX_ROUTE_ELEMENTS, INFO_ID,
    LONGEST_MERGED_READ_BYTES, LONGEST_SIZE_MARKER, MAXIMUM_ID_BYTES, MAXIMUM_INDEX_ELEMENT_BYTES,
    MAXIMUM_INDEXED_BLOCKS, MAXIMUM_NUMBER_BYTES, MERGED_READ_GAP_BYTES, SEEK_HEAD_ID, SEEK_ID,
    SEEK_POSITION_ID, SEEK_TARGET_ID, SEGMENT_ID, SIMPLE_BLOCK_ID, SIMPLE_TAG_ID,
    SIZE_VALUE_BITS_PER_BYTE, STRING_PADDING, TAG_ID, TAG_NAME_ID, TAG_STRING_ID,
    TAG_TRACK_UNIQUE_ID_ID, TAGS_ID, TARGETS_ID, TRACK_ENTRY_ID, TRACK_NUMBER_ID,
    TRACK_UNIQUE_ID_ID, TRACKS_ID,
};

/// VIDEO-09: a subtitle track to take out, by its number in the video, and how many bytes its
/// blocks may hold together (LIMIT-01 for text, LIMIT-06 for pictures).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexedTrack {
    pub number: u64,
    pub maximum_bytes: u64,
}

/// VIDEO-09: a small Matroska file holding the video's EBML header, Info and Tracks, and every
/// block of `tracks` in its cluster, all unchanged, so `mkvextract` takes the same tracks out of
/// it as out of the video. `read` gives up to `length` bytes at `offset`, fewer at the end of the
/// file, and None when reading fails or is stopped; `report` hears how many of the clusters with
/// wanted blocks have been read, of how many. None also when the video's index does not place
/// every block of the tracks, as their statistics count them: the video is then read whole.
pub fn subtitles_only(
    read: impl Fn(u64, usize) -> Option<Vec<u8>>,
    tracks: &[IndexedTrack],
    report: impl Fn(u64, u64),
) -> Option<Vec<u8>> {
    let layout = read_layout(&read)?;
    let blocks = indexed_blocks(&layout, tracks)?;
    let clusters = copy_clusters(&read, &report, layout.segment_start, &blocks, tracks)?;
    small_file(&layout, &clusters)
}

/// An element in the bytes it was read from.
#[derive(Debug, Clone, Copy)]
struct Element {
    id: u32,
    start: usize,
    data_start: usize,
    data_end: usize,
}

/// An EBML size or a block's track number, and where it ends; a size with every value bit set is
/// unknown.
struct CodedNumber {
    value: u64,
    is_unknown: bool,
    end: usize,
}

/// What the small file copies from the video, and what the index is read from.
struct Layout {
    ebml_header: Vec<u8>,
    /// Where the segment's data starts in the file; the index's positions count from here.
    segment_start: u64,
    info: Vec<u8>,
    tracks: Vec<u8>,
    tags: Vec<u8>,
    cues: Vec<u8>,
}

/// A block the index places: its cluster's position in the segment, its own position in the
/// cluster's data, and its track's number. In order, blocks follow the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct IndexedBlock {
    cluster: u64,
    relative: u64,
    number: u64,
}

/// Where a cluster's data starts in the file, and its Timestamp element.
struct ClusterStart {
    data_start: u64,
    timestamp: Vec<u8>,
}

/// A cluster of the small file: the video's Timestamp element and the wanted blocks, unchanged.
struct ClusterCopy {
    timestamp: Vec<u8>,
    blocks: Vec<u8>,
}

/// Blocks read at once: where the read starts and ends in the file, and each block's position
/// and track number.
struct Span {
    start: u64,
    end: u64,
    blocks: Vec<(u64, u64)>,
}

/// The length of an EBML ID or coded number, from its first byte: one more than its leading zero
/// bits.
fn coded_length(first_byte: u8, maximum: usize) -> Option<usize> {
    let length = usize::try_from(first_byte.leading_zeros()).ok()? + 1;
    (length <= maximum).then_some(length)
}

fn element_id(bytes: &[u8], offset: usize) -> Option<(u32, usize)> {
    let length = coded_length(*bytes.get(offset)?, MAXIMUM_ID_BYTES)?;
    let end = offset.checked_add(length)?;
    let id = bytes
        .get(offset..end)?
        .iter()
        .fold(0, |id, byte| id << u8::BITS | u32::from(*byte));
    Some((id, end))
}

fn coded_number(bytes: &[u8], offset: usize) -> Option<CodedNumber> {
    let first_byte = *bytes.get(offset)?;
    let length = coded_length(first_byte, MAXIMUM_NUMBER_BYTES)?;
    let length_bits = u32::try_from(length).ok()?;
    let end = offset.checked_add(length)?;
    let first_value = first_byte & u8::MAX.checked_shr(length_bits).unwrap_or_default();
    let value = bytes
        .get(offset + 1..end)?
        .iter()
        .fold(u64::from(first_value), |value, byte| {
            value << u8::BITS | u64::from(*byte)
        });
    let every_bit_set = (1 << (SIZE_VALUE_BITS_PER_BYTE * length_bits)) - 1;
    Some(CodedNumber {
        value,
        is_unknown: value == every_bit_set,
        end,
    })
}

/// The element at `offset`, which must have a known size and end within `bytes`.
fn element_at(bytes: &[u8], offset: usize) -> Option<Element> {
    let (id, size_start) = element_id(bytes, offset)?;
    let size = coded_number(bytes, size_start)?;
    let data_end = size.end.checked_add(usize::try_from(size.value).ok()?)?;
    let is_whole = !size.is_unknown && data_end <= bytes.len();
    is_whole.then_some(Element {
        id,
        start: offset,
        data_start: size.end,
        data_end,
    })
}

fn children(bytes: &[u8], parent: Element) -> Option<Vec<Element>> {
    let mut found = Vec::new();
    let mut offset = parent.data_start;
    while offset < parent.data_end {
        let child = element_at(bytes, offset).filter(|child| child.data_end <= parent.data_end)?;
        offset = child.data_end;
        found.push(child);
    }
    Some(found)
}

fn children_with_id(bytes: &[u8], parent: Element, id: u32) -> Option<Vec<Element>> {
    let found = children(bytes, parent)?;
    Some(found.into_iter().filter(|child| child.id == id).collect())
}

fn unsigned(bytes: &[u8], element: Element) -> Option<u64> {
    let data = bytes.get(element.data_start..element.data_end)?;
    let fits = data.len() <= MAXIMUM_NUMBER_BYTES;
    fits.then(|| {
        data.iter()
            .fold(0, |value, byte| value << u8::BITS | u64::from(*byte))
    })
}

/// The first of `fields` with this ID, as an unsigned number.
fn field_number(bytes: &[u8], fields: &[Element], id: u32) -> Option<u64> {
    let field = fields.iter().find(|field| field.id == id)?;
    unsigned(bytes, *field)
}

/// The first of `fields` with this ID, as text without its padding.
fn field_text<'bytes>(bytes: &'bytes [u8], fields: &[Element], id: u32) -> Option<&'bytes str> {
    let field = fields.iter().find(|field| field.id == id)?;
    let text = std::str::from_utf8(bytes.get(field.data_start..field.data_end)?).ok()?;
    Some(text.trim_end_matches(STRING_PADDING))
}

/// The whole element at `position` in the file, which must have this ID, a known size and no
/// more than MAXIMUM_INDEX_ELEMENT_BYTES.
fn read_element(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    position: u64,
    id: u32,
) -> Option<Vec<u8>> {
    let header = read(position, ELEMENT_HEADER_BYTES)?;
    let (found_id, size_start) = element_id(&header, 0)?;
    let size = coded_number(&header, size_start)?;
    let length = size.end.checked_add(usize::try_from(size.value).ok()?)?;
    let is_wanted = found_id == id && !size.is_unknown && length <= MAXIMUM_INDEX_ELEMENT_BYTES;
    if !is_wanted {
        return None;
    }
    read(position, length).filter(|bytes| bytes.len() == length)
}

/// VIDEO-09: the EBML header, then the segment, whose first element must be a SeekHead placing
/// Info, Tracks, Tags and Cues.
fn read_layout(read: &impl Fn(u64, usize) -> Option<Vec<u8>>) -> Option<Layout> {
    let start = read(0, FILE_START_READ_BYTES)?;
    let header = element_at(&start, 0).filter(|header| header.id == EBML_HEADER_ID)?;
    let (segment_id, size_start) = element_id(&start, header.data_end)?;
    let segment_data = coded_number(&start, size_start)?.end;
    if segment_id != SEGMENT_ID {
        return None;
    }
    let segment_start = u64::try_from(segment_data).ok()?;
    let positions = seek_positions(read, segment_start)?;
    let element = |id: u32| {
        let position = segment_start.checked_add(*positions.get(&id)?)?;
        read_element(read, position, id)
    };
    Some(Layout {
        ebml_header: start.get(..header.data_end)?.to_vec(),
        segment_start,
        info: element(INFO_ID)?,
        tracks: element(TRACKS_ID)?,
        tags: element(TAGS_ID)?,
        cues: element(CUES_ID)?,
    })
}

/// VIDEO-09: where the segment's SeekHead places each element, relative to the segment. When it
/// lacks one of INDEX_ROUTE_ELEMENTS but places a second SeekHead, that one is read too; the
/// first place given for an element counts.
fn seek_positions(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    segment_start: u64,
) -> Option<BTreeMap<u32, u64>> {
    let mut positions = seek_entries(&read_element(read, segment_start, SEEK_HEAD_ID)?)?;
    let second = positions.remove(&SEEK_HEAD_ID);
    let is_complete = INDEX_ROUTE_ELEMENTS
        .iter()
        .all(|id| positions.contains_key(id));
    let Some(second) = second.filter(|_| !is_complete) else {
        return Some(positions);
    };
    let second_head = read_element(read, segment_start.checked_add(second)?, SEEK_HEAD_ID)?;
    for (id, position) in seek_entries(&second_head)? {
        positions.entry(id).or_insert(position);
    }
    Some(positions)
}

fn seek_entries(seek_head: &[u8]) -> Option<BTreeMap<u32, u64>> {
    let head = element_at(seek_head, 0)?;
    let mut entries = BTreeMap::new();
    for seek in children_with_id(seek_head, head, SEEK_ID)? {
        let fields = children(seek_head, seek)?;
        let id = u32::try_from(field_number(seek_head, &fields, SEEK_TARGET_ID)?).ok()?;
        let position = field_number(seek_head, &fields, SEEK_POSITION_ID)?;
        entries.entry(id).or_insert(position);
    }
    Some(entries)
}

/// VIDEO-09: each track's UID by its number, from Tracks.
fn track_unique_ids(tracks: &[u8]) -> Option<BTreeMap<u64, u64>> {
    let element = element_at(tracks, 0)?;
    let mut unique_ids = BTreeMap::new();
    for entry in children_with_id(tracks, element, TRACK_ENTRY_ID)? {
        let fields = children(tracks, entry)?;
        let number = field_number(tracks, &fields, TRACK_NUMBER_ID)?;
        unique_ids.insert(number, field_number(tracks, &fields, TRACK_UNIQUE_ID_ID)?);
    }
    Some(unique_ids)
}

/// VIDEO-09: each track's number of blocks by its UID, from the statistics tags. A tag that does
/// not read, or is about more than one track, is passed over.
fn frame_counts(tags: &[u8]) -> BTreeMap<u64, u64> {
    let tag_elements =
        element_at(tags, 0).and_then(|element| children_with_id(tags, element, TAG_ID));
    let mut counts = BTreeMap::new();
    let found = tag_elements
        .unwrap_or_default()
        .into_iter()
        .filter_map(|tag| frame_count(tags, tag));
    for (unique_id, count) in found {
        counts.entry(unique_id).or_insert(count);
    }
    counts
}

/// The one track a tag is about, by its UID, and the tag's NUMBER_OF_FRAMES.
fn frame_count(tags: &[u8], tag: Element) -> Option<(u64, u64)> {
    let fields = children(tags, tag)?;
    let targets = fields.iter().find(|field| field.id == TARGETS_ID)?;
    let tracks = children_with_id(tags, *targets, TAG_TRACK_UNIQUE_ID_ID)?;
    let [track] = tracks.as_slice() else {
        return None;
    };
    let count = fields
        .iter()
        .filter(|field| field.id == SIMPLE_TAG_ID)
        .find_map(|simple_tag| frame_count_value(tags, *simple_tag))?;
    Some((unsigned(tags, *track)?, count))
}

fn frame_count_value(tags: &[u8], simple_tag: Element) -> Option<u64> {
    let fields = children(tags, simple_tag)?;
    if field_text(tags, &fields, TAG_NAME_ID)? != FRAME_COUNT_TAG {
        return None;
    }
    field_text(tags, &fields, TAG_STRING_ID)?.parse().ok()
}

/// VIDEO-09: the index's entries for these tracks.
fn cue_blocks(cues: &[u8], numbers: &BTreeSet<u64>) -> Option<Vec<IndexedBlock>> {
    let element = element_at(cues, 0)?;
    let mut entries = Vec::new();
    for point in children_with_id(cues, element, CUE_POINT_ID)? {
        entries.extend(children_with_id(cues, point, CUE_TRACK_POSITIONS_ID)?);
    }
    let mut blocks = Vec::new();
    for entry in entries {
        let fields = children(cues, entry)?;
        let number = field_number(cues, &fields, CUE_TRACK_ID)?;
        if !numbers.contains(&number) {
            continue;
        }
        blocks.push(IndexedBlock {
            cluster: field_number(cues, &fields, CUE_CLUSTER_POSITION_ID)?,
            relative: field_number(cues, &fields, CUE_RELATIVE_POSITION_ID)?,
            number,
        });
    }
    Some(blocks)
}

/// VIDEO-09: every block of the wanted tracks, in file order, when the index places each of them
/// once and places as many as the track's statistics count.
fn indexed_blocks(layout: &Layout, tracks: &[IndexedTrack]) -> Option<Vec<IndexedBlock>> {
    let numbers: BTreeSet<u64> = tracks.iter().map(|track| track.number).collect();
    let unique_ids = track_unique_ids(&layout.tracks)?;
    let counts = frame_counts(&layout.tags);
    let listed = cue_blocks(&layout.cues, &numbers)?;
    let blocks: BTreeSet<IndexedBlock> = listed.iter().copied().collect();
    if blocks.len() != listed.len() || blocks.len() > MAXIMUM_INDEXED_BLOCKS {
        return None;
    }
    let mut indexed: BTreeMap<u64, u64> = BTreeMap::new();
    for block in &blocks {
        *indexed.entry(block.number).or_default() += 1;
    }
    let frames_of = |number: &u64| {
        let unique_id = unique_ids.get(number)?;
        counts.get(unique_id).copied()
    };
    let is_complete = numbers
        .iter()
        .all(|number| frames_of(number) == Some(indexed.get(number).copied().unwrap_or_default()));
    is_complete.then(|| blocks.into_iter().collect())
}

/// VIDEO-09: each cluster with wanted blocks, in file order, reported as it is read; each track's
/// blocks must stay within its limit.
fn copy_clusters(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    report: &impl Fn(u64, u64),
    segment_start: u64,
    blocks: &[IndexedBlock],
    tracks: &[IndexedTrack],
) -> Option<Vec<ClusterCopy>> {
    let mut bytes_left: BTreeMap<u64, u64> = tracks
        .iter()
        .map(|track| (track.number, track.maximum_bytes))
        .collect();
    let in_same_cluster =
        |first: &IndexedBlock, second: &IndexedBlock| first.cluster == second.cluster;
    let total = u64::try_from(blocks.chunk_by(in_same_cluster).count()).ok()?;
    let mut clusters = Vec::new();
    for cluster_blocks in blocks.chunk_by(in_same_cluster) {
        let position = segment_start.checked_add(cluster_blocks.first()?.cluster)?;
        let start = cluster_start(read, position)?;
        let found = read_blocks(read, start.data_start, cluster_blocks, &bytes_left)?;
        clusters.push(ClusterCopy {
            timestamp: start.timestamp,
            blocks: within_limits(&mut bytes_left, found)?,
        });
        report(u64::try_from(clusters.len()).ok()?, total);
    }
    Some(clusters)
}

/// The blocks' bytes in order, each taken off its track's bytes left.
fn within_limits(
    bytes_left: &mut BTreeMap<u64, u64>,
    blocks: Vec<(u64, Vec<u8>)>,
) -> Option<Vec<u8>> {
    let mut copied = Vec::new();
    for (number, block) in blocks {
        let left = bytes_left.get_mut(&number)?;
        *left = left.checked_sub(u64::try_from(block.len()).ok()?)?;
        copied.extend(block);
    }
    Some(copied)
}

/// VIDEO-09: a cluster's start: its Timestamp comes first, after a checksum if there is one. Its
/// size may be unknown, as only its start is needed.
fn cluster_start(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    position: u64,
) -> Option<ClusterStart> {
    let start = read(position, CLUSTER_START_READ_BYTES)?;
    let (id, size_start) = element_id(&start, 0)?;
    let data_start = coded_number(&start, size_start)?.end;
    if id != CLUSTER_ID {
        return None;
    }
    let first = element_at(&start, data_start)?;
    let timestamp = if first.id == CHECKSUM_ID {
        element_at(&start, first.data_end)?
    } else {
        first
    };
    if timestamp.id != CLUSTER_TIMESTAMP_ID {
        return None;
    }
    Some(ClusterStart {
        data_start: position.checked_add(u64::try_from(data_start).ok()?)?,
        timestamp: start.get(timestamp.start..timestamp.data_end)?.to_vec(),
    })
}

/// VIDEO-09: a cluster's wanted blocks, unchanged, with their track numbers. Blocks less than
/// MERGED_READ_GAP_BYTES apart are read together.
fn read_blocks(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    data_start: u64,
    blocks: &[IndexedBlock],
    bytes_left: &BTreeMap<u64, u64>,
) -> Option<Vec<(u64, Vec<u8>)>> {
    let mut found = Vec::with_capacity(blocks.len());
    for span in spans(data_start, blocks)? {
        found.extend(blocks_in_span(read, &span, bytes_left)?);
    }
    Some(found)
}

fn spans(data_start: u64, blocks: &[IndexedBlock]) -> Option<Vec<Span>> {
    let mut spans: Vec<Span> = Vec::new();
    for block in blocks {
        let position = data_start.checked_add(block.relative)?;
        let end = position.checked_add(BLOCK_START_READ_BYTES)?;
        let joins_last = spans.last().is_some_and(|span| {
            let is_near = position.saturating_sub(span.end) <= MERGED_READ_GAP_BYTES;
            is_near && end.saturating_sub(span.start) <= LONGEST_MERGED_READ_BYTES
        });
        if !joins_last {
            spans.push(Span {
                start: position,
                end,
                blocks: Vec::new(),
            });
        }
        let span = spans.last_mut()?;
        span.end = span.end.max(end);
        span.blocks.push((position, block.number));
    }
    Some(spans)
}

/// Each block of a span, which must be a block of its own track.
fn blocks_in_span(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    span: &Span,
    bytes_left: &BTreeMap<u64, u64>,
) -> Option<Vec<(u64, Vec<u8>)>> {
    let bytes = read(span.start, usize::try_from(span.end - span.start).ok()?)?;
    span.blocks
        .iter()
        .map(|&(position, number)| {
            let offset = usize::try_from(position - span.start).ok()?;
            let block = block_at(read, &bytes, offset, position, *bytes_left.get(&number)?)?;
            (block_track(&block)? == number).then_some((number, block))
        })
        .collect()
}

/// The whole SimpleBlock or BlockGroup at `offset` in a span's bytes, read again from `position`
/// in the file when it runs past them. None when it holds more than `limit` bytes.
fn block_at(
    read: &impl Fn(u64, usize) -> Option<Vec<u8>>,
    bytes: &[u8],
    offset: usize,
    position: u64,
    limit: u64,
) -> Option<Vec<u8>> {
    let (id, size_start) = element_id(bytes, offset)?;
    let size = coded_number(bytes, size_start)?;
    let length = (size.end - offset).checked_add(usize::try_from(size.value).ok()?)?;
    let is_block = id == BLOCK_GROUP_ID || id == SIMPLE_BLOCK_ID;
    let fits = !size.is_unknown && u64::try_from(length).ok()? <= limit;
    if !is_block || !fits {
        return None;
    }
    if let Some(block) = bytes.get(offset..offset.checked_add(length)?) {
        return Some(block.to_vec());
    }
    read(position, length).filter(|block| block.len() == length)
}

/// The track number a SimpleBlock, or a BlockGroup's Block, starts with.
fn block_track(block: &[u8]) -> Option<u64> {
    let element = element_at(block, 0)?;
    if element.id == SIMPLE_BLOCK_ID {
        return Some(coded_number(block, element.data_start)?.value);
    }
    let inner = children_with_id(block, element, BLOCK_ID)?
        .into_iter()
        .next()?;
    Some(coded_number(block, inner.data_start)?.value)
}

/// VIDEO-09: the EBML header, then a segment of Info, Tracks and the clusters.
fn small_file(layout: &Layout, clusters: &[ClusterCopy]) -> Option<Vec<u8>> {
    let mut segment = [layout.info.as_slice(), layout.tracks.as_slice()].concat();
    for cluster in clusters {
        let length = cluster.timestamp.len().checked_add(cluster.blocks.len())?;
        segment.extend(CLUSTER_ID.to_be_bytes());
        segment.extend(size_field(length)?);
        segment.extend(&cluster.timestamp);
        segment.extend(&cluster.blocks);
    }
    let mut file = layout.ebml_header.clone();
    file.extend(SEGMENT_ID.to_be_bytes());
    file.extend(size_field(segment.len())?);
    file.extend(segment);
    Some(file)
}

/// A size written in all 8 bytes, so no size has to be known before what follows it.
fn size_field(length: usize) -> Option<[u8; MAXIMUM_NUMBER_BYTES]> {
    let mut field = u64::try_from(length).ok()?.to_be_bytes();
    if field[0] != 0 {
        return None;
    }
    field[0] = LONGEST_SIZE_MARKER;
    Some(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_TRACK: u64 = 1;
    const SUBTITLE_TRACK: u64 = 2;
    const VIDEO_UNIQUE_ID: u64 = 0xF00D;
    const SUBTITLE_UNIQUE_ID: u64 = 0x5EED;
    const NO_LIMIT: u64 = u64::MAX;
    /// A track number below 127, written in one byte with its length marker.
    const ONE_BYTE_MARKER: u8 = 0x80;
    /// A block's timestamp, relative to its cluster, and its flags.
    const BLOCK_TIMING_AND_FLAGS: [u8; 3] = [0, 0, 0];
    const EBML_HEADER_DATA: &[u8] = b"matroska";
    const INFO_DATA: &[u8] = b"info";
    const SUBTITLE_TRACKS: [IndexedTrack; 1] = [IndexedTrack {
        number: SUBTITLE_TRACK,
        maximum_bytes: NO_LIMIT,
    }];

    fn element(id: u32, data: &[u8]) -> Vec<u8> {
        let id_bytes: Vec<u8> = id
            .to_be_bytes()
            .into_iter()
            .skip_while(|byte| *byte == 0)
            .collect();
        [
            id_bytes,
            size_field(data.len()).unwrap().to_vec(),
            data.to_vec(),
        ]
        .concat()
    }

    fn parent(id: u32, children: &[Vec<u8>]) -> Vec<u8> {
        element(id, &children.concat())
    }

    /// A number in all 8 bytes, so that positions do not change an element's length.
    fn number(id: u32, value: u64) -> Vec<u8> {
        element(id, &value.to_be_bytes())
    }

    fn block_data(track: u64, text: &str) -> Vec<u8> {
        let track_byte = ONE_BYTE_MARKER | u8::try_from(track).unwrap();
        [&[track_byte][..], &BLOCK_TIMING_AND_FLAGS, text.as_bytes()].concat()
    }

    fn block_group(track: u64, text: &str) -> Vec<u8> {
        parent(
            BLOCK_GROUP_ID,
            &[element(BLOCK_ID, &block_data(track, text))],
        )
    }

    fn simple_block(track: u64, text: &str) -> Vec<u8> {
        element(SIMPLE_BLOCK_ID, &block_data(track, text))
    }

    fn track_entry(track: u64, unique_id: u64) -> Vec<u8> {
        parent(
            TRACK_ENTRY_ID,
            &[
                number(TRACK_NUMBER_ID, track),
                number(TRACK_UNIQUE_ID_ID, unique_id),
            ],
        )
    }

    fn frame_count_tag(unique_id: u64, frames: &str) -> Vec<u8> {
        parent(
            TAG_ID,
            &[
                parent(TARGETS_ID, &[number(TAG_TRACK_UNIQUE_ID_ID, unique_id)]),
                parent(
                    SIMPLE_TAG_ID,
                    &[
                        element(TAG_NAME_ID, FRAME_COUNT_TAG.as_bytes()),
                        element(TAG_STRING_ID, frames.as_bytes()),
                    ],
                ),
            ],
        )
    }

    fn cue_point(track: u64, cluster: u64, relative: Option<u64>) -> Vec<u8> {
        let mut fields = vec![
            number(CUE_TRACK_ID, track),
            number(CUE_CLUSTER_POSITION_ID, cluster),
        ];
        fields.extend(relative.map(|relative| number(CUE_RELATIVE_POSITION_ID, relative)));
        parent(CUE_POINT_ID, &[parent(CUE_TRACK_POSITIONS_ID, &fields)])
    }

    fn seek_head(places: &[(u32, usize)]) -> Vec<u8> {
        let seeks: Vec<Vec<u8>> = places
            .iter()
            .map(|&(id, position)| {
                parent(
                    SEEK_ID,
                    &[
                        number(SEEK_TARGET_ID, u64::from(id)),
                        number(SEEK_POSITION_ID, u64::try_from(position).unwrap()),
                    ],
                )
            })
            .collect();
        parent(SEEK_HEAD_ID, &seeks)
    }

    /// A cluster holding a subtitle block, a picture block and another subtitle block.
    struct TestCluster {
        timestamp: Vec<u8>,
        blocks: [Vec<u8>; 3],
        relative_positions: [u64; 3],
    }

    impl TestCluster {
        fn new() -> Self {
            let timestamp = number(CLUSTER_TIMESTAMP_ID, 0);
            let blocks = [
                block_group(SUBTITLE_TRACK, "Bună"),
                simple_block(VIDEO_TRACK, "picture"),
                block_group(SUBTITLE_TRACK, "ziua"),
            ];
            let mut next = timestamp.len();
            let relative_positions = blocks.each_ref().map(|block| {
                let position = next;
                next += block.len();
                u64::try_from(position).unwrap()
            });
            Self {
                timestamp,
                blocks,
                relative_positions,
            }
        }

        fn bytes(&self) -> Vec<u8> {
            let mut children = vec![self.timestamp.clone()];
            children.extend(self.blocks.iter().cloned());
            parent(CLUSTER_ID, &children)
        }
    }

    /// Index entries, from the cluster's position and the positions of its blocks.
    type CuePoints = dyn Fn(u64, &[u64; 3]) -> Vec<Vec<u8>>;

    /// How a test video is made: the subtitle track's statistics, its index entries, and whether
    /// a second SeekHead at the end places the Cues.
    struct Recipe<'recipe> {
        frames: &'recipe str,
        cue_points: &'recipe CuePoints,
        second_seek_head: bool,
    }

    fn complete_cues(cluster: u64, relative: &[u64; 3]) -> Vec<Vec<u8>> {
        vec![
            cue_point(VIDEO_TRACK, cluster, Some(relative[1])),
            cue_point(SUBTITLE_TRACK, cluster, Some(relative[0])),
            cue_point(SUBTITLE_TRACK, cluster, Some(relative[2])),
        ]
    }

    const COMPLETE: Recipe<'static> = Recipe {
        frames: "2",
        cue_points: &complete_cues,
        second_seek_head: false,
    };

    fn tracks() -> Vec<u8> {
        parent(
            TRACKS_ID,
            &[
                track_entry(VIDEO_TRACK, VIDEO_UNIQUE_ID),
                track_entry(SUBTITLE_TRACK, SUBTITLE_UNIQUE_ID),
            ],
        )
    }

    /// A video of a SeekHead, Info, Tracks, Tags, the test cluster and Cues, and with a second
    /// SeekHead, that one last.
    fn video(recipe: &Recipe<'_>) -> Vec<u8> {
        let info = element(INFO_ID, INFO_DATA);
        let tracks = tracks();
        let tags = parent(
            TAGS_ID,
            &[
                frame_count_tag(VIDEO_UNIQUE_ID, "1"),
                frame_count_tag(SUBTITLE_UNIQUE_ID, recipe.frames),
            ],
        );
        let cluster = TestCluster::new();
        let head_length = seek_head(&[(0, 0); INDEX_ROUTE_ELEMENTS.len()]).len();
        let info_at = head_length;
        let tracks_at = info_at + info.len();
        let tags_at = tracks_at + tracks.len();
        let cluster_at = tags_at + tags.len();
        let cluster_bytes = cluster.bytes();
        let cues_at = cluster_at + cluster_bytes.len();
        let cluster_position = u64::try_from(cluster_at).unwrap();
        let cues = parent(
            CUES_ID,
            &(recipe.cue_points)(cluster_position, &cluster.relative_positions),
        );
        let mut first_head = vec![
            (INFO_ID, info_at),
            (TRACKS_ID, tracks_at),
            (TAGS_ID, tags_at),
        ];
        let mut ending = Vec::new();
        if recipe.second_seek_head {
            let second_at = cues_at + cues.len();
            first_head.push((SEEK_HEAD_ID, second_at));
            ending.push(seek_head(&[(CUES_ID, cues_at)]));
        } else {
            first_head.push((CUES_ID, cues_at));
        }
        let mut segment = vec![
            seek_head(&first_head),
            info,
            tracks,
            tags,
            cluster_bytes,
            cues,
        ];
        segment.extend(ending);
        [
            element(EBML_HEADER_ID, EBML_HEADER_DATA),
            parent(SEGMENT_ID, &segment),
        ]
        .concat()
    }

    fn reader(bytes: &[u8]) -> impl Fn(u64, usize) -> Option<Vec<u8>> + '_ {
        move |offset, length| {
            let start = usize::try_from(offset).ok()?.min(bytes.len());
            let end = start.saturating_add(length).min(bytes.len());
            Some(bytes[start..end].to_vec())
        }
    }

    fn small_file_of(
        read: impl Fn(u64, usize) -> Option<Vec<u8>>,
        tracks: &[IndexedTrack],
    ) -> Option<Vec<u8>> {
        subtitles_only(read, tracks, |_, _| {})
    }

    /// What the small file of the test video must hold: its subtitle blocks, without the
    /// picture block.
    fn expected_small_file() -> Vec<u8> {
        let cluster = TestCluster::new();
        let small_cluster = parent(
            CLUSTER_ID,
            &[
                cluster.timestamp,
                cluster.blocks[0].clone(),
                cluster.blocks[2].clone(),
            ],
        );
        let segment = parent(
            SEGMENT_ID,
            &[element(INFO_ID, INFO_DATA), tracks(), small_cluster],
        );
        [element(EBML_HEADER_ID, EBML_HEADER_DATA), segment].concat()
    }

    /// VIDEO-09: with every subtitle block indexed, the small file holds the video's header,
    /// Info and Tracks, and the cluster's timestamp and subtitle blocks, all unchanged; a second
    /// SeekHead that places the Cues is followed.
    #[test]
    fn a_complete_index_gives_the_subtitle_blocks_alone() {
        let file = video(&COMPLETE);
        assert_eq!(
            small_file_of(reader(&file), &SUBTITLE_TRACKS),
            Some(expected_small_file())
        );
        let with_second_head = video(&Recipe {
            second_seek_head: true,
            ..COMPLETE
        });
        assert_eq!(
            small_file_of(reader(&with_second_head), &SUBTITLE_TRACKS),
            Some(expected_small_file())
        );
    }

    /// VIDEO-06 and VIDEO-09: each cluster read is reported, with how many there are.
    #[test]
    fn clusters_are_reported_as_they_are_read() {
        let file = video(&COMPLETE);
        let reports = std::cell::RefCell::new(Vec::new());
        let small_file = subtitles_only(reader(&file), &SUBTITLE_TRACKS, |done, total| {
            reports.borrow_mut().push((done, total));
        });
        assert_eq!(small_file, Some(expected_small_file()));
        assert_eq!(reports.into_inner(), [(1, 1)]);
    }

    /// VIDEO-09: an index with fewer or more entries than the statistics count, without
    /// statistics, or without the blocks' own positions, is not used.
    #[test]
    fn an_incomplete_index_is_not_used() {
        let first_only = |cluster: u64, relative: &[u64; 3]| {
            vec![cue_point(SUBTITLE_TRACK, cluster, Some(relative[0]))]
        };
        let without_positions = |cluster: u64, _: &[u64; 3]| {
            vec![
                cue_point(SUBTITLE_TRACK, cluster, None),
                cue_point(SUBTITLE_TRACK, cluster, None),
            ]
        };
        let twice = |cluster: u64, relative: &[u64; 3]| {
            vec![
                cue_point(SUBTITLE_TRACK, cluster, Some(relative[0])),
                cue_point(SUBTITLE_TRACK, cluster, Some(relative[0])),
            ]
        };
        let recipes = [
            Recipe {
                cue_points: &first_only,
                ..COMPLETE
            },
            Recipe {
                frames: "3",
                ..COMPLETE
            },
            Recipe {
                frames: "two",
                ..COMPLETE
            },
            Recipe {
                cue_points: &without_positions,
                ..COMPLETE
            },
            Recipe {
                cue_points: &twice,
                ..COMPLETE
            },
        ];
        for recipe in &recipes {
            let file = video(recipe);
            assert_eq!(small_file_of(reader(&file), &SUBTITLE_TRACKS), None);
        }
    }

    /// VIDEO-09: an entry that leads to another track's block, a track whose blocks hold more
    /// than its limit, a file cut short and a read that fails all leave the index unused.
    #[test]
    fn doubtful_reads_leave_the_index_unused() {
        let picture_twice = |cluster: u64, relative: &[u64; 3]| {
            vec![
                cue_point(SUBTITLE_TRACK, cluster, Some(relative[0])),
                cue_point(SUBTITLE_TRACK, cluster, Some(relative[1])),
            ]
        };
        let leads_elsewhere = video(&Recipe {
            cue_points: &picture_twice,
            ..COMPLETE
        });
        assert_eq!(
            small_file_of(reader(&leads_elsewhere), &SUBTITLE_TRACKS),
            None
        );
        let file = video(&COMPLETE);
        let small_limit = [IndexedTrack {
            number: SUBTITLE_TRACK,
            maximum_bytes: u64::try_from(TestCluster::new().blocks[0].len()).unwrap(),
        }];
        assert_eq!(small_file_of(reader(&file), &small_limit), None);
        let cut_short = &file[..file.len() - 1];
        assert_eq!(small_file_of(reader(cut_short), &SUBTITLE_TRACKS), None);
        assert_eq!(small_file_of(|_, _| None, &SUBTITLE_TRACKS), None);
        assert_eq!(
            small_file_of(reader(b"not a video"), &SUBTITLE_TRACKS),
            None
        );
    }

    /// EBML numbers: the length comes from the leading zero bits, the marker is not part of the
    /// value, and a size with every value bit set is unknown.
    #[test]
    fn coded_numbers_read_as_ebml_writes_them() {
        let one_byte = coded_number(&[0x82], 0).unwrap();
        assert_eq!(
            (one_byte.value, one_byte.is_unknown, one_byte.end),
            (2, false, 1)
        );
        let two_bytes = coded_number(&[0x40, 0x02], 0).unwrap();
        assert_eq!((two_bytes.value, two_bytes.end), (2, 2));
        assert!(coded_number(&[0xFF], 0).unwrap().is_unknown);
        let longest = coded_number(&size_field(5).unwrap(), 0).unwrap();
        assert_eq!((longest.value, longest.end), (5, MAXIMUM_NUMBER_BYTES));
        assert!(coded_number(&[0x00], 0).is_none());
        assert!(coded_number(&[0x40], 0).is_none());
        assert_eq!(
            element_id(&[0x1A, 0x45, 0xDF, 0xA3], 0),
            Some((EBML_HEADER_ID, 4))
        );
    }
}
