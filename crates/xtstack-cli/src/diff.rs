const LCS_LIMIT: usize = 400_000;
const CONTEXT: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Same,
    Removed,
    Added,
}

fn split_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    for line in &mut lines {
        if let Some(stripped) = line.strip_suffix('\r') {
            *line = stripped;
        }
    }
    lines
}

fn kept<T: PartialEq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut out: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    if a.len().saturating_mul(b.len()) <= LCS_LIMIT {
        let width = b.len() + 1;
        let mut best = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                best[i * width + j] = if a[i] == b[j] {
                    best[(i + 1) * width + j + 1] + 1
                } else {
                    best[(i + 1) * width + j].max(best[i * width + j + 1])
                };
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

struct Line<'a> {
    op: Op,
    text: &'a str,
}

fn lines<'a>(old: &'a str, new: &'a str) -> Vec<Line<'a>> {
    let (a, b) = (split_lines(old), split_lines(new));
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut keep = kept(&a, &b);
    keep.push((a.len(), b.len()));
    for (x, y) in keep {
        while i < x {
            out.push(Line { op: Op::Removed, text: a[i] });
            i += 1;
        }
        while j < y {
            out.push(Line { op: Op::Added, text: b[j] });
            j += 1;
        }
        if x < a.len() {
            out.push(Line { op: Op::Same, text: a[x] });
            i = x + 1;
            j = y + 1;
        }
    }
    out
}

fn hunk_ranges(ops: &[Line]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (at, line) in ops.iter().enumerate() {
        if line.op == Op::Same {
            continue;
        }
        let start = at.saturating_sub(CONTEXT);
        let end = (at + CONTEXT + 1).min(ops.len());
        if let Some(last) = out.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
        } else {
            out.push((start, end));
        }
    }
    out
}

pub fn unified(path: &str, old: &str, new: &str, from: u32, to: u32) -> Vec<String> {
    let ops = lines(old, new);
    let mut out = vec![format!("--- {path} ({from} -> {to})")];
    for (start, end) in hunk_ranges(&ops) {
        let before = &ops[..start];
        let old_before = before.iter().filter(|l| l.op != Op::Added).count();
        let new_before = before.iter().filter(|l| l.op != Op::Removed).count();
        let old_len = ops[start..end].iter().filter(|l| l.op != Op::Added).count();
        let new_len = ops[start..end].iter().filter(|l| l.op != Op::Removed).count();
        let old_start = if old_len == 0 { old_before } else { old_before + 1 };
        let new_start = if new_len == 0 { new_before } else { new_before + 1 };
        out.push(format!("@@ -{old_start},{old_len} +{new_start},{new_len} @@"));
        for line in &ops[start..end] {
            let mark = match line.op {
                Op::Same => ' ',
                Op::Removed => '-',
                Op::Added => '+',
            };
            out.push(format!("{mark}{}", line.text));
        }
    }
    out
}
