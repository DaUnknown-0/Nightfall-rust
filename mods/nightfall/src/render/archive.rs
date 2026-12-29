//! Reading single files out of a zip archive on the disk, piece by piece: a texture goes straight from the disk into the memory of
//! the engine, and the archive (up to 40 MB) is never in memory as a whole.
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Entry { name: String, packed: bool, bytes: u64, pub size: usize, at: u64 }
#[derive(Clone)]
pub struct Archive { path: PathBuf, entries: Vec<Entry> }

fn n16(d: &[u8], i: usize) -> usize { d.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]).into()) }
fn n32(d: &[u8], i: usize) -> usize { d.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize) }
fn bad(what: impl Into<String>) -> Error { Error::new(ErrorKind::InvalidData, what.into()) }
fn part(f: &mut File, at: u64, len: usize) -> Result<Vec<u8>, Error> { f.seek(SeekFrom::Start(at))?; let mut b = vec![0; len]; f.read_exact(&mut b)?; Ok(b) }

impl Archive {
    pub fn open(path: &Path) -> Result<Archive, Error> {
        let mut f = File::open(path)?;
        let size = f.metadata()?.len();
        let tail = size.min(66_000);
        let end = part(&mut f, size - tail, tail as usize)?;
        let e = (0..=end.len().saturating_sub(22)).rev().find(|i| end[*i..].starts_with(b"PK\x05\x06")).ok_or_else(|| bad("not a zip file"))?;
        let list = part(&mut f, n32(&end, e + 16) as u64, n32(&end, e + 12))?;
        let (mut at, mut entries) = (0, Vec::new());
        for _ in 0..n16(&end, e + 10) {
            let name = list.get(at + 46..at + 46 + n16(&list, at + 28)).filter(|_| list[at..].starts_with(b"PK\x01\x02")).ok_or_else(|| bad("damaged zip file"))?;
            let packed = match n16(&list, at + 10) { 0 => false, 8 => true, m => return Err(bad(format!("packing method {m}"))) };
            entries.push(Entry { name: String::from_utf8_lossy(name).replace('\\', "/"), packed, bytes: n32(&list, at + 20) as u64, size: n32(&list, at + 24), at: n32(&list, at + 42) as u64 });
            at += 46 + n16(&list, at + 28) + n16(&list, at + 30) + n16(&list, at + 32);
        }
        Ok(Archive { path: path.into(), entries })
    }
    pub fn find(&self, name: &str) -> Option<&Entry> { self.entries.iter().find(|e| e.name == name) }
    pub fn reader(&self, e: &Entry) -> Result<impl Read, Error> {
        let mut f = File::open(&self.path)?;
        let head = part(&mut f, e.at, 30)?;
        f.seek(SeekFrom::Current((n16(&head, 26) + n16(&head, 28)) as i64))?;
        let raw = f.take(e.bytes);
        Ok(if e.packed { Out::Packed(Box::new(Unpack { raw, state: InflateState::new_boxed(DataFormat::Raw), buf: vec![0; 1 << 16], from: 0, to: 0 })) } else { Out::Plain(raw) })
    }
    /// None when it is not in there.
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some(e) = self.find(name) else { return Ok(None) };
        let mut d = vec![0; e.size];
        self.reader(e)?.read_exact(&mut d).map_err(|x| bad(format!("{name}: {x}")))?;
        Ok(Some(d))
    }
}

enum Out { Plain(std::io::Take<File>), Packed(Box<Unpack>) }
struct Unpack { raw: std::io::Take<File>, state: Box<InflateState>, buf: Vec<u8>, from: usize, to: usize }
impl Read for Out {
    fn read(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        let u = match self { Out::Plain(f) => return f.read(out), Out::Packed(u) => u };
        if out.is_empty() { return Ok(0); }
        loop {
            if u.from == u.to { u.from = 0; u.to = u.raw.read(&mut u.buf)?; }
            let r = inflate(&mut u.state, &u.buf[u.from..u.to], out, MZFlush::None);
            u.from += r.bytes_consumed;
            if r.bytes_written > 0 { return Ok(r.bytes_written); }
            match r.status { Ok(MZStatus::StreamEnd) => return Ok(0), Ok(_) if r.bytes_consumed > 0 => {} _ => return Err(bad("damaged data")) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_both_kinds() {
        // one stored and one packed file, written by hand
        let text = "Nightfall ".repeat(20_000);
        let packed = miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6);
        let (mut zip, mut list) = (Vec::new(), Vec::new());
        for (name, method, data, size) in [("a\\b.txt", 0u16, b"plain".to_vec(), 5), ("c", 8, packed, text.len())] {
            let at = zip.len() as u32;
            let sizes = [(data.len() as u32).to_le_bytes(), (size as u32).to_le_bytes()].concat();
            zip.extend([b"PK\x03\x04\x14\0\0\0".as_slice(), &method.to_le_bytes(), &[0; 8], &sizes, &(name.len() as u16).to_le_bytes(), &[0, 0], name.as_bytes(), &data].concat());
            list.extend([b"PK\x01\x02\x14\0\x14\0\0\0".as_slice(), &method.to_le_bytes(), &[0; 8], &sizes, &(name.len() as u16).to_le_bytes(), &[0; 12], &at.to_le_bytes(), name.as_bytes()].concat());
        }
        let at = zip.len() as u32;
        zip.extend([list.as_slice(), b"PK\x05\x06\0\0\0\0\x02\0\x02\0", &(list.len() as u32).to_le_bytes(), &at.to_le_bytes(), &[0, 0]].concat());
        let p = std::env::temp_dir().join(format!("nightfall_archive_{}.zip", std::process::id()));
        std::fs::write(&p, zip).unwrap();
        let a = Archive::open(&p).unwrap();
        assert_eq!((a.read("a/b.txt").unwrap().unwrap(), a.read("c").unwrap().unwrap()), (b"plain".to_vec(), text.clone().into_bytes()));
        assert!(a.read("d").unwrap().is_none());
        // the first bytes apart from the rest, as for the head of a texture
        let mut r = a.reader(a.find("c").unwrap()).unwrap();
        let (mut head, mut rest) = ([0; 10], vec![0; text.len() - 10]);
        r.read_exact(&mut head).unwrap();
        r.read_exact(&mut rest).unwrap();
        assert!(&head == b"Nightfall " && rest == text.as_bytes()[10..]);
        std::fs::remove_file(p).unwrap();
        assert!(Archive::open(Path::new("nowhere.zip")).is_err());
    }
}
