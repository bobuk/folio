//! The words about ordinary Markdown ([`crate::ordinary`]) and clean copies
//! ([`crate::clean_copy`]): one table per language.

pub(super) const RU: &[(&str, &str)] = &[
    ("decide", "Сделать решением"),
    ("decide_one", "Сделать решением: {what}"),
    (
        "decide_help",
        "Список станет решением: у него будет один выбранный вариант, и агент его увидит",
    ),
    ("decide_title", "Сделать этот список решением?"),
    (
        "decide_none",
        "Ни один вариант не отмечен: решение будет ждать твоего выбора",
    ),
    ("decide_marked", "Отмеченный вариант станет твоим выбором"),
    ("decide_many", "Отмечено несколько вариантов. Выбери один"),
    ("decide_file", "Сам файл не изменится"),
    ("decide_failed", "Список остался текстом: {what}"),
    ("decide_changed", "Этот список изменился. Посмотри на него ещё раз"),
    ("lost_title", "Этого больше нет в тексте"),
    ("lost_choice", "Решение"),
    ("lost_missing", "списка этого решения больше нет в тексте"),
    (
        "lost_ambiguous",
        "в тексте несколько таких списков: неясно, который из них",
    ),
    ("copy_title", "Сохранить чистую копию"),
    (
        "copy_note",
        "Новый файл с текстом и принятыми решениями, без разметки folio",
    ),
    ("copy_options", "Добавить остальные варианты решений"),
    ("copy_discussion", "Добавить обсуждение"),
    ("copy_choose", "Выбрать файл…"),
    ("copy_save", "Сохранить"),
    ("copy_saved", "Копия сохранена: {what}"),
    ("copy_failed", "Копия не сохранена: {what}"),
];

pub(super) const EN: &[(&str, &str)] = &[
    ("decide", "Make it a decision"),
    ("decide_one", "Make it a decision: {what}"),
    (
        "decide_help",
        "The list becomes a decision: it has one chosen option, and the agent sees it",
    ),
    ("decide_title", "Make this list a decision?"),
    (
        "decide_none",
        "No option is marked: the decision will wait for your choice",
    ),
    ("decide_marked", "The marked option becomes your choice"),
    ("decide_many", "Several options are marked. Choose one"),
    ("decide_file", "The file itself does not change"),
    ("decide_failed", "The list stayed text: {what}"),
    ("decide_changed", "This list changed. Look at it again"),
    ("lost_title", "Not in the text any more"),
    ("lost_choice", "Decision"),
    ("lost_missing", "the list of this decision is not in the text any more"),
    (
        "lost_ambiguous",
        "the text has several such lists: it is not clear which one it is",
    ),
    ("copy_title", "Save a clean copy"),
    (
        "copy_note",
        "A new file with the text and the answers, with no folio markup",
    ),
    ("copy_options", "Add the other options of the decisions"),
    ("copy_discussion", "Add the discussion"),
    ("copy_choose", "Choose a file…"),
    ("copy_save", "Save"),
    ("copy_saved", "The copy is saved: {what}"),
    ("copy_failed", "The copy is not saved: {what}"),
];

pub(super) const UK: &[(&str, &str)] = &[
    ("decide", "Зробити рішенням"),
    ("decide_one", "Зробити рішенням: {what}"),
    (
        "decide_help",
        "Список стане рішенням: у нього буде один обраний варіант, і агент його побачить",
    ),
    ("decide_title", "Зробити цей список рішенням?"),
    (
        "decide_none",
        "Жоден варіант не позначено: рішення чекатиме на твій вибір",
    ),
    ("decide_marked", "Позначений варіант стане твоїм вибором"),
    ("decide_many", "Позначено кілька варіантів. Обери один"),
    ("decide_file", "Сам файл не зміниться"),
    ("decide_failed", "Список лишився текстом: {what}"),
    ("decide_changed", "Цей список змінився. Подивися на нього ще раз"),
    ("lost_title", "Цього більше немає в тексті"),
    ("lost_choice", "Рішення"),
    ("lost_missing", "списку цього рішення більше немає в тексті"),
    ("lost_ambiguous", "у тексті кілька таких списків: неясно, котрий із них"),
    ("copy_title", "Зберегти чисту копію"),
    (
        "copy_note",
        "Новий файл із текстом і ухваленими рішеннями, без розмітки folio",
    ),
    ("copy_options", "Додати решту варіантів рішень"),
    ("copy_discussion", "Додати обговорення"),
    ("copy_choose", "Вибрати файл…"),
    ("copy_save", "Зберегти"),
    ("copy_saved", "Копію збережено: {what}"),
    ("copy_failed", "Копію не збережено: {what}"),
];
