//! The words of the window, in the person's language (SPEC §3: no words of a language go into
//! the file; the window draws them). One table per language: a new language is a new table and
//! a new [`Lang`].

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

const RU: &[(&str, &str)] = &[
    ("title", "folio"),
    ("untitled", "Без названия"),
    ("decided", "Решено:"),
    ("from_you", "От тебя:"),
    ("risk", "Риск:"),
    ("section_goal", "Цель"),
    ("section_what", "Что делаем"),
    ("section_bounds", "Границы"),
    ("section_check", "Как проверить"),
    ("section_finding_out", "Что выясняем"),
    ("done", "Готово"),
    ("done_state", "Готово: документ закрыт"),
    ("reopen", "Открыть снова"),
    ("ready", "Ничего не держит"),
    ("holds", "Держит:"),
    ("holds_waiting", "ждёт решения: {what}"),
    ("holds_rewriting", "переписывается: {what}"),
    ("holds_thread", "вопрос без ответа: {what}"),
    ("holds_empty", "в документе нет ни одного блока"),
    ("waits", "Ждёт тебя"),
    ("waits_irreversible", "нельзя отменить"),
    ("waits_scope", "меняет объём работы"),
    ("waits_norec", "нет рекомендации"),
    ("recommended", "рекомендую"),
    ("chosen_by_agent", "выбрал агент"),
    ("chosen_by_you", "выбрал ты"),
    ("rewrite", "переписывается"),
    ("by_you", "твой текст"),
    ("changed", "изменилось"),
    ("new_answer", "новый ответ"),
    ("seen_all", "Всё прочитано ({n})"),
    ("you", "Ты"),
    ("agent", "Агент"),
    ("daemon", "CM"),
    ("ask", "Спросить"),
    ("ask_label", "Вопрос"),
    ("ask_hint", "⌘Enter — отправить"),
    ("whole_block", "весь блок"),
    ("send", "Отправить"),
    ("cancel", "Отмена"),
    ("reply", "Ответить"),
    ("reply_label", "Ответ"),
    ("close_thread", "Закрыть"),
    ("reopen_thread", "Открыть"),
    ("closed", "закрыто · {n}"),
    ("queued", "в очереди"),
    ("answering", "агент отвечает"),
    ("not_listening", "агент не слушает"),
    ("suggestion", "Предложение"),
    ("accept", "Принять"),
    ("reject", "Отклонить"),
    ("accepted", "принято"),
    ("rejected", "отклонено"),
    ("stale", "устарело"),
    ("why_ambiguous", "цитата встречается в тексте {n} раза: место неясно"),
    ("why_orphaned", "цитаты больше нет в тексте"),
    ("why_stale", "текст изменился после предложения"),
    ("conflict", "Правки разошлись; вторая версия сохранена: {what}"),
    ("error", "Не вышло: {what}"),
    ("edit_help", "Двойной щелчок — править"),
    ("edit_label", "Текст абзаца"),
    ("own_label", "Свой вариант"),
    ("own_more", "Свой вариант…"),
    ("save", "Сохранить"),
    ("edit_now", "Пока ты писал, блок изменился. Сейчас в нём:"),
    (
        "edit_stale",
        "Не сохранено: блок изменился. Твой текст остался; сохрани ещё раз, чтобы заменить.",
    ),
];

const EN: &[(&str, &str)] = &[
    ("title", "folio"),
    ("untitled", "Untitled"),
    ("decided", "Decided:"),
    ("from_you", "From you:"),
    ("risk", "Risk:"),
    ("section_goal", "Goal"),
    ("section_what", "What we do"),
    ("section_bounds", "Bounds"),
    ("section_check", "How to check"),
    ("section_finding_out", "Finding out"),
    ("done", "Done"),
    ("done_state", "Done: the document is closed"),
    ("reopen", "Open again"),
    ("ready", "Nothing holds it"),
    ("holds", "Holds it:"),
    ("holds_waiting", "waits for a decision: {what}"),
    ("holds_rewriting", "being rewritten: {what}"),
    ("holds_thread", "a question with no answer: {what}"),
    ("holds_empty", "the document has no blocks"),
    ("waits", "Waits for you"),
    ("waits_irreversible", "cannot be undone"),
    ("waits_scope", "changes the scope"),
    ("waits_norec", "no recommendation"),
    ("recommended", "recommended"),
    ("chosen_by_agent", "the agent chose"),
    ("chosen_by_you", "you chose"),
    ("rewrite", "being rewritten"),
    ("by_you", "your text"),
    ("changed", "changed"),
    ("new_answer", "new answer"),
    ("seen_all", "Mark all read ({n})"),
    ("you", "You"),
    ("agent", "Agent"),
    ("daemon", "CM"),
    ("ask", "Ask"),
    ("ask_label", "Question"),
    ("ask_hint", "⌘Enter to send"),
    ("whole_block", "the whole block"),
    ("send", "Send"),
    ("cancel", "Cancel"),
    ("reply", "Reply"),
    ("reply_label", "Answer"),
    ("close_thread", "Close"),
    ("reopen_thread", "Open"),
    ("closed", "closed · {n}"),
    ("queued", "queued"),
    ("answering", "the agent is answering"),
    ("not_listening", "the agent is not listening"),
    ("suggestion", "Suggestion"),
    ("accept", "Accept"),
    ("reject", "Reject"),
    ("accepted", "accepted"),
    ("rejected", "rejected"),
    ("stale", "out of date"),
    (
        "why_ambiguous",
        "the quote appears {n} times in the text: the place is unclear",
    ),
    ("why_orphaned", "the quote is no longer in the text"),
    ("why_stale", "the text changed after the suggestion"),
    ("conflict", "The edits diverged; the other version is saved: {what}"),
    ("error", "Did not work: {what}"),
    ("edit_help", "Double-click to edit"),
    ("edit_label", "Paragraph text"),
    ("own_label", "Your own option"),
    ("own_more", "Your own option…"),
    ("save", "Save"),
    ("edit_now", "The block changed while you were writing. Now it says:"),
    (
        "edit_stale",
        "Not saved: the block changed. Your text is kept; save again to replace it.",
    ),
];

const UK: &[(&str, &str)] = &[
    ("title", "folio"),
    ("untitled", "Без назви"),
    ("decided", "Вирішено:"),
    ("from_you", "Від тебе:"),
    ("risk", "Ризик:"),
    ("section_goal", "Мета"),
    ("section_what", "Що робимо"),
    ("section_bounds", "Межі"),
    ("section_check", "Як перевірити"),
    ("section_finding_out", "Що з’ясовуємо"),
    ("done", "Готово"),
    ("done_state", "Готово: документ закрито"),
    ("reopen", "Відкрити знову"),
    ("ready", "Ніщо не тримає"),
    ("holds", "Тримає:"),
    ("holds_waiting", "чекає рішення: {what}"),
    ("holds_rewriting", "переписується: {what}"),
    ("holds_thread", "питання без відповіді: {what}"),
    ("holds_empty", "у документі немає жодного блоку"),
    ("waits", "Чекає на тебе"),
    ("waits_irreversible", "не можна скасувати"),
    ("waits_scope", "змінює обсяг роботи"),
    ("waits_norec", "немає рекомендації"),
    ("recommended", "рекомендую"),
    ("chosen_by_agent", "обрав агент"),
    ("chosen_by_you", "обрав ти"),
    ("rewrite", "переписується"),
    ("by_you", "твій текст"),
    ("changed", "змінилося"),
    ("new_answer", "нова відповідь"),
    ("seen_all", "Усе прочитано ({n})"),
    ("you", "Ти"),
    ("agent", "Агент"),
    ("daemon", "CM"),
    ("ask", "Запитати"),
    ("ask_label", "Питання"),
    ("ask_hint", "⌘Enter — надіслати"),
    ("whole_block", "увесь блок"),
    ("send", "Надіслати"),
    ("cancel", "Скасувати"),
    ("reply", "Відповісти"),
    ("reply_label", "Відповідь"),
    ("close_thread", "Закрити"),
    ("reopen_thread", "Відкрити"),
    ("closed", "закрито · {n}"),
    ("queued", "у черзі"),
    ("answering", "агент відповідає"),
    ("not_listening", "агент не слухає"),
    ("suggestion", "Пропозиція"),
    ("accept", "Прийняти"),
    ("reject", "Відхилити"),
    ("accepted", "прийнято"),
    ("rejected", "відхилено"),
    ("stale", "застаріло"),
    ("why_ambiguous", "цитата трапляється в тексті {n} рази: місце неясне"),
    ("why_orphaned", "цитати більше немає в тексті"),
    ("why_stale", "текст змінився після пропозиції"),
    ("conflict", "Правки розійшлися; другу версію збережено: {what}"),
    ("error", "Не вдалося: {what}"),
    ("edit_help", "Подвійне клацання — правити"),
    ("edit_label", "Текст абзацу"),
    ("own_label", "Свій варіант"),
    ("own_more", "Свій варіант…"),
    ("save", "Зберегти"),
    ("edit_now", "Поки ти писав, блок змінився. Зараз у ньому:"),
    (
        "edit_stale",
        "Не збережено: блок змінився. Твій текст лишився; збережи ще раз, щоб замінити.",
    ),
];

fn table(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        Lang::Ru => RU,
        Lang::En => EN,
        Lang::Uk => UK,
    }
}

/// The text of `key`; the key itself when the table has none (a missing word shows, it never
/// panics).
pub fn t(lang: Lang, key: &str) -> &str {
    table(lang).iter().find(|(k, _)| *k == key).map_or(key, |(_, v)| *v)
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
        let mut keys: Vec<&str> = RU.iter().map(|(k, _)| *k).collect();
        keys.sort_unstable();
        let n = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), n);
    }

    #[test]
    fn every_table_has_the_keys_of_the_russian_one() {
        fn keys(t: &[(&'static str, &'static str)]) -> Vec<&'static str> {
            t.iter().map(|(k, _)| *k).collect()
        }
        assert_eq!(keys(EN), keys(RU));
        assert_eq!(keys(UK), keys(RU));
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
