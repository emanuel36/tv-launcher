//! Compares the names of games found in different places.

/// Roman numerals in the titles of sequels.
const ROMAN: [&str; 19] = [
    "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv",
    "xvi", "xvii", "xviii", "xix", "xx",
];

/// What is left of a name after removing the ways in which the same game is written. Two names
/// are the same game only if this is equal.
pub fn clean(name: &str) -> String {
    let plain: String = name
        .to_lowercase()
        .chars()
        .filter_map(without_accent)
        .collect();
    plain
        .split(|c: char| !c.is_alphanumeric())
        .map(|word| match ROMAN.iter().position(|roman| *roman == word) {
            Some(index) => (index + 2).to_string(),
            None => word.to_owned(),
        })
        .collect()
}

/// A name ready to be searched, with joined words and numbers apart.
pub fn search_term(name: &str) -> String {
    let chars: Vec<char> = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let mut term = String::new();
    for (at, &c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| chars[at]);
        let after = chars.get(at + 1);
        let new_word = before.is_some_and(|before| {
            (before.is_lowercase() && c.is_uppercase())
                || (before.is_alphabetic() && c.is_numeric())
                || (before.is_uppercase()
                    && c.is_uppercase()
                    && after.is_some_and(|after| after.is_lowercase()))
        });
        if new_word {
            term.push(' ');
        }
        term.push(c);
    }
    term.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Removes the accents of Latin letters, also when they are characters of their own.
fn without_accent(c: char) -> Option<char> {
    Some(match c {
        '\u{300}'..='\u{36f}' | '\u{2122}' | '\u{ae}' | '\u{a9}' => return None,
        '\u{e0}'..='\u{e5}' | '\u{101}' => 'a',
        '\u{e7}' => 'c',
        '\u{e8}'..='\u{eb}' | '\u{113}' => 'e',
        '\u{ec}'..='\u{ef}' | '\u{12b}' => 'i',
        '\u{f1}' => 'n',
        '\u{f2}'..='\u{f6}' | '\u{f8}' | '\u{14d}' => 'o',
        '\u{f9}'..='\u{fc}' | '\u{16b}' => 'u',
        '\u{fd}' | '\u{ff}' => 'y',
        other => other,
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_names_are_recognized() {
        for (a, b) in [
            ("EA SPORTS FC\u{2122} 27", "EA SPORTS FC 27"),
            ("Grand Theft Auto VI", "Grand Theft Auto 6"),
            ("Pok\u{e9}mon", "Pokemon"),
            ("Poke\u{301}mon", "Pokemon"),
            ("ForzaHorizon6", "Forza Horizon 6"),
        ] {
            assert_eq!(clean(a), clean(b));
        }
    }

    #[test]
    fn different_names_stay_different() {
        assert_ne!(clean("FC27"), clean("EA SPORTS FC 27"));
        assert_ne!(clean("Forza Horizon 5"), clean("Forza Horizon 6"));
        assert_ne!(clean("\u{5922}"), "");
    }

    #[test]
    fn joined_words_are_split_for_searching() {
        assert_eq!(search_term("ForzaHorizon6"), "Forza Horizon 6");
        assert_eq!(search_term("GTAGame_x"), "GTA Game x");
        assert_eq!(search_term("EA SPORTS FC\u{2122} 27"), "EA SPORTS FC 27");
    }
}
