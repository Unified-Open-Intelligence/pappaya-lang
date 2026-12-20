use pappaya_diag::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rejected(());

pub(crate) type Lowered<T> = Result<T, Rejected>;

pub(crate) fn reject(diagnostics: &mut Vec<Diagnostic>, diagnostic: Diagnostic) -> Rejected {
    diagnostics.push(diagnostic);
    Rejected(())
}

pub(crate) fn already_rejected(diagnostics: &[Diagnostic]) -> Option<Rejected> {
    (!diagnostics.is_empty()).then_some(Rejected(()))
}

pub(crate) fn both<A, B>(first: Lowered<A>, second: Lowered<B>) -> Lowered<(A, B)> {
    Ok((first?, second?))
}
