//! Lower case without accents.

/// Prepares text for a comparison that ignores case and accents.
#[must_use]
pub fn fold(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for c in input.chars() {
        fold_char(c, &mut output);
    }
    output
}

pub(crate) fn fold_char(c: char, output: &mut String) {
    if c.is_ascii() {
        output.push(c.to_ascii_lowercase());
        return;
    }
    for lower in c.to_lowercase() {
        match without_accent(lower) {
            Some(plain) => output.push_str(plain),
            None => output.push(lower),
        }
    }
}

// shortcut: Latin letters and combining marks only, take unicode-normalization when another script needs it
const fn without_accent(lower: char) -> Option<&'static str> {
    Some(match lower {
        'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ð' | 'ď' | 'đ' => "d",
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        '’' => "'",
        '\u{300}'..='\u{36f}' => "",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_removes_case_and_accents() {
        assert_eq!(fold("Éléphant ŒUVRE Straße"), "elephant oeuvre strasse");
        assert_eq!(fold("e\u{301}"), "e");
        assert_eq!(fold("日本"), "日本");
    }
}
