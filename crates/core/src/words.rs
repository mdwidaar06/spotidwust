//! When each word is sung, from LRCLIB's word-timed lyrics. They are other
//! people's work and often made for another cut of a song, so nothing is taken
//! on trust: the lines in use (Spotify's own, mostly) say when each line is
//! sung, and words are only added to a line whose text and time they match.
//! Every other line stays as it is and lights up as a whole.
use crate::lyrics::{Line, Word};
use crate::queue::Item;
use serde_json::Value;

/// A word, or part of one, as a lyrics file times it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sung {
    pub text: String,
    pub t: u32,
    pub end: Option<u32>,
}

/// How far apart the two may be before the recordings are lined up, in ms,
/// how far a line may be off after that, and how much is left as it is.
const REACH: i64 = 4000;
const CLOSE: i64 = 600;
const SMALL: i64 = 200;
/// Fewer lines than this say nothing about whether two recordings match.
const FEWEST: usize = 4;
/// Songs further apart in length than this, in seconds, aren't the same.
const SAME_LENGTH: f64 = 4.0;

/// The words of a "Lyricsfile", YAML as LRCLIB writes it. Only that much YAML
/// is read: anything unexpected in it gives none at all.
pub fn parse(file: &str) -> Option<Vec<Vec<Sung>>> {
    #[derive(Default)]
    struct Entry {
        text: Option<String>,
        start: Option<u32>,
        end: Option<u32>,
    }
    let mut lines: Vec<(Entry, Vec<Entry>)> = Vec::new();
    let mut inside = false;
    // Where the dash of a line is; those of its words are further in.
    let mut dash = None;
    for raw in file.lines() {
        let content = raw.trim_start();
        let indent = raw.len() - content.len();
        if content.is_empty() {
            continue;
        }
        if indent == 0 && !content.starts_with("- ") {
            inside = content.trim_end() == "lines:";
            continue;
        }
        if !inside {
            continue;
        }
        let (mut pair, mut at) = (content, indent);
        if let Some(rest) = content.strip_prefix("- ") {
            let first = *dash.get_or_insert(indent);
            if indent <= first {
                lines.push(Default::default());
            } else {
                lines.last_mut()?.1.push(Entry::default());
            }
            pair = rest.trim_start();
            at = raw.len() - pair.len();
        }
        let (key, value) = pair.split_once(':')?;
        let line = lines.last_mut()?;
        let entry = if at <= dash? + 2 { &mut line.0 } else { line.1.last_mut()? };
        let number = || value.trim().parse::<f64>().ok().map(|ms| ms.max(0.0).round() as u32);
        match key {
            "text" => entry.text = Some(scalar(value)?),
            "start_ms" => entry.start = Some(number()?),
            "end_ms" => entry.end = number(),
            _ => {}
        }
    }
    let line = |(line, words): (Entry, Vec<Entry>)| {
        let mut sung = words.into_iter().map(|w| Some(Sung { t: w.start?, end: w.end.filter(|end| Some(*end) > w.start), text: w.text? })).collect::<Option<Vec<_>>>()?;
        if let Some(last) = sung.last_mut() {
            last.end = last.end.or(line.end.filter(|end| *end > last.t));
        }
        Some(sung)
    };
    lines.into_iter().map(line).collect()
}

/// A piece of text in YAML: bare, or in quotes of either kind, on one line.
fn scalar(value: &str) -> Option<String> {
    // What's between the quotes may end in spaces, which count.
    let value = value.trim();
    if let Some(inside) = value.strip_prefix('\'') {
        return inside.strip_suffix('\'').map(|s| s.replace("''", "'"));
    }
    if value.starts_with('"') {
        return serde_json::from_str(value).ok();
    }
    (!value.starts_with(['|', '>', '&', '*', '!', '{', '['])).then(|| value.to_string())
}

/// The letters and digits of `text`, in lower case, and the byte each is from.
/// Lyrics differ in commas and capitals, not in these.
fn letters(text: &str) -> Vec<(char, usize)> {
    text.char_indices().filter(|(_, c)| c.is_alphanumeric()).flat_map(|(at, c)| c.to_lowercase().map(move |c| (c, at))).collect()
}

fn median(mut of: Vec<i64>) -> Option<i64> {
    of.sort_unstable();
    of.get(of.len() / 2).copied()
}

/// Whether the words are only spread evenly over their lines: made up, not heard.
fn made_up(lines: &[Vec<Sung>]) -> bool {
    let mut spreads: Vec<f64> = Vec::new();
    for line in lines.iter().filter(|line| line.len() >= 5) {
        let gaps: Vec<f64> = line.windows(2).map(|w| f64::from(w[1].t) - f64::from(w[0].t)).collect();
        let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
        if mean > 0.0 {
            spreads.push((gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64).sqrt() / mean);
        }
    }
    spreads.sort_by(f64::total_cmp);
    spreads.get(spreads.len() / 2).is_some_and(|middle| *middle < 0.12)
}

/// The words of a line written a little differently from how they were timed:
/// "goin'" for "going", or one left out. Most must be the same, the first
/// among them; one that isn't there is lit along with the one before it.
fn nearly(text: &str, sung: &[&Sung]) -> Option<Vec<Word>> {
    let plain = |text: &str| -> Vec<char> { letters(text).into_iter().map(|(c, _)| c).collect() };
    let alike = |a: &[char], b: &[char]| a == b || (a.len() > 2 && b.len() > 2 && a[..3] == b[..3]);
    let mut from = 0;
    let ours: Vec<(usize, Vec<char>)> = text
        .split_whitespace()
        .filter_map(|word| {
            let at = from + text[from..].find(word)?;
            from = at + word.len();
            Some((at, plain(word))).filter(|(_, word)| !word.is_empty())
        })
        .collect();
    let theirs: Vec<Vec<char>> = sung.iter().map(|s| plain(&s.text)).collect();
    // The longest run of words that are in both, in the same order.
    let mut most = vec![vec![0usize; theirs.len() + 1]; ours.len() + 1];
    for i in (0..ours.len()).rev() {
        for j in (0..theirs.len()).rev() {
            most[i][j] = if alike(&ours[i].1, &theirs[j]) { most[i + 1][j + 1] + 1 } else { most[i + 1][j].max(most[i][j + 1]) };
        }
    }
    let both = most[0][0];
    // Pieces of words, or a line of a few words, prove too little.
    if both < 3 || both * 4 < ours.len() * 3 || both * 4 < theirs.len() * 3 {
        return None;
    }
    let (mut i, mut j, mut words) = (0, 0, Vec::new());
    while i < ours.len() && j < theirs.len() {
        if alike(&ours[i].1, &theirs[j]) {
            words.push(Word { at: ours[i].0, t: sung[j].t, end: sung[j].end });
            (i, j) = (i + 1, j + 1);
        } else if most[i + 1][j] >= most[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    (words[0].at == ours[0].0 && words.is_sorted_by_key(|w| w.t)).then_some(words)
}

/// `lines` with the words' times where they fit, and how many lines have
/// them. None if this isn't the same recording, or not a real timing.
pub fn fit(lines: &[Line], sung: &[Vec<Sung>]) -> Option<(Vec<Line>, usize)> {
    if made_up(sung) {
        return None;
    }
    // All that is sung, one letter after the other, and where each piece begins in it.
    let mut stream: Vec<char> = Vec::new();
    let mut pieces: Vec<(usize, &Sung)> = Vec::new();
    for piece in sung.iter().flatten() {
        let from = stream.len();
        stream.extend(letters(&piece.text).into_iter().map(|(c, _)| c));
        if stream.len() > from {
            pieces.push((from, piece));
        }
    }
    let ends = |at: usize| at == stream.len() || pieces.binary_search_by_key(&at, |p| p.0).is_ok();
    // Where each line could be: from which piece to which.
    let texts: Vec<Vec<(char, usize)>> = lines.iter().map(|l| if l.t.is_some() { letters(&l.text) } else { Vec::new() }).collect();
    let places = |text: &[(char, usize)]| -> Vec<(usize, usize)> {
        if text.is_empty() {
            return Vec::new();
        }
        let fits = |from: usize| stream[from..].len() >= text.len() && stream[from..].iter().zip(text).all(|(a, (b, _))| a == b) && ends(from + text.len());
        (0..pieces.len()).filter(|i| fits(pieces[*i].0)).map(|i| (i, pieces.partition_point(|p| p.0 < pieces[i].0 + text.len()))).collect()
    };
    let found: Vec<Vec<(usize, usize)>> = texts.iter().map(|text| places(text)).collect();
    let off = |line: usize, (from, _): (usize, usize)| i64::from(lines[line].t.unwrap_or(0)) - i64::from(pieces[from].1.t);
    let nearest = |line: usize, by: i64| found[line].iter().copied().min_by_key(|place| (off(line, *place) - by).abs());

    // Another cut starts earlier or later: by how much, the lines say together.
    let apart: Vec<i64> = (0..lines.len()).filter_map(|i| nearest(i, 0).map(|place| off(i, place))).filter(|by| by.abs() <= REACH).collect();
    let enough = FEWEST.max(texts.iter().filter(|t| !t.is_empty()).count() * 2 / 5);
    if apart.len() < enough {
        return None;
    }
    let by = median(apart)?;
    let shift = if by.abs() <= SMALL { 0 } else { by };

    let mut out = lines.to_vec();
    let mut count = 0;
    for (i, line) in out.iter_mut().enumerate() {
        let moved = |t: u32| (i64::from(t) + shift).max(0) as u32;
        let Some((from, to)) = nearest(i, by).filter(|place| (off(i, *place) - by).abs() <= CLOSE) else {
            let Some(start) = line.t.map(|t| i64::from(t) - by).filter(|_| !texts[i].is_empty()) else { continue };
            let until = lines[i + 1..].iter().find_map(|l| l.t).map_or(i64::MAX, |t| i64::from(t) - by);
            let near = |t: u32| (start - CLOSE..until).contains(&i64::from(t));
            let sung: Vec<&Sung> = pieces.iter().map(|p| p.1).filter(|p| near(p.t)).collect();
            if let Some(words) = nearly(&line.text, &sung).filter(|words| (i64::from(words[0].t) - start).abs() <= CLOSE) {
                line.words = words.into_iter().map(|w| Word { at: w.at, t: moved(w.t), end: w.end.map(moved) }).collect();
                count += 1;
            }
            continue;
        };
        let begin = pieces[from].0;
        let words: Vec<Word> = pieces[from..to].iter().map(|(at, piece)| Word { at: texts[i][at - begin].1, t: moved(piece.t), end: piece.end.map(moved) }).collect();
        if words.is_sorted_by_key(|w| w.t) && (words.len() > 1 || !line.text.trim().contains(char::is_whitespace)) {
            line.words = words;
            count += 1;
        }
    }
    (count >= enough).then_some((out, count))
}

/// The best fit among LRCLIB's answers.
fn best(lines: &[Line], item: &Item, answers: &[Value]) -> Option<(Vec<Line>, usize)> {
    let long = f64::from(item.duration_ms) / 1000.0;
    let same = |answer: &&Value| answer["hasWordSync"] == true && answer["duration"].as_f64().is_some_and(|d| (d - long).abs() <= SAME_LENGTH);
    // The same file is often there many times over.
    let mut seen: Vec<Vec<Vec<Sung>>> = Vec::new();
    let mut best: Option<(Vec<Line>, usize)> = None;
    for sung in answers.iter().filter(same).filter_map(|answer| parse(answer["lyricsfile"].as_str()?)) {
        if seen.contains(&sung) {
            continue;
        }
        if let Some(fitted) = fit(lines, &sung).filter(|(_, count)| best.as_ref().is_none_or(|(_, most)| count > most)) {
            best = Some(fitted);
        }
        seen.push(sung);
    }
    best
}

async fn ask(http: &reqwest::Client, what: &str, query: &[(&str, String)]) -> anyhow::Result<Value> {
    let response = http.get(format!("https://lrclib.net/api/{what}")).query(query).header("User-Agent", crate::lyrics::AGENT).timeout(std::time::Duration::from_secs(20)).send().await?;
    Ok(if response.status().is_success() { response.json().await? } else { Value::Null })
}

/// `lines` with the times of their words, if LRCLIB has any that fit.
pub async fn find(http: &reqwest::Client, item: &Item, lines: &[Line]) -> Option<Vec<Line>> {
    let sung = lines.iter().filter(|l| l.t.is_some() && l.text.chars().any(char::is_alphanumeric)).count();
    if sung < FEWEST {
        return None;
    }
    let mut query = vec![("track_name", item.name.clone()), ("artist_name", item.artists.first()?.name.clone())];
    // The best match is a small answer, and mostly enough. All of them are a big one.
    let mut by_length = query.clone();
    by_length.push(("duration", (item.duration_ms / 1000).to_string()));
    let first = ask(http, "get", &by_length).await.ok().and_then(|answer| best(lines, item, &[answer]));
    if let Some((lines, count)) = &first {
        if count * 4 >= sung * 3 {
            return Some(lines.clone());
        }
    }
    // "Song - Remastered 2011" is there as "Song" too.
    if let Some((name, _)) = item.name.split_once(" - ") {
        query[0].1 = name.to_string();
    }
    let all = ask(http, "search", &query).await.unwrap_or_default();
    let second = best(lines, item, all.as_array().map_or(&[], Vec::as_slice));
    first.into_iter().chain(second).max_by_key(|(_, count)| *count).map(|(lines, _)| lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "version: '1.0'\nmetadata:\n  title: 'lines:'\nlines:\n- text: Oh, I've gone\n  start_ms: 1000\n  end_ms: 2600\n  words:\n  - text: 'Oh, '\n    start_ms: 1010\n  - text: 'I''ve '\n    start_ms: 1300\n    end_ms: 1500\n  - text: gone\n    start_ms: 2100\n- text: No words\n  start_ms: 3000\nplain: |-\n  - text: not this\n";

    fn sung(words: &[(&str, u32)]) -> Vec<Sung> {
        words.iter().map(|(text, t)| Sung { text: format!("{text} "), t: *t, end: None }).collect()
    }

    fn line(t: u32, text: &str) -> Line {
        Line { t: Some(t), text: text.into(), words: Vec::new() }
    }

    /// Five lines, and their words as somebody timed them.
    fn song() -> (Vec<Line>, Vec<Vec<Sung>>) {
        let lines = vec![line(1000, "One, two three!"), line(3000, "Four five"), line(5000, "Six seven"), line(7000, "♪"), line(9000, "Eight nine"), line(11000, "Ten")];
        let words = vec![sung(&[("one", 1050), ("two", 1200), ("three", 1900)]), sung(&[("Four", 3010), ("five", 3900)]), sung(&[("six", 5020), ("seven", 5200)]), sung(&[("eight", 9000), ("nine", 9900)]), sung(&[("ten", 11050)])];
        (lines, words)
    }

    #[test]
    fn a_lyricsfile_is_read_and_anything_else_is_not() {
        let word = |text: &str, t, end| Sung { text: text.into(), t, end };
        assert_eq!(parse(FILE), Some(vec![vec![word("Oh, ", 1010, None), word("I've ", 1300, Some(1500)), word("gone", 2100, Some(2600))], Vec::new()]));
        // Further in, as other programs write it, and in the other quotes.
        let other = "lines:\n  - start_ms: 5\n    words:\n      - start_ms: 7\n        text: \"a \\\"b\\\"\"\n    text: x\n";
        assert_eq!(parse(other), Some(vec![vec![word("a \"b\"", 7, None)]]));
        for broken in ["lines:\n- text: |-\n    several\n", "lines:\n- text: 'open\n", "lines:\n- text: a\n  words:\n  - text: a\n", "lines:\n  text: a\n"] {
            assert_eq!(parse(broken), None, "{broken}");
        }
        assert_eq!(parse("nothing"), Some(Vec::new()));
    }

    #[test]
    fn words_go_to_the_lines_they_fit() {
        let (lines, words) = song();
        let (out, count) = fit(&lines, &words).unwrap();
        assert_eq!(count, 5);
        // The text stays as it was, and each word begins where it does in it.
        assert_eq!(out[0].text, "One, two three!");
        assert_eq!(out[0].words.iter().map(|w| (&out[0].text[w.at..], w.t)).collect::<Vec<_>>(), [("One, two three!", 1050), ("two three!", 1200), ("three!", 1900)]);
        assert!(out[3].words.is_empty());
    }

    #[test]
    fn another_cut_is_moved_and_another_song_is_left() {
        let (lines, mut words) = song();
        for w in words.iter_mut().flatten() {
            w.t += 1500;
        }
        // By what most lines say, so to within a few hundredths of a second.
        assert_eq!(fit(&lines, &words).unwrap().0[0].words[0].t, 1030);
        // One line at the wrong time lights up as a whole.
        let (_, mut words) = song();
        for w in &mut words[1] {
            w.t += 900;
        }
        let (out, count) = fit(&lines, &words).unwrap();
        assert!(count == 4 && out[1].words.is_empty());
        // Other words, or other times all over: not this song.
        assert!(fit(&lines, &[sung(&[("la", 1000), ("la", 1300)])]).is_none());
        let (_, mut words) = song();
        for (i, line) in words.iter_mut().enumerate() {
            line.iter_mut().for_each(|w| w.t += 1300 * i as u32);
        }
        assert!(fit(&lines, &words).is_none());
    }

    #[test]
    fn a_word_written_differently_does_not_cost_the_line() {
        let (mut lines, mut words) = song();
        lines.push(line(13000, "I'm goin' on through the night"));
        words.push(sung(&[("I'm", 13010), ("going", 13300), ("through", 14000), ("the", 14300), ("night", 14500)]));
        let (out, count) = fit(&lines, &words).unwrap();
        assert_eq!((count, out[6].words.iter().map(|w| (w.at, w.t)).collect::<Vec<_>>()), (6, vec![(0, 13010), (4, 13300), (13, 14000), (21, 14300), (25, 14500)]));
        // Another line at that time is another line.
        lines[6].text = "You were never on the other side".into();
        assert!(fit(&lines, &words).unwrap().0[6].words.is_empty());
    }

    #[test]
    fn words_only_spread_evenly_are_not_used() {
        let lines: Vec<Line> = (0..6).map(|i| line(i * 5000, "a b c d e f")).collect();
        let even = |gaps: [u32; 6]| -> Vec<Vec<Sung>> { (0..6).map(|i| ["a", "b", "c", "d", "e", "f"].iter().zip(gaps).map(|(text, t)| Sung { text: text.to_string(), t: i * 5000 + t, end: None }).collect()).collect() };
        assert!(fit(&lines, &even([0, 400, 800, 1200, 1600, 2000])).is_none());
        assert!(fit(&lines, &even([0, 150, 700, 900, 1700, 2000])).is_some());
    }

    #[test]
    fn a_line_sung_twice_gets_its_own_times() {
        let lines: Vec<Line> = (0..5).map(|i| line(i * 2000, "Again and")).collect();
        let words: Vec<Vec<Sung>> = (0..5).map(|i| sung(&[("again", i * 2000 + 20), ("and", i * 2000 + 700)])).collect();
        let (out, _) = fit(&lines, &words).unwrap();
        assert_eq!(out.iter().map(|l| l.words[0].t).collect::<Vec<_>>(), [20, 2020, 4020, 6020, 8020]);
    }

    /// Asks LRCLIB itself, as the app does.
    #[tokio::test]
    #[ignore = "asks LRCLIB"]
    async fn found_on_lrclib() {
        let http = reqwest::Client::new();
        for (name, artist, seconds) in [("Blinding Lights", "The Weeknd", 200), ("As It Was", "Harry Styles", 167), ("Billie Jean", "Michael Jackson", 294), ("Hotel California - 2013 Remaster", "Eagles", 391), ("Numb", "Linkin Park", 186)] {
            let item = Item { name: name.into(), artists: vec![crate::queue::Named { id: String::new(), name: artist.into() }], duration_ms: seconds * 1000, ..Item::default() };
            let lines = crate::lyrics::lrclib(&http, &item).await.unwrap();
            let since = std::time::Instant::now();
            let found = find(&http, &item, &lines).await;
            println!("{name}: {} lines, {:?} with words, {:?}", lines.len(), found.map(|l| l.iter().filter(|l| !l.words.is_empty()).count()), since.elapsed());
        }
    }

    /// Against saved answers of LRCLIB's search (`LRCLIB_ANSWERS`: a list of
    /// lists): how many lines get words, against somebody else's line times.
    #[test]
    #[ignore = "needs saved answers"]
    fn real_songs() {
        let all: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("LRCLIB_ANSWERS").unwrap()).unwrap()).unwrap();
        for song in all.as_array().unwrap() {
            let answers = song[4].as_array().unwrap();
            let worded: Vec<&Value> = answers.iter().filter(|a| a["hasWordSync"] == true).collect();
            let unread = worded.iter().filter(|a| parse(a["lyricsfile"].as_str().unwrap()).is_none_or(|p| p.is_empty())).count();
            let mut said = Vec::new();
            for base in answers.iter().filter(|a| a["hasWordSync"] != true && a["syncedLyrics"].is_string()).filter(|a| worded.iter().any(|w| (w["duration"].as_f64().unwrap() - a["duration"].as_f64().unwrap()).abs() <= 1.0)).take(5) {
                let lines = crate::lyrics::parse_lrc(base["syncedLyrics"].as_str().unwrap());
                let item = Item { duration_ms: (base["duration"].as_f64().unwrap() * 1000.0) as u32, ..Item::default() };
                let total = lines.iter().filter(|l| l.text.chars().any(char::is_alphanumeric)).count();
                said.push(best(&lines, &item, answers).map_or(format!("-/{total}"), |(_, n)| format!("{n}/{total}")));
            }
            println!("{} worded {} unread {unread}: {}", song[0], worded.len(), said.join("  "));
        }
    }
}
