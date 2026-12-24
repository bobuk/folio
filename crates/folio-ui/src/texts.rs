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
    ("agent_connecting", "Агент ещё не подключился"),
    ("agent_listening", "Агент следит за документом"),
    (
        "agent_awaiting",
        "Агент следит за документом, но ещё не взялся. Ждут: {n}",
    ),
    ("agent_working", "Агент работает"),
    ("agent_rewriting", "Агент переписывает: {what}"),
    ("agent_busy", "Агент занят другим. Ждут: {n}"),
    ("agent_silent", "Агент не отвечает больше двух минут. Ждут: {n}"),
    ("agent_stopped", "Агент больше не следит за документом"),
    ("copy_request", "Скопировать просьбу агенту"),
    ("copied", "Скопировано"),
    (
        "agent_request",
        "Продолжи обсуждение документа {file} в folio: проверь, какие мои вопросы и решения остались без ответа, ответь на них и следи за документом, пока я не нажму «Готово».",
    ),
    ("pick_waiting", "ждёт агента"),
    ("pick_seen", "агент увидел"),
    ("pick_rewriting", "агент переписывает: {what}"),
    ("pick_complete", "агент всё учёл"),
    ("rewrite_waits", "ждёт переписывания"),
    ("holds_rewrite_waits", "ждёт переписывания: {what}"),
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
    ("kind_question", "Вопрос"),
    ("kind_instruction", "Инструкция"),
    ("kind_none", "Вид не указан"),
    ("kind_help", "Поменять вид: вопрос или инструкция"),
    ("make_instruction", "Сделать инструкцией"),
    ("make_question", "Отозвать инструкцию"),
    ("state_open", "открыта"),
    ("state_completed", "выполнена"),
    ("state_not_performed", "не выполнена"),
    ("state_withdrawn", "инструкция отозвана"),
    ("state_inherited", "осталось без ответа"),
    ("report_completed", "Выполнено"),
    ("report_not_performed", "Не выполнено"),
    ("earlier", "Раньше ({n}) · {what}"),
    ("folded_open", "открытых инструкций: {n}"),
    ("instructions_left", "Открытых инструкций: {n}"),
    ("inherited_left", "Старых сообщений без ответа: {n}"),
    ("hide", "Скрыть"),
    ("drop_typed", "Удалить набранное"),
    ("kept_open", "Продолжить"),
    ("kept_ask", "Неотправленный вопрос к «{quote}»"),
    ("kept_ask_block", "Неотправленный вопрос ко всему блоку"),
    ("kept_reply", "Неотправленный ответ"),
    ("kept_order", "Неотправленная инструкция к «{quote}»"),
    ("kept_order_block", "Неотправленная инструкция ко всему блоку"),
    ("kept_reply_order", "Неотправленная инструкция"),
    ("kept_own", "Несохранённый свой вариант"),
    ("kept_edit", "Несохранённая правка"),
    ("kept_empty", "(пусто)"),
    ("kept_was", "Что здесь было, когда ты начал писать:"),
    (
        "kept_error",
        "Набранное не сохраняется, оно есть только в этом окне: {what}",
    ),
    (
        "lost",
        "Ты это не отправил, а место в документе исчезло или обсуждение закрыто",
    ),
    ("copy_typed", "Скопировать набранное"),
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
    ("agent_connecting", "The agent has not connected yet"),
    ("agent_listening", "The agent is watching the document"),
    (
        "agent_awaiting",
        "The agent is watching but has not picked it up yet. Waiting: {n}",
    ),
    ("agent_working", "The agent is working"),
    ("agent_rewriting", "The agent is rewriting: {what}"),
    ("agent_busy", "The agent is busy with something else. Waiting: {n}"),
    (
        "agent_silent",
        "The agent has not responded for over two minutes. Waiting: {n}",
    ),
    ("agent_stopped", "The agent is no longer watching the document"),
    ("copy_request", "Copy a request for the agent"),
    ("copied", "Copied"),
    (
        "agent_request",
        "Go on with the discussion of the document {file} in folio: check which of my questions and choices are still open, handle them, and keep watching the document until I press Done.",
    ),
    ("pick_waiting", "waiting for the agent"),
    ("pick_seen", "the agent has seen it"),
    ("pick_rewriting", "the agent is rewriting: {what}"),
    ("pick_complete", "the agent has dealt with it"),
    ("rewrite_waits", "waiting to be rewritten"),
    ("holds_rewrite_waits", "waiting to be rewritten: {what}"),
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
    ("kind_question", "Question"),
    ("kind_instruction", "Instruction"),
    ("kind_none", "No kind given"),
    ("kind_help", "Change the kind: a question or an instruction"),
    ("make_instruction", "Make it an instruction"),
    ("make_question", "Withdraw the instruction"),
    ("state_open", "open"),
    ("state_completed", "completed"),
    ("state_not_performed", "not performed"),
    ("state_withdrawn", "instruction withdrawn"),
    ("state_inherited", "left with no answer"),
    ("report_completed", "Completed"),
    ("report_not_performed", "Not performed"),
    ("earlier", "Earlier ({n}) · {what}"),
    ("folded_open", "open instructions: {n}"),
    ("instructions_left", "Open instructions: {n}"),
    ("inherited_left", "Older messages with no answer: {n}"),
    ("hide", "Hide"),
    ("drop_typed", "Discard what I typed"),
    ("kept_open", "Continue"),
    ("kept_ask", "Unsent question on «{quote}»"),
    ("kept_ask_block", "Unsent question on the whole block"),
    ("kept_reply", "Unsent reply"),
    ("kept_order", "Unsent instruction on «{quote}»"),
    ("kept_order_block", "Unsent instruction on the whole block"),
    ("kept_reply_order", "Unsent instruction"),
    ("kept_own", "Unsaved option of your own"),
    ("kept_edit", "Unsaved edit"),
    ("kept_empty", "(empty)"),
    ("kept_was", "What it said when you started to write:"),
    (
        "kept_error",
        "What you type is not being saved; it is only in this window: {what}",
    ),
    (
        "lost",
        "You did not send this, and its place left the document or its thread is closed",
    ),
    ("copy_typed", "Copy what I typed"),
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
    ("agent_connecting", "Агент ще не під’єднався"),
    ("agent_listening", "Агент стежить за документом"),
    (
        "agent_awaiting",
        "Агент стежить за документом, але ще не взявся. Чекають: {n}",
    ),
    ("agent_working", "Агент працює"),
    ("agent_rewriting", "Агент переписує: {what}"),
    ("agent_busy", "Агент зайнятий іншим. Чекають: {n}"),
    ("agent_silent", "Агент не відповідає понад дві хвилини. Чекають: {n}"),
    ("agent_stopped", "Агент більше не стежить за документом"),
    ("copy_request", "Скопіювати прохання агентові"),
    ("copied", "Скопійовано"),
    (
        "agent_request",
        "Продовж обговорення документа {file} у folio: перевір, які мої питання й рішення лишилися без відповіді, опрацюй їх і стеж за документом, доки я не натисну «Готово».",
    ),
    ("pick_waiting", "чекає на агента"),
    ("pick_seen", "агент побачив"),
    ("pick_rewriting", "агент переписує: {what}"),
    ("pick_complete", "агент усе врахував"),
    ("rewrite_waits", "чекає переписування"),
    ("holds_rewrite_waits", "чекає переписування: {what}"),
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
    ("kind_question", "Питання"),
    ("kind_instruction", "Інструкція"),
    ("kind_none", "Вид не вказано"),
    ("kind_help", "Змінити вид: питання чи інструкція"),
    ("make_instruction", "Зробити інструкцією"),
    ("make_question", "Відкликати інструкцію"),
    ("state_open", "відкрита"),
    ("state_completed", "виконана"),
    ("state_not_performed", "не виконана"),
    ("state_withdrawn", "інструкцію відкликано"),
    ("state_inherited", "лишилося без відповіді"),
    ("report_completed", "Виконано"),
    ("report_not_performed", "Не виконано"),
    ("earlier", "Раніше ({n}) · {what}"),
    ("folded_open", "відкритих інструкцій: {n}"),
    ("instructions_left", "Відкритих інструкцій: {n}"),
    ("inherited_left", "Старих повідомлень без відповіді: {n}"),
    ("hide", "Сховати"),
    ("drop_typed", "Видалити набране"),
    ("kept_open", "Продовжити"),
    ("kept_ask", "Ненадіслане питання до «{quote}»"),
    ("kept_ask_block", "Ненадіслане питання до всього блоку"),
    ("kept_reply", "Ненадіслана відповідь"),
    ("kept_order", "Ненадіслана інструкція до «{quote}»"),
    ("kept_order_block", "Ненадіслана інструкція до всього блоку"),
    ("kept_reply_order", "Ненадіслана інструкція"),
    ("kept_own", "Незбережений свій варіант"),
    ("kept_edit", "Незбережена правка"),
    ("kept_empty", "(порожньо)"),
    ("kept_was", "Що тут було, коли ти почав писати:"),
    (
        "kept_error",
        "Набране не зберігається, воно є лише в цьому вікні: {what}",
    ),
    (
        "lost",
        "Ти цього не надіслав, а місце в документі зникло або обговорення закрито",
    ),
    ("copy_typed", "Скопіювати набране"),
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
