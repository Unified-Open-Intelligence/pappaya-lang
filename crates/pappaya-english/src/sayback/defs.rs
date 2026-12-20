use std::collections::HashMap;

use pappaya_syntax::ast::{ConstDef, EnumDef, FnDef, Item, Program, StructDef};

use super::ty::{IO_ERROR, STRING, Ty, Typed, UNIT};

pub(super) struct Defs<'a> {
    pub(super) items: &'a [Item],
    pub(super) structs: HashMap<&'a str, &'a StructDef>,
    pub(super) enums: HashMap<&'a str, &'a EnumDef>,
    pub(super) consts: Vec<&'a ConstDef>,
    pub(super) fns: Vec<&'a FnDef>,
    pub(super) option_owners: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Defs<'a> {
    pub(super) fn new(program: &'a Program) -> Defs<'a> {
        let mut defs = Defs {
            items: &program.items,
            structs: HashMap::new(),
            enums: HashMap::new(),
            consts: Vec::new(),
            fns: Vec::new(),
            option_owners: HashMap::new(),
        };
        for item in &program.items {
            defs.add(item);
        }
        defs
    }

    fn add(&mut self, item: &'a Item) {
        match item {
            Item::Struct(def) => {
                self.structs.insert(&def.name.text, def);
            }
            Item::Enum(def) => {
                self.enums.insert(&def.name.text, def);
                for variant in &def.variants {
                    let owners = self.option_owners.entry(&variant.name.text).or_default();
                    owners.push(&def.name.text);
                }
            }
            Item::Const(def) => self.consts.push(def),
            Item::Function(def) => self.fns.push(def),
        }
    }

    pub(super) fn function(&self, name: &str) -> Option<&'a FnDef> {
        self.fns.iter().copied().find(|f| f.name.text == name)
    }

    pub(super) fn constant(&self, name: &str) -> Option<&'a ConstDef> {
        self.consts.iter().copied().find(|c| c.name.text == name)
    }

    pub(super) fn is_const(&self, name: &str) -> bool {
        self.constant(name).is_some()
    }

    pub(super) fn ret_of(&self, name: &str) -> Option<Ty> {
        self.function(name).map(returns)
    }

    pub(super) fn field_type(&self, record: &str, field: &str) -> Typed {
        let def = self.structs.get(record)?;
        let (_, ty) = def.fields.iter().find(|(name, _)| name.text == field)?;
        Some(Ty::written(ty))
    }

    pub(super) fn payload(&self, choice: &str, option: &str) -> Vec<Ty> {
        if choice == IO_ERROR {
            return vec![Ty::plain(STRING)];
        }
        self.enums
            .get(choice)
            .and_then(|def| def.variants.iter().find(|v| v.name.text == option))
            .map(|variant| variant.payload.iter().map(Ty::written).collect())
            .unwrap_or_default()
    }

    pub(super) fn kind_names(&self) -> Vec<&'a str> {
        self.items
            .iter()
            .filter_map(|item| match item {
                Item::Struct(def) => Some(def.name.text.as_str()),
                Item::Enum(def) => Some(def.name.text.as_str()),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn returns(f: &FnDef) -> Ty {
    f.ret.as_ref().map_or_else(|| Ty::plain(UNIT), Ty::written)
}

pub(super) fn written_ret(f: &FnDef) -> Typed {
    f.ret.as_ref().map(Ty::written)
}
