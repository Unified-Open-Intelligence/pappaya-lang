use crate::list::List;

pub trait Show {
    fn show(&self, out: &mut String);

    fn is_unit(&self) -> bool {
        false
    }

    fn error_text(&self) -> String {
        shown(self)
    }
}

pub fn shown<T: Show + ?Sized>(value: &T) -> String {
    let mut out = String::new();
    value.show(&mut out);
    out
}

impl Show for i64 {
    fn show(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
}

impl Show for f64 {
    fn show(&self, out: &mut String) {
        out.push_str(&format!("{self:?}"));
    }
}

impl Show for bool {
    fn show(&self, out: &mut String) {
        out.push_str(if *self { "true" } else { "false" });
    }
}

impl Show for () {
    fn show(&self, out: &mut String) {
        out.push_str("()");
    }

    fn is_unit(&self) -> bool {
        true
    }
}

impl Show for String {
    fn show(&self, out: &mut String) {
        out.push('"');
        for c in self.chars() {
            match c {
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                other => out.push(other),
            }
        }
        out.push('"');
    }

    fn error_text(&self) -> String {
        self.clone()
    }
}

impl<T: Show> Show for Box<T> {
    fn show(&self, out: &mut String) {
        self.as_ref().show(out);
    }
}

impl<T: Show> Show for List<T> {
    fn show(&self, out: &mut String) {
        out.push('[');
        for (index, item) in self.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            item.show(out);
        }
        out.push(']');
    }
}

fn wrapped<T: Show>(out: &mut String, wrapper: &str, carried: &T) {
    out.push_str(wrapper);
    out.push('(');
    carried.show(out);
    out.push(')');
}

impl<T: Show> Show for Option<T> {
    fn show(&self, out: &mut String) {
        match self {
            Some(carried) => wrapped(out, "Some", carried),
            None => out.push_str("None"),
        }
    }
}

impl<T: Show, E: Show> Show for Result<T, E> {
    fn show(&self, out: &mut String) {
        match self {
            Ok(carried) => wrapped(out, "Ok", carried),
            Err(carried) => wrapped(out, "Err", carried),
        }
    }
}
