//! A "bill of materials" (Bom), the list of files a Mac package installs, which Installer keeps
//! as its receipt (`pkgutil --files`, `lsbom`). The format ("BOMStore"): a header, numbered
//! blocks, named variables pointing at blocks, and a block table; big-endian throughout.
//! Written here as bomutils' mkbom does.

/// A file or folder in the package: its path ("." or "./Name.app/..."), mode (with the file
/// type bits: 0o100644, 0o40755...) and contents (None for a folder).
pub struct Item<'a> {
    pub path: String,
    pub mode: u16,
    pub data: Option<&'a [u8]>,
}

struct Blocks(Vec<Vec<u8>>);

impl Blocks {
    /// Adds a block; its number (block 0 is the empty one).
    fn add(&mut self, b: Vec<u8>) -> u32 {
        self.0.push(b);
        self.0.len() as u32
    }
}

fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

/// A tree of paths (the BOM's B-tree): leaf pages of up to 256 entries, linked, under a branch
/// page when there's more than one. `entries`: (block of the entry, block of its BOMFile).
fn tree(blocks: &mut Blocks, entries: &[(u32, u32)], block_size: u32, count: u32) -> u32 {
    let page = |blocks: &mut Blocks, leaf: bool, es: &[(u32, u32)], fwd: u32, back: u32| {
        let mut b = Vec::new();
        b.extend_from_slice(&(leaf as u16).to_be_bytes());
        b.extend_from_slice(&(es.len() as u16).to_be_bytes());
        be32(&mut b, fwd);
        be32(&mut b, back);
        for (a, f) in es {
            be32(&mut b, *a);
            be32(&mut b, *f);
        }
        blocks.add(b)
    };
    let root = if entries.len() <= 256 {
        page(blocks, true, entries, 0, 0)
    } else {
        let chunks: Vec<&[(u32, u32)]> = entries.chunks(256).collect();
        // Leaf pages get their numbers in order, so each knows its neighbours'.
        let first = blocks.0.len() as u32 + 1;
        let mut branch = Vec::new();
        for (i, c) in chunks.iter().enumerate() {
            let me = first + i as u32;
            let fwd = if i + 1 < chunks.len() { me + 1 } else { 0 };
            let back = if i > 0 { me - 1 } else { 0 };
            let got = page(blocks, true, c, fwd, back);
            debug_assert_eq!(got, me);
            branch.push((me, c.last().unwrap().1));
        }
        page(blocks, false, &branch, 0, 0)
    };
    let mut t = b"tree".to_vec();
    be32(&mut t, 1);
    be32(&mut t, root);
    be32(&mut t, block_size);
    be32(&mut t, count);
    t.push(0);
    blocks.add(t)
}

/// POSIX `cksum`: the CRC that BOMs keep for each file.
pub fn cksum(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let mut c = (i as u32) << 24;
            for _ in 0..8 {
                c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04C1_1DB7 } else { c << 1 };
            }
            *v = c;
        }
        t
    });
    let mut crc = 0u32;
    let mut step = |b: u8| crc = (crc << 8) ^ t[((crc >> 24) ^ b as u32) as usize];
    for b in data {
        step(*b);
    }
    let mut n = data.len();
    while n > 0 {
        step((n & 0xff) as u8);
        n >>= 8;
    }
    !crc
}

/// The BOM for `items`, which are in path order with "." first and every folder before what's in it.
pub fn bom(items: &[Item]) -> Vec<u8> {
    let mut blocks = Blocks(Vec::new());
    let mut ids: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    let mut entries = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let id = i as u32 + 1;
        ids.insert(it.path.as_str(), id);
        let (parent, name) = match it.path.rfind('/') {
            Some(k) => (ids.get(&it.path[..k]).copied().unwrap_or(0), &it.path[k + 1..]),
            None => (0, it.path.as_str()),
        };
        // PathInfo2: what it is.
        let mut info = Vec::new();
        info.push(if it.data.is_some() { 1 } else { 2 });
        info.push(1);
        info.extend_from_slice(&3u16.to_be_bytes());
        info.extend_from_slice(&it.mode.to_be_bytes());
        be32(&mut info, 0); // user: root
        be32(&mut info, 80); // group: admin
        be32(&mut info, 0); // modified
        be32(&mut info, it.data.map_or(0, |d| d.len() as u32));
        info.push(1);
        be32(&mut info, it.data.map_or(0, cksum));
        be32(&mut info, 0); // no link name
        let info = blocks.add(info);
        // PathInfo1: its number, and the block above.
        let mut p1 = Vec::new();
        be32(&mut p1, id);
        be32(&mut p1, info);
        let p1 = blocks.add(p1);
        // BOMFile: its parent and name.
        let mut f = Vec::new();
        be32(&mut f, parent);
        f.extend_from_slice(name.as_bytes());
        f.push(0);
        let f = blocks.add(f);
        entries.push((p1, f));
    }
    let paths = tree(&mut blocks, &entries, 4096, items.len() as u32);
    let hl = tree(&mut blocks, &[], 4096, 0);
    let size64 = tree(&mut blocks, &[], 128, 0);
    let vtree = tree(&mut blocks, &[], 128, 0);
    let mut vindex = Vec::new();
    be32(&mut vindex, 1);
    be32(&mut vindex, vtree);
    be32(&mut vindex, 0);
    vindex.push(0);
    let vindex = blocks.add(vindex);
    let mut info = Vec::new();
    be32(&mut info, 1);
    be32(&mut info, items.len() as u32);
    be32(&mut info, 1);
    info.extend_from_slice(&[0; 16]);
    let info = blocks.add(info);

    // The file: header (512 bytes), blocks, variables, block table.
    let mut out = vec![0u8; 512];
    let mut table = Vec::new();
    be32(&mut table, blocks.0.len() as u32 + 1);
    be32(&mut table, 0);
    be32(&mut table, 0);
    for b in &blocks.0 {
        be32(&mut table, out.len() as u32);
        be32(&mut table, b.len() as u32);
        out.extend_from_slice(b);
    }
    // The free list: two empty entries, as Apple's tools write it.
    be32(&mut table, 2);
    table.extend_from_slice(&[0; 16]);
    let mut vars = Vec::new();
    let names = [("BomInfo", info), ("Paths", paths), ("HLIndex", hl), ("VIndex", vindex), ("Size64", size64)];
    be32(&mut vars, names.len() as u32);
    for (n, b) in names {
        be32(&mut vars, b);
        vars.push(n.len() as u8);
        vars.extend_from_slice(n.as_bytes());
    }
    let vars_at = out.len() as u32;
    out.extend_from_slice(&vars);
    let table_at = out.len() as u32;
    out.extend_from_slice(&table);
    out[..8].copy_from_slice(b"BOMStore");
    let mut h = Vec::new();
    be32(&mut h, 1);
    be32(&mut h, blocks.0.len() as u32);
    be32(&mut h, table_at);
    be32(&mut h, table.len() as u32);
    be32(&mut h, vars_at);
    be32(&mut h, vars.len() as u32);
    out[8..8 + h.len()].copy_from_slice(&h);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn cksum_matches_posix() {
        // `printf 'hello\n' | cksum` → 3015617425
        assert_eq!(super::cksum(b"hello\n"), 3015617425);
        assert_eq!(super::cksum(b""), 4294967295);
    }

    #[test]
    fn many_paths_make_a_branch() {
        let data = b"x".to_vec();
        let mut items = vec![super::Item { path: ".".into(), mode: 0o40755, data: None }];
        for i in 0..600 {
            items.push(super::Item { path: format!("./f{:04}", i), mode: 0o100644, data: Some(&data) });
        }
        let b = super::bom(&items);
        assert_eq!(&b[..8], b"BOMStore");
        assert!(b.len() > 600 * 30);
    }
}
