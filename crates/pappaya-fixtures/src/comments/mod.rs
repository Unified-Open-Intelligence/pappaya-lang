pub type Place = (usize, usize);

pub fn comment_lines(source: &str) -> Vec<usize> {
    let mut lines: Vec<usize> = pappaya_markers(source)
        .into_iter()
        .map(|(row, _)| row)
        .collect();
    lines.dedup();
    lines
}

pub fn pappaya_markers(source: &str) -> Vec<Place> {
    let chars: Vec<char> = source.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(marker) = marker_at(&chars, i) {
            found.push(i);
            i = match marker {
                "*/" => i + 2,
                opening => pappaya_comment_text(&chars, i + 2, opening == "/*", &mut found),
            };
        } else if chars[i] == '"' {
            i = skip_pappaya_string(&chars, i + 1);
        } else {
            i += 1;
        }
    }
    places_of(&chars, &found)
}

fn marker_at(chars: &[char], i: usize) -> Option<&'static str> {
    match (chars[i], chars.get(i + 1)) {
        ('/', Some('/')) => Some("//"),
        ('/', Some('*')) => Some("/*"),
        ('*', Some('/')) => Some("*/"),
        _ => None,
    }
}

fn pappaya_comment_text(
    chars: &[char],
    mut i: usize,
    closes: bool,
    found: &mut Vec<usize>,
) -> usize {
    while i < chars.len() && chars[i] != '\n' {
        match marker_at(chars, i) {
            Some("*/") if closes => {
                found.push(i);
                return i + 2;
            }
            Some(_) => {
                found.push(i);
                i += 2;
            }
            None => i += 1,
        }
    }
    i
}

fn places_of(chars: &[char], indices: &[usize]) -> Vec<Place> {
    let mut places = Vec::new();
    let (mut row, mut line_start, mut seen) = (1, 0, 0);
    for &index in indices {
        for (k, &c) in chars.iter().enumerate().take(index).skip(seen) {
            if c == '\n' {
                row += 1;
                line_start = k + 1;
            }
        }
        seen = index;
        places.push((row, index - line_start + 1));
    }
    places
}

fn skip_pappaya_string(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && !at_a_pappaya_line_end(chars, i) {
        match chars[i] {
            '"' => return i + 1,
            '\\' if at_a_pappaya_line_end(chars, i + 1) => return i + 1,
            '\\' => i += 2,
            _ => i += 1,
        }
    }
    i
}

fn at_a_pappaya_line_end(chars: &[char], i: usize) -> bool {
    match chars.get(i) {
        None | Some('\n') => true,
        Some('\r') => chars.get(i + 1) == Some(&'\n'),
        Some(_) => false,
    }
}
