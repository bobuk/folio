//! The words of the window, in the person's language (SPEC §3: no words of a language go into
//! the file; the window draws them). One table per language, in a file of its own: a new language
//! is a new table and a new [`Lang`].

mod anchor;
mod call;
mod en;
mod history;
mod markdown;
mod notifications;
mod ru;
mod share;
mod tasks;
mod uk;

use en::EN;
use ru::RU;
use uk::UK;

/// The language of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Ru,
    En,
    Uk,
}

impl Lang {
    /// The language of a code from CM's prefs (`ru`, `en`, `uk`); an unknown code is Russian.
    pub fn of_code(code: &str) -> Lang {
        match code {
            "en" => Lang::En,
            "uk" => Lang::Uk,
            _ => Lang::Ru,
        }
    }

    /// The language of a system locale (`uk-UA`, `ru_RU.UTF-8`); English for any other one.
    pub fn of_locale(locale: &str) -> Lang {
        match locale.split(['-', '_', '.', '@']).next() {
            Some("ru") => Lang::Ru,
            Some("uk") => Lang::Uk,
            _ => Lang::En,
        }
    }

    /// The code of the language.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Uk => "uk",
        }
    }
}

type Table = &'static [(&'static str, &'static str)];

/// The tables of a language: the window's, and those about calling the agent, the tasks, the
/// threads beside their words, the versions with undo, ordinary Markdown with clean copies, the
/// other devices, and the notifications.
fn tables(lang: Lang) -> [Table; 8] {
    match lang {
        Lang::Ru => [
            RU,
            call::RU,
            tasks::RU,
            anchor::RU,
            history::RU,
            markdown::RU,
            share::RU,
            notifications::RU,
        ],
        Lang::En => [
            EN,
            call::EN,
            tasks::EN,
            anchor::EN,
            history::EN,
            markdown::EN,
            share::EN,
            notifications::EN,
        ],
        Lang::Uk => [
            UK,
            call::UK,
            tasks::UK,
            anchor::UK,
            history::UK,
            markdown::UK,
            share::UK,
            notifications::UK,
        ],
    }
}

/// The text of `key`; the key itself when the table has none (a missing word shows, it never
/// panics).
pub fn t(lang: Lang, key: &str) -> &str {
    let mut all = tables(lang).into_iter().flatten();
    all.find(|(k, _)| *k == key).map_or(key, |(_, v)| *v)
}

/// One of the window's own words `is` it.
pub(crate) fn is_word(lang: Lang, is: impl Fn(&str) -> bool) -> bool {
    tables(lang).into_iter().flatten().any(|(_, v)| is(v))
}

/// The text of `key` with `{name}` places filled.
pub fn tf(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    args.iter().fold(t(lang, key).to_owned(), |s, (name, value)| {
        s.replace(&format!("{{{name}}}"), value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_there_once() {
        let mut keys: Vec<&str> = tables(Lang::Ru).into_iter().flatten().map(|(k, _)| *k).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn every_table_has_the_keys_of_the_russian_one() {
        let keys = |lang| tables(lang).map(|t| t.iter().map(|(k, _)| *k).collect::<Vec<_>>());
        assert_eq!(keys(Lang::En), keys(Lang::Ru));
        assert_eq!(keys(Lang::Uk), keys(Lang::Ru));
        // The strip at the bottom, its list, and the panel after Done.
        let all: Vec<&str> = keys(Lang::Ru).into_iter().flatten().collect();
        for key in [
            "next",
            "next_help",
            "nothing_waits",
            "footer_empty",
            "empty_page",
            "remaining",
            "remaining_agent",
            "remaining_list",
            "waits_choice",
            "waits_answer",
            "done_held",
            "done_tasks",
            "done_tasks_help",
            "done_unkept",
            "done_unsent",
            "completed",
            "completed_accepted",
            "completed_open",
            "completed_error",
        ] {
            assert!(all.contains(&key), "{key}");
            for lang in [Lang::Ru, Lang::En, Lang::Uk] {
                assert!(!t(lang, key).trim().is_empty(), "{key}");
            }
        }
    }

    #[test]
    fn codes_go_both_ways() {
        for l in [Lang::Ru, Lang::En, Lang::Uk] {
            assert_eq!(Lang::of_code(l.code()), l);
        }
        assert_eq!(Lang::of_code("de"), Lang::Ru);
    }

    #[test]
    fn a_locale_gives_its_language_and_english_when_folio_has_no_such_words() {
        for (locale, want) in [
            ("ru-RU", Lang::Ru),
            ("ru_RU.UTF-8", Lang::Ru),
            ("uk", Lang::Uk),
            ("en-US", Lang::En),
            ("de_DE", Lang::En),
            ("C", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(Lang::of_locale(locale), want, "{locale}");
        }
    }

    #[test]
    fn places_are_filled() {
        assert_eq!(tf(Lang::Ru, "closed", &[("n", "3")]), "закрыто · 3");
    }
}
