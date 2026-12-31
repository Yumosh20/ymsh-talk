//! Nacharbeit am erkannten Text: Füllwörter streichen und eigene Wörter durchsetzen.

/// Laute ohne Bedeutung in Grundform (gedehnte Buchstaben zusammengezogen). Bewusst ohne "um"
/// und "eh": das sind deutsche Wörter.
const FILLERS: [&str; 10] = ["äh", "ähm", "öh", "öhm", "hm", "uh", "uhm", "erm", "ehm", "ı"];

/// `spacing`: Leerzeichen nach Satzzeichen. `capitals`: Satzanfänge groß.
pub fn polish(text: &str, fillers: bool, spacing: bool, capitals: bool, words: &str) -> String {
    let text = if fillers { strip_tags(&strip_fillers(text)) } else { text.to_string() };
    let mut text = join_addresses(&text);
    if spacing {
        text = space_punctuation(&text);
    }
    if capitals {
        text = capitalize_sentences(&text);
    }
    // Zuletzt, damit die eigene Schreibweise auch am Satzanfang gilt.
    replace(&text, words)
}

/// Kein Leerzeichen vor, eines nach dem Satzzeichen. Zahlen, Adressen, Dateinamen und "z.B." bleiben.
fn space_punctuation(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for i in 0..c.len() {
        let next = c.get(i + 1).copied();
        // " ," wird "," - aber nicht bei " .env" oder " :)".
        let alone = c.get(i + 2).map_or(true, |a| a.is_whitespace());
        if c[i] == ' ' && next.is_some_and(|n| ",;!?".contains(n) || ".:".contains(n) && alone) {
            continue;
        }
        out.push(c[i]);
        let Some(next) = next else { continue };
        let letters_before = c[..i].iter().rev().take_while(|x| x.is_alphabetic()).count();
        let insert = match c[i] {
            ',' | ';' | '!' | '?' => next.is_alphabetic(),
            // "Ende.Dann", nicht "example.de", "3.Mai" oder "z.B.".
            '.' => letters_before >= 2 && next.is_uppercase() && c.get(i + 2).is_some_and(|a| a.is_lowercase()),
            ':' => letters_before >= 2 && next.is_uppercase(),
            _ => false,
        };
        // In Internetadressen stehen "?" und Co. mitten im Wort.
        let word_start = c[..i].iter().rposition(|x| x.is_whitespace()).map_or(0, |p| p + 1);
        let in_link = c[word_start..i].iter().collect::<String>().contains("://");
        if insert && !in_link {
            out.push(' ');
        }
    }
    out
}

/// Nach diesen Wörtern beendet der Punkt keinen Satz.
const ABBREVIATIONS: [&str; 12] = ["bzw", "usw", "ca", "ggf", "dr", "prof", "nr", "inkl", "evtl", "vgl", "etc", "vs"];

/// Erster Buchstabe und jeder nach ".", "!", "?" oder Zeilenumbruch groß.
fn capitalize_sentences(text: &str) -> String {
    // Türkisch erkennbar: dort wird i zu İ.
    let turkish = text.contains(['ğ', 'ş', 'ı', 'İ', 'Ğ', 'Ş']);
    let mut start = true;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let words: Vec<String> = line
                .split(' ')
                .map(|word| {
                    if word.is_empty() {
                        return String::new();
                    }
                    // Adressen und Namen wie "iPhone" oder "example.de" bleiben, wie sie sind.
                    let core = word.trim_matches(|c: char| !c.is_alphanumeric());
                    let keep = core.contains(['@', '.', '/']) || core.chars().any(char::is_uppercase);
                    let out = match word.find(char::is_alphanumeric) {
                        Some(at) if start && !keep => {
                            let (lead, rest) = word.split_at(at);
                            match rest.strip_prefix('i') {
                                Some(tail) if turkish => format!("{lead}İ{tail}"),
                                _ => format!("{lead}{}", capitalize(rest)),
                            }
                        }
                        _ => word.to_string(),
                    };
                    let body = word.trim_end_matches(['"', '“', '”', ')', '»']);
                    let stem = body.trim_end_matches('.').to_lowercase();
                    // Einzelbuchstaben ("z. B.") und Zahlen ("am 2. und") sind kein Satzende.
                    let dot_ends = body.ends_with('.')
                        && stem.chars().count() > 1
                        && !stem.chars().all(|c| c.is_ascii_digit())
                        && !stem.contains('.')
                        && !body.ends_with("..")
                        && !ABBREVIATIONS.contains(&stem.as_str());
                    start = body.ends_with(['!', '?']) || dot_ends;
                    out
                })
                .collect();
            start = true;
            words.join(" ")
        })
        .collect();
    lines.join("\n")
}

/// Damit das nächste Diktat nicht am Satzzeichen klebt.
pub fn with_trailing_space(mut text: String) -> String {
    if text.ends_with(['.', '!', '?', ',', ':', ';']) {
        text.push(' ');
    }
    text
}

fn is_filler(token: &str) -> bool {
    let core = token.trim_matches(|c: char| !c.is_alphanumeric());
    let mut base: Vec<char> = core.chars().flat_map(char::to_lowercase).collect();
    base.dedup();
    FILLERS.contains(&base.iter().collect::<String>().as_str())
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

fn strip_fillers(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut raise = false;
    for token in text.split_whitespace() {
        let sentence_start = out.last().map_or(true, |w| w.ends_with(['.', '!', '?']));
        if !is_filler(token) {
            out.push(if raise { capitalize(token) } else { token.to_string() });
            raise = false;
            continue;
        }
        // Stand der Laut am Satzanfang, beginnt jetzt das nächste Wort den Satz.
        raise |= sentence_start && token.starts_with(char::is_uppercase);
        // Ein Satzende am Füllwort gehört zum Wort davor.
        if let (Some(end @ ('.' | '!' | '?')), Some(last)) = (token.chars().last(), out.last_mut()) {
            if !last.ends_with(['.', '!', '?']) {
                if last.ends_with(',') {
                    last.pop();
                }
                last.push(end);
            }
        }
    }
    out.join(" ")
}

/// Angehängtes "Genau." oder ", genau." am Satzende ist kein Teil des Satzes. "Das passt genau" bleibt.
fn strip_tags(text: &str) -> String {
    const TAGS: [&str; 5] = ["genau", "ja genau", "so", "so genau", "genau ja"];
    let plain = |words: &[&str]| {
        words.iter().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect::<Vec<_>>().join(" ")
    };
    let mut sentences: Vec<Vec<&str>> = vec![Vec::new()];
    for token in text.split_whitespace() {
        sentences.last_mut().unwrap().push(token);
        if token.ends_with(['.', '!', '?']) {
            sentences.push(Vec::new());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for mut words in sentences.into_iter().filter(|s| !s.is_empty()) {
        // Nach einer Frage ist "Genau." die Antwort, ganz am Anfang eine Zustimmung: beides bleibt.
        let after_statement = out.last().is_some_and(|w| w.ends_with(['.', '!']));
        if after_statement && TAGS.contains(&plain(&words).as_str()) {
            continue;
        }
        for n in [2, 1] {
            let len = words.len();
            if len > n && words[len - n - 1].ends_with(',') && ["genau", "ja genau"].contains(&plain(&words[len - n..]).as_str()) {
                let end = words[len - 1].chars().last().filter(|c| ['.', '!', '?'].contains(c));
                words.truncate(len - n);
                let mut last = words[words.len() - 1].trim_end_matches(',').to_string();
                last.extend(end);
                out.extend(words[..words.len() - 1].iter().map(|w| w.to_string()));
                out.push(last);
                words.clear();
                break;
            }
        }
        out.extend(words.iter().map(|w| w.to_string()));
    }
    out.join(" ")
}

/// Gesprochene Adressen zusammensetzen: "info at example punkt de" wird zu info@example.de.
fn join_addresses(text: &str) -> String {
    const ENDINGS: [&str; 6] = ["com", "de", "net", "org", "io", "eu"];
    let core = |w: &str| w.trim_end_matches(['.', ',', '!', '?']).to_lowercase();
    let tokens: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if ["at", "ät"].contains(&tokens[i].to_lowercase().as_str()) && !out.is_empty() && i + 1 < tokens.len() {
            let dotted = core(tokens[i + 1]).rsplit_once('.').is_some_and(|(_, end)| ENDINGS.contains(&end));
            let spoken = i + 3 < tokens.len()
                && ["punkt", "dot"].contains(&tokens[i + 2].to_lowercase().as_str())
                && ENDINGS.contains(&core(tokens[i + 3]).as_str());
            if dotted || spoken {
                let (domain, used) = if dotted {
                    (tokens[i + 1].to_lowercase(), 2)
                } else {
                    (format!("{}.{}", tokens[i + 1], tokens[i + 3]).to_lowercase(), 4)
                };
                let local = out.pop().unwrap_or_default().to_lowercase();
                out.push(format!("{local}@{domain}"));
                i += used;
                continue;
            }
        }
        out.push(tokens[i].to_string());
        i += 1;
    }
    out.join(" ")
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Eine Zeile je Eintrag: "gehört = richtig" oder nur das Wort in der gewünschten Schreibweise.
/// Ersetzt wird in einem Durchgang und nur an ganzen Wörtern, längste Einträge zuerst.
fn replace(text: &str, words: &str) -> String {
    let mut rules: Vec<(Vec<char>, String)> = words
        .lines()
        .filter_map(|line| {
            let (from, to) = line.split_once('=').unwrap_or((line, line));
            let from: Vec<char> = from.trim().chars().map(lower).collect();
            (!from.is_empty()).then_some((from, to.trim().replace("\\n", "\n")))
        })
        .collect();
    if rules.is_empty() {
        return text.to_string();
    }
    rules.sort_by_key(|r| std::cmp::Reverse(r.0.len()));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // Neben einem @ steht eine Adresse, die bleibt, wie sie ist.
        let starts_word = i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '@');
        let hit = rules.iter().find(|(from, _)| {
            let end = i + from.len();
            starts_word
                && end <= chars.len()
                && chars[i..end].iter().map(|&c| lower(c)).eq(from.iter().copied())
                && chars.get(end).map_or(true, |c| !c.is_alphanumeric() && *c != '@')
        });
        match hit {
            Some((from, to)) => {
                out.push_str(to);
                i += from.len();
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fillers_go_but_real_words_stay() {
        assert_eq!(strip_fillers("Ähm, das ist, äh, gut. Hmm. wir sehen uns um acht."), "Das ist, gut. Wir sehen uns um acht.");
        assert_eq!(strip_fillers("Das war es, ähm."), "Das war es.");
        assert_eq!(strip_fillers("Das ist eh egal."), "Das ist eh egal.");
    }

    #[test]
    fn trailing_tags_go_but_the_sentence_stays() {
        assert_eq!(strip_tags("Wir treffen uns morgen. Genau."), "Wir treffen uns morgen.");
        assert_eq!(strip_tags("Wir treffen uns morgen, genau."), "Wir treffen uns morgen.");
        assert_eq!(strip_tags("Das ist fertig, ja genau. So."), "Das ist fertig.");
        assert_eq!(strip_tags("Das passt genau."), "Das passt genau.");
        assert_eq!(strip_tags("Genau. Stimmt das? Genau."), "Genau. Stimmt das? Genau.");
    }

    #[test]
    fn punctuation_gets_its_space_but_numbers_and_addresses_stay() {
        assert_eq!(space_punctuation("Ende.Dann weiter ,oder?Ja!gut"), "Ende. Dann weiter, oder? Ja! gut");
        for same in ["Um 10:30 Uhr kostet es 3,50 Euro.", "info@example.de und datei.txt, z.B. die .env :)", "https://example.com/a?b=1", "Am 3.Mai"] {
            assert_eq!(space_punctuation(same), same);
        }
    }

    #[test]
    fn sentences_start_with_capitals() {
        assert_eq!(capitalize_sentences("hallo. wie geht's? gut!\nbis dann."), "Hallo. Wie geht's? Gut!\nBis dann.");
        for same in ["Obst, z. B. Äpfel bzw. birnen.", "Am 2. und 3. geht es... vielleicht.", "Er nutzt. iPhone und example.de."] {
            assert_eq!(capitalize_sentences(same), same);
        }
        assert_eq!(capitalize_sentences("şimdi gel. iyi olur."), "Şimdi gel. İyi olur.");
    }

    #[test]
    fn own_spelling_wins_and_space_is_appended() {
        assert_eq!(polish("yumosh ist da.gut so.", false, true, true, "yumosh"), "yumosh ist da.gut so.");
        assert_eq!(with_trailing_space("Fertig.".into()), "Fertig. ");
        assert_eq!(with_trailing_space("kein Satzende".into()), "kein Satzende");
    }

    #[test]
    fn spoken_addresses_and_snippets() {
        assert_eq!(join_addresses("Schreib an Info at example punkt de."), "Schreib an info@example.de.");
        assert_eq!(join_addresses("Info at Example.com bitte"), "info@example.com bitte");
        assert_eq!(join_addresses("We meet at noon."), "We meet at noon.");
        let words = "alex = alex7@example.com\nmeine Mail = alex7@example.com";
        assert_eq!(replace("Meine Mail. Alex.", words), "alex7@example.com. alex7@example.com.");
        assert_eq!(replace("alex@example.com", words), "alex@example.com");
    }

    #[test]
    fn snippets_may_span_lines() {
        assert_eq!(replace("Meine Signatur", "meine signatur = Viele Grüße\\nAlex"), "Viele Grüße\nAlex");
    }

    #[test]
    fn own_words_replace_whole_words_only() {
        let words = "yu mosh = yumosh\nDaVinci\nreel = Reel\n\n = leer";
        assert_eq!(replace("Yu Mosh schneidet in davinci ein reel, keine reels.", words), "yumosh schneidet in DaVinci ein Reel, keine reels.");
    }
}
