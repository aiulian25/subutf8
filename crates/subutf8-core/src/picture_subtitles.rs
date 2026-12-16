use std::collections::HashMap;

use crate::constants::{
    CLOCK_TICKS_PER_MILLISECOND, HEXADECIMAL, LAST_PICTURE_MILLISECONDS, LUMINANCE_SCALE,
    LUMINANCE_WEIGHTS, MAXIMUM_CONTROL_SEQUENCES, MAXIMUM_PICTURE_PIXELS, PACK_HEADER_REST_BYTES,
    PACK_STREAM, PACK_STUFFING_BITS, PALETTE_ENTRIES, PGS_COLORED_RUN,
    PGS_COMPOSITION_HEADER_BYTES, PGS_COMPOSITION_SEGMENT, PGS_CROP_BYTES, PGS_CROPPED_OBJECT,
    PGS_END_SEGMENT, PGS_FIRST_FRAGMENT, PGS_LONG_RUN, PGS_MAGIC, PGS_OBJECT_SEGMENT,
    PGS_PALETTE_ENTRY_BYTES, PGS_PALETTE_SEGMENT, PGS_RUN_LENGTH_BITS, PICTURE_MARGIN,
    PRIVATE_STREAM, SPU_ALPHAS, SPU_AREA, SPU_COLOURS, SPU_DELAY_TICKS, SPU_END, SPU_FIELDS,
    SPU_FORCED_START, SPU_RUN_THRESHOLDS, SPU_START, SPU_STOP, START_CODE_PREFIX,
    VOBSUB_ALPHA_STEP, VOBSUB_COLOURS, VOBSUB_FILE_POSITION_KEY, VOBSUB_LIST_SEPARATOR,
    VOBSUB_PALETTE_KEY, VOBSUB_SCALE, VOBSUB_TIMESTAMP_KEY, WHITE,
};
use crate::text_subtitles::{Cue, write_subrip};

/// VIDEO-08: a grey picture for OCR, with dark text on white, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// VIDEO-08: one subtitle made of a picture, with its timings in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureSubtitle {
    pub start: u64,
    pub end: u64,
    pub picture: Picture,
}

/// Big-endian reads from untrusted bytes; each read is `None` past the end.
struct Bytes<'data> {
    data: &'data [u8],
    position: usize,
}

impl<'data> Bytes<'data> {
    fn at(data: &'data [u8], position: usize) -> Self {
        Self { data, position }
    }

    fn take(&mut self, count: usize) -> Option<&'data [u8]> {
        let end = self.position.checked_add(count)?;
        let taken = self.data.get(self.position..end)?;
        self.position = end;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|taken| taken[0])
    }

    fn number(&mut self, count: usize) -> Option<usize> {
        let taken = self.take(count)?;
        Some(
            taken
                .iter()
                .fold(0, |number, byte| (number << 8) | usize::from(*byte)),
        )
    }
}

/// Ink is how dark a pixel shows on white: its luminance where it is opaque.
fn ink(luminance: u32, alpha: u32) -> u8 {
    let ink = luminance * alpha / u32::from(WHITE);
    WHITE - u8::try_from(ink.min(u32::from(WHITE))).unwrap_or(WHITE)
}

fn blank_picture(width: usize, height: usize) -> Option<Picture> {
    let pixels = width.checked_mul(height)?;
    if pixels == 0 || pixels > MAXIMUM_PICTURE_PIXELS {
        return None;
    }
    Some(Picture {
        width,
        height,
        pixels: vec![WHITE; pixels],
    })
}

fn milliseconds_of_clock(clock: usize) -> u64 {
    u64::try_from(clock).unwrap_or(u64::MAX) / CLOCK_TICKS_PER_MILLISECOND
}

/// VIDEO-08: the subtitles of a PGS stream, as `mkvextract` writes it (`.sup`). Each display
/// set shows its objects, drawn with its palette, until the next one; a stream that ends while
/// one shows gives it a few seconds. Whatever cannot be read is left out.
pub fn pgs_subtitles(data: &[u8]) -> Vec<PictureSubtitle> {
    let mut stream = PgsStream::default();
    let mut bytes = Bytes::at(data, 0);
    while let Some((kind, time, payload)) = pgs_segment(&mut bytes) {
        stream.apply(kind, time, payload);
    }
    stream.finish()
}

fn pgs_segment<'data>(bytes: &mut Bytes<'data>) -> Option<(u8, u64, &'data [u8])> {
    if bytes.take(PGS_MAGIC.len())? != PGS_MAGIC {
        return None;
    }
    let clock = bytes.number(4)?;
    bytes.number(4)?;
    let kind = bytes.byte()?;
    let size = bytes.number(2)?;
    Some((kind, milliseconds_of_clock(clock), bytes.take(size)?))
}

#[derive(Default)]
struct PgsStream {
    /// Each palette's ink for each of its 256 entries.
    palettes: HashMap<u8, Vec<u8>>,
    objects: HashMap<usize, PgsObject>,
    composition: Option<Composition>,
    shown: Option<(u64, Picture)>,
    subtitles: Vec<PictureSubtitle>,
}

struct PgsObject {
    width: usize,
    height: usize,
    runs: Vec<u8>,
}

struct Composition {
    time: u64,
    palette: u8,
    /// Object IDs, with where each goes on the screen.
    placements: Vec<(usize, usize, usize)>,
}

impl PgsStream {
    fn apply(&mut self, kind: u8, time: u64, payload: &[u8]) {
        match kind {
            PGS_COMPOSITION_SEGMENT => {
                self.end_shown(time);
                self.composition = composition(time, payload);
            }
            PGS_PALETTE_SEGMENT => self.palette(payload),
            PGS_OBJECT_SEGMENT => self.object(payload),
            PGS_END_SEGMENT => self.show(),
            _ => {}
        }
    }

    fn end_shown(&mut self, end: u64) {
        let Some((start, picture)) = self.shown.take() else {
            return;
        };
        self.subtitles.push(PictureSubtitle {
            start,
            end,
            picture,
        });
    }

    fn palette(&mut self, payload: &[u8]) {
        let mut bytes = Bytes::at(payload, 0);
        let (Some(id), Some(_version)) = (bytes.byte(), bytes.byte()) else {
            return;
        };
        let inks = self
            .palettes
            .entry(id)
            .or_insert_with(|| vec![WHITE; PALETTE_ENTRIES]);
        while let Some(entry) = bytes.take(PGS_PALETTE_ENTRY_BYTES) {
            let [index, luminance, _, _, alpha] =
                [entry[0], entry[1], entry[2], entry[3], entry[4]];
            inks[usize::from(index)] = ink(u32::from(luminance), u32::from(alpha));
        }
    }

    /// An object comes in one segment, or in several whose first gives its size.
    fn object(&mut self, payload: &[u8]) {
        let mut bytes = Bytes::at(payload, 0);
        let (Some(id), Some(_version), Some(flags)) = (bytes.number(2), bytes.byte(), bytes.byte())
        else {
            return;
        };
        if flags & PGS_FIRST_FRAGMENT == 0 {
            if let Some(object) = self.objects.get_mut(&id) {
                object.runs.extend_from_slice(&payload[bytes.position..]);
            }
            return;
        }
        let (Some(_length), Some(width), Some(height)) =
            (bytes.number(3), bytes.number(2), bytes.number(2))
        else {
            return;
        };
        let runs = payload[bytes.position..].to_vec();
        self.objects.insert(
            id,
            PgsObject {
                width,
                height,
                runs,
            },
        );
    }

    fn show(&mut self) {
        let Some(composition) = &self.composition else {
            return;
        };
        let Some(inks) = self.palettes.get(&composition.palette) else {
            return;
        };
        let Some(picture) = draw_objects(&composition.placements, &self.objects, inks) else {
            return;
        };
        self.shown = Some((composition.time, picture));
    }

    fn finish(mut self) -> Vec<PictureSubtitle> {
        let last_end = self
            .shown
            .as_ref()
            .map(|(start, _)| start + LAST_PICTURE_MILLISECONDS);
        if let Some(end) = last_end {
            self.end_shown(end);
        }
        self.subtitles
    }
}

/// The screen's size, frame rate, number, state and palette-update flag come first.
fn composition(time: u64, payload: &[u8]) -> Option<Composition> {
    let mut bytes = Bytes::at(payload, 0);
    bytes.take(PGS_COMPOSITION_HEADER_BYTES)?;
    let palette = bytes.byte()?;
    let count = bytes.byte()?;
    let mut placements = Vec::new();
    for _ in 0..count {
        let id = bytes.number(2)?;
        bytes.byte()?;
        let flags = bytes.byte()?;
        let x = bytes.number(2)?;
        let y = bytes.number(2)?;
        if flags & PGS_CROPPED_OBJECT != 0 {
            bytes.take(PGS_CROP_BYTES)?;
        }
        placements.push((id, x, y));
    }
    Some(Composition {
        time,
        palette,
        placements,
    })
}

/// The objects of a display set on one picture as large as they need, darker ink winning where
/// two overlap.
fn draw_objects(
    placements: &[(usize, usize, usize)],
    objects: &HashMap<usize, PgsObject>,
    inks: &[u8],
) -> Option<Picture> {
    let placed: Vec<(&PgsObject, usize, usize)> = placements
        .iter()
        .filter_map(|(id, x, y)| objects.get(id).map(|object| (object, *x, *y)))
        .collect();
    let left = placed.iter().map(|(_, x, _)| *x).min()?;
    let top = placed.iter().map(|(_, _, y)| *y).min()?;
    let right = placed.iter().map(|(object, x, _)| x + object.width).max()?;
    let bottom = placed
        .iter()
        .map(|(object, _, y)| y + object.height)
        .max()?;
    let mut picture = blank_picture(right - left, bottom - top)?;
    for (object, x, y) in placed {
        let indexes = pgs_pixels(&object.runs, object.width, object.height)?;
        for (row, line) in indexes.chunks(object.width).enumerate() {
            for (column, index) in line.iter().enumerate() {
                let target = (y - top + row) * picture.width + (x - left + column);
                let pixel = &mut picture.pixels[target];
                *pixel = (*pixel).min(inks[usize::from(*index)]);
            }
        }
    }
    Some(picture)
}

/// PGS's run-length code: a byte that is not zero is one pixel of that colour; after a zero,
/// the next byte says whether a run follows, how long it is, and whether a colour comes with
/// it, and two zeros end the line.
fn pgs_pixels(runs: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut indexes = vec![0; width.checked_mul(height)?];
    let mut bytes = Bytes::at(runs, 0);
    let (mut column, mut row) = (0, 0);
    while row < height {
        let Some(first) = bytes.byte() else {
            break;
        };
        let (length, colour) = if first != 0 {
            (1, first)
        } else {
            let Some(flags) = bytes.byte() else {
                break;
            };
            if flags == 0 {
                column = 0;
                row += 1;
                continue;
            }
            let mut length = usize::from(flags & PGS_RUN_LENGTH_BITS);
            if flags & PGS_LONG_RUN != 0 {
                length = (length << 8) | usize::from(bytes.byte()?);
            }
            let colour = if flags & PGS_COLORED_RUN != 0 {
                bytes.byte()?
            } else {
                0
            };
            (length, colour)
        };
        let end = (column + length).min(width);
        indexes[row * width + column.min(width)..row * width + end].fill(colour);
        column += length;
    }
    Some(indexes)
}

/// VIDEO-08: the subtitles of a VobSub track, as `mkvextract` writes it: the index, with the
/// palette and each subtitle's time and position, and the `.sub` file's packets. Each picture
/// is doubled for OCR. Whatever cannot be read is left out.
pub fn vobsub_subtitles(index: &str, data: &[u8]) -> Vec<PictureSubtitle> {
    let luminances = vobsub_luminances(index);
    let entries: Vec<(u64, usize)> = index.lines().filter_map(vobsub_entry).collect();
    entries
        .iter()
        .enumerate()
        .filter_map(|(position, (time, file_position))| {
            let next = entries.get(position + 1).map(|(next_time, _)| *next_time);
            let packet = subpicture_at(data, *file_position)?;
            subpicture(&packet, &luminances, *time, next)
        })
        .collect()
}

fn vobsub_luminances(index: &str) -> Vec<u32> {
    let colours = index
        .lines()
        .find_map(|line| line.strip_prefix(VOBSUB_PALETTE_KEY))
        .unwrap_or_default();
    let mut luminances: Vec<u32> = colours
        .split(VOBSUB_LIST_SEPARATOR)
        .map(|colour| u32::from_str_radix(colour.trim(), HEXADECIMAL).unwrap_or(0))
        .map(|rgb| {
            let channels = [rgb >> 16, (rgb >> 8) & 0xFF, rgb & 0xFF];
            channels
                .iter()
                .zip(LUMINANCE_WEIGHTS)
                .map(|(channel, weight)| channel * weight)
                .sum::<u32>()
                / LUMINANCE_SCALE
        })
        .collect();
    luminances.resize(VOBSUB_COLOURS, 0);
    luminances
}

/// `timestamp: 00:00:01:000, filepos: 000000000`.
fn vobsub_entry(line: &str) -> Option<(u64, usize)> {
    let rest = line.strip_prefix(VOBSUB_TIMESTAMP_KEY)?;
    let (clock, position) = rest.split_once(VOBSUB_LIST_SEPARATOR)?;
    let fields: Vec<u64> = clock
        .trim()
        .split(':')
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let [hours, minutes, seconds, milliseconds] = fields.as_slice() else {
        return None;
    };
    let time = ((hours * 60 + minutes) * 60 + seconds) * 1000 + milliseconds;
    let position = position.trim().strip_prefix(VOBSUB_FILE_POSITION_KEY)?;
    let position = usize::from_str_radix(position.trim(), HEXADECIMAL).ok()?;
    Some((time, position))
}

/// The subpicture whose packets start at `start`: pack headers are passed over, and the private
/// stream's packets give their bytes after the substream number, until the subpicture's own size.
fn subpicture_at(data: &[u8], start: usize) -> Option<Vec<u8>> {
    let mut bytes = Bytes::at(data, start);
    let mut subpicture = Vec::new();
    let mut size = None;
    while size.is_none_or(|size| subpicture.len() < size) {
        if bytes.take(START_CODE_PREFIX.len())? != START_CODE_PREFIX {
            return None;
        }
        let stream = bytes.byte()?;
        if stream == PACK_STREAM {
            let header = bytes.take(PACK_HEADER_REST_BYTES)?;
            bytes.take(usize::from(header.last()? & PACK_STUFFING_BITS))?;
            continue;
        }
        let length = bytes.number(2)?;
        let packet = bytes.take(length)?;
        if stream != PRIVATE_STREAM {
            continue;
        }
        let header_length = usize::from(*packet.get(2)?);
        let (_substream, fragment) = packet.get(3 + header_length..)?.split_first()?;
        subpicture.extend_from_slice(fragment);
        if size.is_none() && subpicture.len() >= 2 {
            size = Some(usize::from(subpicture[0]) << 8 | usize::from(subpicture[1]));
        }
    }
    subpicture.truncate(size?);
    Some(subpicture)
}

#[derive(Default)]
struct SubpictureControls {
    start_delay: u64,
    stop_delay: Option<u64>,
    colours: [u8; 4],
    alphas: [u8; 4],
    area: Option<(usize, usize, usize, usize)>,
    fields: Option<(usize, usize)>,
}

/// Two bytes that hold four nibbles, for pixel values 3, 2, 1 and 0.
fn four_nibbles(bytes: &mut Bytes<'_>) -> Option<[u8; 4]> {
    let first = bytes.byte()?;
    let second = bytes.byte()?;
    Some([second & 0xF, second >> 4, first & 0xF, first >> 4])
}

/// A subpicture's control sequences, followed from one to the next.
fn subpicture_controls(data: &[u8]) -> Option<SubpictureControls> {
    let mut controls = SubpictureControls::default();
    let mut sequence = Bytes::at(data, 2).number(2)?;
    for _ in 0..MAXIMUM_CONTROL_SEQUENCES {
        let mut bytes = Bytes::at(data, sequence);
        let delay = u64::try_from(bytes.number(2)?).ok()?;
        let next = bytes.number(2)?;
        loop {
            match bytes.byte()? {
                SPU_FORCED_START | SPU_START => controls.start_delay = delay,
                SPU_STOP => controls.stop_delay = Some(delay),
                SPU_COLOURS => controls.colours = four_nibbles(&mut bytes)?,
                SPU_ALPHAS => controls.alphas = four_nibbles(&mut bytes)?,
                SPU_AREA => {
                    let area = bytes.number(6)?;
                    controls.area = Some((
                        area >> 36,
                        (area >> 24) & 0xFFF,
                        (area >> 12) & 0xFFF,
                        area & 0xFFF,
                    ));
                }
                SPU_FIELDS => controls.fields = Some((bytes.number(2)?, bytes.number(2)?)),
                SPU_END => break,
                _ => return None,
            }
        }
        if next == sequence {
            break;
        }
        sequence = next;
    }
    Some(controls)
}

fn subpicture(
    data: &[u8],
    luminances: &[u32],
    time: u64,
    next: Option<u64>,
) -> Option<PictureSubtitle> {
    let controls = subpicture_controls(data)?;
    let (left, right, top, bottom) = controls.area?;
    let (top_field, bottom_field) = controls.fields?;
    let width = right.checked_sub(left)? + 1;
    let height = bottom.checked_sub(top)? + 1;
    let inks: Vec<u8> = (0..4)
        .map(|value| {
            let luminance = luminances[usize::from(controls.colours[value])];
            ink(
                luminance,
                u32::from(controls.alphas[value]) * VOBSUB_ALPHA_STEP,
            )
        })
        .collect();
    let mut picture = blank_picture(width, height)?;
    for (first_row, offset) in [(0, top_field), (1, bottom_field)] {
        let mut nibbles = Nibbles::at(data, offset);
        for row in (first_row..height).step_by(2) {
            let line = &mut picture.pixels[row * width..(row + 1) * width];
            nibbles.line(line, &inks)?;
        }
    }
    let delay_end = |delay: u64| time + delay * SPU_DELAY_TICKS / CLOCK_TICKS_PER_MILLISECOND;
    let end = controls
        .stop_delay
        .map(delay_end)
        .or(next)
        .unwrap_or(time + LAST_PICTURE_MILLISECONDS);
    Some(PictureSubtitle {
        start: delay_end(controls.start_delay),
        end,
        picture: doubled(&picture)?,
    })
}

/// A field's run-length code, read four bits at a time.
struct Nibbles<'data> {
    data: &'data [u8],
    position: usize,
}

impl<'data> Nibbles<'data> {
    fn at(data: &'data [u8], byte: usize) -> Self {
        Self {
            data,
            position: byte * 2,
        }
    }

    fn next(&mut self) -> Option<u16> {
        let byte = *self.data.get(self.position / 2)?;
        let nibble = if self.position.is_multiple_of(2) {
            byte >> 4
        } else {
            byte & 0xF
        };
        self.position += 1;
        Some(u16::from(nibble))
    }

    /// One line: runs of a length and a pixel value, a length of 0 filling the line, and the
    /// next line starting on a whole byte.
    fn line(&mut self, line: &mut [u8], inks: &[u8]) -> Option<()> {
        let mut column = 0;
        while column < line.len() {
            let mut code = self.next()?;
            for threshold in SPU_RUN_THRESHOLDS {
                if code >= threshold {
                    break;
                }
                code = (code << 4) | self.next()?;
            }
            let length = usize::from(code >> 2);
            let end = if length == 0 {
                line.len()
            } else {
                (column + length).min(line.len())
            };
            line[column..end].fill(inks[usize::from(code & 3)]);
            column = end;
        }
        self.position += self.position % 2;
        Some(())
    }
}

/// VIDEO-08: DVD pictures are small, so each pixel becomes four.
fn doubled(picture: &Picture) -> Option<Picture> {
    let mut larger = blank_picture(picture.width * VOBSUB_SCALE, picture.height * VOBSUB_SCALE)?;
    for (target, pixel) in larger.pixels.iter_mut().enumerate() {
        let row = target / larger.width / VOBSUB_SCALE;
        let column = target % larger.width / VOBSUB_SCALE;
        *pixel = picture.pixels[row * picture.width + column];
    }
    Some(larger)
}

/// VIDEO-08: a picture as a binary portable greymap, which Tesseract reads, with a white margin.
pub fn portable_greymap(picture: &Picture) -> Vec<u8> {
    let width = picture.width + 2 * PICTURE_MARGIN;
    let height = picture.height + 2 * PICTURE_MARGIN;
    let mut image = format!("P5\n{width} {height}\n{WHITE}\n").into_bytes();
    let blank_rows = vec![WHITE; width * PICTURE_MARGIN];
    let side = vec![WHITE; PICTURE_MARGIN];
    image.extend_from_slice(&blank_rows);
    for line in picture.pixels.chunks(picture.width) {
        image.extend_from_slice(&side);
        image.extend_from_slice(line);
        image.extend_from_slice(&side);
    }
    image.extend_from_slice(&blank_rows);
    image
}

/// VIDEO-08: the text OCR read from each picture, as SubRip. Lines are trimmed and empty ones
/// dropped; a picture without text gives no subtitle, and a picture that carries on the one
/// before with the same text, as fades do, lengthens it.
pub fn subrip_from_ocr(subtitles: &[PictureSubtitle], texts: &[String]) -> String {
    let mut cues: Vec<Cue> = Vec::new();
    for (subtitle, text) in subtitles.iter().zip(texts) {
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }
        let text = lines.join("\n");
        let carries_on = cues
            .last()
            .is_some_and(|last| last.text == text && subtitle.start <= last.end);
        if carries_on {
            if let Some(last) = cues.last_mut() {
                last.end = last.end.max(subtitle.end);
            }
            continue;
        }
        cues.push(Cue {
            start: subtitle.start,
            end: subtitle.end,
            text,
        });
    }
    write_subrip(&cues)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/source");

    fn timings(subtitles: &[PictureSubtitle]) -> Vec<(u64, u64)> {
        subtitles
            .iter()
            .map(|subtitle| (subtitle.start, subtitle.end))
            .collect()
    }

    fn has_text(picture: &Picture) -> bool {
        let dark = picture.pixels.iter().filter(|pixel| **pixel < 128).count();
        dark > 0 && dark < picture.pixels.len() / 2
    }

    /// VIDEO-08: the fixture's two PGS subtitles, at their times, each with dark text on white.
    #[test]
    fn pgs_pictures_are_read() {
        let data = fs::read(Path::new(FIXTURES).join("pictures.sup")).unwrap();
        let subtitles = pgs_subtitles(&data);
        assert_eq!(timings(&subtitles), [(1000, 3560), (4000, 6048)]);
        assert!(subtitles.iter().all(|subtitle| has_text(&subtitle.picture)));
    }

    /// VIDEO-08: the fixture's two VobSub subtitles, at their times, doubled for OCR.
    #[test]
    fn vobsub_pictures_are_read() {
        let index = fs::read_to_string(Path::new(FIXTURES).join("pictures.idx")).unwrap();
        let data = fs::read(Path::new(FIXTURES).join("pictures.sub")).unwrap();
        let subtitles = vobsub_subtitles(&index, &data);
        assert_eq!(timings(&subtitles), [(1000, 3560), (4000, 6048)]);
        assert!(subtitles.iter().all(|subtitle| has_text(&subtitle.picture)));
        assert_eq!(subtitles[0].picture.width % VOBSUB_SCALE, 0);
    }

    /// VIDEO-08: damaged streams give what can be read, and never fail.
    #[test]
    fn damaged_pictures_are_left_out() {
        let data = fs::read(Path::new(FIXTURES).join("pictures.sup")).unwrap();
        for cut in [0, 13, 100, data.len() / 2] {
            assert!(pgs_subtitles(&data[..cut]).len() <= 1, "{cut}");
        }
        let index = fs::read_to_string(Path::new(FIXTURES).join("pictures.idx")).unwrap();
        let sub = fs::read(Path::new(FIXTURES).join("pictures.sub")).unwrap();
        assert!(vobsub_subtitles(&index, &sub[..600]).is_empty());
        assert!(vobsub_subtitles("palette: zz", &sub).is_empty());
    }

    #[test]
    fn greymaps_have_a_white_margin() {
        let picture = Picture {
            width: 2,
            height: 1,
            pixels: vec![0, 0],
        };
        let image = portable_greymap(&picture);
        let width = 2 + 2 * PICTURE_MARGIN;
        let header = format!("P5\n{width} {}\n255\n", 1 + 2 * PICTURE_MARGIN);
        assert!(image.starts_with(header.as_bytes()));
        let pixels = &image[header.len()..];
        assert_eq!(pixels.iter().filter(|pixel| **pixel == 0).count(), 2);
        assert_eq!(pixels.len(), width * (1 + 2 * PICTURE_MARGIN));
    }

    /// VIDEO-08: fades repeat a picture with the same text, which becomes one subtitle.
    #[test]
    fn ocr_text_becomes_subrip() {
        let picture = Picture {
            width: 1,
            height: 1,
            pixels: vec![WHITE],
        };
        let subtitle = |start, end| PictureSubtitle {
            start,
            end,
            picture: picture.clone(),
        };
        let subtitles = [
            subtitle(1000, 1500),
            subtitle(1500, 2000),
            subtitle(3000, 4000),
            subtitle(5000, 6000),
        ];
        let texts = ["  Bună!\n\n", "Bună!", "\n", "Ce faci?\nBine. "].map(String::from);
        let expected = "1\n00:00:01,000 --> 00:00:02,000\nBună!\n\n\
            2\n00:00:05,000 --> 00:00:06,000\nCe faci?\nBine.\n\n";
        assert_eq!(subrip_from_ocr(&subtitles, &texts), expected);
    }
}
