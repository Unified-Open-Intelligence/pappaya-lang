pub const STRICT_JSON: &str = concat!(
    r#"{"diagnostics":[{"code":"E0200","fix":{"edits":[{"replacement":"var","span":{"col":5,"end_col":8,"end_line":2,"line":2}}],"message":"declare `x` with `var`"},"#,
    r#""message":"`x` is declared with `let` and cannot change; declare it with `var`","rule":"R4","span":{"col":5,"end_col":6,"end_line":3,"line":3}},"#,
    r#"{"code":"E0111","message":"a condition must be a Bool, found Int","rule":"R8","span":{"col":8,"end_col":9,"end_line":4,"line":4}}]}"#,
    "\n"
);
pub const ENGLISH_TWICE_JSON: &str = concat!(
    r#"{"refusals":[{"chapter":null,"code":"G0006","col":1,"file":"main.pap","heading":"G0006 (E4) at main.pap, sentence 3 (main.pap:4:1): To greet:","#,
    r#""line":4,"message":"this name is already defined","rule":"E4","sentence":"To greet:","shapes":[]}]}"#,
    "\n"
);
