//! The words of the notifications and of their modes ([`crate::notifications`]). What goes to the
//! system says how many, never what.

use super::Table;

pub(super) const RU: Table = &[
    ("notify", "Уведомления"),
    ("notify_all", "Все"),
    ("notify_all_note", "Решения, ответы на твои вопросы и готовые правки"),
    ("notify_needed", "Только когда нужен ответ"),
    (
        "notify_needed_note",
        "Решения, которые ждут тебя, и ответы на твои вопросы",
    ),
    ("notify_nothing", "Ничего"),
    ("notify_nothing_note", "Ни уведомлений, ни числа на значке"),
    ("notify_waiting", "Ждут решения: {n}"),
    ("notify_replies", "Новые ответы: {n}"),
    ("notify_edits", "Готовые правки: {n}"),
    (
        "notify_denied",
        "Система не разрешает folio показывать уведомления. Разреши их в настройках системы.",
    ),
    ("notify_unavailable", "Здесь folio не может показать уведомление."),
    ("notify_settings", "Открыть настройки"),
    ("notify_not_kept", "Выбор не сохранён: {what}"),
];

pub(super) const EN: Table = &[
    ("notify", "Notifications"),
    ("notify_all", "All"),
    (
        "notify_all_note",
        "Decisions, answers to your questions and finished edits",
    ),
    ("notify_needed", "Only when needed"),
    (
        "notify_needed_note",
        "Decisions that wait for you and answers to your questions",
    ),
    ("notify_nothing", "Nothing"),
    ("notify_nothing_note", "No notifications and no number on the icon"),
    ("notify_waiting", "Waiting decisions: {n}"),
    ("notify_replies", "New answers: {n}"),
    ("notify_edits", "Finished edits: {n}"),
    (
        "notify_denied",
        "The system does not let folio show notifications. Allow them in the system settings.",
    ),
    ("notify_unavailable", "folio cannot show a notification here."),
    ("notify_settings", "Open the settings"),
    ("notify_not_kept", "The choice is not saved: {what}"),
];

pub(super) const UK: Table = &[
    ("notify", "Сповіщення"),
    ("notify_all", "Усі"),
    (
        "notify_all_note",
        "Рішення, відповіді на твої запитання й готові правки",
    ),
    ("notify_needed", "Лише коли потрібна відповідь"),
    (
        "notify_needed_note",
        "Рішення, які чекають на тебе, і відповіді на твої запитання",
    ),
    ("notify_nothing", "Нічого"),
    ("notify_nothing_note", "Ні сповіщень, ні числа на значку"),
    ("notify_waiting", "Чекають рішення: {n}"),
    ("notify_replies", "Нові відповіді: {n}"),
    ("notify_edits", "Готові правки: {n}"),
    (
        "notify_denied",
        "Система не дозволяє folio показувати сповіщення. Дозволь їх у налаштуваннях системи.",
    ),
    ("notify_unavailable", "Тут folio не може показати сповіщення."),
    ("notify_settings", "Відкрити налаштування"),
    ("notify_not_kept", "Вибір не збережено: {what}"),
];
