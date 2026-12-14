use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Int(i64),
    Text(String),
}

impl Cell {
    pub fn text(&self) -> &str {
        if let Cell::Text(s) = self { s } else { "" }
    }

    pub fn int(&self) -> Option<i64> {
        if let Cell::Int(n) = self { Some(*n) } else { None }
    }
}

pub struct Table {
    cols: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn get<'a>(&self, row: &'a [Cell], col: &str) -> &'a Cell {
        self.cols.iter().position(|c| c == col).and_then(|i| row.get(i)).unwrap_or(&Cell::Null)
    }
}

pub struct Db {
    main: Vec<u8>,
    wal: HashMap<u32, Vec<u8>>,
    size: usize,
    usable: usize,
}

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    Some(b.get(at..at + n)?.iter().fold(0, |v, &x| v << 8 | u64::from(x)))
}

fn varint(b: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for i in 0..9 {
        let x = *b.get(at + i)?;
        if i == 8 {
            return Some((v << 8 | u64::from(x), 9));
        }
        v = v << 7 | u64::from(x & 0x7f);
        if x & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

fn wal(bytes: &[u8], size: usize) -> HashMap<u32, Vec<u8>> {
    let mut pages = HashMap::new();
    let ok = matches!(be(bytes, 0, 4), Some(0x377f_0682 | 0x377f_0683)) && be(bytes, 8, 4) == Some(size as u64);
    let (Some(salt), true) = (bytes.get(16..24), ok) else { return pages };
    let (mut at, mut pending) = (32, Vec::new());
    while let (Some(head), Some(page)) = (bytes.get(at..at + 24), bytes.get(at + 24..at + 24 + size)) {
        if &head[8..16] != salt {
            break;
        }
        pending.push((be(head, 0, 4).unwrap_or(0) as u32, page));
        if be(head, 4, 4).is_some_and(|n| n > 0) {
            pages.extend(pending.drain(..).map(|(n, p)| (n, p.to_vec())));
        }
        at += 24 + size;
    }
    pages
}

pub fn open(path: &Path) -> Option<Db> {
    let main = std::fs::read(path).ok()?;
    if !main.starts_with(b"SQLite format 3\0") || be(&main, 56, 4) != Some(1) {
        return None;
    }
    let size = match be(&main, 16, 2)? {
        1 => 65_536,
        n => n as usize,
    };
    let usable = size.checked_sub(be(&main, 20, 1)? as usize).filter(|u| size >= 512 && *u >= 480)?;
    let mut wal_path = path.as_os_str().to_owned();
    wal_path.push("-wal");
    let wal = std::fs::read(wal_path).map_or_else(|_| HashMap::new(), |b| wal(&b, size));
    Some(Db { main, wal, size, usable })
}

impl Db {
    fn page(&self, n: u32) -> Option<&[u8]> {
        match self.wal.get(&n) {
            Some(p) => Some(p),
            None => self.main.get((n as usize).checked_sub(1)? * self.size..n as usize * self.size),
        }
    }

    fn payload(&self, p: &[u8], at: usize) -> Option<Vec<u8>> {
        let (len, a) = varint(p, at)?;
        let (_, b) = varint(p, at + a)?;
        let (len, start, u) = (len as usize, at + a + b, self.usable);
        let (x, m) = (u - 35, (u - 12) * 32 / 255 - 23);
        let k = m + (len.saturating_sub(m)) % (u - 4);
        let local = if len <= x { len } else if k <= x { k } else { m };
        let mut out = p.get(start..start + local)?.to_vec();
        let mut next = if local < len { be(p, start + local, 4)? as u32 } else { 0 };
        while out.len() < len && next != 0 {
            let o = self.page(next)?;
            let take = (len - out.len()).min(u - 4);
            out.extend_from_slice(o.get(4..4 + take)?);
            next = be(o, 0, 4)? as u32;
        }
        (out.len() == len).then_some(out)
    }

    fn walk(&self, n: u32, depth: u8, out: &mut Vec<Vec<Cell>>) {
        let Some(p) = self.page(n).filter(|_| depth < 24) else { return };
        let h = if n == 1 { 100 } else { 0 };
        let (kind, cells) = (p.get(h).copied().unwrap_or(0), be(p, h + 3, 2).unwrap_or(0) as usize);
        let at = |i: usize, head: usize| be(p, h + head + 2 * i, 2).map(|o| o as usize);
        match kind {
            0x0d => out.extend((0..cells).filter_map(|i| record(&self.payload(p, at(i, 8)?)?))),
            0x05 => {
                for i in 0..cells {
                    if let Some(child) = at(i, 12).and_then(|o| be(p, o, 4)) {
                        self.walk(child as u32, depth + 1, out);
                    }
                }
                if let Some(right) = be(p, h + 8, 4) {
                    self.walk(right as u32, depth + 1, out);
                }
            }
            _ => {}
        }
    }

    pub fn table(&self, name: &str) -> Option<Table> {
        let mut master = Vec::new();
        self.walk(1, 0, &mut master);
        let row = master.into_iter().find(|r| r.first().map(Cell::text) == Some("table") && r.get(1).map(Cell::text) == Some(name))?;
        let mut rows = Vec::new();
        self.walk(u32::try_from(row.get(3)?.int()?).ok()?, 0, &mut rows);
        Some(Table { cols: columns(row.get(4)?.text()), rows })
    }
}

fn record(b: &[u8]) -> Option<Vec<Cell>> {
    let (head, mut at) = varint(b, 0)?;
    let mut body = head as usize;
    let mut out = Vec::new();
    while at < head as usize {
        let (t, n) = varint(b, at)?;
        at += n;
        let (cell, len) = match t {
            0 => (Cell::Null, 0),
            1..=6 => {
                let len = [1, 2, 3, 4, 6, 8][t as usize - 1];
                let raw = be(b, body, len)?;
                let shift = 64 - 8 * len as u32;
                (Cell::Int(((raw << shift) as i64) >> shift), len)
            }
            7 => (Cell::Null, 8),
            8 | 9 => (Cell::Int(t as i64 - 8), 0),
            t if t >= 13 && t % 2 == 1 => {
                let len = (t as usize - 13) / 2;
                (Cell::Text(String::from_utf8_lossy(b.get(body..body + len)?).into_owned()), len)
            }
            t => (Cell::Null, (t as usize).saturating_sub(12) / 2),
        };
        out.push(cell);
        body += len;
    }
    Some(out)
}

fn columns(sql: &str) -> Vec<String> {
    let body = sql.split_once('(').map_or("", |s| s.1);
    let mut out = Vec::new();
    for part in body.split(',') {
        let word = part.split_whitespace().next().unwrap_or_default();
        if ["CONSTRAINT", "PRIMARY", "FOREIGN", "UNIQUE", "CHECK"].contains(&word.to_uppercase().as_str()) {
            break;
        }
        out.push(word.trim_matches(['`', '"', '[', ']']).to_string());
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const SIZE: usize = 512;

    fn varint_of(mut v: u64) -> Vec<u8> {
        let mut out = vec![(v & 0x7f) as u8];
        v >>= 7;
        while v > 0 {
            out.insert(0, (v & 0x7f) as u8 | 0x80);
            v >>= 7;
        }
        out
    }

    pub fn row(cells: &[Cell]) -> Vec<u8> {
        let (mut types, mut body) = (Vec::new(), Vec::new());
        for c in cells {
            match c {
                Cell::Null => types.push(0),
                Cell::Int(n) => {
                    types.push(6);
                    body.extend(n.to_be_bytes());
                }
                Cell::Text(s) => {
                    types.extend(varint_of(13 + 2 * s.len() as u64));
                    body.extend(s.as_bytes());
                }
            }
        }
        let mut out = varint_of(types.len() as u64 + 1);
        out.extend(types);
        out.extend(body);
        out
    }

    fn leaf(rows: &[Vec<u8>], at: usize, pages: &mut Vec<Vec<u8>>) -> Vec<u8> {
        let mut page = vec![0u8; SIZE];
        let (x, m) = (SIZE - 35, (SIZE - 12) * 32 / 255 - 23);
        let mut end = SIZE;
        page[at] = 0x0d;
        page[at + 3..at + 5].copy_from_slice(&(rows.len() as u16).to_be_bytes());
        for (i, r) in rows.iter().enumerate() {
            let mut cell = varint_of(r.len() as u64);
            cell.extend(varint_of(i as u64 + 1));
            let k = m + (r.len().saturating_sub(m)) % (SIZE - 4);
            let local = if r.len() <= x { r.len() } else if k <= x { k } else { m };
            cell.extend(&r[..local]);
            if local < r.len() {
                let mut rest = &r[local..];
                cell.extend((pages.len() as u32 + 1).to_be_bytes());
                while !rest.is_empty() {
                    let take = rest.len().min(SIZE - 4);
                    let mut o = vec![0u8; SIZE];
                    let next = if take < rest.len() { pages.len() as u32 + 2 } else { 0 };
                    o[..4].copy_from_slice(&next.to_be_bytes());
                    o[4..4 + take].copy_from_slice(&rest[..take]);
                    pages.push(o);
                    rest = &rest[take..];
                }
            }
            end -= cell.len();
            page[end..end + cell.len()].copy_from_slice(&cell);
            page[at + 8 + 2 * i..at + 10 + 2 * i].copy_from_slice(&(end as u16).to_be_bytes());
        }
        page
    }

    pub fn write(path: &Path, name: &str, cols: &str, rows: &[Vec<Cell>], wal_rows: Option<&[Vec<Cell>]>) {
        let sql = format!("CREATE TABLE `{name}` ({cols}, CONSTRAINT `pk` PRIMARY KEY(`a`, `b`))");
        let mut pages: Vec<Vec<u8>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let master = row(&[Cell::Text("table".into()), Cell::Text(name.into()), Cell::Text(name.into()), Cell::Int(2), Cell::Text(sql)]);
        let half = rows.len() / 2;
        let encode = |rows: &[Vec<Cell>]| rows.iter().map(|r| row(r)).collect::<Vec<_>>();
        let first = leaf(&[master], 100, &mut pages);
        let (left, right) = (leaf(&encode(&rows[..half]), 0, &mut pages), leaf(&encode(&rows[half..]), 0, &mut pages));
        (pages[0], pages[2], pages[3]) = (first, left, right);
        let mut interior = vec![0u8; SIZE];
        interior[0] = 0x05;
        interior[3..5].copy_from_slice(&1u16.to_be_bytes());
        interior[8..12].copy_from_slice(&4u32.to_be_bytes());
        interior[12..14].copy_from_slice(&((SIZE - 6) as u16).to_be_bytes());
        interior[SIZE - 6..SIZE - 2].copy_from_slice(&3u32.to_be_bytes());
        interior[SIZE - 2] = half as u8;
        pages[1] = interior;
        let head = &mut pages[0];
        head[..16].copy_from_slice(b"SQLite format 3\0");
        head[16..18].copy_from_slice(&(SIZE as u16).to_be_bytes());
        head[56..60].copy_from_slice(&1u32.to_be_bytes());
        std::fs::write(path, pages.concat()).unwrap();
        let mut wal_path = path.as_os_str().to_owned();
        wal_path.push("-wal");
        let Some(extra) = wal_rows else {
            _ = std::fs::remove_file(wal_path);
            return;
        };
        let mut log = vec![0u8; 32];
        log[..4].copy_from_slice(&0x377f_0682u32.to_be_bytes());
        log[8..12].copy_from_slice(&(SIZE as u32).to_be_bytes());
        log[16..24].copy_from_slice(b"saltsalt");
        let mut frame = |n: u32, commit: u32, salt: &[u8], page: Vec<u8>| {
            let mut head = vec![0u8; 24];
            head[..4].copy_from_slice(&n.to_be_bytes());
            head[4..8].copy_from_slice(&commit.to_be_bytes());
            head[8..16].copy_from_slice(salt);
            log.extend(head);
            log.extend(page);
        };
        let mut spare = Vec::new();
        frame(4, 4, b"saltsalt", leaf(&encode(extra), 0, &mut spare));
        frame(3, 4, b"oldsalts", vec![0u8; SIZE]);
        std::fs::write(wal_path, log).unwrap();
    }

    #[test]
    fn reads_rows_across_pages_overflow_and_the_wal() {
        let dir = std::env::temp_dir().join(format!("nova-sqlite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("t.db");
        let rows: Vec<Vec<Cell>> = (0..6).map(|i| vec![Cell::Text(format!("r{i}")), Cell::Int(-(i * 1000)), if i == 4 { Cell::Text("x".repeat(1500)) } else { Cell::Null }]).collect();
        write(&db, "message", "`id` text PRIMARY KEY, `n` integer NOT NULL, `data` text", &rows, None);
        let t = open(&db).unwrap().table("message").unwrap();
        assert_eq!(t.cols, ["id", "n", "data"]);
        assert_eq!(t.rows, rows, "an interior page, two leaves and a row that spills onto overflow pages");
        assert_eq!(t.get(&t.rows[5], "n").int(), Some(-5000));
        assert_eq!(t.get(&t.rows[0], "missing"), &Cell::Null);
        write(&db, "message", "`id` text, `n` integer, `data` text", &rows, Some(&[vec![Cell::Text("fresh".into())]]));
        let t = open(&db).unwrap().table("message").unwrap();
        assert_eq!(t.rows.iter().map(|r| r[0].text()).collect::<Vec<_>>(), ["r0", "r1", "r2", "fresh"], "a committed WAL frame replaces its page; a frame with old salts is ignored");
        assert!(open(&dir.join("none.db")).is_none() && open(&dir.join("t.db-wal")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
