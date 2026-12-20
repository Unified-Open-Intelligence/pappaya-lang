use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use pappaya_rust::build::{
    Binary, BuildError, LOCK_SUFFIX, RUNTIME_ENTRY, RUNTIME_KEY_DIGITS, Target,
};
use pappaya_rust::{MAP_FILE, PROGRAM_FILE, SHIM_FILE};

const LINK_HOPS: usize = 40;
const FORMER_RUNTIME_KEY_DIGITS: usize = 16;

#[cfg(unix)]
type Identity = (u64, u64);

#[cfg(not(unix))]
type Identity = PathBuf;

#[cfg(unix)]
fn identity(path: &Path) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path)
        .ok()
        .map(|metadata| (metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn identity(path: &Path) -> Option<Identity> {
    fs::canonicalize(path).ok()
}

pub fn resolved(path: &Path) -> PathBuf {
    let mut rest = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut real = PathBuf::new();
    let mut hops = 0;
    loop {
        let mut components = rest.components();
        let Some(component) = components.next() else {
            return real;
        };
        let remaining = components.as_path().to_path_buf();
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                real.pop();
            }
            other => {
                real.push(other);
                if hops < LINK_HOPS
                    && let Ok(target) = fs::read_link(&real)
                {
                    hops += 1;
                    real.pop();
                    rest = real.join(target).join(remaining);
                    real = PathBuf::new();
                    continue;
                }
            }
        }
        rest = remaining;
    }
}

struct Placeholder {
    path: PathBuf,
    identity: Option<Identity>,
}

impl Placeholder {
    fn is_untouched(&self) -> bool {
        self.identity.is_some()
            && identity(&self.path) == self.identity
            && fs::symlink_metadata(&self.path)
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == 0)
    }
}

#[derive(Default)]
pub struct Claimed {
    placeholders: Vec<Placeholder>,
    folders: Vec<PathBuf>,
    inputs: Vec<PathBuf>,
    bound: Vec<(PathBuf, PathBuf)>,
}

impl Drop for Claimed {
    fn drop(&mut self) {
        for placeholder in &self.placeholders {
            if placeholder.is_untouched() {
                let _ = fs::remove_file(&placeholder.path);
            }
        }
        for folder in self.folders.iter().rev() {
            let _ = fs::remove_dir(folder);
        }
    }
}

impl Claimed {
    pub fn recheck(&self, destination: &Path, target: Target) -> Result<(), BuildError> {
        refuse_inputs(&self.inputs, &[(destination, target)], held)?;
        let Some((_, checked)) = self.bound.iter().find(|(named, _)| named == destination) else {
            return Ok(());
        };
        let now = bound_place(destination, target);
        if now == *checked {
            return Ok(());
        }
        Err(BuildError::files_at(
            format!(
                "cannot write {}: it now leads to {}, not to {}, which was checked; build again",
                destination.display(),
                now.display(),
                checked.display()
            ),
            destination,
        ))
    }

    fn make_folder(&mut self, folder: &Path, shown: &Path) -> Result<(), BuildError> {
        let missing: Vec<&Path> = folder
            .ancestors()
            .take_while(|ancestor| fs::symlink_metadata(ancestor).is_err())
            .collect();
        for ancestor in missing.into_iter().rev() {
            match fs::create_dir(ancestor) {
                Ok(()) => self.folders.push(ancestor.to_path_buf()),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(cannot("make", shown, &error)),
            }
        }
        Ok(())
    }

    fn hold(&mut self, real: &Path, shown: &Path) -> Result<(), BuildError> {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(real)
        {
            Ok(_) => {
                self.placeholders.push(Placeholder {
                    path: real.to_path_buf(),
                    identity: identity(real),
                });
                Ok(())
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(error) => Err(cannot("write", shown, &error)),
        }
    }
}

fn cannot(what: &str, path: &Path, error: &std::io::Error) -> BuildError {
    BuildError::files_at(format!("cannot {what} {}: {error}", path.display()), path)
}

fn clash(reason: String, path: &Path) -> BuildError {
    BuildError::clash_at(reason, path)
}

#[derive(PartialEq)]
enum Place {
    Known(Identity),
    Under(Identity, Vec<OsString>),
    Named(PathBuf),
}

fn place(path: &Path) -> Option<Place> {
    let real = resolved(path);
    let mut below = Vec::new();
    for ancestor in real.ancestors() {
        if let Some(found) = identity(ancestor) {
            below.reverse();
            return Some(if below.is_empty() {
                Place::Known(found)
            } else {
                Place::Under(found, below)
            });
        }
        below.extend(ancestor.file_name().map(OsStr::to_os_string));
    }
    Some(Place::Named(real))
}

fn refuse_folders(writes: &[PathBuf]) -> Result<(), BuildError> {
    match writes
        .iter()
        .find(|write| fs::metadata(resolved(write)).is_ok_and(|metadata| metadata.is_dir()))
    {
        Some(folder) => Err(BuildError::files_at(
            format!("cannot write {}: it is a folder", folder.display()),
            folder,
        )),
        None => Ok(()),
    }
}

fn nearest_existing(path: &Path) -> Option<Identity> {
    resolved(path).ancestors().find_map(identity)
}

fn blocked_on_the_way(
    path: &Path,
    missing_may_be_made: bool,
    made_from: Option<&Identity>,
) -> Option<(PathBuf, String)> {
    let components: Vec<Component> = path.components().collect();
    let mut prefix = PathBuf::new();
    for (position, component) in components
        .iter()
        .enumerate()
        .take(components.len().saturating_sub(1))
    {
        prefix.push(component);
        match fs::metadata(&prefix) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Some((prefix, "is not a folder".to_string())),
            Err(error)
                if error.kind() == ErrorKind::NotFound
                    && made_from
                        .is_some_and(|base| nearest_existing(&prefix).as_ref() == Some(base)) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let climbs_out = components[position + 1..].contains(&Component::ParentDir);
                if missing_may_be_made && !climbs_out {
                    return None;
                }
                return Some((prefix, "does not exist".to_string()));
            }
            Err(error) => return Some((prefix, format!("cannot be entered: {error}"))),
        }
    }
    None
}

fn names_a_folder(path: &Path) -> bool {
    let raw = path.as_os_str().to_string_lossy();
    raw.ends_with(std::path::is_separator)
        || raw == "."
        || raw.ends_with("/.")
        || matches!(path.components().next_back(), Some(Component::ParentDir))
}

fn refuse_paths_as_given(folder: Option<&Path>, output: &Path) -> Result<(), BuildError> {
    if let Some(folder) = folder
        && let Some((blocked, why)) = blocked_on_the_way(&folder.join(PROGRAM_FILE), true, None)
    {
        return Err(BuildError::files_at(
            format!(
                "cannot make {}: {} {why}",
                folder.display(),
                blocked.display()
            ),
            folder,
        ));
    }
    let made_from = folder.and_then(nearest_existing);
    if let Some((blocked, why)) = blocked_on_the_way(output, false, made_from.as_ref()) {
        return Err(BuildError::files_at(
            format!(
                "cannot write {}: {} {why}",
                output.display(),
                blocked.display()
            ),
            output,
        ));
    }
    if names_a_folder(output) {
        return Err(BuildError::files_at(
            format!(
                "cannot write {}: the name ends as a folder's does, not a file's",
                output.display()
            ),
            output,
        ));
    }
    Ok(())
}

fn held(path: &Path) -> Option<Identity> {
    identity(&resolved(path))
}

pub fn is_pappaya_source(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy().to_lowercase();
        name.ends_with(".papx") || name.ends_with(".pap")
    })
}

fn targets<'a>(
    output: &'a Path,
    folder: Option<&'a Path>,
    emitted: &'a [PathBuf],
    cache: Option<&'a Path>,
) -> Vec<(&'a Path, Target)> {
    let mut targets = vec![(output, Target::Output)];
    targets.extend(folder.map(|folder| (folder, Target::Rust)));
    targets.extend(emitted.iter().map(|file| (file.as_path(), Target::Rust)));
    targets.extend(cache.map(|cache| (cache, Target::Cache)));
    targets
}

fn holders_of(input: &Path) -> Vec<PathBuf> {
    let named = own_entry(input).unwrap_or_else(|| resolved(input));
    let real = resolved(input);
    named
        .ancestors()
        .skip(1)
        .chain(real.ancestors().skip(1))
        .map(Path::to_path_buf)
        .collect()
}

fn bound_place(destination: &Path, target: Target) -> PathBuf {
    match target {
        Target::Output | Target::Rust if destination.file_name().is_some() => {
            own_entry(destination).unwrap_or_else(|| resolved(destination))
        }
        _ => resolved(destination),
    }
}

fn refuse_inputs<P: PartialEq>(
    inputs: &[PathBuf],
    targets: &[(&Path, Target)],
    place_of: impl Fn(&Path) -> Option<P>,
) -> Result<(), BuildError> {
    let places: Vec<(&Path, Target, P)> = targets
        .iter()
        .filter_map(|&(target, kind)| place_of(target).map(|place| (target, kind, place)))
        .collect();
    for input in inputs {
        let file = place_of(input);
        let holders: Vec<P> = holders_of(input)
            .iter()
            .filter_map(|holder| place_of(holder))
            .collect();
        for (target, kind, place) in &places {
            let relation = if file.as_ref() == Some(place) {
                "is"
            } else if holders.contains(place) {
                "holds"
            } else {
                continue;
            };
            return Err(clash(
                format!(
                    "{} {relation} the program file {}; {}",
                    kind.shown(target),
                    input.display(),
                    kind.hint()
                ),
                target,
            ));
        }
    }
    Ok(())
}

fn refuse_clashes<P: PartialEq>(
    folder: Option<&Path>,
    writes: &[PathBuf],
    place_of: impl Fn(&Path) -> Option<P>,
) -> Result<(), BuildError> {
    let places: Vec<Option<P>> = writes.iter().map(|write| place_of(write)).collect();
    if let Some(folder) = folder
        && places[0].is_some()
        && places[0] == place_of(folder)
    {
        return Err(clash(
            format!(
                "{} is the folder the Rust goes to; name another output with -o",
                writes[0].display()
            ),
            &writes[0],
        ));
    }
    for (position, (write, place)) in writes.iter().zip(&places).enumerate() {
        if place.is_some() && places[..position].contains(place) {
            return Err(clash(
                format!(
                    "{} would be written twice; name another output with -o",
                    write.display()
                ),
                write,
            ));
        }
    }
    Ok(())
}

fn is_folder(folder: &Path, real: &Path, known: Option<&Identity>) -> bool {
    match (known, identity(folder)) {
        (Some(known), Some(found)) => *known == found,
        _ => folder == real,
    }
}

fn is_runtime_entry(name: &OsStr) -> bool {
    let name = name.to_string_lossy().to_lowercase();
    let Some(rest) = name.strip_prefix(RUNTIME_ENTRY) else {
        return false;
    };
    let key = rest.strip_suffix(LOCK_SUFFIX).unwrap_or(rest);
    [FORMER_RUNTIME_KEY_DIGITS, RUNTIME_KEY_DIGITS].contains(&key.len())
        && key.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn own_entry(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Some(resolved(parent).join(name))
}

fn links_on_the_way(path: &Path) -> impl Iterator<Item = PathBuf> {
    path.components()
        .scan(PathBuf::new(), |prefix, component| {
            prefix.push(component);
            Some(prefix.clone())
        })
        .filter(|prefix| fs::symlink_metadata(prefix).is_ok_and(|metadata| metadata.is_symlink()))
        .collect::<Vec<_>>()
        .into_iter()
}

fn is_runtime_lock(entry: &Path) -> bool {
    entry
        .file_name()
        .is_some_and(|name| name.to_string_lossy().to_lowercase().ends_with(LOCK_SUFFIX))
}

fn runtime_entry_holding(path: &Path, cache: &Path) -> Option<PathBuf> {
    let cache = resolved(cache);
    let known = identity(&cache);
    let is_entry = |ancestor: &&Path| {
        ancestor.file_name().is_some_and(is_runtime_entry)
            && ancestor
                .parent()
                .is_some_and(|parent| is_folder(parent, &cache, known.as_ref()))
    };
    [Some(resolved(path)), own_entry(path)]
        .into_iter()
        .chain(links_on_the_way(path).map(|link| own_entry(&link)))
        .flatten()
        .find_map(|named| named.ancestors().find(is_entry).map(Path::to_path_buf))
}

fn refuse_inputs_in_runtime_entries(
    inputs: &[PathBuf],
    cache: Option<&Path>,
) -> Result<(), BuildError> {
    let Some(cache) = cache else {
        return Ok(());
    };
    for input in inputs {
        let Some(entry) = runtime_entry_holding(input, cache) else {
            continue;
        };
        if is_runtime_lock(&entry) {
            return Err(clash(
                format!(
                    "the program file {} is {}, pappaya's runtime lock; move it out of the cache folder",
                    input.display(),
                    entry.display()
                ),
                input,
            ));
        }
        return Err(clash(
            format!(
                "the program file {} is in the runtime cache entry {}, which a build may replace; move it out of the cache folder",
                input.display(),
                entry.display()
            ),
            input,
        ));
    }
    Ok(())
}

fn refuse_writes_in_runtime_entries(
    folder: Option<&Path>,
    writes: &[PathBuf],
    cache: Option<&Path>,
) -> Result<(), BuildError> {
    let Some(cache) = cache else {
        return Ok(());
    };
    for named in folder
        .into_iter()
        .chain(writes.iter().map(PathBuf::as_path))
    {
        if let Some(entry) = runtime_entry_holding(named, cache) {
            if is_runtime_lock(&entry) {
                return Err(clash(
                    format!(
                        "{} is {}, pappaya's runtime lock; name another output",
                        named.display(),
                        entry.display()
                    ),
                    named,
                ));
            }
            return Err(clash(
                format!(
                    "{} is in the runtime cache entry {}, which a build may replace; name another output",
                    named.display(),
                    entry.display()
                ),
                named,
            ));
        }
    }
    Ok(())
}

fn refuse_output_above_folder(output: &Path, folder: Option<&Path>) -> Result<(), BuildError> {
    let Some(folder) = folder else {
        return Ok(());
    };
    let Some(output_place) = place(output) else {
        return Ok(());
    };
    let holder = resolved(folder)
        .ancestors()
        .skip(1)
        .any(|ancestor| place(ancestor).as_ref() == Some(&output_place));
    if holder {
        return Err(clash(
            format!(
                "{} holds the folder the Rust goes to, {}; name another output with -o",
                output.display(),
                folder.display()
            ),
            output,
        ));
    }
    Ok(())
}

pub fn claim(
    inputs: &[PathBuf],
    binary: Binary<'_>,
    emit_rust: Option<&Path>,
    cache: Option<&Path>,
) -> Result<Claimed, BuildError> {
    let output = binary.path();
    let mut writes = vec![output.to_path_buf()];
    if let Some(folder) = emit_rust {
        writes.extend([PROGRAM_FILE, MAP_FILE, SHIM_FILE].map(|name| folder.join(name)));
    }
    let targets = targets(output, emit_rust, &writes[1..], cache);
    refuse_inputs_in_runtime_entries(inputs, cache)?;
    refuse_inputs(inputs, &targets, place)?;
    refuse_clashes(emit_rust, &writes, place)?;
    refuse_output_above_folder(output, emit_rust)?;
    if is_pappaya_source(output) {
        return Err(clash(
            format!(
                "the output {} would be a Pappaya file; name another output with -o",
                output.display()
            ),
            output,
        ));
    }
    refuse_writes_in_runtime_entries(emit_rust, &writes, cache)?;
    refuse_folders(&writes)?;
    refuse_paths_as_given(emit_rust, output)?;
    binary.refuse_existing_default()?;
    let mut claimed = Claimed::default();
    if let Some(folder) = emit_rust {
        claimed.make_folder(&resolved(folder), folder)?;
    }
    if let Binary::Named(output) = binary {
        claimed.hold(&resolved(output), output)?;
    }
    for write in &writes[1..] {
        claimed.hold(&resolved(write), write)?;
    }
    refuse_inputs(inputs, &targets, held)?;
    refuse_clashes(emit_rust, &writes, held)?;
    claimed.inputs = inputs.to_vec();
    claimed.bound = targets
        .iter()
        .filter(|(_, target)| matches!(target, Target::Output | Target::Rust))
        .map(|&(named, target)| (named.to_path_buf(), bound_place(named, target)))
        .collect();
    Ok(claimed)
}
