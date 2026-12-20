use pappaya_interp::Value;
use pappaya_rt::{List, Show, shown};

fn same<T: Show>(native: T, interpreted: Value) {
    assert_eq!(shown(&native), interpreted.to_string());
}

#[test]
fn numbers_and_truth_values_print_as_the_interpreter_prints_them() {
    for n in [0, 7, -42, i64::MAX, i64::MIN] {
        same(n, Value::Int(n));
    }
    for x in [
        0.0,
        -0.0,
        1.0,
        0.1 + 0.2,
        1e100,
        1e-7,
        123_456_789.125,
        f64::MAX,
        f64::MIN_POSITIVE,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ] {
        same(x, Value::Float(x));
    }
    same(true, Value::Bool(true));
    same(false, Value::Bool(false));
    same((), Value::Unit);
}

#[test]
fn text_prints_quoted_and_escaped_as_the_interpreter_prints_it() {
    for text in [
        "",
        "plain",
        "tab\there",
        "line\nbreak",
        "quote \" and \\",
        "café ☕",
        "\r",
    ] {
        same(text.to_string(), Value::Str(text.to_string()));
    }
}

#[test]
fn lists_options_and_results_print_as_the_interpreter_prints_them() {
    same(
        List::from(vec![List::from(vec![1_i64, 2]), List::new()]),
        Value::list_of(vec![
            Value::list_of(vec![Value::Int(1), Value::Int(2)]),
            Value::list_of(vec![]),
        ]),
    );
    same(Some(3_i64), Value::some(Value::Int(3)));
    same(None::<i64>, Value::optional(None));
    same(
        Ok::<String, String>("done".to_string()),
        Value::ok(Value::Str("done".to_string())),
    );
    same(
        Err::<i64, String>("no".to_string()),
        Value::err(Value::Str("no".to_string())),
    );
    same(
        Some(Box::new(List::from(vec![1.5_f64]))),
        Value::some(Value::list_of(vec![Value::Float(1.5)])),
    );
}

#[test]
fn checked_arithmetic_that_fits_gives_the_plain_answer() {
    let at = pappaya_rt::site(1, 1, 1, 2);
    assert_eq!(pappaya_rt::add(2, 3, at), 5);
    assert_eq!(pappaya_rt::sub(2, 3, at), -1);
    assert_eq!(pappaya_rt::mul(-4, 3, at), -12);
    assert_eq!(pappaya_rt::div(-7, 2, at), -3);
    assert_eq!(pappaya_rt::rem(-7, 2, at), -1);
    assert_eq!(pappaya_rt::rem(i64::MIN, -1, at), 0);
    assert_eq!(pappaya_rt::neg(i64::MAX, at), -i64::MAX);
    assert_eq!(pappaya_rt::concat("ab", "cd"), "abcd");
}
