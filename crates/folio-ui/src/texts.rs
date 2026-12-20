//! The words of the window, in the person's language (SPEC §3: no words of a language go into
//! the file; the window draws them). One table per language: a new language is a new table and
//! a new [`Lang`].

/// The language of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Ru,
}

impl Lang {
    /// The language of a code from CM's prefs (`ru`, `en`, `uk`). Only Russian has a table
    /// yet: every code is Russian until English comes.
    pub fn of_code(code: &str) -> Lang {
        let _ = code;
        Lang::Ru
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

fn table(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        Lang::Ru => RU,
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
    fn places_are_filled() {
        assert_eq!(tf(Lang::Ru, "closed", &[("n", "3")]), "закрыто · 3");
    }
}
