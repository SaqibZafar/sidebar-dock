//! Languages. Every string the dock shows goes through `t`, keyed by its English text, so the English is the
//! source and a missing translation falls back to it. Each language is one table in `src/lang`.
use std::collections::HashMap;
use std::sync::RwLock;

/// Code, the language's own name, reads right to left, native digits (0 none, 1 Arabic-Indic, 2 Persian).
pub const LANGS: [(&str, &str, bool, u8); 16] = [
    ("en", "English", false, 0), ("ar", "العربية", true, 1), ("ur", "اردو", true, 0), ("fa", "فارسی", true, 2),
    ("tr", "Türkçe", false, 0), ("id", "Bahasa Indonesia", false, 0), ("ms", "Bahasa Melayu", false, 0), ("bn", "বাংলা", false, 0),
    ("hi", "हिन्दी", false, 0), ("fr", "Français", false, 0), ("es", "Español", false, 0), ("de", "Deutsch", false, 0),
    ("pt", "Português", false, 0), ("ru", "Русский", false, 0), ("zh", "简体中文", false, 0), ("ja", "日本語", false, 0),
];
fn table(code: &str) -> &'static [(&'static str, &'static str)] {
    use crate::lang::*;
    match code { "ar" => ar::T, "ur" => ur::T, "fa" => fa::T, "tr" => tr::T, "id" => id::T, "ms" => ms::T, "bn" => bn::T, "hi" => hi::T, "fr" => fr::T, "es" => es::T, "de" => de::T, "pt" => pt::T, "ru" => ru::T, "zh" => zh::T, "ja" => ja::T, _ => &[] }
}
#[cfg(not(target_os = "macos"))]
fn words(code: &str) -> HashMap<&'static str, &'static str> { table(code).iter().copied().collect() }
/// The texts were written for Windows. On a Mac the same ones are shown with the system's and the computer's own names
/// put in, in English too, so no language needs a second table. Each language's words are made once and kept.
#[cfg(target_os = "macos")]
fn words(code: &str) -> HashMap<&'static str, &'static str> {
    static MADE: std::sync::Mutex<Vec<(String, HashMap<&'static str, &'static str>)>> = std::sync::Mutex::new(vec![]);
    let mut made = MADE.lock().unwrap();
    if let Some(m) = made.iter().find(|m| m.0 == code) { return m.1.clone(); }
    let own: HashMap<_, _> = table(code).iter().copied().collect();
    // Every table has the same keys, so any one of them lists the English texts.
    let m: HashMap<&'static str, &'static str> = crate::lang::fr::T.iter().map(|(k, _)| {
        let v = own.get(k).copied().filter(|v| !v.is_empty()).unwrap_or(k);
        let mac = for_mac(v);
        (*k, if mac == v { v } else { &*Box::leak(mac.into_boxed_str()) })
    }).collect();
    made.push((code.to_string(), m.clone()));
    m
}
#[cfg(any(target_os = "macos", test))]
fn for_mac(s: &str) -> String {
    let s = s.replace("Windows", "macOS");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find("PC") {
        let alone = !rest[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) && !rest[i + 2..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
        out.push_str(&rest[..i]);
        out.push_str(if alone { "Mac" } else { "PC" });
        rest = &rest[i + 2..];
    }
    out + rest
}
struct Cur { code: &'static str, map: HashMap<&'static str, &'static str>, rtl: bool, digits: u8 }
static CUR: RwLock<Option<Cur>> = RwLock::new(None);

/// Switches language. `western` keeps the digits 0-9 even where the language has its own.
pub fn set(code: &str, western: bool) {
    let l = LANGS.iter().find(|l| l.0 == code).unwrap_or(&LANGS[0]);
    let mut c = CUR.write().unwrap();
    if c.as_ref().is_some_and(|c| c.code == l.0 && c.digits == if western { 0 } else { l.3 }) { return; }
    *c = Some(Cur { code: l.0, map: words(l.0), rtl: l.2, digits: if western { 0 } else { l.3 } });
}
/// The text in the current language. Pass the English text; it comes back unchanged when there is no translation.
pub fn t(s: &str) -> &str {
    match CUR.read().unwrap().as_ref().and_then(|c| c.map.get(s).copied()) { Some(x) if !x.is_empty() => x, _ => s }
}
/// `t` for text with values in it: `tf("{0} in {1}", &["Asr", "2 h"])`. A translation may put {0} and {1} in any order.
pub fn tf(s: &str, args: &[&str]) -> String {
    let mut out = t(s).to_string();
    // In a right-to-left language each value is kept whole ("3:25 PM", "Lahore"), so it can't be split or reordered by the text around it.
    let wrap = rtl();
    for (i, a) in args.iter().enumerate() { out = out.replace(&format!("{{{i}}}"), &if wrap { format!("{}{a}\u{202C}", if crate::gfx::has_rtl(a) { '\u{202B}' } else { '\u{202A}' }) } else { a.to_string() }); }
    out
}
/// Numbers in the current language's digits: "5:05" becomes "٥:٠٥" in Arabic. Use it for every number shown.
pub fn n(s: &str) -> String {
    let d = CUR.read().unwrap().as_ref().map_or(0, |c| c.digits);
    if d == 0 { return s.to_string(); }
    let zero = if d == 1 { 0x0660 } else { 0x06F0 };
    s.chars().map(|c| if c.is_ascii_digit() { char::from_u32(zero + c as u32 - '0' as u32).unwrap_or(c) } else { c }).collect()
}
/// False for languages written in another script than Latin, where plain Latin text and digits keep the English typeface.
pub fn latin(code: &str) -> bool { !["ar", "ur", "fa", "bn", "hi", "ru", "zh", "ja"].contains(&code) }
pub fn rtl() -> bool { CUR.read().unwrap().as_ref().is_some_and(|c| c.rtl) }
/// The language the system is set to, when it is one of ours; otherwise English.
#[cfg(target_os = "macos")]
pub fn system_lang() -> String { ours(&crate::sys::language()) }
#[cfg(windows)]
pub fn system_lang() -> String {
    let mut b = [0u16; 85];
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut b) };
    ours(&String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]))
}
fn ours(name: &str) -> String {
    let name = name.to_lowercase();
    let two = name.split(['-', '_']).next().unwrap_or("en").to_string();
    if LANGS.iter().any(|l| l.0 == two) { two } else { "en".into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A translation must carry the same {0}, {1} placeholders as its English text.
    #[test]
    fn placeholders_match() {
        for l in &LANGS[1..] {
            for (k, v) in table(l.0) {
                if v.is_empty() { continue; }
                for i in 0..6 { let p = format!("{{{i}}}"); assert_eq!(k.contains(&p), v.contains(&p), "{}: {k:?} -> {v:?}", l.0); }
            }
        }
    }
    #[test]
    fn mac_wording() {
        assert_eq!(for_mac("Windows could not find this PC's location."), "macOS could not find this Mac's location.");
        assert_eq!(for_mac("Install on this PC"), "Install on this Mac");
        assert_eq!(for_mac("PCMCIA and UPC"), "PCMCIA and UPC");
    }
    #[test]
    fn digits_and_fallback() {
        set("ar", false);
        assert_eq!(n("5:05"), "٥:٠٥");
        assert_eq!(t("A text nobody translated"), "A text nobody translated");
        set("ar", true);
        assert_eq!(n("5:05"), "5:05");
        set("en", false);
        assert_eq!(tf("{0} in {1}", &["Asr", "2 h"]), "Asr in 2 h");
    }
}
