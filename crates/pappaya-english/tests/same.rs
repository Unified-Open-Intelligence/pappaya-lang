use pappaya_english::same_program;
use pappaya_syntax::ast::Program;
use pappaya_syntax::parse;

fn strict(source: &str) -> Program {
    let program = parse(source).expect("the strict program parses");
    pappaya_check::check(&program).expect("the strict program checks");
    program
}

#[test]
fn main_arguments_stay_apart_from_a_local_of_the_same_name() {
    let reads_the_arguments = strict(
        "function main(args: List[String], out: Stdout) {\n    let keep = args;\n    let main_arguments = [\"local\"];\n    print(out, args[0]);\n}\n",
    );
    let reads_the_local = strict(
        "function main(args: List[String], out: Stdout) {\n    let keep = args;\n    let main_arguments = [\"local\"];\n    print(out, main_arguments[0]);\n}\n",
    );
    assert!(!same_program(&reads_the_arguments, &reads_the_local));
}

#[test]
fn main_arguments_compare_equal_whatever_their_name() {
    let named_args =
        strict("function main(args: List[String], out: Stdout) {\n    print(out, args[0]);\n}\n");
    let named_words = strict(
        "function main(words: List[String], out_0: Stdout) {\n    print(out_0, words[0]);\n}\n",
    );
    assert!(same_program(&named_args, &named_words));
}

#[test]
fn writing_to_standard_output_differs_from_writing_to_standard_error() {
    let to_output = strict(
        "function main(out: Stdout, err: Stderr) {\n    print(out, \"x\");\n    print(err, \"y\");\n}\n",
    );
    let to_error = strict(
        "function main(out: Stdout, err: Stderr) {\n    print(err, \"x\");\n    print(out, \"y\");\n}\n",
    );
    assert!(!same_program(&to_output, &to_error));
}

#[test]
fn handles_compare_equal_whatever_their_name() {
    let short = strict("function main(out: Stdout, err: Stderr) {\n    print(err, \"x\");\n}\n");
    let long = strict(
        "function main(standard_error: Stderr, standard_output: Stdout) {\n    print(standard_error, \"x\");\n}\n",
    );
    assert!(same_program(&short, &long));
}

#[test]
fn a_different_value_is_a_different_program() {
    let one = strict("function main(out: Stdout) {\n    print(out, \"1\");\n}\n");
    let two = strict("function main(out: Stdout) {\n    print(out, \"2\");\n}\n");
    assert!(!same_program(&one, &two));
}

#[test]
fn an_else_holding_only_an_if_equals_an_else_if() {
    let chained = strict(
        "function main(out: Stdout) {\n    let x = 1;\n    if x == 1 {\n        print(out, \"a\");\n    } else if x == 2 {\n        print(out, \"b\");\n    }\n}\n",
    );
    let nested = strict(
        "function main(out: Stdout) {\n    let x = 1;\n    if x == 1 {\n        print(out, \"a\");\n    } else {\n        if x == 2 {\n            print(out, \"b\");\n        }\n    }\n}\n",
    );
    assert!(same_program(&chained, &nested));
}
