//! The typeface for each language: which ones are offered, and fetching one the PC does not have.
//!
//! The list has three parts: a few fonts chosen for the language, the fonts already on this PC that suit it, and
//! every other Google font that covers its script, from a catalogue built into the program (assets/fonts.txt, made
//! by tools/make_fonts.py). A font that is not on the PC is downloaded from Google Fonts when the user picks it,
//! and only then: its name goes to fonts.googleapis.com and the files come from fonts.gstatic.com.
use crate::i18n::{n, t, tf};
use crate::picker::{self, Choice, Extra};
use crate::gfx::Gfx;
use crate::{net, sys, App, Note};
use std::path::PathBuf;

/// One line per family, most popular first: `Family Name|scripts`, with a trailing `!` when it is too large to fetch.
static CATALOGUE: &str = include_str!("../assets/fonts.txt");
/// The only place font files are taken from.
const FILES: &str = "https://fonts.gstatic.com/";
/// net.rs refuses replies over its size limit with this message.
const TOO_LARGE: &str = "The reply was too large";

/// The letter the catalogue uses for the script a language is written in.
fn script(lang: &str) -> char {
    match lang { "tr" => 'x', "ru" => 'c', "ar" | "ur" | "fa" => 'a', "bn" => 'b', "hi" => 'd', "zh" => 'z', "ja" => 'j', _ => 'l' }
}
/// Three fonts chosen for the language, each with a few words on why.
fn recommended(lang: &str) -> [(&'static str, &'static str); 3] {
    match lang {
        "ar" => [("Noto Sans Arabic", t("Plain script, fits more")), ("IBM Plex Sans Arabic", t("Modern and even")), ("Cairo", t("Rounded, easy to read"))],
        "fa" => [("Vazirmatn", t("Made for Persian")), ("Noto Sans Arabic", t("Plain script, fits more")), ("Noto Naskh Arabic", t("Naskh, as books are printed"))],
        "ur" => [("Noto Nastaliq Urdu", t("Nastaliq, as Urdu is usually printed")), ("Gulzar", t("Nastaliq, lighter")), ("Noto Sans Arabic", t("Plain script, fits more"))],
        "ru" => [("Inter", t("Very clear at small sizes")), ("Roboto", t("Familiar from Android")), ("PT Sans", t("Made for Russian"))],
        "bn" => [("Noto Sans Bengali", t("Plain and even")), ("Hind Siliguri", t("Made for screens")), ("Tiro Bangla", t("Traditional, like print"))],
        "hi" => [("Noto Sans Devanagari", t("Plain and even")), ("Mukta", t("Open and friendly")), ("Hind", t("Made for screens"))],
        // The full Chinese families are larger than the program will download; the first two below fit.
        "zh" => [("ZCOOL XiaoWei", t("Light, with fine strokes")), ("ZCOOL KuaiLe", t("Rounded and playful")), ("Noto Sans SC", t("Plain and even"))],
        "ja" => [("Noto Sans JP", t("Plain and even")), ("BIZ UDPGothic", t("Designed for easy reading")), ("Zen Kaku Gothic New", t("Modern and light"))],
        _ => [("Geist", t("Built in, clean and compact")), ("Inter", t("Very clear at small sizes")), ("IBM Plex Sans", t("Plain, with a technical feel"))],
    }
}
/// Fonts that come with macOS and suit the language. Only the installed ones are shown.
#[cfg(target_os = "macos")]
fn windows_fonts(lang: &str) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![(crate::gfx::SYSTEM_FONT, t("Windows default"))];
    v.extend(match script(lang) {
        'a' => {
            let mut v = vec![("Geeza Pro", t("Plain script, fits more")), ("Al Nile", t("Modern and even")), ("Baghdad", t("Traditional, like print"))];
            if lang == "ur" { v.insert(0, ("Noto Nastaliq Urdu", t("Nastaliq, as Urdu is usually printed"))); }
            v
        }
        'b' => vec![("Kohinoor Bangla", t("Plain and even")), ("Bangla MN", t("Traditional, like print"))],
        'd' => vec![("Kohinoor Devanagari", t("Plain and even")), ("Devanagari MT", t("Traditional, like print"))],
        'z' => vec![("PingFang SC", t("Light and modern")), ("Songti SC", t("Traditional, like print")), ("Kaiti SC", t("Brush style"))],
        'j' => vec![("Hiragino Sans", t("Plain and even")), ("Hiragino Mincho ProN", t("Traditional, like print"))],
        _ => vec![("Helvetica Neue", t("Familiar and neutral")), ("Avenir Next", t("Modern and even")), ("Verdana", t("Wide, very legible")), ("Georgia", t("Serif, like print")), ("Menlo", t("Even width, for code"))],
    });
    v
}
/// Fonts that come with Windows and suit the language. Only the installed ones are shown.
#[cfg(windows)]
fn windows_fonts(lang: &str) -> Vec<(&'static str, &'static str)> {
    match script(lang) {
        'a' => {
            let mut v = vec![("Segoe UI", t("Windows default")), ("Tahoma", t("Older Windows style"))];
            if lang == "ur" { v.push(("Urdu Typesetting", t("Nastaliq from Windows"))); }
            v.extend([("Arial", t("Familiar and neutral")), ("Sakkal Majalla", t("Traditional, like print"))]);
            v
        }
        'b' => vec![("Nirmala UI", t("Windows default")), ("Vrinda", t("Older Windows style")), ("Shonar Bangla", t("Traditional, like print"))],
        'd' => vec![("Nirmala UI", t("Windows default")), ("Mangal", t("Older Windows style")), ("Kokila", t("Traditional, like print"))],
        'z' => vec![("Microsoft YaHei UI", t("Windows default")), ("DengXian", t("Light and modern")), ("SimSun", t("Traditional, like print")), ("KaiTi", t("Brush style"))],
        'j' => vec![("Yu Gothic UI", t("Windows default")), ("Meiryo UI", t("Older Windows style")), ("BIZ UDPGothic", t("Designed for easy reading")), ("Yu Mincho", t("Traditional, like print"))],
        _ => vec![
            ("Segoe UI Variable Display", t("Windows default")), ("Segoe UI", t("Older Windows style")), ("Bahnschrift", t("Narrow and technical")),
            ("Calibri", t("Soft and rounded")), ("Arial", t("Familiar and neutral")), ("Verdana", t("Wide, very legible")), ("Georgia", t("Serif, like print")),
            ("Cascadia Mono", t("Even width, for code")), ("Consolas", t("Even width, for code")),
        ],
    }
}

/// One family of the catalogue: its name, the scripts it covers, and whether it is too large to download.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Family<'a> { name: &'a str, scripts: &'a str, big: bool }
/// Reads the catalogue, skipping any line that is not in its expected shape.
fn catalogue(text: &str) -> impl Iterator<Item = Family<'_>> {
    text.lines().filter_map(|l| {
        let (name, s) = l.split_once('|')?;
        let name = name.trim();
        let (s, big) = match s.trim().strip_suffix('!') { Some(s) => (s, true), None => (s.trim(), false) };
        let ok = !name.is_empty() && name.len() <= 80 && !name.chars().any(char::is_control) && !s.is_empty() && s.len() <= 16 && s.chars().all(|c| "lxcabdzj".contains(c));
        ok.then_some(Family { name, scripts: s, big })
    })
}

/// The picker's rows: one label, hint and sample typeface per family, the section headings, the family behind
/// each row, and the families too large to download.
struct Offer { items: Vec<Choice>, faces: Vec<String>, heads: Vec<(usize, String)>, names: Vec<String>, big: Vec<String> }
fn on_pc(g: &Gfx, family: &str) -> bool { family == "Geist" || g.has_own(family) || g.has_system(family) }
fn offer(g: &Gfx, lang: &str, cur: &str) -> Offer {
    let sc = script(lang);
    let cat: Vec<Family> = catalogue(CATALOGUE).filter(|f| f.scripts.contains(sc)).collect();
    let big = |name: &str| cat.iter().any(|f| f.name == name && f.big);
    let lang_name = crate::i18n::LANGS.iter().find(|l| l.0 == lang).map_or("English", |l| l.1);
    let mut o = Offer { items: vec![], faces: vec![], heads: vec![], names: vec![], big: cat.iter().filter(|f| f.big).map(|f| f.name.to_string()).collect() };
    let add = |o: &mut Offer, family: &str, hint: &str, face: bool| {
        if o.names.iter().any(|x| x == family) { return; }
        o.items.push(Choice { label: family.to_string(), hint: hint.to_string(), on: family == cur });
        o.faces.push(if face { family.to_string() } else { String::new() });
        o.names.push(family.to_string());
    };
    o.heads.push((0, tf("Recommended for {0}", &[lang_name])));
    for (f, hint) in recommended(lang) {
        let here = on_pc(g, f);
        add(&mut o, f, if big(f) && !here { t("Too large to download") } else { hint }, here);
    }
    o.heads.push((o.items.len(), t("Already on this PC").to_string()));
    add(&mut o, "Geist", t("Built in"), true);
    for (f, hint) in windows_fonts(lang) { if g.has_system(f) { add(&mut o, f, hint, true); } }
    for f in &cat { if g.has_own(f.name) { add(&mut o, f.name, t("Downloaded"), true); } }
    // A font chosen earlier from a list that no longer offers it stays visible, so the tick has somewhere to be.
    if on_pc(g, cur) { add(&mut o, cur, "", true); }
    o.heads.push((o.items.len(), t("More from Google Fonts").to_string()));
    for f in &cat { add(&mut o, f.name, if f.big { t("Too large to download") } else { "" }, false); }
    o
}

/// Lets the user choose the typeface for the current language, and applies it.
pub fn choose(a: &mut App) {
    let lang = a.cfg.lang.clone();
    let cur = a.cfg.font();
    let Offer { items, faces, heads, names, big } = offer(&a.g, &lang, &cur);
    picker::set_style(&a.th, &cur, crate::i18n::rtl());
    let sample = sample(&lang);
    let got = picker::pick_with(a.hwnd(), t("Font"), &items, &Extra { heads: &heads, faces: &faces, sample: &sample, search: t("Search fonts") });
    (a.mouse, a.hover) = ((-1.0, -1.0), None);
    let Some(family) = got.and_then(|i| names.get(i)).cloned() else { return };
    if family == cur { return; }
    if on_pc(&a.g, &family) { return use_font(a, &family); }
    if big.contains(&family) { return too_large(a, &family); }
    if a.demo { return; }

    // The download can take a while on a slow connection, so it runs on its own thread; `arrived` applies the font.
    let (p, dir, fam) = (a.poster(), sys::folder().join("fonts"), family.clone());
    std::thread::spawn(move || {
        let r = match download(&fam, &dir) { Ok(()) => Ok(format!("{lang}\n{fam}").into_bytes()), Err(Fail::TooLarge) => Err(format!("large\n{fam}")), Err(Fail::Other) => Err(format!("other\n{fam}")) };
        p.send(KIND, 0, r);
    });
}
/// The number the font download uses to send its result to the main thread; no widget has it.
pub const KIND: usize = usize::MAX - 1;
/// A font download finished: use the font, or say why not.
pub fn arrived(a: &mut App, r: Result<Vec<u8>, String>) {
    match r {
        Ok(b) => {
            let text = String::from_utf8_lossy(&b).to_string();
            let Some((lang, family)) = text.split_once('\n') else { return };
            let _ = a.g.load_fonts(&sys::font_files());
            if a.g.has_own(family) {
                // The font is for the language it was picked in, even if the user has switched since.
                a.cfg.kv.insert(format!("font.{lang}"), family.to_string());
                if lang == a.cfg.lang { picker::set_style(&a.th, family, crate::i18n::rtl()); }
            } else { a.notify(Note { title: t("Could not use the font").into(), body: tf("{0} was downloaded but Windows could not read it.", &[family]), icon: '\u{E783}', accent: a.th.red }); }
        }
        Err(e) => match e.split_once('\n') {
            Some(("large", family)) => too_large(a, family),
            Some((_, family)) => a.notify(Note { title: t("Could not download the font").into(), body: tf("{0} could not be downloaded. Check the connection and try again.", &[family]), icon: '\u{E783}', accent: a.th.red }),
            None => {}
        },
    }
}
/// A few words to show each typeface with. Until the words are translated, the language's own name stands in, so the
/// sample is always in the language's script.
fn sample(lang: &str) -> String {
    if lang == "en" || t("Prayer times {0}") != "Prayer times {0}" { return tf("Prayer times {0}", &[&n("5:05")]); }
    let name = crate::i18n::LANGS.iter().find(|l| l.0 == lang).map_or("", |l| l.1);
    tf("{0} {1}", &[name, &n("5:05")])
}
fn use_font(a: &mut App, family: &str) {
    a.cfg.kv.insert(format!("font.{}", a.cfg.lang), family.to_string());
    // The pop-ups keep the style they were last given; without this they would go on in the font just replaced.
    picker::set_style(&a.th, family, crate::i18n::rtl());
}
/// A family too large to download: say so, and offer the Windows fonts for the language instead.
fn too_large(a: &mut App, family: &str) {
    let have: Vec<(&str, &str)> = windows_fonts(&a.cfg.lang).into_iter().filter(|f| a.g.has_system(f.0)).collect();
    if have.is_empty() {
        let note = Note { title: tf("{0} is too large to download", &[family]), body: t("Choose another font from the list.").into(), icon: '\u{E783}', accent: a.th.amber };
        return a.notify(note);
    }
    let cur = a.cfg.font();
    let items: Vec<Choice> = have.iter().map(|f| Choice { label: f.0.into(), hint: f.1.into(), on: f.0 == cur }).collect();
    let faces: Vec<String> = have.iter().map(|f| f.0.to_string()).collect();
    let heads = [(0, t("Windows fonts instead").to_string())];
    let sample = sample(&a.cfg.lang);
    let title = tf("{0} is too large to download", &[family]);
    let got = picker::pick_with(a.hwnd(), &title, &items, &Extra { heads: &heads, faces: &faces, sample: &sample, search: "" });
    (a.mouse, a.hover) = ((-1.0, -1.0), None);
    if let Some(f) = got.and_then(|i| have.get(i)) { use_font(a, f.0); }
}

enum Fail { TooLarge, Other }
fn fail(e: String) -> Fail { if e.starts_with(TOO_LARGE) { Fail::TooLarge } else { Fail::Other } }
fn css_url(family: &str, weights: &str) -> String { format!("https://fonts.googleapis.com/css2?family={}:wght@{weights}", net::encode(family).replace("%20", "+")) }

/// Fetches the regular and semibold files of a Google font into `dir`.
fn download(family: &str, dir: &std::path::Path) -> Result<(), Fail> {
    let css = |w: &str| net::get(&css_url(family, w), &[]).map(|b| parse_css(&String::from_utf8_lossy(&b)));
    // Google answers with the weights it has among those asked for, and with an error (400) when it has none of them.
    // Only that answer is worth a second request; when the connection itself failed, asking again would only double
    // the wait and send the name twice.
    let first = css("400;600");
    let faces = if ask_again(&first) { css("100;200;300;400;500;600;700;800;900").map_err(fail)? } else { first.map_err(fail)? };
    let pick = weights(&faces);
    if pick.is_empty() { return Err(Fail::Other); }
    std::fs::create_dir_all(dir).map_err(|_| Fail::Other)?;
    // Everything is fetched to temporary names first, so a failure halfway leaves no half-installed family.
    let mut done: Vec<(PathBuf, PathBuf)> = vec![];
    let mut out = Ok(());
    for (wt, url) in pick {
        let body = match net::get(&url, &[]) { Ok(b) => b, Err(e) => { out = Err(fail(e)); break; } };
        let Some(ext) = font_ext(&body) else { out = Err(Fail::Other); break };
        let path = dir.join(format!("{}-{wt}.{ext}", file_stem(family)));
        let part = path.with_extension("part");
        if std::fs::write(&part, &body).is_err() { let _ = std::fs::remove_file(&part); out = Err(Fail::Other); break; }
        done.push((part, path));
    }
    if out.is_ok() {
        // Rename one by one; if a later rename fails, the files already renamed are taken away again so the family
        // is never left with one weight of two.
        let mut moved = 0;
        while moved < done.len() && std::fs::rename(&done[moved].0, &done[moved].1).is_ok() { moved += 1; }
        if moved == done.len() { return Ok(()); }
        for (_, path) in &done[..moved] { let _ = std::fs::remove_file(path); }
    }
    for (part, _) in &done { let _ = std::fs::remove_file(part); }
    out.and(Err(Fail::Other))
}
/// True when the first css2 request should be followed by one for every weight: Google had none of 400 and 600 (an
/// empty or error answer from the server), not when the connection failed or the reply was too large.
fn ask_again(first: &Result<Vec<(u32, String)>, String>) -> bool {
    match first { Ok(f) => f.is_empty(), Err(e) => e.starts_with("The server answered") }
}
/// Reads Google's css2 reply: the weight and address of each upright face, from fonts.gstatic.com only.
fn parse_css(css: &str) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = vec![];
    for block in css.split("@font-face").skip(1).take(64) {
        let body = block.split('}').next().unwrap_or("");
        let prop = |name: &str| body.split(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim().trim_start_matches('{').trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim());
        if prop("font-style").is_some_and(|s| !s.eq_ignore_ascii_case("normal")) { continue; }
        // A variable face gives a range such as "100 900"; its first number is enough to sort it.
        let wt = match prop("font-weight") { Some(w) => match w.split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) { Some(x) if (1..=1000).contains(&x) => x, _ => continue }, None => 400 };
        let Some(src) = prop("src") else { continue };
        let Some(start) = src.find("url(") else { continue };
        let rest = &src[start + 4..];
        let Some(end) = rest.find(')') else { continue };
        let url = rest[..end].trim().trim_matches(|c| c == '\'' || c == '"').trim();
        if !allowed(url) || out.iter().any(|f| f.1 == url) { continue; }
        out.push((wt, url.to_string()));
    }
    out
}
/// Only plain https addresses on fonts.gstatic.com, nothing that could point anywhere else.
fn allowed(url: &str) -> bool {
    let Some(path) = url.strip_prefix(FILES) else { return false };
    url.len() < 400 && !path.is_empty() && !path.starts_with('/') && !path.contains("//") && !path.contains("..")
        && path.chars().all(|c| c.is_ascii_alphanumeric() || "-_./~".contains(c))
}
/// The regular face (nearest to 400) and a bolder one for headings (600, else the nearest heavier), at most two files.
fn weights(faces: &[(u32, String)]) -> Vec<(u32, String)> {
    let Some(reg) = faces.iter().min_by_key(|f| ((f.0 as i32 - 400).abs(), f.0)).cloned() else { return vec![] };
    let bold = faces.iter().filter(|f| f.0 > reg.0 && f.1 != reg.1).min_by_key(|f| ((f.0 as i32 - 600).abs(), f.0)).cloned();
    std::iter::once(reg).chain(bold).collect()
}
/// "ttf" or "otf" when the bytes are a font file DirectWrite can open on its own.
fn font_ext(b: &[u8]) -> Option<&'static str> {
    if b.len() < 12 { return None; }
    match &b[..4] { [0, 1, 0, 0] | b"true" => Some("ttf"), b"OTTO" => Some("otf"), _ => None }
}
fn file_stem(family: &str) -> String {
    let s: String = family.chars().filter(char::is_ascii_alphanumeric).take(60).collect();
    if s.is_empty() { "font".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_googles_reply() {
        let css = "@font-face {\n  font-family: 'Noto Nastaliq Urdu';\n  font-style: normal;\n  font-weight: 400;\n  src: url(https://fonts.gstatic.com/s/notonastaliqurdu/v23/LhWN.ttf) format('truetype');\n}\n\
                   @font-face {\n  font-family: 'Noto Nastaliq Urdu';\n  font-style: normal;\n  font-weight: 600;\n  src: url(https://fonts.gstatic.com/s/notonastaliqurdu/v23/QgH5.ttf) format('truetype');\n}\n";
        let f = parse_css(css);
        assert_eq!(f, vec![(400, "https://fonts.gstatic.com/s/notonastaliqurdu/v23/LhWN.ttf".into()), (600, "https://fonts.gstatic.com/s/notonastaliqurdu/v23/QgH5.ttf".into())]);
        assert_eq!(weights(&f).len(), 2);
        // Quoted addresses, a missing weight, a variable range, and an italic face that is left out.
        let css = "@font-face{font-style:normal;src:url('https://fonts.gstatic.com/a.ttf')}@font-face{font-weight:100 900;src:url(\"https://fonts.gstatic.com/b.ttf\")}\
                   @font-face{font-style:italic;font-weight:400;src:url(https://fonts.gstatic.com/c.ttf)}";
        assert_eq!(parse_css(css), vec![(400, "https://fonts.gstatic.com/a.ttf".into()), (100, "https://fonts.gstatic.com/b.ttf".into())]);
    }
    #[test]
    fn refuses_hostile_replies() {
        for bad in ["http://fonts.gstatic.com/a.ttf", "https://fonts.gstatic.com.evil.example/a.ttf", "https://evil.example/fonts.gstatic.com/a.ttf",
                    "https://fonts.gstatic.com@evil.example/a.ttf", "https://fonts.gstatic.com/../a.ttf", "https://fonts.gstatic.com//evil.example/a.ttf",
                    "https://fonts.gstatic.com/a.ttf?x=http://evil", "https://fonts.gstatic.com/a\\b.ttf", "https://fonts.gstatic.com/a b.ttf", "", "url("] {
            assert!(parse_css(&format!("@font-face {{ src: url({bad}); }}")).is_empty(), "{bad}");
        }
        assert!(parse_css("").is_empty());
        assert!(parse_css("<!DOCTYPE html><title>400: Font family not found</title>").is_empty());
        assert!(parse_css("@font-face { src: url(https://fonts.gstatic.com/a.ttf").len() <= 1);
        assert!(parse_css("@font-face { font-weight: 99999; src: url(https://fonts.gstatic.com/a.ttf); }").is_empty());
        assert!(parse_css("@font-face { font-weight: -4; src: url(https://fonts.gstatic.com/a.ttf); }").is_empty());
        // A huge reply is read only so far, and never yields more than two files.
        let many: String = (0..100_000).map(|i| format!("@font-face {{ font-weight: {}; src: url(https://fonts.gstatic.com/{i}.ttf); }}", 100 + i % 9 * 100)).collect();
        let f = parse_css(&many);
        assert_eq!(f.len(), 64);
        let w = weights(&f);
        assert_eq!(w.iter().map(|f| f.0).collect::<Vec<_>>(), vec![400, 600]);
        // The same address twice is fetched once.
        assert_eq!(parse_css("@font-face{src:url(https://fonts.gstatic.com/a.ttf)}@font-face{font-weight:600;src:url(https://fonts.gstatic.com/a.ttf)}").len(), 1);
    }
    #[test]
    fn asks_again_only_when_google_lacks_the_weights() {
        assert!(ask_again(&Ok(vec![])));
        assert!(ask_again(&Err("The server answered with error 400".into())));
        assert!(!ask_again(&Ok(vec![(400, "https://fonts.gstatic.com/a.ttf".into())])));
        assert!(!ask_again(&Err("Could not reach the server (offline)".into())));
        assert!(!ask_again(&Err(TOO_LARGE.into())));
    }
    #[test]
    fn picks_weights() {
        let f = |v: &[u32]| weights(&v.iter().map(|w| (*w, format!("https://fonts.gstatic.com/{w}.ttf"))).collect::<Vec<_>>()).iter().map(|x| x.0).collect::<Vec<_>>();
        assert_eq!(f(&[400]), vec![400]);
        assert_eq!(f(&[300, 500, 700]), vec![300, 500]);
        assert_eq!(f(&[400, 700]), vec![400, 700]);
        assert_eq!(f(&[100, 900]), vec![100, 900]);
        assert_eq!(f(&[]), Vec::<u32>::new());
    }
    #[test]
    fn checks_files_and_names() {
        assert_eq!(font_ext(&[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), Some("ttf"));
        assert_eq!(font_ext(b"OTTO........"), Some("otf"));
        assert_eq!(font_ext(b"wOF2........"), None);
        assert_eq!(font_ext(b"<!DOCTYPE html>"), None);
        assert_eq!(font_ext(b"OTTO"), None);
        assert_eq!(file_stem("Noto Nastaliq Urdu"), "NotoNastaliqUrdu");
        assert_eq!(file_stem("../..\\con"), "con");
        assert_eq!(file_stem("..."), "font");
        assert_eq!(css_url("Noto Sans JP", "400;600"), "https://fonts.googleapis.com/css2?family=Noto+Sans+JP:wght@400;600");
        assert_eq!(css_url("A&b=c", "400"), "https://fonts.googleapis.com/css2?family=A%26b%3Dc:wght@400");
    }
    #[test]
    fn reads_the_catalogue() {
        let text = "Roboto|lxc\nNoto Sans SC|lxcz!\n|l\nNo scripts|\nBad|lq\nweird\n  Spaced Name  | a \n";
        let v: Vec<Family> = catalogue(text).collect();
        assert_eq!(v, vec![Family { name: "Roboto", scripts: "lxc", big: false }, Family { name: "Noto Sans SC", scripts: "lxcz", big: true }, Family { name: "Spaced Name", scripts: "a", big: false }]);
        let all: Vec<Family> = catalogue(CATALOGUE).collect();
        assert!(all.len() > 1000, "{}", all.len());
        assert_eq!(all.len(), CATALOGUE.lines().count(), "every line of fonts.txt reads");
        assert!(all.iter().any(|f| f.name == "Noto Sans SC" && f.big));
    }
    /// Every language has three recommended fonts, each covering its script and listed in the catalogue.
    #[test]
    fn every_language_has_three() {
        let cat: Vec<Family> = catalogue(CATALOGUE).collect();
        for (code, ..) in crate::i18n::LANGS {
            let r = recommended(code);
            let sc = script(code);
            for (f, hint) in r {
                assert!(!hint.is_empty(), "{code} {f}");
                assert!(cat.iter().any(|c| c.name == f && c.scripts.contains(sc)), "{code}: {f} is not a Google font for its script");
            }
            assert!(r[0].0 != r[1].0 && r[1].0 != r[2].0 && r[0].0 != r[2].0, "{code}");
            // At least two of them can actually be downloaded.
            assert!(r.iter().filter(|f| !cat.iter().any(|c| c.name == f.0 && c.big)).count() >= 2, "{code}");
            assert!(!windows_fonts(code).is_empty());
        }
        assert_eq!(recommended("ur")[0].0, "Noto Nastaliq Urdu");
        assert_eq!(recommended("xx")[0].0, "Geist");
    }

    /// Downloads real families from Google Fonts into a folder in temp, then loads them. Sends only the family names
    /// and file requests. Run by hand: `cargo test fonts::tests::live_download -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_download() {
        let dir = std::env::temp_dir().join("sidebar-fonts-check");
        let _ = std::fs::remove_dir_all(&dir);
        // One weight only (Gulzar), regular and semibold (Inter), and no 400 or 600 at all (Sunflower: 300, 500, 700).
        for f in ["Gulzar", "Inter", "Sunflower"] { assert!(download(f, &dir).is_ok(), "{f}"); }
        let files = sys_files(&dir);
        for f in &files { println!("{} {} bytes", f.display(), std::fs::metadata(f).map(|m| m.len()).unwrap_or(0)); }
        assert_eq!(files.len(), 5);
        let mut g = Gfx::new().unwrap();
        g.load_fonts(&files).unwrap();
        for f in ["Gulzar", "Inter", "Sunflower"] { assert!(g.has_own(f), "{f} loads"); }
        // A full Chinese family is over the limit and says so.
        assert!(matches!(download("Noto Sans SC", &dir), Err(Fail::TooLarge)));
        assert!(matches!(download("No Such Family Here", &dir), Err(Fail::Other)));
        assert_eq!(sys_files(&dir).len(), 5, "nothing half-written is left");
        let _ = std::fs::remove_dir_all(&dir);
    }
    fn sys_files(dir: &std::path::Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    /// Opens the real font list for Urdu, types "gul" and presses Enter. Run by hand with --ignored.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn live_picker() {
        let lang = std::env::var("FONTS_LANG").unwrap_or_else(|_| "ur".into());
        crate::i18n::set(&lang, false);
        let g = Gfx::new().unwrap();
        let o = offer(&g, &lang, "Geist");
        println!("{} rows; headings at {:?}", o.items.len(), o.heads.iter().map(|h| h.0).collect::<Vec<_>>());
        for (c, f) in o.items.iter().zip(&o.faces).take(12) { println!("  {} | {} | sample: {}", c.label, c.hint, !f.is_empty()); }
        let mut th = crate::ui::Theme::default();
        (th.ink, th.ink2, th.dim, th.accent) = (0xFFF3F6F9, 0xFFA9B4C1, 0xFF8D99A8, 0xFF4F9EF5);
        picker::set_style(&th, "Geist", crate::i18n::rtl());
        let k = |m: u32, c: usize| (m, c, (0.0f32, 0.0f32));
        use windows::Win32::UI::WindowsAndMessaging::{WM_CHAR, WM_KEYDOWN};
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
        let want = recommended(&lang)[1].0;
        let typed: Vec<_> = want.to_lowercase().chars().map(|c| k(WM_CHAR, c as usize)).chain([k(WM_KEYDOWN, VK_RETURN.0 as usize)]).collect();
        let d = crate::picker::tests::drive("fonts", 300.0, typed);
        let sample = sample(&lang);
        let got = picker::pick_with(windows::Win32::Foundation::HWND::default(), t("Font"), &o.items, &Extra { heads: &o.heads, faces: &o.faces, sample: &sample, search: t("Search fonts") });
        d.join().unwrap();
        assert_eq!(got.and_then(|i| o.names.get(i)).map(String::as_str), Some(want));
    }
}
