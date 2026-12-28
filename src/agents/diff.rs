const CONTEXT: usize = 3;
const MAX_CELLS: usize = 4_000_000;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Hunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Op<'a> {
    Same(&'a str),
    Del(&'a str),
    Add(&'a str),
}

impl Hunk {
    pub fn line(&self) -> u32 {
        (self.new_start + self.lines.iter().take_while(|l| l.starts_with(' ')).count() as u32).max(1)
    }
}

fn ops<'a>(old: &'a str, new: &'a str) -> Vec<Op<'a>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut out: Vec<Op> = a[..head].iter().map(|l| Op::Same(l)).collect();
    let (n, m) = (x.len(), y.len());
    if (n + 1) * (m + 1) > MAX_CELLS {
        out.extend(x.iter().map(|l| Op::Del(l)).chain(y.iter().map(|l| Op::Add(l))));
    } else {
        let w = m + 1;
        let mut t = vec![0u32; (n + 1) * w];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * w + j] = if x[i] == y[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n || j < m {
            if i < n && j < m && x[i] == y[j] {
                out.push(Op::Same(x[i]));
                (i, j) = (i + 1, j + 1);
            } else if j == m || (i < n && t[(i + 1) * w + j] >= t[i * w + j + 1]) {
                out.push(Op::Del(x[i]));
                i += 1;
            } else {
                out.push(Op::Add(y[j]));
                j += 1;
            }
        }
    }
    out.extend(a[a.len() - tail..].iter().map(|l| Op::Same(l)));
    out
}

fn group(ops: &[Op]) -> (Vec<Hunk>, Vec<Option<usize>>) {
    let changes: Vec<usize> = (0..ops.len()).filter(|&i| !matches!(ops[i], Op::Same(_))).collect();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for c in changes {
        match spans.last_mut() {
            Some(s) if c <= s.1 + CONTEXT * 2 => s.1 = c,
            _ => spans.push((c, c)),
        }
    }
    let mut owner = vec![None; ops.len()];
    let hunks = spans
        .iter()
        .enumerate()
        .map(|(k, &(first, last))| {
            let (from, to) = (first.saturating_sub(CONTEXT), (last + 1 + CONTEXT).min(ops.len()));
            let before = &ops[..from];
            let old_start = before.iter().filter(|o| !matches!(o, Op::Add(_))).count() as u32 + 1;
            let new_start = before.iter().filter(|o| !matches!(o, Op::Del(_))).count() as u32 + 1;
            let lines = (from..to)
                .map(|i| {
                    let (sign, text) = match ops[i] {
                        Op::Same(t) => (' ', t),
                        Op::Del(t) => ('-', t),
                        Op::Add(t) => ('+', t),
                    };
                    if sign != ' ' {
                        owner[i] = Some(k);
                    }
                    format!("{sign}{}", text.trim_end_matches(['\n', '\r']))
                })
                .collect();
            Hunk { old_start, new_start, lines }
        })
        .collect();
    (hunks, owner)
}

pub fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    group(&ops(old, new)).0
}

fn flush(out: &mut Vec<(Option<usize>, Option<usize>)>, dels: &mut Vec<usize>, adds: &mut Vec<usize>) {
    out.extend((0..dels.len().max(adds.len())).map(|k| (dels.get(k).copied(), adds.get(k).copied())));
    dels.clear();
    adds.clear();
}

pub fn pairs(old: &[String], new: &[String]) -> Vec<(Option<usize>, Option<usize>)> {
    let line = |s: &String| format!("{}\n", s.replace('\n', "\u{1}"));
    let (a, b): (String, String) = (old.iter().map(line).collect(), new.iter().map(line).collect());
    let (mut out, mut dels, mut adds, mut i, mut j) = (Vec::new(), Vec::new(), Vec::new(), 0, 0);
    for op in ops(&a, &b) {
        match op {
            Op::Same(_) => {
                flush(&mut out, &mut dels, &mut adds);
                out.push((Some(i), Some(j)));
                (i, j) = (i + 1, j + 1);
            }
            Op::Del(_) => {
                dels.push(i);
                i += 1;
            }
            Op::Add(_) => {
                adds.push(j);
                j += 1;
            }
        }
    }
    flush(&mut out, &mut dels, &mut adds);
    out
}

pub fn sides(hunks: &[Hunk], whole: Option<&[String]>) -> Option<(String, String)> {
    let (mut old, mut new) = (Vec::<&str>::new(), Vec::<&str>::new());
    for h in hunks {
        let to = (h.new_start as usize).saturating_sub(1);
        if to < new.len() {
            return None;
        }
        if to > new.len() {
            let gap = whole?.get(new.len()..to)?.iter().map(String::as_str);
            old.extend(gap.clone());
            new.extend(gap);
        }
        for l in &h.lines {
            let (sign, text) = l.split_at(l.chars().next().map_or(0, char::len_utf8));
            if sign != "+" {
                old.push(text);
            }
            if sign != "-" {
                new.push(text);
            }
        }
    }
    if let Some(w) = whole {
        let rest = w.get(new.len()..)?.iter().map(String::as_str);
        old.extend(rest.clone());
        new.extend(rest);
    }
    Some((old.join("\n"), new.join("\n")))
}

pub fn apply(old: &str, new: &str, accepted: &[bool]) -> String {
    let ops = ops(old, new);
    let owner = group(&ops).1;
    let keep = |k: Option<usize>| k.is_some_and(|k| accepted.get(k).copied().unwrap_or(true));
    ops.iter()
        .zip(owner)
        .filter_map(|(op, k)| match *op {
            Op::Same(t) => Some(t),
            Op::Del(t) => (!keep(k)).then_some(t),
            Op::Add(t) => keep(k).then_some(t),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_apart_changes_make_two_hunks_and_either_can_be_applied() {
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 2\n", "line two\n").replace("line 18\n", "line eighteen\nextra\n");
        let h = hunks(&old, &new);
        assert_eq!(h.len(), 2);
        assert_eq!((h[0].old_start, h[0].lines[..3].to_vec()), (1, vec![" line 1".to_string(), "-line 2".into(), "+line two".into()]));
        assert_eq!((h[1].old_start, h[1].new_start), (15, 15));
        assert_eq!(apply(&old, &new, &[true, true]), new);
        assert_eq!(apply(&old, &new, &[false, false]), old);
        let first = apply(&old, &new, &[true, false]);
        assert!(first.contains("line two\n") && first.contains("line 18\n") && !first.contains("extra"));
    }

    #[test]
    fn hunks_and_the_file_give_back_both_sides_and_cells_pair_up() {
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 2\n", "line two\n").replace("line 18\n", "line eighteen\n");
        let whole: Vec<String> = new.lines().map(String::from).collect();
        let (a, b) = sides(&hunks(&old, &new), Some(&whole)).expect("whole file known");
        assert_eq!((a.as_str(), b.as_str()), (old.trim_end(), new.trim_end()));
        assert_eq!(sides(&hunks(&old, &new), None), None, "a gap without the file is unknown");
        let list = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pairs(&list(&["a", "b", "c"]), &list(&["a", "x", "c", "d"])), [(Some(0), Some(0)), (Some(1), Some(1)), (Some(2), Some(2)), (None, Some(3))]);
    }

    #[test]
    fn a_new_file_is_one_added_hunk_and_a_missing_newline_survives() {
        let h = hunks("", "a\nb");
        assert_eq!(h, vec![Hunk { old_start: 1, new_start: 1, lines: vec!["+a".into(), "+b".into()] }]);
        assert_eq!(apply("x\ny", "x\nz", &[true]), "x\nz");
        assert!(hunks("same\n", "same\n").is_empty());
    }
}
