use std::ops::Range;

const LIMIT: usize = 400_000;

fn tokens(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last = None;
    for (at, ch) in text.char_indices() {
        let kind = if ch.is_alphanumeric() {
            0
        } else if ch.is_whitespace() {
            1
        } else {
            2
        };
        let end = at + ch.len_utf8();
        match out.last_mut() {
            Some(range) if last == Some(kind) && kind != 2 => range.end = end,
            _ => out.push(at..end),
        }
        last = Some(kind);
    }
    out
}

fn kept<T: PartialEq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut out: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    if a.len() * b.len() <= LIMIT {
        let width = b.len() + 1;
        let mut best = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                best[i * width + j] =
                    if a[i] == b[j] { best[(i + 1) * width + j + 1] + 1 } else { best[(i + 1) * width + j].max(best[i * width + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                out.push((head + i, head + j));
                (i, j) = (i + 1, j + 1);
            } else if best[(i + 1) * width + j] >= best[i * width + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..tail).map(|i| (old.len() - tail + i, new.len() - tail + i)));
    out
}

fn gaps(text: &str, tokens: &[Range<usize>], kept: impl Iterator<Item = usize>) -> Vec<Range<usize>> {
    let mut same = vec![false; tokens.len()];
    kept.for_each(|i| same[i] = true);
    let mut out: Vec<Range<usize>> = Vec::new();
    for (token, _) in tokens.iter().zip(&same).filter(|(_, same)| !**same) {
        match out.last_mut() {
            Some(range) if text[range.end..token.start].trim().is_empty() => range.end = token.end,
            _ => out.push(token.clone()),
        }
    }
    out.into_iter()
        .map(|range| {
            let part = &text[range.clone()];
            let inner = part.trim();
            if inner.is_empty() {
                return range;
            }
            let start = range.start + part.len() - part.trim_start().len();
            start..start + inner.len()
        })
        .collect()
}

pub fn words(old: &str, new: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (a, b) = (tokens(old), tokens(new));
    let left: Vec<&str> = a.iter().map(|r| &old[r.clone()]).collect();
    let right: Vec<&str> = b.iter().map(|r| &new[r.clone()]).collect();
    let same = kept(&left, &right);
    (gaps(old, &a, same.iter().map(|p| p.0)), gaps(new, &b, same.iter().map(|p| p.1)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Same(String),
    Folded(usize),
    Removed(String, Vec<Range<usize>>),
    Added(String, Vec<Range<usize>>),
}

fn fold(same: &[&str], first: bool, last: bool, out: &mut Vec<Line>) {
    let (before, after) = (usize::from(!first), usize::from(!last));
    if same.len() <= before + after + 1 {
        out.extend(same.iter().map(|l| Line::Same((*l).into())));
        return;
    }
    out.extend(same[..before].iter().map(|l| Line::Same((*l).into())));
    out.push(Line::Folded(same.len() - before - after));
    out.extend(same[same.len() - after..].iter().map(|l| Line::Same((*l).into())));
}

fn one(range: Range<usize>) -> Vec<Range<usize>> {
    vec![range]
}

pub fn lines(old: &str, new: &str) -> Vec<Line> {
    let split = |text: &'_ str| -> Vec<String> { if text.is_empty() { Vec::new() } else { text.split('\n').map(str::to_owned).collect() } };
    let (a, b) = (split(old), split(new));
    let mut same = kept(&a, &b);
    same.push((a.len(), b.len()));
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut run: Vec<&str> = Vec::new();
    let mut first = true;
    for (x, y) in same {
        if i < x || j < y {
            if !run.is_empty() {
                fold(&run, first, false, &mut out);
                run.clear();
            }
            first = false;
            let (cut, add) = (&a[i..x], &b[j..y]);
            let paired: Vec<_> = cut.iter().zip(add).map(|(c, n)| words(c, n)).collect();
            let whole = |text: &str| if text.is_empty() { Vec::new() } else { one(0..text.len()) };
            out.extend(
                cut.iter().enumerate().map(|(n, l)| Line::Removed(l.clone(), paired.get(n).map_or_else(|| whole(l), |p| p.0.clone()))),
            );
            out.extend(
                add.iter().enumerate().map(|(n, l)| Line::Added(l.clone(), paired.get(n).map_or_else(|| whole(l), |p| p.1.clone()))),
            );
        }
        if x < a.len() {
            run.push(&a[x]);
        }
        (i, j) = (x + 1, y + 1);
    }
    if !run.is_empty() {
        fold(&run, first, true, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut<'a>(text: &'a str, ranges: &[Range<usize>]) -> Vec<&'a str> {
        ranges.iter().map(|r| &text[r.clone()]).collect()
    }

    #[test]
    fn only_the_changed_words_are_marked() {
        let (old, new) = ("Export the filter by email", "Export the new filter by mail");
        let (gone, added) = words(old, new);
        assert_eq!((cut(old, &gone), cut(new, &added)), (vec!["email"], vec!["new", "mail"]));
        assert_eq!(words("Active", "New"), (one(0..6), one(0..3)));
        assert_eq!(words("", "6"), (vec![], one(0..1)));
        assert_eq!(words("caf\u{e9} one", "caf\u{e9} two"), (one(6..9), one(6..9)));
    }

    #[test]
    fn long_text_shows_changed_lines_and_folds_the_rest() {
        let old = "a\nb\nc\nd\ne\nf";
        let new = "a\nb\nc\nd\ne two\nf\ng";
        assert_eq!(
            lines(old, new),
            vec![
                Line::Folded(3),
                Line::Same("d".into()),
                Line::Removed("e".into(), vec![]),
                Line::Added("e two".into(), one(2..5)),
                Line::Same("f".into()),
                Line::Added("g".into(), one(0..1)),
            ]
        );
        assert_eq!(lines("", "a"), vec![Line::Added("a".into(), one(0..1))]);
        assert_eq!(lines("a", ""), vec![Line::Removed("a".into(), one(0..1))]);
    }

    #[test]
    fn very_long_text_does_not_hang() {
        let old: Vec<String> = (0..4000).map(|n| format!("old {n}")).collect();
        let new: Vec<String> = (0..4000).map(|n| format!("new {n}")).collect();
        assert_eq!(lines(&old.join("\n"), &new.join("\n")).len(), 8000);
    }
}
