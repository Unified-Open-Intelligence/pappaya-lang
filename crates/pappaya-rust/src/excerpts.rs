use crate::code::string_literal;
use crate::map::Writer;
use crate::types::RUNTIME;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExcerptCluster {
    pub at: u32,
    pub chars: u32,
    pub width: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    pub shown: String,
    pub clusters: Vec<ExcerptCluster>,
}

pub type Measure = fn(u32, &str) -> Excerpt;

fn is_plain(line: &str) -> bool {
    line.chars()
        .all(|c| c == '\t' || c == ' ' || c.is_ascii_graphic())
}

fn numbered_lines(source: &str) -> impl Iterator<Item = (u32, &str)> {
    source
        .split('\n')
        .map(|raw| raw.strip_suffix('\r').unwrap_or(raw))
        .zip(1..)
        .map(|(line, number)| (number, line))
}

fn is_one_letter_wide(cluster: &ExcerptCluster) -> bool {
    cluster.chars == 1 && cluster.width == 1
}

fn stored(cluster: &ExcerptCluster) -> String {
    format!("({}, {}, {})", cluster.at, cluster.chars, cluster.width)
}

fn stored_clusters(excerpt: &Excerpt) -> Vec<String> {
    excerpt
        .clusters
        .iter()
        .filter(|cluster| !is_one_letter_wide(cluster))
        .map(stored)
        .collect()
}

pub fn lines(source: &str, measure: Measure, out: &mut Writer) {
    out.open("lines: &[");
    for (number, text) in numbered_lines(source).filter(|(_, text)| !is_plain(text)) {
        let excerpt = measure(number, text);
        let clusters = stored_clusters(&excerpt);
        out.open(&format!("{RUNTIME}::Line {{"));
        out.line(&format!("number: {number},"));
        out.line(&format!("shown: {},", string_literal(&excerpt.shown)));
        out.line(&format!("clusters: &[{}],", clusters.join(", ")));
        out.close("},");
    }
    out.close("],");
}
