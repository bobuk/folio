//! The words about threads beside their quotes ([`crate::beside`], [`crate::reattach`]): one table
//! per language.

pub(super) const RU: &[(&str, &str)] = &[
    ("closed_threads", "Закрытые ветки: {n}"),
    ("closed_show", "Показать закрытые ветки этого блока"),
    ("closed_hide", "Скрыть закрытые ветки"),
    ("reattach", "Указать место"),
    ("reattach_help", "Выделить слова, к которым относится эта ветка"),
    (
        "reattach_select",
        "Выдели в тексте или в решении слова, к которым относится ветка",
    ),
    ("reattach_title", "Перенести ветку сюда?"),
    ("reattach_confirm", "Перенести"),
    ("reattach_one", "Выдели слова одного блока"),
    (
        "reattach_unclear",
        "Не понять, какие это слова в тексте. Выдели чуть больше",
    ),
    (
        "reattach_twice",
        "Такие же слова с тем же текстом вокруг есть ещё в одном месте. Выдели побольше",
    ),
    (
        "reattach_changed",
        "Этот текст изменился после выделения. Выдели слова ещё раз",
    ),
    ("reattach_failed", "Ветка осталась на прежнем месте"),
    ("reattach_no_block", "блока с этими словами больше нет"),
];

pub(super) const EN: &[(&str, &str)] = &[
    ("closed_threads", "Closed threads: {n}"),
    ("closed_show", "Show the closed threads of this block"),
    ("closed_hide", "Hide the closed threads"),
    ("reattach", "Choose its place"),
    ("reattach_help", "Select the words this thread is about"),
    (
        "reattach_select",
        "Select the words this thread is about, in the text or in a decision",
    ),
    ("reattach_title", "Move the thread here?"),
    ("reattach_confirm", "Move"),
    ("reattach_one", "Select words of one block"),
    (
        "reattach_unclear",
        "It is not clear which words of the text these are. Select a little more",
    ),
    (
        "reattach_twice",
        "The same words with the same text around them stand in another place too. Select more",
    ),
    (
        "reattach_changed",
        "This text changed after you selected it. Select the words again",
    ),
    ("reattach_failed", "The thread stayed where it was"),
    ("reattach_no_block", "the block with these words is gone"),
];

pub(super) const UK: &[(&str, &str)] = &[
    ("closed_threads", "Закриті гілки: {n}"),
    ("closed_show", "Показати закриті гілки цього блоку"),
    ("closed_hide", "Сховати закриті гілки"),
    ("reattach", "Вказати місце"),
    ("reattach_help", "Виділити слова, яких стосується ця гілка"),
    (
        "reattach_select",
        "Виділи в тексті або в рішенні слова, яких стосується гілка",
    ),
    ("reattach_title", "Перенести гілку сюди?"),
    ("reattach_confirm", "Перенести"),
    ("reattach_one", "Виділи слова одного блоку"),
    (
        "reattach_unclear",
        "Незрозуміло, які це слова в тексті. Виділи трохи більше",
    ),
    (
        "reattach_twice",
        "Такі самі слова з тим самим текстом навколо є ще в одному місці. Виділи більше",
    ),
    (
        "reattach_changed",
        "Цей текст змінився після виділення. Виділи слова ще раз",
    ),
    ("reattach_failed", "Гілка залишилася на попередньому місці"),
    ("reattach_no_block", "блоку з цими словами більше немає"),
];
