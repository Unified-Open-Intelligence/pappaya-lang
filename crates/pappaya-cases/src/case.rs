use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    File,
    Folder,
    Strict,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    AcceptedFile,
    AcceptedFolder,
    AcceptedStrict,
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub rule: String,
    pub form: Form,
    pub refusal: Option<String>,
    pub strict_lines: bool,
    pub has_control: bool,
}

impl Case {
    pub fn class(&self) -> Class {
        match (&self.refusal, self.form) {
            (Some(code), _) => Class::Refused(code.clone()),
            (None, Form::File) => Class::AcceptedFile,
            (None, Form::Folder) => Class::AcceptedFolder,
            (None, Form::Strict) => Class::AcceptedStrict,
        }
    }

    pub fn rule_cell(&self) -> String {
        self.rule.clone()
    }

    pub fn files_cell(&self) -> String {
        let name = &self.name;
        match self.form {
            Form::File => format!("`{name}.pap`, `{name}.expect`"),
            Form::Folder => format!("`{name}` (folder), `{name}.expect`"),
            Form::Strict => format!("`{name}.papx`, `{name}.expect`"),
        }
    }

    pub fn expect_cell(&self) -> String {
        match (&self.refusal, self.form, self.strict_lines) {
            (Some(code), _, _) => format!("`refuse {code}`"),
            (None, Form::Strict, _) => "`accept` from strict".to_string(),
            (None, _, true) => "`accept` + strict".to_string(),
            (None, _, false) => "`accept`".to_string(),
        }
    }
}

fn form_of(folder: &Path, name: &str) -> Result<Form, String> {
    if folder.join(format!("{name}.papx")).is_file() {
        Ok(Form::Strict)
    } else if folder.join(name).is_dir() {
        Ok(Form::Folder)
    } else if folder.join(format!("{name}.pap")).is_file() {
        Ok(Form::File)
    } else {
        Err(format!(
            "{name}: a case with no `.pap` file, folder or `.papx` file"
        ))
    }
}

fn load(folder: &Path, name: &str) -> Result<Case, String> {
    let expect_file = folder.join(format!("{name}.expect"));
    let text =
        fs::read_to_string(&expect_file).map_err(|e| format!("{}: {e}", expect_file.display()))?;
    let after = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::to_string)
    };
    let accepted = text.lines().any(|line| line == "expect: accept");
    let refusal = if accepted {
        None
    } else {
        let line = after("diagnostic: ")
            .ok_or_else(|| format!("{name}: a refuse case with no `diagnostic` line"))?;
        Some(line.split(' ').next().unwrap_or_default().to_string())
    };
    Ok(Case {
        name: name.to_string(),
        rule: after("rule: ").ok_or_else(|| format!("{name}: a case with no `rule` line"))?,
        form: form_of(folder, name)?,
        refusal,
        has_control: text
            .lines()
            .any(|line| line.starts_with("control:") || line.starts_with("fix:")),
        strict_lines: text.lines().any(|line| line.starts_with("strict:")),
    })
}

pub fn cases_in(folder: &Path) -> Result<Vec<Case>, String> {
    let entries = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", folder.display()))?;
        if let Some(name) = entry
            .file_name()
            .to_str()
            .and_then(|file| file.strip_suffix(".expect"))
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    names.iter().map(|name| load(folder, name)).collect()
}
