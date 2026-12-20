use pappaya_english::{
    MOST_FIX_STEPS, MOST_READING_STEPS, Refusal, SourceFile, fix_search, measures,
};

const LONG_NAME: usize = 30;
const FEW_NAMES: usize = 10;
const MANY_NAMES: usize = 1_200;
const HEAVY_ITEMS: usize = 500;
const ASKED: &str = "did you mean";

fn main_file(text: String) -> Vec<SourceFile> {
    vec![SourceFile {
        name: "main.pap".to_string(),
        text,
    }]
}

fn word(mut number: usize) -> String {
    let mut letters = Vec::with_capacity(LONG_NAME);
    for _ in 0..LONG_NAME {
        letters.push(char::from(
            b'a' + u8::try_from(number % 26).expect("a letter"),
        ));
        number /= 26;
    }
    letters.into_iter().collect()
}

fn misspelt(name: &str) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    chars[LONG_NAME / 2] = if chars[LONG_NAME / 2] == 'q' {
        'r'
    } else {
        'q'
    };
    chars.into_iter().collect()
}

fn names_then_one_misspelt(count: usize) -> Vec<SourceFile> {
    let meant = word(count);
    let mut text = format!("Let the {meant} be 5.\n");
    for number in 0..count {
        text.push_str(&format!("Let the {} be 1.\n", word(number)));
    }
    text.push_str(&format!("Say the {}.\n", misspelt(&meant)));
    main_file(text)
}

fn searched(files: &[SourceFile]) -> (Box<Refusal>, usize) {
    let (refused, taken) = fix_search(files);
    (refused.expect("a refused program"), taken)
}

#[test]
fn a_near_name_among_few_is_asked_about_and_fixed_within_the_bound() {
    let (refusal, taken) = searched(&names_then_one_misspelt(FEW_NAMES));
    assert_eq!(refusal.code(), "G0005");
    assert!(refusal.message.contains(ASKED), "{}", refusal.message);
    let fix = refusal.fix.expect("a fix");
    assert_eq!(fix, format!("Say the {}.", word(FEW_NAMES)));
    assert!(taken > 0 && taken < MOST_FIX_STEPS, "{taken}");
}

#[test]
fn a_name_search_past_the_bound_keeps_the_refusal_as_it_was() {
    let (refusal, taken) = searched(&names_then_one_misspelt(MANY_NAMES));
    assert_eq!(refusal.code(), "G0005");
    assert!(!refusal.message.contains(ASKED), "{}", refusal.message);
    assert_eq!(refusal.fix, None);
    assert_eq!(taken, MOST_FIX_STEPS);
}

fn heavy(name: &str) -> String {
    let items = vec!["1"; HEAVY_ITEMS - 1].join(", ");
    format!("Let the {name} be a list of {items} and 1.\n")
}

fn heavy_then_one_misspelt(names: &[&str]) -> Vec<SourceFile> {
    let mut text: String = names.iter().map(|name| heavy(name)).collect();
    text.push_str("Let the total be 5.\nSay the totl.\n");
    main_file(text)
}

#[test]
fn a_replay_counts_its_reading_steps_and_past_the_bound_shows_no_fix() {
    let steps = measures(&main_file(heavy("xs")))[0].steps;
    assert!(
        steps < MOST_READING_STEPS && 2 * steps > MOST_FIX_STEPS,
        "{steps}"
    );
    let (one, taken) = searched(&heavy_then_one_misspelt(&["xs"]));
    assert_eq!(one.fix.as_deref(), Some("Say the total."));
    assert!(taken > steps && taken < MOST_FIX_STEPS, "{taken}");
    let (two, taken) = searched(&heavy_then_one_misspelt(&["xs", "ys"]));
    assert_eq!(two.code(), "G0005");
    assert_eq!(two.fix, None);
    assert!(!two.message.contains(ASKED), "{}", two.message);
    assert_eq!(taken, MOST_FIX_STEPS);
}
