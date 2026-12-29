//! Lyrics: Spotify's own (through the playback session), then LRCLIB.
use crate::queue::Item;
use serde_json::Value;

/// A word of a line, or a syllable where the lyrics time those.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    /// Where it starts in the line's text, in bytes. It runs up to the next one.
    pub at: usize,
    /// When it starts, in ms.
    pub t: u32,
    /// When it ends, if the lyrics say so. Otherwise it lasts until the next one.
    pub end: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    /// Start time in ms, when the lyrics are synced.
    pub t: Option<u32>,
    pub text: String,
    /// When each word is sung, for lyrics timed word by word. Empty when only
    /// the line's own start is known.
    pub words: Vec<Word>,
}

impl Line {
    /// When word `i` has been sung: as it says, or once the next one starts.
    /// One followed by a pause, or by the next line at `until`, gets about as
    /// long as it takes to sing.
    pub fn word_end(&self, i: usize, until: u32) -> u32 {
        let word = &self.words[i];
        if let Some(end) = word.end {
            return end;
        }
        let next = self.words.get(i + 1);
        let letters = self.text[word.at..next.map_or(self.text.len(), |n| n.at)].trim().chars().count().min(14) as u32;
        match next {
            Some(next) => next.t.min(word.t + 500 + letters * 130),
            None => until.min(word.t + 200 + letters * 90),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Lyrics {
    pub lines: Vec<Line>,
    /// "Spotify" or "LRCLIB"; empty when nothing was found.
    pub source: String,
}

/// The light moves on to a line this long before it starts, in ms, so it
/// lands as the line is sung.
pub const LEAD_MS: u32 = 250;
/// The least of that, when the line before is sung until then.
const LEAD_LEAST: u32 = 90;

impl Lyrics {
    pub fn synced(&self) -> bool {
        self.lines.iter().any(|l| l.t.is_some())
    }

    /// The line playing at `position_ms`, `LEAD_MS` early.
    pub fn active(&self, position_ms: u32) -> Option<usize> {
        (0..self.lines.len()).rev().find(|i| self.starts(*i).is_some_and(|start| start <= position_ms))
    }

    /// When the light moves on to line `i`: `LEAD_MS` early, unless the last
    /// word of the line before is still being sung. That one is waited for,
    /// if not to the very end.
    pub fn starts(&self, i: usize) -> Option<u32> {
        let t = self.lines[i].t?;
        let early = t.saturating_sub(LEAD_MS);
        let before = self.lines[..i].iter().rev().find(|l| l.t.is_some());
        let sung = before.and_then(|l| l.words.len().checked_sub(1).map(|last| l.word_end(last, t)));
        Some(sung.map_or(early, |end| end.clamp(early, early.max(t.saturating_sub(LEAD_LEAST)))))
    }

    /// Lines whose words are timed start with the first of them. The two
    /// times come from different places, and can be half a second apart.
    pub fn in_step(&self) -> Lyrics {
        let mut lyrics = self.clone();
        for i in 0..lyrics.lines.len() {
            let Some(first) = lyrics.lines[i].words.first().map(|w| w.t).filter(|_| lyrics.lines[i].t.is_some()) else { continue };
            let after = lyrics.lines[..i].iter().rev().find_map(|l| l.t).unwrap_or(0);
            let before = lyrics.lines[i + 1..].iter().find_map(|l| l.t).unwrap_or(u32::MAX);
            lyrics.lines[i].t = Some(first.min(before).max(after));
        }
        lyrics
    }

    /// The same lyrics, `by` ms later in the song, or earlier below 0. None
    /// starts before the song does.
    pub fn moved(&self, by: i32) -> Lyrics {
        let mut moved = self.clone();
        for line in &mut moved.lines {
            let words = line.words.iter_mut().flat_map(|w| [Some(&mut w.t), w.end.as_mut()]);
            for t in [line.t.as_mut()].into_iter().chain(words).flatten() {
                *t = t.saturating_add_signed(by);
            }
        }
        moved
    }
}

/// Word times that can be used: in order, and more than the line's own start
/// (a single time for several words says nothing about each).
fn usable(words: Vec<Word>, text: &str) -> Vec<Word> {
    let ordered = words.iter().flat_map(|w| [Some(w.t), w.end]).flatten().is_sorted();
    if ordered && (words.len() > 1 || !text.trim().contains(char::is_whitespace)) {
        words
    } else {
        Vec::new()
    }
}

/// Spotify's color-lyrics JSON.
pub fn parse_spotify(raw: &str) -> Vec<Line> {
    let Ok(data) = serde_json::from_str::<Value>(raw) else { return Vec::new() };
    let lyrics = &data["lyrics"];
    // Lyrics timed by syllable have line times as well.
    let synced = matches!(lyrics["syncType"].as_str(), Some("LINE_SYNCED" | "SYLLABLE_SYNCED"));
    let Some(lines) = lyrics["lines"].as_array() else { return Vec::new() };
    lines
        .iter()
        .map(|l| {
            let t = number(&l["startTimeMs"]).filter(|_| synced);
            let text = l["words"].as_str().unwrap_or_default().to_string();
            let words = t.and_then(|_| syllables(l, &text)).unwrap_or_default();
            Line { t, text, words }
        })
        .collect()
}

/// A number that may be sent as text.
fn number(v: &Value) -> Option<u32> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())?.try_into().ok()
}

/// The word times in a line's `syllables`: each has a start, and how many
/// characters it covers or its text. That much isn't documented, so none are
/// used unless they add up to the whole line.
fn syllables(line: &Value, text: &str) -> Option<Vec<Word>> {
    let mut counts = Vec::new();
    let mut words = Vec::new();
    for s in line["syllables"].as_array()? {
        let t = number(&s["startTimeMs"])?;
        let count = match ["text", "word", "words", "chars"].iter().find_map(|k| s[*k].as_str()) {
            Some(part) => part.chars().filter(|c| !c.is_whitespace()).count(),
            None => number(&s["numChars"]).or_else(|| number(&s["length"]))? as usize,
        };
        if count > 0 {
            counts.push(count);
            words.push(Word { at: 0, t, end: number(&s["endTimeMs"]).filter(|end| *end > t) });
        }
    }
    for (word, at) in words.iter_mut().zip(pieces(text, &counts)?) {
        word.at = at;
    }
    if let Some(last) = words.last_mut() {
        last.end = last.end.or(number(&line["endTimeMs"]).filter(|end| *end > last.t));
    }
    Some(usable(words, text))
}

/// The byte each piece of `text` starts at, given how long the pieces are.
/// They may be counted in characters, in UTF-16 units or without the spaces:
/// whichever adds up to the whole text.
fn pieces(text: &str, counts: &[usize]) -> Option<Vec<usize>> {
    let ways: [fn(char) -> usize; 3] = [|_| 1, char::len_utf16, |c| usize::from(!c.is_whitespace())];
    let total: usize = counts.iter().sum();
    let length = ways.into_iter().find(|way| text.chars().map(way).sum::<usize>() == total)?;
    let mut rest = text;
    let mut starts = Vec::new();
    for count in counts {
        // A space before a word isn't part of it.
        starts.push(text.len() - rest.trim_start().len());
        let mut taken = 0;
        while taken < *count {
            let c = rest.chars().next()?;
            taken += length(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    Some(starts)
}

/// A time such as `[mm:ss.xx]` at the start of `s`, in ms, and what follows it.
fn stamp(s: &str, open: char, close: char) -> Option<(u32, &str)> {
    let (time, rest) = s.strip_prefix(open)?.split_once(close)?;
    let (m, s) = time.trim().split_once(':')?;
    let (m, s): (u32, f64) = (m.parse().ok()?, s.parse().ok()?);
    (s >= 0.0).then(|| (((m as f64 * 60.0 + s) * 1000.0).round() as u32, rest))
}

/// LRC: `[mm:ss.xx] text` lines, in the order they're sung. A line sung more
/// than once can have several times, and `<mm:ss.xx>` marks in it time its
/// words. Tags like `[ar:…]` are left out.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim_start_matches('\u{feff}').trim();
        let mut times = Vec::new();
        while let Some((t, after)) = stamp(rest, '[', ']') {
            times.push(t);
            rest = after.trim_start();
        }
        let Some(&first) = times.first() else { continue };
        let (mut text, words) = marked_words(rest, first);
        if text.is_empty() {
            text = "♪".into();
        }
        for t in times {
            // The marks are for the first time; the others are as far apart.
            let moved = |ms: u32| ms.saturating_add(t).saturating_sub(first);
            let words = words.iter().map(|w| Word { at: w.at, t: moved(w.t), end: w.end.map(moved) }).collect();
            lines.push(Line { t: Some(t), text: text.clone(), words });
        }
    }
    lines.sort_by_key(|l| l.t);
    lines
}

/// The text of a line without its `<mm:ss.xx>` marks, and the words they
/// time. Text before the first mark starts with the line, at `start`; a mark
/// with no text after it is where the word before ends.
fn marked_words(line: &str, start: u32) -> (String, Vec<Word>) {
    let mut text = String::new();
    let mut words: Vec<Word> = Vec::new();
    let (mut rest, mut t, mut marks) = (line, start, 0);
    loop {
        let mark = rest.match_indices('<').find_map(|(i, _)| stamp(&rest[i..], '<', '>').map(|(t, after)| (i, t, after)));
        let piece = mark.map_or(rest, |(i, ..)| &rest[..i]);
        // Marks come with or without spaces round them: one between words is enough.
        if piece.starts_with(char::is_whitespace) && !text.is_empty() && !text.ends_with(' ') {
            text.push(' ');
        }
        if !piece.trim().is_empty() {
            words.push(Word { at: text.len(), t, end: None });
            text.push_str(piece.trim());
            if piece.ends_with(char::is_whitespace) {
                text.push(' ');
            }
        } else if let Some(word) = words.last_mut() {
            word.end = word.end.or(Some(t));
        }
        let Some((_, at, after)) = mark else { break };
        (rest, t, marks) = (after, at, marks + 1);
    }
    text.truncate(text.trim_end().len());
    let words = if marks > 0 { usable(words, &text) } else { Vec::new() };
    (text, words)
}

/// LRCLIB asks apps to say who they are.
#[cfg(not(test))]
pub const AGENT: &str = "Spotidwid (https://github.com/mdwidaar06/Spotidwust)";
#[cfg(test)]
pub const AGENT: &str = "lyrics-check";

/// LRCLIB's best match for a song (synced when it has them, else plain).
pub async fn lrclib(http: &reqwest::Client, item: &Item) -> anyhow::Result<Vec<Line>> {
    let q = [
        ("track_name", item.name.clone()),
        ("artist_name", item.artists.first().map(|a| a.name.clone()).unwrap_or_default()),
        ("album_name", item.album.as_ref().map(|a| a.name.clone()).unwrap_or_default()),
        ("duration", (item.duration_ms / 1000).to_string()),
    ];
    let response = http
        .get("https://lrclib.net/api/get")
        .query(&q)
        .header("User-Agent", AGENT)
        .send()
        .await?;
    if !response.status().is_success() {
        return Ok(Vec::new());
    }
    let data: Value = response.json().await?;
    if let Some(synced) = data["syncedLyrics"].as_str().filter(|s| !s.is_empty()) {
        return Ok(parse_lrc(synced));
    }
    Ok(data["plainLyrics"]
        .as_str()
        .map(|p| p.lines().map(|text| Line { text: text.to_string(), ..Line::default() }).collect())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(t: u32, text: &str) -> Line {
        Line { t: Some(t), text: text.into(), words: Vec::new() }
    }

    /// Each word with its text: (text, start, end).
    fn words(line: &Line) -> Vec<(&str, u32, Option<u32>)> {
        let ends = line.words.iter().skip(1).map(|w| w.at).chain([line.text.len()]);
        line.words.iter().zip(ends).map(|(w, end)| (&line.text[w.at..end], w.t, w.end)).collect()
    }

    #[test]
    fn parses_lrc() {
        let lines = parse_lrc("[00:01.50] Hello\n[01:02.00]\nnot a line");
        assert_eq!(lines, vec![line(1500, "Hello"), line(62000, "♪")]);
    }

    #[test]
    fn lrc_tags_are_not_lines() {
        let lines = parse_lrc("\u{feff}[ar:Someone]\r\n[ti:A song]\r\n[length:03:20]\r\n[offset:+100]\r\n\r\n[00:01.00]One\r\n[by:x] y\r\n[00:02]Two\r\n");
        assert_eq!(lines, vec![line(1000, "One"), line(2000, "Two")]);
    }

    #[test]
    fn a_line_sung_again_has_several_times() {
        let lines = parse_lrc("[00:10.00][01:10.00] Chorus\n[00:05.00] Verse\n[00:40.00] Bridge [x2]");
        assert_eq!(lines, vec![line(5000, "Verse"), line(10_000, "Chorus"), line(40_000, "Bridge [x2]"), line(70_000, "Chorus")]);
    }

    #[test]
    fn lrc_words_have_their_own_times() {
        let lines = parse_lrc("[00:12.00] <00:12.00> Hello <00:12.50> world\n[00:14.00]<00:14.10>Won<00:14.30>der<00:14.50>ful <00:15.00>day<00:15.80>");
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(words(&lines[0]), [("Hello ", 12_000, None), ("world", 12_500, None)]);
        // Syllables, and a last mark that says when the line ends.
        assert_eq!(lines[1].text, "Wonderful day");
        assert_eq!(words(&lines[1]), [("Won", 14_100, None), ("der", 14_300, None), ("ful ", 14_500, None), ("day", 15_000, Some(15_800))]);
    }

    #[test]
    fn lrc_words_can_end_before_the_next() {
        let lines = parse_lrc("[00:01.00] Oh<00:02.00> <00:03.00>no, <00:04.00>I <3 you");
        assert_eq!(lines[0].text, "Oh no, I <3 you");
        assert_eq!(words(&lines[0]), [("Oh ", 1000, Some(2000)), ("no, ", 3000, None), ("I <3 you", 4000, None)]);
    }

    #[test]
    fn a_chorus_takes_its_words_along() {
        let lines = parse_lrc("[00:10.00][01:10.00] <00:10.20> La <00:10.60> la <00:11.00>");
        assert_eq!(lines[1].t, Some(70_000));
        assert_eq!(words(&lines[1]), [("La ", 70_200, None), ("la", 70_600, Some(71_000))]);
    }

    #[test]
    fn lrc_word_times_that_say_nothing_are_dropped() {
        // One mark for the whole line, marks that run backwards, and none at all.
        let lines = parse_lrc("[00:01.00] <00:01.00> All of it\n[00:02.00] <00:03.00> Not <00:02.00> this\n[00:04.00] <00:04.00>");
        assert_eq!(lines, vec![line(1000, "All of it"), line(2000, "Not this"), line(4000, "♪")]);
        // A line of one word needs no more than one.
        assert_eq!(words(&parse_lrc("[00:01.00] <00:01.20> Hey")[0]), [("Hey", 1200, None)]);
    }

    #[test]
    fn they_can_be_moved_earlier_or_later() {
        let sung = Line { words: vec![Word { at: 0, t: 1000, end: Some(1400) }, Word { at: 4, t: 1500, end: None }], ..line(1000, "One two") };
        let untimed = Line { t: None, text: "Three".into(), words: Vec::new() };
        let lyrics = Lyrics { lines: vec![sung, untimed, line(3000, "Four")], source: "LRCLIB".into() };
        let times = |l: &Lyrics| (l.lines.iter().map(|l| l.t).collect::<Vec<_>>(), l.lines[0].words.iter().map(|w| (w.t, w.end)).collect::<Vec<_>>());
        assert_eq!(lyrics.moved(0), lyrics);
        assert_eq!(times(&lyrics.moved(500)), (vec![Some(1500), None, Some(3500)], vec![(1500, Some(1900)), (2000, None)]));
        // Nothing starts before the song does.
        assert_eq!(times(&lyrics.moved(-1200)), (vec![Some(0), None, Some(1800)], vec![(0, Some(200)), (300, None)]));
        assert_eq!((lyrics.active(3000), lyrics.moved(500).active(3000), lyrics.moved(-500).active(2400)), (Some(2), Some(0), Some(2)));
    }

    #[test]
    fn a_line_waits_for_the_last_word_of_the_one_before() {
        let sung = |end| Line { words: vec![Word { at: 0, t: 1000, end: None }, Word { at: 4, t: 2500, end }], ..line(1000, "One two") };
        let starts = |end| Lyrics { lines: vec![sung(end), line(3000, "Three")], ..Lyrics::default() }.starts(1);
        assert_eq!([Some(2600), Some(2800), Some(2990), Some(3400)].map(starts), [2750, 2800, 2910, 2910].map(Some));
        assert_eq!(starts(None), Some(2910), "2500 and three letters");
        assert_eq!(Lyrics { lines: vec![line(1000, "One"), line(3000, "Two")], ..Lyrics::default() }.starts(1), Some(2750));
        // A word before a pause doesn't take all of it.
        assert_eq!((sung(None).word_end(0, 9000), sung(None).word_end(1, 2600)), (1890, 2600));
    }

    #[test]
    fn a_line_starts_with_its_first_word() {
        let words = |t| vec![Word { at: 0, t, end: None }, Word { at: 4, t: t + 300, end: None }];
        let lines = [(1000, 1400), (3000, 2700), (3100, 3900), (3500, 3400)].map(|(t, first)| Line { words: words(first), ..line(t, "One two") });
        let lyrics = Lyrics { lines: lines.into_iter().chain([line(5000, "Three")]).collect(), ..Lyrics::default() }.in_step();
        assert_eq!(lyrics.lines.iter().map(|l| l.t.unwrap()).collect::<Vec<_>>(), [1400, 2700, 3500, 3500, 5000], "but never before the one above it");
    }

    #[test]
    fn parses_spotify_json() {
        let raw = r#"{"lyrics":{"syncType":"LINE_SYNCED","lines":[{"startTimeMs":"1000","words":"One"},{"startTimeMs":"3000","words":"Two"}]}}"#;
        let lyrics = Lyrics { lines: parse_spotify(raw), source: "Spotify".into() };
        assert!(lyrics.synced());
        assert_eq!(lyrics.active(0), None);
        assert_eq!(lyrics.active(2900), Some(1));
        assert!(!Lyrics { lines: parse_spotify(&raw.replace("LINE_SYNCED", "UNSYNCED")), ..Lyrics::default() }.synced());
    }

    /// A line of Spotify's syllable-synced lyrics.
    fn spotify_line(text: &str, syllables: &str) -> Line {
        let raw = format!(r#"{{"lyrics":{{"syncType":"SYLLABLE_SYNCED","lines":[{{"startTimeMs":"1000","endTimeMs":"0","words":"{text}","syllables":{syllables}}}]}}}}"#);
        parse_spotify(&raw).remove(0)
    }

    #[test]
    fn spotify_syllables_time_the_words() {
        let expected = [("Hello ", 1000, None), ("wor", 1500, None), ("ld", 1800, None)];
        // Counted with the space, before or after it, or without it; numbers or text.
        for syllables in [
            r#"[{"startTimeMs":"1000","numChars":"6"},{"startTimeMs":"1500","numChars":"3"},{"startTimeMs":"1800","numChars":"2"}]"#,
            r#"[{"startTimeMs":1000,"numChars":5},{"startTimeMs":1500,"numChars":4},{"startTimeMs":1800,"numChars":2}]"#,
            r#"[{"startTimeMs":1000,"numChars":5},{"startTimeMs":1500,"numChars":3},{"startTimeMs":1800,"numChars":2}]"#,
            r#"[{"startTimeMs":1000,"text":"Hello "},{"startTimeMs":1500,"text":"wor"},{"startTimeMs":1800,"text":"ld"}]"#,
        ] {
            assert_eq!(words(&spotify_line("Hello world", syllables)), expected, "{syllables}");
        }
        let ends = r#"[{"startTimeMs":1000,"numChars":3,"endTimeMs":1200},{"startTimeMs":1500,"numChars":2,"endTimeMs":"1900"}]"#;
        assert_eq!(words(&spotify_line("Oh 😀", ends)), [("Oh ", 1000, Some(1200)), ("😀", 1500, Some(1900))]);
    }

    #[test]
    fn spotify_syllables_that_make_no_sense_leave_the_line_times() {
        for syllables in [
            "null",
            "[]",
            r#"["Hello", "world"]"#,
            r#"[{"startTimeMs":"soon","numChars":6},{"startTimeMs":"1500","numChars":5}]"#,
            r#"[{"startTimeMs":"1000"},{"startTimeMs":"1500"}]"#,
            r#"[{"startTimeMs":"1000","numChars":6},{"startTimeMs":"1500","numChars":50}]"#,
            r#"[{"startTimeMs":"1500","numChars":6},{"startTimeMs":"1000","numChars":5}]"#,
        ] {
            assert_eq!(spotify_line("Hello world", syllables), line(1000, "Hello world"), "{syllables}");
        }
    }
}
