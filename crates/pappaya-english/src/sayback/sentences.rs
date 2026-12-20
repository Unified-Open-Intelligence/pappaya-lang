use pappaya_syntax::deep;

use super::words::{lower_first, upper_first};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Plain,
    Owner,
    Otherwise,
    Depending,
}

#[derive(Debug, Clone)]
pub(super) struct Sent {
    head: String,
    role: Role,
    body: Option<Vec<Sent>>,
}

impl Sent {
    pub(super) fn plain(head: impl Into<String>) -> Sent {
        Sent {
            head: head.into(),
            role: Role::Plain,
            body: None,
        }
    }

    pub(super) fn owning(head: impl Into<String>, role: Role, body: Vec<Sent>) -> Sent {
        Sent {
            head: head.into(),
            role,
            body: Some(body),
        }
    }

    pub(super) fn do_nothing() -> Sent {
        Sent::plain("Do nothing")
    }

    fn is_inline(&self) -> bool {
        self.role == Role::Plain && self.body.is_none()
    }
}

pub(super) fn number(sents: &[Sent], prefix: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut count = 0;
    for sent in sents {
        if sent.role != Role::Otherwise {
            count += 1;
        }
        let label = prefix.map_or_else(String::new, |p| format!("{p}{count}. "));
        let child_prefix = prefix.map_or_else(String::new, |p| format!("{p}{count}."));
        out.extend(emit(sent, &label, &child_prefix));
    }
    out
}

fn emit(sent: &Sent, label: &str, child_prefix: &str) -> Vec<String> {
    let head = upper_first(&sent.head);
    let Some(body) = &sent.body else {
        return vec![format!("{label}{head}.")];
    };
    match body.as_slice() {
        [only] if sent.role != Role::Depending && only.is_inline() => {
            vec![format!("{label}{head}, {}.", lower_first(&only.head))]
        }
        _ => {
            let mut out = vec![format!("{label}{head}:")];
            out.extend(deep(|| number(body, Some(child_prefix))));
            out
        }
    }
}
