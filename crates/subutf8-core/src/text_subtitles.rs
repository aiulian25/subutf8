use std::collections::HashSet;

use crate::constants::{
    ASS_BOLD_TAG, ASS_BOLD_WEIGHT, ASS_DIALOGUE_PREFIX, ASS_DRAWING_TAG, ASS_END_FIELD,
    ASS_FIELD_COUNT, ASS_FIELD_SEPARATOR, ASS_FRACTION_SEPARATOR, ASS_HARD_SPACE, ASS_ITALIC_TAG,
    ASS_LINE_BREAKS, ASS_ON_VALUE, ASS_OVERRIDE_END, ASS_OVERRIDE_START, ASS_RESET_TAG,
    ASS_START_FIELD, ASS_TAG_START, ASS_TEXT_FIELD, ASS_UNDERLINE_TAG, CLOCK_SEPARATOR, KEPT_TAGS,
    MILLISECONDS_DIGITS, MILLISECONDS_PER_HOUR, MILLISECONDS_PER_MINUTE, MILLISECONDS_PER_SECOND,
    MILLISECONDS_SEPARATOR, NO_BREAK_SPACE, SUBRIP_BOLD_TAG, SUBRIP_ITALIC_TAG,
    SUBRIP_UNDERLINE_TAG, TIMING_ARROW, WEBVTT_CLOSING_TAG, WEBVTT_MILLISECONDS_SEPARATOR,
    WEBVTT_OTHER_BLOCKS, WEBVTT_REFERENCES, WEBVTT_RUBY_TEXT_END, WEBVTT_RUBY_TEXT_TAG,
    WEBVTT_TAG_END, WEBVTT_TAG_NAME_ENDS, WEBVTT_TAG_START,
};
use crate::video_track::TrackFormat;

/// One subtitle with its timings in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Cue {
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) text: String,
}

/// VIDEO-07: a track's text as SubRip. ASS and SSA keep their events, and WebVTT its cues,
/// each with its timings and its italic, bold and underline; styles, positions, colours and
/// effects are dropped. SubRip comes back as it is; pictures are read with OCR instead (VIDEO-08).
pub fn to_subrip(format: TrackFormat, text: &str) -> String {
    match format {
        TrackFormat::SubRip | TrackFormat::Pgs | TrackFormat::VobSub => text.to_owned(),
        TrackFormat::Ass | TrackFormat::Ssa => ass_to_subrip(text),
        TrackFormat::WebVtt => webvtt_to_subrip(text),
    }
}

/// VIDEO-07: events in the order of their start, and those that repeat another exactly, as
/// layered signs do, once.
fn ass_to_subrip(text: &str) -> String {
    let mut cues: Vec<Cue> = text
        .lines()
        .filter_map(|line| line.strip_prefix(ASS_DIALOGUE_PREFIX))
        .filter_map(ass_cue)
        .collect();
    cues.sort_by_key(|cue| cue.start);
    let mut seen = HashSet::new();
    cues.retain(|cue| seen.insert(cue.clone()));
    write_subrip(&cues)
}

fn ass_cue(fields: &str) -> Option<Cue> {
    let fields: Vec<&str> = fields
        .trim_start()
        .splitn(ASS_FIELD_COUNT, ASS_FIELD_SEPARATOR)
        .collect();
    if fields.len() != ASS_FIELD_COUNT {
        return None;
    }
    Some(Cue {
        start: ass_clock(fields[ASS_START_FIELD])?,
        end: ass_clock(fields[ASS_END_FIELD])?,
        text: ass_text(fields[ASS_TEXT_FIELD])?,
    })
}

/// `0:00:01.50`: hours, minutes, seconds and a fraction of a second.
fn ass_clock(clock: &str) -> Option<u64> {
    let (whole, fraction) = clock.trim().split_once(ASS_FRACTION_SEPARATOR)?;
    let mut parts = whole.split(CLOCK_SEPARATOR);
    let hours: u64 = parts.next()?.parse().ok()?;
    let minutes: u64 = parts.next()?.parse().ok()?;
    let seconds: u64 = parts.next()?.parse().ok()?;
    Some(
        hours * MILLISECONDS_PER_HOUR
            + minutes * MILLISECONDS_PER_MINUTE
            + seconds * MILLISECONDS_PER_SECOND
            + fraction_milliseconds(fraction)?,
    )
}

/// `5`, `50` and `500` are all half a second.
fn fraction_milliseconds(fraction: &str) -> Option<u64> {
    let digits: String = fraction.chars().take(MILLISECONDS_DIGITS).collect();
    let padded = format!("{digits:0<MILLISECONDS_DIGITS$}");
    padded.parse().ok()
}

/// Which SubRip tags are open while an ASS line is read.
#[derive(Default)]
struct OpenTags {
    italic: bool,
    bold: bool,
    underline: bool,
}

/// VIDEO-07: an ASS line's text as SubRip: `\N` and `\n` break the line, `\h` is a space that
/// does not break, and override blocks give their italic, bold and underline as SubRip tags.
/// The rest of them is dropped. A drawing is not text, and an event that is only tags is empty,
/// so neither gives a subtitle.
fn ass_text(text: &str) -> Option<String> {
    let mut output = String::new();
    let mut open = OpenTags::default();
    let mut rest = text;
    while let Some(start) = rest.find(ASS_OVERRIDE_START) {
        let Some(length) = rest[start..].find(ASS_OVERRIDE_END) else {
            break;
        };
        output.push_str(&ass_escapes(&rest[..start]));
        let block = &rest[start + 1..start + length];
        if apply_overrides(block, &mut open, &mut output) {
            return None;
        }
        rest = &rest[start + length + 1..];
    }
    output.push_str(&ass_escapes(rest));
    close_tags(&open, &mut output);
    let has_text = !strip_tags(&output).trim().is_empty();
    has_text.then_some(output)
}

fn ass_escapes(text: &str) -> String {
    let with_breaks = ASS_LINE_BREAKS
        .iter()
        .fold(text.to_owned(), |text, line_break| {
            text.replace(line_break, "\n")
        });
    with_breaks.replace(ASS_HARD_SPACE, &NO_BREAK_SPACE.to_string())
}

/// Applies one override block's tags; true when it starts a drawing.
fn apply_overrides(block: &str, open: &mut OpenTags, output: &mut String) -> bool {
    for tag in block.split(ASS_TAG_START).skip(1) {
        let name_length = tag
            .find(|character: char| !character.is_ascii_alphabetic())
            .unwrap_or(tag.len());
        let (name, value) = tag.split_at(name_length);
        if name == ASS_DRAWING_TAG && value.parse::<u32>().is_ok_and(|level| level > 0) {
            return true;
        }
        let is_bold_on = value == ASS_ON_VALUE
            || value
                .parse::<u32>()
                .is_ok_and(|weight| weight >= ASS_BOLD_WEIGHT);
        match name {
            ASS_ITALIC_TAG => switch(
                &mut open.italic,
                value == ASS_ON_VALUE,
                SUBRIP_ITALIC_TAG,
                output,
            ),
            ASS_BOLD_TAG => switch(&mut open.bold, is_bold_on, SUBRIP_BOLD_TAG, output),
            ASS_UNDERLINE_TAG => {
                switch(
                    &mut open.underline,
                    value == ASS_ON_VALUE,
                    SUBRIP_UNDERLINE_TAG,
                    output,
                );
            }
            ASS_RESET_TAG => close_tags(&std::mem::take(open), output),
            _ => {}
        }
    }
    false
}

/// Opens or closes a SubRip tag when its state changes.
fn switch(state: &mut bool, on: bool, tag: &str, output: &mut String) {
    if *state == on {
        return;
    }
    *state = on;
    let slash = if on { "" } else { "/" };
    output.push_str(&format!("<{slash}{tag}>"));
}

fn close_tags(open: &OpenTags, output: &mut String) {
    let states = [open.underline, open.bold, open.italic];
    let tags = [SUBRIP_UNDERLINE_TAG, SUBRIP_BOLD_TAG, SUBRIP_ITALIC_TAG];
    for (is_open, tag) in states.into_iter().zip(tags) {
        if is_open {
            output.push_str(&format!("</{tag}>"));
        }
    }
}

/// The text without SubRip's tags, to tell whether anything is left to show.
fn strip_tags(text: &str) -> String {
    KEPT_TAGS.iter().fold(text.to_owned(), |text, tag| {
        text.replace(&format!("<{tag}>"), "")
            .replace(&format!("</{tag}>"), "")
    })
}

/// VIDEO-07: WebVTT's cues; its header, notes, styles and regions are not subtitles.
fn webvtt_to_subrip(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let cues: Vec<Cue> = lines
        .split(|line| line.trim().is_empty())
        .filter_map(webvtt_cue)
        .collect();
    write_subrip(&cues)
}

/// A block is a cue when its first or second line, after an identifier, holds the timings.
fn webvtt_cue(block: &[&str]) -> Option<Cue> {
    let first = block.first()?;
    let is_other_block = WEBVTT_OTHER_BLOCKS
        .iter()
        .any(|keyword| first.starts_with(keyword));
    if is_other_block {
        return None;
    }
    let timing_position = block
        .iter()
        .take(2)
        .position(|line| line.contains(TIMING_ARROW))?;
    let (start, end) = block[timing_position].split_once(TIMING_ARROW)?;
    let end = end.split_whitespace().next()?;
    let payload = block[timing_position + 1..].join("\n");
    let text = webvtt_text(&payload);
    if strip_tags(&text).trim().is_empty() {
        return None;
    }
    Some(Cue {
        start: webvtt_clock(start)?,
        end: webvtt_clock(end)?,
        text,
    })
}

/// `00:01.500` or `00:00:01.500`.
fn webvtt_clock(clock: &str) -> Option<u64> {
    let (whole, fraction) = clock.trim().split_once(WEBVTT_MILLISECONDS_SEPARATOR)?;
    let fields: Vec<u64> = whole
        .split(CLOCK_SEPARATOR)
        .map(|field| field.parse().ok())
        .collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match fields.as_slice() {
        [minutes, seconds] => (0, *minutes, *seconds),
        [hours, minutes, seconds] => (*hours, *minutes, *seconds),
        _ => return None,
    };
    Some(
        hours * MILLISECONDS_PER_HOUR
            + minutes * MILLISECONDS_PER_MINUTE
            + seconds * MILLISECONDS_PER_SECOND
            + fraction_milliseconds(fraction)?,
    )
}

/// VIDEO-07: a cue's text as SubRip: italic, bold and underline stay, without their classes;
/// voices, classes, languages and inline timings lose their tags; ruby text goes; character
/// references become their characters.
fn webvtt_text(payload: &str) -> String {
    let mut output = String::new();
    let mut rest = payload;
    while let Some(start) = rest.find(WEBVTT_TAG_START) {
        let Some(length) = rest[start..].find(WEBVTT_TAG_END) else {
            break;
        };
        output.push_str(&rest[..start]);
        let tag = &rest[start + 1..start + length];
        rest = &rest[start + length + 1..];
        let is_closing = tag.starts_with(WEBVTT_CLOSING_TAG);
        let name = tag
            .trim_start_matches(WEBVTT_CLOSING_TAG)
            .split(WEBVTT_TAG_NAME_ENDS)
            .next()
            .unwrap_or_default();
        if name == WEBVTT_RUBY_TEXT_TAG && !is_closing {
            let ruby_end = rest
                .find(WEBVTT_RUBY_TEXT_END)
                .map_or(rest.len(), |position| position + WEBVTT_RUBY_TEXT_END.len());
            rest = &rest[ruby_end..];
            continue;
        }
        if KEPT_TAGS.contains(&name) {
            let slash = if is_closing { "/" } else { "" };
            output.push_str(&format!("<{slash}{name}>"));
        }
    }
    output.push_str(rest);
    WEBVTT_REFERENCES
        .iter()
        .fold(output, |text, (reference, character)| {
            text.replace(reference, character)
        })
}

/// Numbered cues, each ending with a blank line, as `mkvextract` writes SubRip.
pub(crate) fn write_subrip(cues: &[Cue]) -> String {
    cues.iter()
        .enumerate()
        .map(|(position, cue)| {
            format!(
                "{}\n{} {TIMING_ARROW} {}\n{}\n\n",
                position + 1,
                subrip_clock(cue.start),
                subrip_clock(cue.end),
                cue.text
            )
        })
        .collect()
}

fn subrip_clock(milliseconds: u64) -> String {
    let hours = milliseconds / MILLISECONDS_PER_HOUR;
    let minutes = milliseconds % MILLISECONDS_PER_HOUR / MILLISECONDS_PER_MINUTE;
    let seconds = milliseconds % MILLISECONDS_PER_MINUTE / MILLISECONDS_PER_SECOND;
    let rest = milliseconds % MILLISECONDS_PER_SECOND;
    format!("{hours:02}:{minutes:02}:{seconds:02}{MILLISECONDS_SEPARATOR}{rest:03}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VIDEO-07: events in the Matroska layout, out of order, with commas, breaks, italic and
    /// bold, a drawing, an event of tags only and a repeat.
    #[test]
    fn ass_events_become_subrip() {
        let ass = "[Script Info]\nScriptType: v4.00+\n\n[Events]\n\
            Format: Layer, Start, End, Style, Text\n\
            Dialogue: 0,0:00:03.50,0:00:05.00,Default,,0,0,0,,Second, with a comma\\Nand a break\n\
            Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\i1}First{\\i0} line\n\
            Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{\\i1}First{\\i0} line\n\
            Dialogue: 0,0:00:06.00,0:00:07.00,Sign,,0,0,0,,{\\p1}m 0 0 l 10 0 10 10{\\p0}\n\
            Dialogue: 0,0:00:06.00,0:00:07.00,Sign,,0,0,0,,{\\pos(10,10)\\b700}Loud\\hsign\n\
            Dialogue: 0,0:00:08.00,0:00:09.00,Default,,0,0,0,,{\\fad(200,200)}\n\
            Dialogue: 1,0:01:02.5,1:02:03.05,Default,,0,0,0,,{\\u1\\iclip(0,0,1,1)}Under\n";
        let expected = "1\n00:00:01,000 --> 00:00:02,000\n<i>First</i> line\n\n\
            2\n00:00:03,500 --> 00:00:05,000\nSecond, with a comma\nand a break\n\n\
            3\n00:00:06,000 --> 00:00:07,000\n<b>Loud\u{a0}sign</b>\n\n\
            4\n00:01:02,500 --> 01:02:03,050\n<u>Under</u>\n\n";
        assert_eq!(to_subrip(TrackFormat::Ass, ass), expected);
    }

    /// VIDEO-07: SSA events, which `mkvextract` writes with `Marked=` first.
    #[test]
    fn ssa_events_become_subrip() {
        let ssa = "[Events]\nFormat: Marked, Start, End, Style, Name, MarginL, MarginR, \
            MarginV, Effect, Text\n\
            Dialogue: Marked=0,0:00:01.00,0:00:02.00,Default,,0000,0000,0000,,Bună ziua!\n";
        let expected = "1\n00:00:01,000 --> 00:00:02,000\nBună ziua!\n\n";
        assert_eq!(to_subrip(TrackFormat::Ssa, ssa), expected);
    }

    /// VIDEO-07: cues with and without identifiers, hours or settings; the header, notes and
    /// styles are left out, and so is a cue with nothing to show.
    #[test]
    fn webvtt_cues_become_subrip() {
        let webvtt = "WEBVTT\n\nNOTE a comment\n\nSTYLE\n::cue { color: yellow }\n\n\
            cue-one\n00:01.000 --> 00:02.000 align:start\n\
            <i.loud>Hello</i> &amp; <c.loud>welcome</c>\n\n\
            00:00:03.000 --> 00:00:04.500\n<v Ana>Bună ziua!</v>\nsecond line\n\n\
            00:00:05.000 --> 00:00:06.000\n<ruby>漢<rt>kan</rt></ruby> &lt;3 <00:00:05.500>later\n\n\
            00:00:07.000 --> 00:00:08.000\n<c></c>\n";
        let expected = "1\n00:00:01,000 --> 00:00:02,000\n<i>Hello</i> & welcome\n\n\
            2\n00:00:03,000 --> 00:00:04,500\nBună ziua!\nsecond line\n\n\
            3\n00:00:05,000 --> 00:00:06,000\n漢 <3 later\n\n";
        assert_eq!(to_subrip(TrackFormat::WebVtt, webvtt), expected);
    }

    #[test]
    fn subrip_comes_back_as_it_is() {
        let subrip = "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n";
        assert_eq!(to_subrip(TrackFormat::SubRip, subrip), subrip);
    }
}
