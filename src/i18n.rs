//! Interface language: English (the original's texts), Croatian and the languages listed in
//! `Lang`. Each language has its own file `i18n_<code>.rs`.
//! `tr` translates a fixed text; `trd` also translates texts built with numbers or names,
//! using the templates below whose `{}` stand for the changing parts.

use std::collections::HashMap;
use std::cell::Cell;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Lang {
    #[default]
    Hr,
    En,
    De,
    Fr,
    It,
    Es,
    Sl,
    Pl,
}

impl Lang {
    /// Every language, in the order of the language menu.
    pub const ALL: [Lang; 8] = [Lang::Hr, Lang::En, Lang::De, Lang::Fr, Lang::It, Lang::Es, Lang::Sl, Lang::Pl];

    /// The name of the language in the language itself.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Hr => "Hrvatski",
            Lang::En => "English",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::It => "Italiano",
            Lang::Es => "Español",
            Lang::Sl => "Slovenščina",
            Lang::Pl => "Polski",
        }
    }

    /// Two-letter code, as given to `--lang`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Hr => "hr",
            Lang::En => "en",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::It => "it",
            Lang::Es => "es",
            Lang::Sl => "sl",
            Lang::Pl => "pl",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code().eq_ignore_ascii_case(code))
    }

    /// The texts of the language: (English original, translation). Empty for English.
    pub fn texts(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Lang::Hr => crate::i18n_hr::HR,
            Lang::En => &[],
            Lang::De => crate::i18n_de::TEXTS,
            Lang::Fr => crate::i18n_fr::TEXTS,
            Lang::It => crate::i18n_it::TEXTS,
            Lang::Es => crate::i18n_es::TEXTS,
            Lang::Sl => crate::i18n_sl::TEXTS,
            Lang::Pl => crate::i18n_pl::TEXTS,
        }
    }

    /// The help pages of the language (title, text); `None` for English, whose pages are the
    /// original ones.
    pub fn help(self) -> Option<&'static [(&'static str, &'static str)]> {
        match self {
            Lang::Hr => Some(crate::i18n_hr::HELP_HR),
            Lang::En => None,
            Lang::De => Some(crate::i18n_de::HELP),
            Lang::Fr => Some(crate::i18n_fr::HELP),
            Lang::It => Some(crate::i18n_it::HELP),
            Lang::Es => Some(crate::i18n_es::HELP),
            Lang::Sl => Some(crate::i18n_sl::HELP),
            Lang::Pl => Some(crate::i18n_pl::HELP),
        }
    }

    /// Short marks under a profile drawing: chord, skin, camber, thickness.
    pub fn profile_marks(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Lang::Hr => ("t", "o", "zakr", "deb"),
            Lang::En => ("c", "s", "cmb", "thk"),
            Lang::De => crate::i18n_de::MARKS,
            Lang::Fr => crate::i18n_fr::MARKS,
            Lang::It => crate::i18n_it::MARKS,
            Lang::Es => crate::i18n_es::MARKS,
            Lang::Sl => crate::i18n_sl::MARKS,
            Lang::Pl => crate::i18n_pl::MARKS,
        }
    }
}

/// Who makes the program; shown in the About window, the same in every language.
pub const AUTHOR: &str = "© 2026 Kodek, obrt za računalno programiranje i ostale usluge, vl. Mihael Rodek";
/// The licence of the program, as named in `Cargo.toml` and `LICENSE`.
pub const LICENCE: &str = "GPL-3.0-or-later";
pub const AUTHOR_SITE: &str = "kodek.hr";
pub const AUTHOR_URL: &str = "https://kodek.hr/";

// The interface runs on one thread; keeping the choice per thread lets tests run side by side.
thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Hr) };
}

pub fn set_lang(l: Lang) {
    LANG.with(|c| c.set(l));
}

pub fn lang() -> Lang {
    LANG.with(|c| c.get())
}

fn exact() -> &'static HashMap<&'static str, &'static str> {
    static M: [OnceLock<HashMap<&'static str, &'static str>>; 8] = [const { OnceLock::new() }; 8];
    let l = lang();
    M[l as usize].get_or_init(|| l.texts().iter().filter(|(e, _)| !e.contains("{}")).copied().collect())
}

/// Templates with `{}` parts, longest fixed text first so the most specific one wins.
fn templates() -> &'static Vec<(Vec<&'static str>, Vec<&'static str>)> {
    static T: [OnceLock<Vec<(Vec<&'static str>, Vec<&'static str>)>>; 8] = [const { OnceLock::new() }; 8];
    let l = lang();
    T[l as usize].get_or_init(|| {
        let mut v: Vec<_> = l
            .texts()
            .iter()
            .filter(|(e, _)| e.contains("{}"))
            .map(|(e, h)| (e.split("{}").collect::<Vec<_>>(), h.split("{}").collect::<Vec<_>>()))
            .collect();
        v.sort_by_key(|(p, _)| std::cmp::Reverse(p.iter().map(|s| s.len()).sum::<usize>()));
        v
    })
}

/// Translate a fixed text (returned unchanged in English or when no translation exists).
pub fn tr(s: &str) -> &str {
    if lang() == Lang::En {
        return s;
    }
    exact().get(s).copied().unwrap_or(s)
}

fn fill(parts: &[&str], s: &str) -> Option<Vec<String>> {
    let rest = s.strip_prefix(parts[0])?;
    let mut rest = rest;
    let mut caps = Vec::new();
    for (i, p) in parts.iter().enumerate().skip(1) {
        let last = i == parts.len() - 1;
        let at = if last {
            if p.is_empty() { rest.len() } else if rest.ends_with(p) { rest.len() - p.len() } else { return None }
        } else if p.is_empty() {
            return None;
        } else {
            rest.find(p)?
        };
        caps.push(rest[..at].to_string());
        rest = &rest[at + p.len()..];
    }
    if rest.is_empty() { Some(caps) } else { None }
}

/// Translate a text that may contain numbers or names (lines and multi-line texts too).
pub fn trd(s: &str) -> String {
    if lang() == Lang::En {
        return s.to_string();
    }
    if let Some(t) = exact().get(s) {
        return t.to_string();
    }
    if s.contains('\n') {
        return s.split('\n').map(trd).collect::<Vec<_>>().join("\n");
    }
    for (en, hr) in templates() {
        if let Some(caps) = fill(en, s) {
            let caps: Vec<String> = caps.iter().map(|c| trd(c)).collect();
            let mut out = String::from(hr[0]);
            for (i, part) in hr.iter().enumerate().skip(1) {
                out += caps.get(i - 1).map(|c| c.as_str()).unwrap_or("");
                out += part;
            }
            return out;
        }
    }
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translates_fixed_and_built_texts() {
        set_lang(Lang::Hr);
        assert_eq!(tr("Cancel"), "Odustani");
        assert_eq!(trd("Panel 2 cut"), "Rezanje panela 2");
        assert_eq!(trd("Heat 40 %"), "Grijanje 40 %");
        set_lang(Lang::En);
        assert_eq!(tr("Cancel"), "Cancel");
        set_lang(Lang::Hr);
    }
}
