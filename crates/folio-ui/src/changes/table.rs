//! Two versions of one table: which rows and columns are the same ones, which went and which came
//! (SPEC §7). The cells that stand together are compared by words.

use std::collections::BTreeMap;
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::compare::Words;
use crate::suggest::Piece;

/// A table of a text: the source of its cells, the header first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Source {
    /// Its bytes in the text.
    pub at: Range<usize>,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

/// Two versions of a table as one: a column or a row that went stands before what came there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<Piece>,
    /// The header is the first one.
    pub rows: Vec<Row>,
}

/// A row with a cell for every column of [`Table::columns`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub piece: Piece,
    pub cells: Vec<Words>,
}

/// The tables that stand in the text itself, not in a list or a quote.
pub(super) fn tables(text: &str) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    let mut depth = 0;
    let mut open = false;
    for (event, at) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Table(_)) if depth == 0 => {
                open = true;
                depth += 1;
                out.push(Source {
                    at,
                    header: Vec::new(),
                    rows: Vec::new(),
                });
            }
            Event::End(TagEnd::Table) => {
                open = false;
                depth -= 1;
            }
            Event::Start(tag) => {
                depth += 1;
                let Some(table) = out.last_mut().filter(|_| open) else {
                    continue;
                };
                match tag {
                    Tag::TableRow => table.rows.push(Vec::new()),
                    Tag::TableCell => {
                        let cell = text[at].trim().trim_matches('|').trim().to_owned();
                        table.rows.last_mut().unwrap_or(&mut table.header).push(cell);
                    }
                    _ => {}
                }
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    out
}

/// What stands together in two lists, in the order of both; one with no pair goes alone.
type Pairs = Vec<(Option<usize>, Option<usize>)>;

/// Pairs `n` things with `m` in their order so that the sum of `score` is the greatest; what has no
/// score is no pair. Between two pairs what went stands first.
pub(super) fn align(n: usize, m: usize, score: impl Fn(usize, usize) -> Option<f32>) -> Pairs {
    let scores: Vec<Vec<Option<f32>>> = (0..n).map(|i| (0..m).map(|j| score(i, j)).collect()).collect();
    // The best sum of what is left from (i, j) on.
    let mut best = vec![vec![0.0f32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let alone = best[i + 1][j].max(best[i][j + 1]);
            let pair = scores[i][j].map_or(0.0, |s| s + best[i + 1][j + 1]);
            best[i][j] = alone.max(pair);
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let pair = scores[i][j].map(|s| s + best[i + 1][j + 1]);
        if pair.is_some_and(|p| p >= best[i][j]) {
            out.push((Some(i), Some(j)));
            (i, j) = (i + 1, j + 1);
        } else if best[i + 1][j] >= best[i][j + 1] {
            out.push((Some(i), None));
            i += 1;
        } else {
            out.push((None, Some(j)));
            j += 1;
        }
    }
    out.extend((i..n).map(|i| (Some(i), None)));
    out.extend((j..m).map(|j| (None, Some(j))));
    gone_first(out)
}

fn gone_first(pairs: Pairs) -> Pairs {
    let mut out = Pairs::new();
    let mut new = Pairs::new();
    for p in pairs {
        match p {
            (None, _) => new.push(p),
            (_, None) => out.push(p),
            _ => {
                out.append(&mut new);
                out.push(p);
            }
        }
    }
    out.append(&mut new);
    out
}

/// How much of `a` and `b` is the same, 0..1, whatever its order.
fn share<'a>(a: impl Iterator<Item = &'a str>, b: impl Iterator<Item = &'a str>) -> f32 {
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut n, mut common) = (0, 0);
    for x in a {
        *left.entry(x).or_default() += 1;
        n += 1;
    }
    for x in b {
        n += 1;
        if let Some(k) = left.get_mut(x).filter(|k| **k > 0) {
            *k -= 1;
            common += 1;
        }
    }
    if n == 0 { 0.0 } else { 2.0 * common as f32 / n as f32 }
}

/// How alike two cells are; two empty ones say nothing.
fn alike(a: &str, b: &str) -> Option<f32> {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => None,
        _ if a == b => Some(1.0),
        _ => Some(share(a.split_whitespace(), b.split_whitespace())),
    }
}

impl Source {
    fn column(&self, i: usize) -> impl Iterator<Item = &str> {
        self.rows
            .iter()
            .filter_map(move |r| r.get(i))
            .map(String::as_str)
            .filter(|c| !c.is_empty())
    }

    fn cells(&self) -> impl Iterator<Item = &str> {
        let all = self.header.iter().chain(self.rows.iter().flatten());
        all.map(String::as_str).filter(|c| !c.is_empty())
    }

    /// The columns: the ones with the same title, else with much the same cells.
    fn columns(&self, now: &Source) -> Pairs {
        align(self.header.len(), now.header.len(), |i, j| {
            let same = share(self.column(i), now.column(j));
            match (&self.header[i], &now.header[j]) {
                (a, b) if a == b && !a.is_empty() => Some(1.0 + same),
                (a, b) if a == b => Some(0.3 + same),
                _ => (same >= 0.5).then_some(same),
            }
        })
    }

    /// The rows by the cells of the columns in both; the first cell names its row.
    fn rows(&self, now: &Source, columns: &Pairs) -> Pairs {
        let both: Vec<(usize, usize)> = columns.iter().filter_map(|(i, j)| Some(((*i)?, (*j)?))).collect();
        align(self.rows.len(), now.rows.len(), |r, s| {
            let (was, now) = (&self.rows[r], &now.rows[s]);
            let cells = || both.iter().map(|&(i, j)| alike(cell(was, i), cell(now, j)));
            let known: Vec<f32> = cells().flatten().collect();
            if known.is_empty() {
                // Empty rows, or no column in both.
                return (!both.is_empty()).then_some(0.1);
            }
            let named = cells().next().flatten() == Some(1.0);
            let score = known.iter().sum::<f32>() / known.len() as f32 + if named { 0.5 } else { 0.0 };
            (score >= 0.4).then_some(score)
        })
    }
}

fn cell(row: &[String], i: usize) -> &str {
    row.get(i).map_or("", String::as_str)
}

/// How much `a` and `b` are one table: `None` when they are two.
pub(super) fn same_table(a: &Source, b: &Source) -> Option<f32> {
    let titles = share(a.header.iter().map(String::as_str), b.header.iter().map(String::as_str));
    let score = titles + share(a.cells(), b.cells());
    (score >= 0.5).then_some(score)
}

fn piece(pair: (Option<usize>, Option<usize>)) -> Piece {
    match pair {
        (Some(_), Some(_)) => Piece::Same,
        (Some(_), None) => Piece::Gone,
        (None, _) => Piece::New,
    }
}

impl Table {
    pub(super) fn between(was: &Source, now: &Source) -> Table {
        let columns = was.columns(now);
        let row = |piece: Piece, a: Option<&Vec<String>>, b: Option<&Vec<String>>| Row {
            piece,
            cells: columns
                .iter()
                .map(|(i, j)| {
                    let at = |r: Option<&Vec<String>>, i: Option<usize>| match (r, i) {
                        (Some(r), Some(i)) => cell(r, i).to_owned(),
                        _ => String::new(),
                    };
                    Words::between(&at(a, *i), &at(b, *j))
                })
                .collect(),
        };
        let mut rows = vec![row(Piece::Same, Some(&was.header), Some(&now.header))];
        rows.extend(was.rows(now, &columns).into_iter().map(|p| {
            row(
                piece(p),
                p.0.and_then(|i| was.rows.get(i)),
                p.1.and_then(|j| now.rows.get(j)),
            )
        }));
        Table {
            columns: columns.into_iter().map(piece).collect(),
            rows,
        }
    }

    /// A table that is there in one version only.
    pub(super) fn whole(t: &Source, piece: Piece) -> Table {
        let row = |cells: &Vec<String>| Row {
            piece,
            cells: (0..t.header.len())
                .map(|i| Words::whole(cell(cells, i), piece))
                .collect(),
        };
        Table {
            columns: vec![piece; t.header.len()],
            rows: std::iter::once(&t.header).chain(&t.rows).map(row).collect(),
        }
    }

    pub fn changed(&self) -> bool {
        let words = |r: &Row| r.cells.iter().any(Words::changed);
        self.columns.iter().any(|p| *p != Piece::Same) || self.rows.iter().any(|r| r.piece != Piece::Same || words(r))
    }
}
