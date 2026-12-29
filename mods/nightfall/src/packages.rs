//! The map packages (.nf2) in BepInEx/nightfall-models, and where they come from: a release of the public repository Nightfall-Models. Never the
//! game thread: reading, hashing and loading happen on workers.
//!
//! What was found right is written down with size and time stamp (`verified.txt`, the same file as in the C# mods) and read in full again only
//! once a week. The five maps of the game are loaded at the start, any other one when it is chosen in the lobby or played, and the rest quietly
//! while no round runs, as far as the mod it belongs to is installed. With the environment variable NIGHTFALL_MODELS_DIR the folder it names is
//! used as it is: nothing is loaded, deleted or compared with the catalogue.
use crate::prelude::*;
use common::download;
use il2::host::{self, Dir};
use il2::task;
use kit::http::Progress;
use std::collections::BTreeMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, Arc};

const TAG: &str = "v8";
/// Key, size, SHA-256.
const CATALOG: [(&str, u64, &str); 18] = [
    ("skeld", 34393533, "15dd8645347bd5a6346938d53a98f91b2da1ec65e232c800a187da1d3c8555d4"),
    ("mira", 31460342, "6e016ad8b15bd4546ae518eb97aa7c2eb8ac57d1099d5843dda24d923643d109"),
    ("polus", 27449380, "3e2825ce49b38c1b397c85c8049979e19ff0bf1f4022e24a7c00605e7fd57444"),
    ("airship", 35521600, "de035799fd26be1726149836f1fc89b028e9e56b9e475d83e8bfbd3a7afba778"),
    ("fungle", 34286952, "252b014179f4d9e9d2a94c890f1d318ad4216abb3e75cf098c4014ca7d041ebe"),
    ("museum", 31321132, "39bf6a6a66d0c483cb879c1af92a2e373176574767292baac34ef38e2da92c8f"),
    ("wald", 26909082, "55ebcaba686c58ae0ceb55349d7369084ec37bbdb406ab9cfd937c1c4234d12f"),
    ("park", 26766196, "b93e8c845c8b865fed6e69c3b75f3a959e2c1452ff8bb4adb933f590c89db2b2"),
    ("graveyard", 35941228, "b4ea734ea6f7e982d4ba66b9c709e361c43a014be8ea30ee08c499853e5657c7"),
    ("villa", 28693093, "932ad51b1ccfb57fae3d42008dea0b590171a09704d5d51b6f03ec41f76e4124"),
    ("train", 17425734, "eb2d2c0f2499f54e921b6850f42d803ba30744fb06c80c3fc5f2f950d3c6557a"),
    ("villa_large", 32921001, "ae0e1085d2ed5b11c49764bf9513878445e01dc1abc975386ccbd904c70e79d4"),
    ("wintermanor", 33139955, "00d3b20cd28e2ef20bb3c126322c7d1cd7b1926cdcad3199a82a20adc62d05c4"),
    ("amberhive", 28265786, "d3debcd9b18530c158f918e7d41c9e933053d5556bc41455bfbb223835d39b7a"),
    ("amberhive_2f", 29713328, "429ac6fb435402000b3c27c6a40e5a01631a293dc505ebc5c4ea5539900fedde"),
    ("krampusmarket", 29568613, "5447c7a9f7953f1f003f0b4c4386eff154bf13ba78136b6963eaf3c6a4105ba6"),
    ("glacier", 27236258, "1fa97e8e76dd09f72fde35c0793b30e7af7198139598587969b22436fa70294c"),
    ("polarwinter", 19939368, "24b98af8d234744b689b95b7d0b61ad9d302ae351f05de709fe908f494ff9fd8"),
];
/// The first five belong to the game, the rest to these mods.
const OWNERS: [(&str, &[&str]); 3] = [
    ("com.daunknown0.atlas", &["museum", "wald", "park", "amberhive", "amberhive_2f"]),
    ("com.daunknown.unknownshalloween", &["graveyard", "villa", "villa_large", "train"]),
    ("com.daunknown.unknownscoldcase", &["wintermanor", "krampusmarket", "glacier", "polarwinter"]),
];
/// Packages of an older format. Each goes once its successor lies there and is right; only these names.
const OLD: [&str; 11] = ["skeld", "mira", "polus", "airship", "fungle", "graveyard", "train", "villa", "museum", "wald", "park"];
const TRIES: u32 = 3;
/// After so many seconds without anything to do the rest is loaded.
const CALM: f32 = 45.0;

#[derive(Clone, Default)]
enum Is { #[default] Unknown, Missing, /** Its checksum */ Right(Rc<str>), Loading(Arc<Progress>), /** Asked for again at this time */ Failed(f32) }
#[derive(Default)]
struct State { files: BTreeMap<String, Is>, notes: Notes, checked: bool, checking: bool, loading: bool, /** Chosen in the lobby or played right now */ wanted: Vec<String>, calm_since: f32 }
static S: MainCell<RefCell<State>> = MainCell::new(RefCell::new(State { files: BTreeMap::new(), notes: Notes { full: 0, known: BTreeMap::new() }, checked: false, checking: false, loading: false, wanted: Vec::new(), calm_since: 0.0 }));

fn own_folder() -> Option<PathBuf> { std::env::var("NIGHTFALL_MODELS_DIR").ok().filter(|v| !v.trim().is_empty()).map(PathBuf::from) }
pub fn folder() -> PathBuf { own_folder().unwrap_or_else(|| host::path(Dir::BepInEx).join("nightfall-models")) }
fn file(folder: &Path, key: &str) -> PathBuf { folder.join(format!("{key}.nf2")) }
fn listed(key: &str) -> Option<&'static (&'static str, u64, &'static str)> { CATALOG.iter().find(|c| c.0 == key) }

/// Where the package of a map lies. None: missing, not looked at yet, or not right.
pub fn path(key: &str) -> Option<PathBuf> { matches!(S.borrow().files.get(key), Some(Is::Right(_))).then(|| file(&folder(), key)) }
pub fn there(key: &str) -> bool { matches!(S.borrow().files.get(key), Some(Is::Right(_))) }
/// Key and the start of the checksum, for the handshake. "" while there is none.
pub fn identity(key: &str) -> String { match S.borrow().files.get(key) { Some(Is::Right(sha)) => format!("{key}:{}", &sha[..12]), _ => String::new() } }
/// Exists for this map, whether it is here or not.
pub fn known(key: &str) -> bool { listed(key).is_some() || there(key) }
/// Percent, while it is being loaded.
pub fn loading(key: &str) -> Option<u32> {
    let size = listed(key)?.1;
    match S.borrow().files.get(key) { Some(Is::Loading(p)) => Some((p.done.load(Relaxed) as u64 * 100 / size) as u32), _ => None }
}
/// These are needed now: they go before everything else.
pub fn want(keys: &[&str]) {
    let mut s = S.borrow_mut();
    if s.wanted.iter().map(String::as_str).ne(keys.iter().copied()) {
        s.wanted = keys.iter().map(|k| k.to_string()).collect();
        // what has failed gets a new chance when it is asked for anew
        for k in keys { if let Some(f) = s.files.get_mut(*k) { if matches!(f, Is::Failed(_)) { *f = Is::Missing; } } }
    }
}

// ------------------------------------------------------------------------------------------------------------------ what was found right

const NOTES: &str = "verified.txt";
/// 100 ns
const WEEK: i64 = 7 * 864_000_000_000;
/// The note of a file: size, time stamp, checksum.
type Note = (u64, i64, String);
#[derive(Clone, Default, Debug, PartialEq)]
struct Notes { /** When all files were read last, ticks of .NET */ full: i64, known: BTreeMap<String, Note> }
impl Notes {
    fn parse(text: &str) -> Notes {
        let mut n = Notes::default();
        for l in text.lines() {
            match l.split('\t').collect::<Vec<_>>()[..] {
                ["#full", at] => n.full = at.parse().unwrap_or(0),
                [name, size, at, sha] => if let (Ok(size), Ok(at)) = (size.parse(), at.parse()) { n.known.insert(name.into(), (size, at, sha.into())); },
                _ => {}
            }
        }
        n
    }
    fn text(&self) -> String { self.known.iter().fold(format!("#full\t{}\r\n", self.full), |t, (n, (size, at, sha))| t + &format!("{n}\t{size}\t{at}\t{sha}\r\n")) }
    /// Time for reading everything again?
    fn stale(&self, now: i64) -> bool { self.full <= 0 || self.full > now || now - self.full > WEEK }
    fn save(&self, folder: &Path) {
        let part = folder.join(format!("{NOTES}.part"));
        let _ = std::fs::write(&part, self.text()).and_then(|()| std::fs::rename(&part, folder.join(NOTES)));
    }
}
fn now_ticks() -> i64 { kit::Clock::utc().seconds() * 10_000_000 + 621_355_968_000_000_000 }
fn stamp(p: &Path) -> Option<(u64, i64)> { let m = std::fs::metadata(p).ok()?; m.is_file().then(|| (m.file_size(), m.last_write_time() as i64 + 504_911_232_000_000_000)) }
fn hash(p: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let (mut f, mut h, mut b) = (std::fs::File::open(p)?, kit::Hash::new(), vec![0u8; 1 << 18]);
    loop { match f.read(&mut b)? { 0 => return Ok(kit::hex(&h.done())), n => h.add(&b[..n]) } }
}
/// The checksum of a file if it is right. `want`: size and checksum from the catalogue, None in a folder of one's own.
fn check(folder: &Path, key: &str, want: Option<(u64, &str)>, notes: &mut Notes, full: bool) -> Option<String> {
    let (p, name) = (file(folder, key), format!("{key}.nf2"));
    let (size, at) = stamp(&p)?;
    // of another size: an older release that is being replaced
    if want.is_some_and(|w| w.0 != size) { return None; }
    if !full { if let Some((s, a, sha)) = notes.known.get(&name) { if (*s, *a) == (size, at) && want.is_none_or(|w| w.1.eq_ignore_ascii_case(sha)) { return Some(sha.clone()); } } }
    let sha = hash(&p).ok()?;
    if want.is_some_and(|w| !w.1.eq_ignore_ascii_case(&sha)) { notes.known.remove(&name); return None; }
    notes.known.insert(name, (size, at, sha.clone()));
    Some(sha)
}
/// Worker: everything that lies there, and the tidying up.
fn survey(folder: PathBuf, own: bool) -> (Notes, Vec<(String, Option<String>)>) {
    if own {
        let mut notes = Notes::default();
        let keys: Vec<String> = std::fs::read_dir(&folder).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".nf2").map(Into::into)).collect();
        return (notes.clone(), keys.into_iter().map(|k| { let s = check(&folder, &k, None, &mut notes, true); (k, s) }).collect());
    }
    let _ = std::fs::create_dir_all(&folder);
    // what a download left behind when the game was closed
    for f in std::fs::read_dir(&folder).into_iter().flatten().flatten() { if f.file_name().to_string_lossy().ends_with(".nf2.part") { let _ = std::fs::remove_file(f.path()); } }
    let before = std::fs::read_to_string(folder.join(NOTES)).map(|t| Notes::parse(&t)).unwrap_or_default();
    let (mut notes, now) = (before.clone(), now_ticks());
    let full = notes.stale(now);
    if full { notes.full = now; }
    let found: Vec<_> = CATALOG.iter().map(|(k, size, sha)| (k.to_string(), check(&folder, k, Some((*size, sha)), &mut notes, full))).collect();
    for (k, _) in found.iter().filter(|f| f.1.is_some()) { drop_old(&folder, k); }
    if notes != before { notes.save(&folder); }
    (notes, found)
}
/// The package of the old format, now that the new one is there and right.
fn drop_old(folder: &Path, key: &str) { if OLD.contains(&key) { let _ = std::fs::remove_file(folder.join(format!("{key}.nfm"))); } }

// ------------------------------------------------------------------------------------------------------------------ loading

fn installed(guid: &str) -> bool { !host::data(&format!("ModManager.RegisteredMod.{guid}")).is_null() }
/// What to load next, and whether somebody waits for it.
fn next() -> Option<(&'static str, bool)> {
    let s = S.borrow();
    let now = engine::real_time();
    let open = |k: &str| match s.files.get(k) { Some(Is::Missing) => true, Some(Is::Failed(at)) => now >= *at, _ => false };
    let wanted = s.wanted.iter().filter_map(|k| listed(k)).map(|c| c.0).find(|k| open(k));
    if let Some(k) = wanted.or_else(|| CATALOG[..5].iter().map(|c| c.0).find(|k| open(k))) { return Some((k, true)); }
    if now - s.calm_since < CALM || now::ship() { return None; }
    OWNERS.iter().filter(|(guid, keys)| keys.iter().any(|k| open(k)) && installed(guid)).flat_map(|(_, keys)| keys.iter()).copied().find(|k| open(k)).map(|k| (k, false))
}
// From the menu on: starts whatever there is to do.
every_frame! { WORK @16; { tick(); } }
fn tick() {
    if now::ship() { S.borrow_mut().calm_since = engine::real_time(); }
    { let s = S.borrow(); if s.checking || s.loading { return; } }
    if !S.borrow().checked {
        S.borrow_mut().checking = true;
        let (dir, own) = (folder(), own_folder().is_some());
        task::spawn(async move {
            let begin = engine::real_time();
            let r = kit::work(move || survey(dir, own)).await;
            let mut s = S.borrow_mut();
            (s.checked, s.checking, s.calm_since) = (true, false, engine::real_time());
            match r {
                Ok((notes, found)) => {
                    let right = found.iter().filter(|f| f.1.is_some()).count();
                    s.files = found.into_iter().map(|(k, sha)| (k, sha.map_or(Is::Missing, |s| Is::Right(s.to_ascii_lowercase().into())))).collect();
                    s.notes = notes;
                    info!("map packages: {right} there and right, looked at in {:.0} ms.", (engine::real_time() - begin) * 1000.0);
                }
                Err(e) => warning!("the map packages could not be checked: {e}"),
            }
        });
        return;
    }
    if own_folder().is_some() { return; }
    let Some((key, waited_for)) = next() else { return };
    let &(_, size, sha) = listed(key).unwrap();
    let progress = Arc::new(Progress::default());
    { let mut s = S.borrow_mut(); s.loading = true; s.files.insert(key.into(), Is::Loading(progress.clone())); }
    task::spawn(async move {
        info!("loading the map package {key} ({} MB).", size >> 20);
        let done = load(key, size, sha, progress, waited_for).await;
        let at = engine::real_time();
        let mut s = S.borrow_mut();
        (s.loading, s.calm_since) = (false, s.calm_since.min(at));
        s.files.insert(key.into(), if done { Is::Right(sha.into()) } else { Is::Failed(at + 600.0) });
        drop(s);
        if waited_for { board(); }
    });
}
async fn load(key: &'static str, size: u64, sha: &'static str, progress: Arc<Progress>, waited_for: bool) -> bool {
    let url = format!("https://github.com/{}/Nightfall-Models/releases/download/{TAG}/{key}.nf2", common::REPO_OWNER);
    for t in 1..=TRIES {
        let (url, to, p, dir, mut notes) = (url.clone(), file(&folder(), key), progress.clone(), folder(), S.borrow().notes.clone());
        progress.done.store(0, Relaxed);
        let job = kit::work(move || download::to_file(&url, &to, size, sha, &format!("Nightfall/{}", VERSION.name()), Some(&p)).map(|()| {
            // the download was compared with its checksum while it came in
            if let Some((size, at)) = stamp(&to) { notes.known.insert(format!("{key}.nf2"), (size, at, sha.into())); notes.save(&dir); }
            drop_old(&dir, key);
            notes
        }));
        let watch = waited_for.then(|| task::spawn_while(|| true, async { loop { board(); task::wait(0.25).await; } }));
        let r = job.await.and_then(|r| r);
        if let Some(w) = watch { w.stop(); }
        match r {
            Ok(notes) => { S.borrow_mut().notes = notes; info!("map package {key} is there."); return true; }
            Err(e) => {
                warning!("map package {key}: {e} (try {t} of {TRIES})");
                if download::pointless(&e) || t == TRIES { return false; }
                task::wait(10.0 * t as f32).await;
            }
        }
    }
    false
}
/// The line "how far are the downloads": the maps of the game and the one that was chosen.
fn board() {
    let s = S.borrow();
    let mut sum = (0, 0);
    for (i, (k, size, _)) in CATALOG.iter().enumerate() {
        if i >= 5 && !s.wanted.iter().any(|w| w == k) { continue; }
        match s.files.get(*k) { Some(Is::Missing) => sum.1 += size, Some(Is::Loading(p)) => { sum.0 += p.done.load(Relaxed) as u64; sum.1 += size; } _ => {} }
    }
    drop(s);
    if sum.1 > 0 { download::report("Nightfall", sum.0, sum.1); } else { download::finished("Nightfall"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("nf_test_{name}")); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d }
    #[test]
    fn catalogue() {
        assert!(CATALOG.iter().all(|c| c.2.len() == 64 && c.1 < 40 << 20));
        assert_eq!(CATALOG.len(), 5 + OWNERS.iter().map(|o| o.1.len()).sum::<usize>());
        assert!(OWNERS.iter().flat_map(|o| o.1).all(|k| listed(k).is_some()) && OLD.iter().all(|k| listed(k).is_some()));
    }
    #[test]
    fn notes_like_in_csharp() {
        let n = Notes::parse("#full\t639000000000000000\r\nskeld.nf2\t34393533\t638999999999999999\tab12\r\nbroken\t1\r\n");
        assert_eq!((n.full, n.known.len()), (639_000_000_000_000_000, 1));
        assert_eq!(n.known["skeld.nf2"], (34_393_533, 638_999_999_999_999_999, "ab12".into()));
        assert_eq!(Notes::parse(&n.text()), n);
        assert!(!n.stale(n.full + WEEK) && n.stale(n.full + WEEK + 1) && n.stale(n.full - 1) && Notes::default().stale(5));
        let now = now_ticks();
        assert!(now > 639_000_000_000_000_000 && now < 680_000_000_000_000_000);
    }
    #[test]
    fn checked_by_note_or_by_reading() {
        let d = dir("check");
        std::fs::write(file(&d, "x"), b"hello").unwrap();
        let right = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let mut n = Notes::default();
        assert!(check(&d, "x", Some((4, right)), &mut n, false).is_none(), "another size");
        assert_eq!(check(&d, "x", Some((5, right)), &mut n, false).as_deref(), Some(right));
        let (_, at) = stamp(&file(&d, "x")).unwrap();
        assert!((now_ticks() - at).abs() < 600 * 10_000_000, "the time stamp of the file in ticks of .NET");
        assert_eq!(n.known["x.nf2"], (5, at, right.into()));
        // the note counts, unless everything is read anew
        n.known.insert("x.nf2".into(), (5, at, "ff".into()));
        assert_eq!(check(&d, "x", Some((5, "ff")), &mut n, false).as_deref(), Some("ff"));
        assert!(check(&d, "x", Some((5, "ff")), &mut n, true).is_none() && n.known.is_empty());
        assert!(check(&d, "y", None, &mut n, false).is_none());
    }
    #[test]
    fn only_old_packages_with_a_successor_go() {
        let d = dir("old");
        for f in ["skeld.nfm", "polus.nfm", "mine.nfm", "polus.nf2.part", "a.part"] { std::fs::write(d.join(f), b"x").unwrap(); }
        survey(d.clone(), false);
        let there = |f: &str| d.join(f).exists();
        assert!(there("skeld.nfm") && there("polus.nfm") && there("mine.nfm") && there("a.part") && !there("polus.nf2.part"), "no new package is right here");
        drop_old(&d, "skeld");
        drop_old(&d, "mine");
        assert!(!there("skeld.nfm") && there("polus.nfm") && there("mine.nfm"));
    }
}
