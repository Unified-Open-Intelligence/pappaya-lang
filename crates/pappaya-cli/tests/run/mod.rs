use std::process::Output;

pub fn pappaya(args: &[&str]) -> Output {
    crate::command::pappaya()
        .args(args)
        .output()
        .expect("pappaya runs")
}
