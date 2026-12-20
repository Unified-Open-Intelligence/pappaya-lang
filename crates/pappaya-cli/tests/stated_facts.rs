use std::fs;
use std::path::PathBuf;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bytes(path: &str) -> Vec<u8> {
    fs::read(repo().join(path)).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
}

fn text(path: &str) -> String {
    fs::read_to_string(repo().join(path)).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 24 || data[..8] != PNG_SIGNATURE || &data[12..16] != b"IHDR" {
        return None;
    }
    let number =
        |at: usize| u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    Some((number(16), number(20)))
}

fn ico_sizes(data: &[u8]) -> Option<Vec<(u32, u32)>> {
    if data.len() < 6 || data[..4] != [0, 0, 1, 0] {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([data[4], data[5]]));
    let side = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
    (0..count)
        .map(|index| {
            let entry = data.get(6 + index * 16..6 + index * 16 + 16)?;
            Some((side(entry[0]), side(entry[1])))
        })
        .collect()
}

fn table_row<'a>(readme: &'a str, file: &str) -> &'a str {
    let cell = format!("| `{file}` |");
    readme
        .lines()
        .find(|line| line.starts_with(&cell))
        .unwrap_or_else(|| panic!("no table row for {file}"))
}

const PNG_ICONS: [(&str, &str, u32, u32); 6] = [
    ("Pappaya-Favicon-16.png", "16 by 16", 16, 16),
    ("Pappaya-Favicon-32.png", "32 by 32", 32, 32),
    ("Pappaya-Apple-Touch-Icon.png", "180 by 180", 180, 180),
    ("Pappaya-Icon-192.png", "192 by 192", 192, 192),
    ("Pappaya-Icon-512.png", "512 by 512", 512, 512),
    ("Pappaya-Social-Preview.png", "1280 by 640", 1280, 640),
];

#[test]
fn each_brand_png_has_the_size_its_row_states() {
    let readme = text("brand/README.md");
    for (png, stated, width, height) in PNG_ICONS {
        assert!(
            table_row(&readme, png).contains(stated),
            "{png} does not state {stated}"
        );
        assert_eq!(
            png_size(&bytes(&format!("brand/{png}"))),
            Some((width, height)),
            "{png}"
        );
    }
}

#[test]
fn the_brand_ico_holds_the_sizes_its_row_states() {
    let readme = text("brand/README.md");
    assert!(table_row(&readme, "Pappaya-Favicon.ico").contains("ICO (16, 32 and 48 pixels)"));
    let mut sizes = ico_sizes(&bytes("brand/Pappaya-Favicon.ico")).expect("an ICO directory");
    sizes.sort();
    assert_eq!(sizes, [(16, 16), (32, 32), (48, 48)]);
}

#[test]
fn the_image_readers_refuse_what_is_not_their_format() {
    let mut png = PNG_SIGNATURE.to_vec();
    png.extend([0, 0, 0, 13]);
    png.extend(b"IHDR");
    png.extend(7u32.to_be_bytes());
    png.extend(9u32.to_be_bytes());
    assert_eq!(png_size(&png), Some((7, 9)));
    png[1] = b'Q';
    assert_eq!(png_size(&png), None);
    let mut ico = vec![0, 0, 1, 0, 1, 0];
    ico.extend([0, 0, 0, 0]);
    ico.extend([0; 12]);
    assert_eq!(ico_sizes(&ico), Some(vec![(256, 256)]));
    ico[4] = 2;
    assert_eq!(ico_sizes(&ico), None);
}
