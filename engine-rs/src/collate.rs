use std::cmp::Ordering;

const ACCENTS: [(&str, char); 14] = [
    ("àáâãäåāăąạảấầẩẫậắằẳẵặ", 'a'),
    ("çćĉċč", 'c'),
    ("ďđ", 'd'),
    ("èéêëēĕėęěẹẻẽếềểễệ", 'e'),
    ("ĝğġģ", 'g'),
    ("ìíîïĩīĭįıỉị", 'i'),
    ("ñńņňł", 'n'),
    ("òóôõöøōŏőọỏốồổỗộớờởỡợơ", 'o'),
    ("ŕŗř", 'r'),
    ("śŝşš", 's'),
    ("ţťŧ", 't'),
    ("ùúûüũūŭůűųụủứừửữựư", 'u'),
    ("ýÿŷỳỵỷỹ", 'y'),
    ("źżž", 'z'),
];

fn ignorable(ch: char) -> bool {
    ch.is_control() || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{300}'..='\u{36f}')
}

fn primary(ch: char) -> (u8, char) {
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    if lower.is_whitespace() {
        return (0, lower);
    }
    if lower.is_ascii_digit() {
        return (2, lower);
    }
    if lower.is_alphabetic() {
        let base = ACCENTS.iter().find(|(set, _)| set.contains(lower)).map(|(_, base)| *base).unwrap_or(lower);
        return (3, base);
    }
    (1, lower)
}

pub fn locale_compare(left: &str, right: &str) -> Ordering {
    let keys = |text: &str| text.chars().filter(|ch| !ignorable(*ch)).map(primary).collect::<Vec<_>>();
    keys(left)
        .cmp(&keys(right))
        .then_with(|| left.to_lowercase().cmp(&right.to_lowercase()))
        .then_with(|| right.cmp(left))
}
