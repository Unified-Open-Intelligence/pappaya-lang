use crate::types::Ty;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Known<'t>(&'t Ty);

impl<'t> Known<'t> {
    pub(crate) fn ty(self) -> &'t Ty {
        self.0
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Expected<'t> {
    Free,
    Deferred,
    Type(Known<'t>),
}

impl<'t> Expected<'t> {
    pub(crate) fn of(ty: &'t Ty) -> Expected<'t> {
        match ty {
            Ty::Hole | Ty::Unknown => Expected::Deferred,
            known => Expected::Type(Known(known)),
        }
    }

    pub(crate) fn ty(self) -> Option<&'t Ty> {
        match self {
            Expected::Type(known) => Some(known.ty()),
            Expected::Free | Expected::Deferred => None,
        }
    }
}

impl<'t> From<Option<&'t Ty>> for Expected<'t> {
    fn from(ty: Option<&'t Ty>) -> Self {
        ty.map_or(Expected::Free, Expected::of)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare(expected: Expected<'_>) -> bool {
        matches!(expected.ty(), Some(Ty::Hole | Ty::Unknown))
    }

    #[test]
    fn an_expected_type_is_never_a_bare_hole_or_failed_type() {
        for ty in [Ty::Hole, Ty::Unknown] {
            assert!(matches!(Expected::of(&ty), Expected::Deferred));
            assert!(matches!(Expected::from(Some(&ty)), Expected::Deferred));
            assert!(!bare(Expected::of(&ty)));
        }
        assert_eq!(Expected::of(&Ty::Int).ty(), Some(&Ty::Int));
        assert!(matches!(Expected::from(None), Expected::Free));
        let open = Ty::option(Ty::Hole);
        assert_eq!(Expected::of(&open).ty(), Some(&open));
    }
}
