//! The words about calling the agent back ([`crate::call`]): one table per language.

pub(super) const RU: &[(&str, &str)] = &[
    ("call_agent", "Позвать агента"),
    ("call_again", "Позвать ещё раз"),
    ("call_starting", "Позванный агент запускается"),
    ("call_working", "Позванный агент работает"),
    ("call_watching", "Агент всё разобрал и ждёт новых вопросов"),
    ("call_stopping", "Агент останавливается"),
    ("call_stop", "Остановить"),
    ("call_title", "Разрешить folio запустить агента?"),
    ("call_program", "Программа: {agent}, {what}"),
    ("call_folder", "Папка: {what}"),
    ("call_may", "Что ему можно:"),
    ("may_read_folder", "читать файлы в этой папке"),
    (
        "may_read_all",
        "читать любые файлы, которые доступны тебе, в том числе вне этой папки, с ключами и паролями",
    ),
    ("may_edit_folder", "менять файлы в этой папке"),
    (
        "may_commands",
        "выполнять команды folio для ответа и команды, которые только читают эту папку",
    ),
    (
        "may_sandbox",
        "выполнять любые команды в песочнице: запись только в эту папку, во временные и в файлы folio об этом документе, без сети",
    ),
    (
        "may_own_read",
        "только читать: за этим следит сама программа, folio проверить это не может",
    ),
    (
        "may_own_edit",
        "читать и менять файлы в этой папке: за этим следит сама программа, folio проверить это не может",
    ),
    ("may_never", "запрещено: {what}"),
    ("may_variables", "получить из окружения этого окна: {what}"),
    (
        "call_secrets",
        "Всё, что агент прочитает, уйдёт в сервис, с которым работает {agent}. Если в файлах, которые он может прочитать, есть секреты, они могут попасть туда же.",
    ),
    (
        "call_remember",
        "folio запомнит разрешение только для этого документа и спросит снова, если изменятся программа, папка или права.",
    ),
    ("call_allow", "Разрешить и позвать"),
    ("call_deny", "Не запускать"),
    ("call_new_title", "Прежний разговор недоступен. Начать новый?"),
    (
        "call_new_note",
        "Новый разговор начнётся с этого документа и того, что в нём ждёт ответа. Прежнего обсуждения агент не увидит.",
    ),
    ("call_new", "Начать новый разговор"),
    ("call_cannot", "folio не может позвать агента"),
    (
        "call_unknown",
        "folio не знает, какой агент открыл этот документ. Попроси агента один раз связать его с документом: folio agent bind {file}",
    ),
    (
        "unfit_folder",
        "Папки агента больше нет: {what}. Верни её или попроси агента связать документ заново.",
    ),
    (
        "unfit_limits",
        "Ограничения агента нельзя соблюсти, поэтому folio его не запускает: {what}",
    ),
    (
        "call_by_hand",
        "Можно вернуться к агенту самому: скопируй просьбу и отправь её в его разговор.",
    ),
    ("call_close", "Закрыть"),
    (
        "fail_program",
        "Программа агента не найдена: {what}. Установи её или попроси агента связать документ заново.",
    ),
    (
        "fail_login",
        "{agent} просит войти. Войди в терминале ({what}) и позови снова.",
    ),
    (
        "fail_quota",
        "У {agent} кончился лимит. Подожди, пока он обновится, и позови снова.",
    ),
    (
        "fail_conversation",
        "Прежний разговор агента недоступен. Позови ещё раз, чтобы начать новый.",
    ),
    (
        "fail_limits",
        "Агент не подтвердил ограничения, и folio его остановил. Обнови программу агента или вернись к нему сам.",
    ),
    (
        "fail_changed",
        "Программа, папка или права изменились. Позови ещё раз, чтобы посмотреть и разрешить.",
    ),
    (
        "fail_unanswered",
        "Агент закончил, но ответил не на всё. Можно позвать его ещё раз.",
    ),
    (
        "fail_lost",
        "Работа агента оборвалась. Вопросы и записанные ответы на месте, можно позвать ещё раз.",
    ),
    (
        "fail_code",
        "Агент не запустился или закончил с ошибкой (код {n}). Можно позвать ещё раз.",
    ),
    ("fail_other", "Не вышло: {what}"),
];

pub(super) const EN: &[(&str, &str)] = &[
    ("call_agent", "Call the agent"),
    ("call_again", "Call again"),
    ("call_starting", "The called agent is starting"),
    ("call_working", "The called agent is working"),
    (
        "call_watching",
        "The agent has handled everything and waits for new questions",
    ),
    ("call_stopping", "The agent is stopping"),
    ("call_stop", "Stop"),
    ("call_title", "Let folio start the agent?"),
    ("call_program", "Program: {agent}, {what}"),
    ("call_folder", "Folder: {what}"),
    ("call_may", "What it may do:"),
    ("may_read_folder", "read files in this folder"),
    (
        "may_read_all",
        "read any file you can read, also outside this folder, with keys and passwords in it",
    ),
    ("may_edit_folder", "change files in this folder"),
    (
        "may_commands",
        "run folio’s commands to answer, and commands that only read this folder",
    ),
    (
        "may_sandbox",
        "run any command in a sandbox: it writes only in this folder, temporary ones and folio's files of this document, with no network",
    ),
    (
        "may_own_read",
        "only read: the program sees to it itself, folio cannot check it",
    ),
    (
        "may_own_edit",
        "read and change files in this folder: the program sees to it itself, folio cannot check it",
    ),
    ("may_never", "denied: {what}"),
    ("may_variables", "get from the environment of this window: {what}"),
    (
        "call_secrets",
        "Everything the agent reads goes to the service {agent} works with. If files it may read hold secrets, they can go there too.",
    ),
    (
        "call_remember",
        "folio remembers this for this document only, and asks again when the program, the folder or the rights change.",
    ),
    ("call_allow", "Allow and call"),
    ("call_deny", "Do not start"),
    (
        "call_new_title",
        "The earlier conversation is not available. Start a new one?",
    ),
    (
        "call_new_note",
        "A new conversation starts from this document and what waits in it. The agent will not see the earlier discussion.",
    ),
    ("call_new", "Start a new conversation"),
    ("call_cannot", "folio cannot call the agent"),
    (
        "call_unknown",
        "folio does not know which agent opened this document. Ask the agent to bind it once: folio agent bind {file}",
    ),
    (
        "unfit_folder",
        "The agent’s folder is gone: {what}. Bring it back, or ask the agent to bind the document again.",
    ),
    (
        "unfit_limits",
        "folio does not start the agent, since its limits cannot be kept: {what}",
    ),
    (
        "call_by_hand",
        "You can go back to the agent yourself: copy the request and send it in its conversation.",
    ),
    ("call_close", "Close"),
    (
        "fail_program",
        "The agent’s program is not there: {what}. Install it, or ask the agent to bind the document again.",
    ),
    (
        "fail_login",
        "{agent} asks to sign in. Sign in in a terminal ({what}) and call again.",
    ),
    (
        "fail_quota",
        "The limit of {agent} is used up. Wait until it resets and call again.",
    ),
    (
        "fail_conversation",
        "The agent’s earlier conversation is not available. Call again to start a new one.",
    ),
    (
        "fail_limits",
        "The agent did not confirm its limits, and folio stopped it. Update the agent’s program, or go back to it yourself.",
    ),
    (
        "fail_changed",
        "The program, the folder or the rights have changed. Call again to look and allow.",
    ),
    (
        "fail_unanswered",
        "The agent ended and did not handle everything. You can call it again.",
    ),
    (
        "fail_lost",
        "The agent was cut off. The questions and the written answers are in place; you can call again.",
    ),
    (
        "fail_code",
        "The agent did not start or ended with an error (code {n}). You can call again.",
    ),
    ("fail_other", "It did not work: {what}"),
];

pub(super) const UK: &[(&str, &str)] = &[
    ("call_agent", "Покликати агента"),
    ("call_again", "Покликати ще раз"),
    ("call_starting", "Покликаний агент запускається"),
    ("call_working", "Покликаний агент працює"),
    ("call_watching", "Агент усе опрацював і чекає нових питань"),
    ("call_stopping", "Агент зупиняється"),
    ("call_stop", "Зупинити"),
    ("call_title", "Дозволити folio запустити агента?"),
    ("call_program", "Програма: {agent}, {what}"),
    ("call_folder", "Тека: {what}"),
    ("call_may", "Що йому можна:"),
    ("may_read_folder", "читати файли в цій теці"),
    (
        "may_read_all",
        "читати будь-які файли, доступні тобі, зокрема поза цією текою, з ключами й паролями",
    ),
    ("may_edit_folder", "змінювати файли в цій теці"),
    (
        "may_commands",
        "виконувати команди folio для відповіді й команди, які лише читають цю теку",
    ),
    (
        "may_sandbox",
        "виконувати будь-які команди в пісочниці: запис лише в цю теку, у тимчасові та у файли folio про цей документ, без мережі",
    ),
    (
        "may_own_read",
        "лише читати: за цим стежить сама програма, folio перевірити це не може",
    ),
    (
        "may_own_edit",
        "читати й змінювати файли в цій теці: за цим стежить сама програма, folio перевірити це не може",
    ),
    ("may_never", "заборонено: {what}"),
    ("may_variables", "отримати з оточення цього вікна: {what}"),
    (
        "call_secrets",
        "Усе, що агент прочитає, піде до сервісу, з яким працює {agent}. Якщо у файлах, які він може прочитати, є секрети, вони можуть потрапити туди ж.",
    ),
    (
        "call_remember",
        "folio запам’ятає дозвіл лише для цього документа й запитає знову, якщо зміняться програма, тека або права.",
    ),
    ("call_allow", "Дозволити й покликати"),
    ("call_deny", "Не запускати"),
    ("call_new_title", "Попередня розмова недоступна. Почати нову?"),
    (
        "call_new_note",
        "Нова розмова почнеться з цього документа й того, що в ньому чекає відповіді. Попереднього обговорення агент не побачить.",
    ),
    ("call_new", "Почати нову розмову"),
    ("call_cannot", "folio не може покликати агента"),
    (
        "call_unknown",
        "folio не знає, який агент відкрив цей документ. Попроси агента один раз зв’язати його з документом: folio agent bind {file}",
    ),
    (
        "unfit_folder",
        "Теки агента більше немає: {what}. Поверни її або попроси агента зв’язати документ заново.",
    ),
    (
        "unfit_limits",
        "Обмежень агента не можна дотримати, тому folio його не запускає: {what}",
    ),
    (
        "call_by_hand",
        "Можна повернутися до агента самому: скопіюй прохання й надішли його в розмову з ним.",
    ),
    ("call_close", "Закрити"),
    (
        "fail_program",
        "Програму агента не знайдено: {what}. Установи її або попроси агента зв’язати документ заново.",
    ),
    (
        "fail_login",
        "{agent} просить увійти. Увійди в терміналі ({what}) і поклич знову.",
    ),
    (
        "fail_quota",
        "У {agent} вичерпано ліміт. Почекай, доки він оновиться, і поклич знову.",
    ),
    (
        "fail_conversation",
        "Попередня розмова агента недоступна. Поклич ще раз, щоб почати нову.",
    ),
    (
        "fail_limits",
        "Агент не підтвердив обмежень, і folio його зупинив. Онови програму агента або повернися до нього сам.",
    ),
    (
        "fail_changed",
        "Програма, тека або права змінилися. Поклич ще раз, щоб переглянути й дозволити.",
    ),
    (
        "fail_unanswered",
        "Агент закінчив, але відповів не на все. Можна покликати його ще раз.",
    ),
    (
        "fail_lost",
        "Роботу агента перервано. Питання й записані відповіді на місці, можна покликати ще раз.",
    ),
    (
        "fail_code",
        "Агент не запустився або закінчив з помилкою (код {n}). Можна покликати ще раз.",
    ),
    ("fail_other", "Не вийшло: {what}"),
];
