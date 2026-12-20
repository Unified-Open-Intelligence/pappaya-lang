use pappaya_english::Refusal;

pub fn broken_refusal_rule(refusal: &Refusal) -> Option<String> {
    (refusal.code() == "G0001" && refusal.shapes.is_empty()).then(|| {
        format!(
            "a G0001 refusal shows no shapes of the nearest forms (E15.1): {}",
            refusal.heading()
        )
    })
}
