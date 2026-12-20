//! Small runtime localization for the egui interface.
//!
//! Keys are the original English UI strings. Unknown strings (file paths,
//! addon names, backend errors, release notes, ...) are passed through unchanged.

use std::sync::atomic::{AtomicBool, Ordering};

static RUSSIAN: AtomicBool = AtomicBool::new(true);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Russian,
    English,
}

impl Language {
    pub fn from_code(code: &str) -> Language {
        match code.trim().to_lowercase().as_str() {
            "en" | "english" => Language::English,
            "ru" | "russian" | "русский" => Language::Russian,
            _ => Language::Russian,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::Russian => "ru",
            Language::English => "en",
        }
    }

    pub fn set(self) {
        RUSSIAN.store(self == Language::Russian, Ordering::Relaxed);
    }

    pub fn current() -> Language {
        if RUSSIAN.load(Ordering::Relaxed) {
            Language::Russian
        } else {
            Language::English
        }
    }
}

pub fn tr(key: &str) -> String {
    if Language::current() == Language::English {
        // Most callers pass English keys. Also accept already-localized static
        // strings so a live language switch can restore their English source.
        return RU
            .iter()
            .find(|(_, russian)| *russian == key)
            .map(|(english, _)| (*english).to_string())
            .unwrap_or_else(|| key.to_string());
    }
    let translated = RU
        .iter()
        .find(|(english, _)| *english == key)
        .map(|(_, russian)| *russian)
        .unwrap_or(key);
    translated.to_string()
}

/// Format a translated template. Supports `{name}` placeholders and
/// optional `.N` / `.0` / `.1` / `.2` / `.3` numeric precision. This keeps
/// wording localized while preserving values and units.
pub fn trf(key: &str, args: &[(&str, String)]) -> String {
    let template = tr(key);
    format_template(&template, args)
}


fn format_template(template: &str, args: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        if rest[start..].starts_with("{{") {
            out.push('{');
            rest = &rest[start + 2..];
            continue;
        }
        let Some(relative_end) = rest[start + 1..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let end = start + 1 + relative_end;
        let inside = &rest[start + 1..end];
        let (name, spec) = match inside.find(':') {
            Some(i) => (&inside[..i], &inside[i + 1..]),
            None => (inside, ""),
        };
        if name.is_empty() {
            // Keep unknown placeholders intact instead of dropping user data.
            out.push_str(&rest[start..=end]);
        } else if let Some((_, value)) = args.iter().find(|(key, _)| *key == name) {
            out.push_str(&render_value(value, spec));
        } else {
            out.push_str(&rest[start..=end]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    replace_escaped_braces(out)
}


fn render_value(value: &str, spec: &str) -> String {
    if let Some(precision) = spec
        .strip_prefix('.')
        .and_then(|p| p.parse::<usize>().ok())
    {
        if let Ok(number) = value.parse::<f64>() {
            return match precision {
                0 => format!("{number:.0}"),
                1 => format!("{number:.1}"),
                2 => format!("{number:.2}"),
                3 => format!("{number:.3}"),
                _ => {
                    let mut rendered = format!("{number:.precision$}");
                    rendered.shrink_to_fit();
                    rendered
                }
            };
        }
    }
    value.to_string()
}

fn replace_escaped_braces(text: String) -> String {
    text.replace("}}", "}").replace("{{", "{")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_and_english_switching_and_formatting() {
        Language::Russian.set();
        assert_eq!(tr("Particles"), "Частицы");
        assert_eq!(tr("Addons"), "Аддоны");
        assert_eq!(tr("Install"), "Установить");
        assert_eq!(
            trf("Applied to {layers} laser layers.", &[("layers", "5".to_string())]),
            "Применено к 5 лазерным слоям."
        );
        let numeric = trf(
            "core {core:.3}; widest halo {widest:.3}",
            &[("core", "0.216".to_string()), ("widest", "1.152".to_string())],
        );
        assert!(numeric.contains("0.216"), "{numeric}");
        assert!(numeric.contains("1.152"), "{numeric}");

        let russian_particles = tr("Particles");
        Language::English.set();
        assert_eq!(tr("Particles"), "Particles");
        assert_eq!(tr(&russian_particles), "Particles");
        assert_eq!(
            trf("Applied to {layers} laser layers.", &[("layers", "5".to_string())]),
            "Applied to 5 laser layers."
        );
        Language::Russian.set();
    }
}

pub const RU: &[(&str, &str)] = &[
    (" s", " с"),
    ("Addon Details", "Подробности аддона"),
    ("Addon Management", "Управление аддонами"),
    ("Addon Name:", "Название аддона:"),
    ("Addon folder: {path}", "Папка аддона: {path}"),
    ("Addons", "Аддоны"),
    ("Advanced", "Дополнительно"),
    ("All controls show currently applied values read back from PCF. Change a value and press Apply; the PCFs are read back again so the sliders match what was saved.", "Все ползунки показывают применённые значения, перечитанные из PCF. Измените значение и нажмите «Применить»; PCF-файлы будут перечитаны, чтобы ползунки соответствовали сохранённому."),
    ("Alpha", "Прозрачность"),
    ("An error occurred while uninstalling: {e}", "Ошибка при удалении: {e}"),
    ("Animation", "Анимация"),
    ("Applied to {layers} laser layers.", "Применено к {layers} лазерным слоям."),
    ("Apply", "Применить"),
    ("Applying laser trail...", "Применение лазерного трейла..."),
    ("Attempt to automatically fix broken models. Try disabling this first if something is broken!", "Пытаться автоматически исправлять сломанные модели. Если что-то не работает, сначала попробуйте отключить это!"),
    ("Auto-Detect", "Автоопределение"),
    ("Auto-Detect TF2 Installation", "Автоматически найти TF2"),
    ("Automatically pack and install the generated addon with the preloader.", "Автоматически упаковать и установить созданный аддон через прелоудер."),
    ("Automatically pack the Laser Trail addon into the preloader VPK and add it to the top of the load order.", "Автоматически упаковать аддон Laser Trail в VPK прелоудера и поставить его на верхнее место порядка загрузки."),
    ("Available Addons", "Доступные аддоны"),
    ("Beam thickness (widest halo)", "Толщина луча (самый широкий ореол)"),
    ("Becomes", "Станет"),
    ("Blue", "Синий"),
    ("Brightness", "Яркость"),
    ("Brightness / glow (core)", "Яркость / свечение (core)"),
    ("Browse", "Обзор"),
    ("Browse...", "Обзор..."),
    ("Bundled laser trail loaded. Move a slider, then Apply.", "Встроенный лазерный трейл загружен. Измените ползунок и нажмите «Применить»."),
    ("Cancel", "Отмена"),
    ("Cannot Delete", "Нельзя удалить"),
    ("Choose interface language", "Выберите язык интерфейса"),
    ("Color (optional):", "Цвет (необязательно):"),
    ("Colour", "Цвет"),
    ("CompVM", "CompVM"),
    ("CompVM install failed", "Не удалось сгенерировать CompVM"),
    ("Competitive Viewmodels", "Competitive Viewmodels (модели обзора)"),
    ("Confirm Restore", "Подтвердить восстановление"),
    ("Conflicts detected, hover over ⚠ for details", "Обнаружены конфликты; наведите на ⚠ для подробностей"),
    ("Contains:", "Содержит:"),
    ("Copies preload_room.bsp into tf/maps and adds\n`map_background preload_room; wait 10; disconnect`\nto autoexec.cfg so viewmodels preload with the game.", "Копирует preload_room.bsp в tf/maps и добавляет\n`map_background preload_room; wait 10; disconnect`\nв autoexec.cfg, чтобы модели обзора загружались вместе с игрой."),
    ("Could not automatically detect TF2 installation.", "Не удалось автоматически найти установку TF2."),
    ("Could not locate the game directory: {reason}", "Не удалось найти каталог игры: {reason}"),
    ("Current profile: {active_name}", "Текущий профиль: {active_name}"),
    ("Currently applied in PCF", "Сейчас применено в PCF"),
    ("Cyan", "Циан"),
    ("Delete", "Удалить"),
    ("Delete Addon", "Удалить аддон"),
    ("Delete Particle Mod", "Удалить particle-мод"),
    ("Delete Profile", "Удалить профиль"),
    ("Delete profile '{active_name}'? This cannot be undone.", "Удалить профиль «{active_name}»? Это действие нельзя отменить."),
    ("Demoman", "Подрывник"),
    ("Density", "Плотность"),
    ("Density (jitter)", "Плотность (разброс)"),
    ("Description:", "Описание:"),
    ("Deselect All", "Снять выделение"),
    ("Deselect all particle effects for every mod?", "Снять выделение со всех эффектов частиц для каждого мода?"),
    ("Directory does not exist!", "Каталог не существует!"),
    ("Disable", "Отключить"),
    ("Disable paint colors on cosmetics", "Отключить цвета раскрасок на косметике"),
    ("Download cueki's Mods", "Скачать моды cueki"),
    ("Downloading Mods", "Загрузка модов"),
    ("Downloading cueki's mods (~77 MB)...", "Загрузка модов cueki (~77 МБ)..."),
    ("Edit Profile", "Изменить профиль"),
    ("Edit Profile...", "Изменить профиль..."),
    ("Edit mod.json", "Редактировать mod.json"),
    ("Edit {name}", "Редактировать {name}"),
    ("Enable", "Включить"),
    ("Enable TF2 console on startup", "Открывать консоль TF2 при запуске"),
    ("Engineer", "Инженер"),
    ("English", "English"),
    ("Error", "Ошибка"),
    ("Experimental", "Экспериментальный"),
    ("Export", "Экспортировать"),
    ("Export Failed", "Экспорт не удался"),
    ("Export as VPK", "Экспортировать как VPK"),
    ("Export {name}", "Экспорт {name}"),
    ("Failed to create VPK file.", "Не удалось создать VPK-файл."),
    ("Failed to download mods: {e}", "Не удалось скачать моды: {e}"),
    ("Finish Setup", "Завершить настройку"),
    ("First Time Setup", "Первоначальная настройка"),
    ("Game Directory:", "Каталог игры:"),
    ("GameBanana Link:", "Ссылка GameBanana:"),
    ("Generating competitive viewmodels...", "Генерация моделей обзора Competitive..."),
    ("Green", "Зелёный"),
    ("Guide", "Гид"),
    ("HUD", "HUD"),
    ("Heavy", "Пулемётчик"),
    ("Hide Banners", "Скрыть знамёна"),
    ("Hide Bison", "Скрыть Bison"),
    ("Hide Consumables", "Скрыть расходники"),
    ("Hide Cow Mangler", "Скрыть Cow Mangler"),
    ("Hide Dead Ringer", "Скрыть Dead Ringer"),
    ("Hide Disguise Kit", "Скрыть набор маскировки"),
    ("Hide Double Barrels", "Скрыть двуствольные ружья"),
    ("Hide Flamethrowers", "Скрыть огнемёты"),
    ("Hide Flare Guns", "Скрыть сигнальные пистолеты"),
    ("Hide Gas Passer", "Скрыть Gas Passer"),
    ("Hide Grenade Launchers", "Скрыть гранатомёты"),
    ("Hide Gunslinger", "Скрыть Gunslinger"),
    ("Hide Huntsman", "Скрыть Лучник"),
    ("Hide Invis Watches", "Скрыть часы невидимости"),
    ("Hide Mediguns", "Скрыть медипушки"),
    ("Hide Melee", "Скрыть ближний бой"),
    ("Hide Melee Inspects", "Скрыть осмотр ближнего боя"),
    ("Hide Miniguns", "Скрыть пулемёты"),
    ("Hide Original", "Скрыть Original"),
    ("Hide PDA", "Скрыть PDA"),
    ("Hide Pistols", "Скрыть пистолеты"),
    ("Hide Pomson", "Скрыть Pomson"),
    ("Hide Primaries", "Скрыть основное оружие"),
    ("Hide Primary Inspects", "Скрыть осмотр основного оружия"),
    ("Hide Revolvers", "Скрыть револьверы"),
    ("Hide Rocket Launchers", "Скрыть ракетомёты"),
    ("Hide SMGs", "Скрыть пистолеты-пулемёты"),
    ("Hide Sappers", "Скрыть sappers"),
    ("Hide Scatterguns", "Скрыть одноствольные ружья"),
    ("Hide Secondary Inspects", "Скрыть осмотр дополнительного оружия"),
    ("Hide Short Circuit", "Скрыть Short Circuit"),
    ("Hide Shortstop", "Скрыть Shortstop"),
    ("Hide Shortstop Push Anim", "Скрыть анимацию толчка Shortstop"),
    ("Hide Shotguns", "Скрыть ружья"),
    ("Hide Sniper Rifles", "Скрыть снайперские винтовки"),
    ("Hide Stickybomb Launchers", "Скрыть липучкомёты"),
    ("Hide Thermal Thruster", "Скрыть Thermal Thruster"),
    ("Hide Throwables", "Скрыть метательное"),
    ("Hide Toolbox Carry Anim", "Скрыть анимацию переноски инструментов"),
    ("Hide Wrangler", "Скрыть Wrangler"),
    ("Hide Wrenches", "Скрыть гаечные ключи"),
    ("Hide selected viewmodels and their animations, then install them as a normal preloader addon. Hover an option to preview it.", "Скрыть выбранные модели обзора и их анимации, затем установить результат как обычный addon прелоудера. Наведите на параметр для предпросмотра."),
    ("Hover an option to see its guide image.", "Наведите на параметр, чтобы увидеть изображение гида."),
    ("Import Previous Settings", "Импортировать прежние настройки"),
    ("Install", "Установить"),
    ("Install Viewmodels", "Установить модели обзора"),
    ("Install after applying", "Установить после применения"),
    ("Install after generating", "Установить после генерации"),
    ("Install preload map", "Установить preload-карту"),
    ("Installation Complete - Launch Options Required", "Установка завершена — требуются параметры запуска"),
    ("Installation completed successfully!\n\nIMPORTANT: You must add the following to your game's launch options:\n\n+exec w/config.cfg\n\nThis ensures the preloader works correctly with your game.", "Установка успешно завершена!\n\nВАЖНО: добавьте следующее в параметры запуска игры:\n\n+exec w/config.cfg\n\nЭто нужно для корректной работы прелоудера."),
    ("Installation failed and cleanup also failed.\n\nOriginal error: {e}\nCleanup error: {ce}\n\nPlease verify your game files through Steam:\nLibrary > Right-click Team Fortress 2 > Properties > Installed Files > Verify integrity of game files", "Установка не удалась, и откат тоже не удался.\n\nИсходная ошибка: {e}\nОшибка очистки: {ce}\n\nПроверьте файлы игры через Steam:\nБиблиотека > ПКМ по Team Fortress 2 > Свойства > Установленные файлы > Проверить целостность файлов игры"),
    ("Installation failed: {e}\n\nFiles have been restored to default state.", "Установка не удалась: {e}\n\nФайлы восстановлены до исходного состояния."),
    ("Installing to {name}...", "Установка в {name}..."),
    ("Invalid Directory", "Недопустимый каталог"),
    ("Invalid target directory!", "Недопустимый целевой каталог!"),
    ("Language", "Язык"),
    ("Laser Trail", "Лазерный трейл"),
    ("Open Laser Trail", "Открыть Laser Trail"),
    ("Generated addon patches rockettrail.pcf, rockettrail_dx80.pcf and halloween.pcf.", "Созданный addon изменяет rockettrail.pcf, rockettrail_dx80.pcf и halloween.pcf."),
    ("{layers} laser_* layers; halo + core trail effects.", "Слои laser_*: {layers}; halo + core эффекты трейла."),
    ("Laser Trail failed", "Ошибка лазерного трейла"),
    ("Laser Trail ready", "Лазерный трейл готов"),
    ("Laser Trail removed", "Лазерный трейл удалён"),
    ("Laser projectile trails (laser-trail_tf2) tuned in the Laser Trail tab.", "Лазерные трейлы снарядов (laser-trail_tf2), настроенные на вкладке Laser Trail."),
    ("Laser trail files are not loaded.", "Файлы лазерного трейла не загружены."),
    ("Layer", "Слой"),
    ("Layers", "Слои"),
    ("Load Order (Drag to Reorder)", "Порядок загрузки (перетаскивание)"),
    ("Materials", "Материалы"),
    ("Max", "Макс."),
    ("Medic", "Медик"),
    ("Melee", "Ближний бой"),
    ("Misc", "Разное"),
    ("Model", "Модель"),
    ("Mods installed successfully!", "Моды успешно установлены!"),
    ("Mods uninstalled successfully!", "Моды успешно удалены!"),
    ("New Profile", "Новый профиль"),
    ("No", "Нет"),
    ("No Addons Selected", "Аддоны не выбраны"),
    ("No Viewmodels Selected", "Модели обзора не выбраны"),
    ("No addons selected. Continue?", "Аддоны не выбраны. Продолжить?"),
    ("No changes — move a slider first.", "Нет изменений — сначала измените ползунок."),
    ("No game directory configured!", "Каталог игры не настроен!"),
    ("No game directory configured! Set it in Settings.\n\n{reason}\n\nChecked path: {checked_path}", "Каталог игры не настроен. Укажите его в настройках.\n\n{reason}\n\nПроверен путь: {checked_path}"),
    ("No laser_* particle systems were found in rockettrail.pcf.", "В rockettrail.pcf не найдены системы частиц laser_*."),
    ("No particle mods. Drop a VPK, ZIP, or folder here!", "Нет particle-модов. Перетащите сюда VPK, ZIP или папку!"),
    ("No release notes available", "Описание выпуска недоступно"),
    ("OK", "OK"),
    ("Open Folder", "Открыть папку"),
    ("Open mod page", "Открыть страницу мода"),
    ("Orange", "Оранжевый"),
    ("PDA", "PDA"),
    ("Particle Selection", "Выбор частиц"),
    ("Particles", "Частицы"),
    ("Permanently delete addon '{name}'? This cannot be undone.", "Окончательно удалить аддон «{name}»? Это действие нельзя отменить."),
    ("Permanently delete particle mod '{mod_name}'? This cannot be undone.", "Окончательно удалить particle-мод «{mod_name}»? Это действие нельзя отменить."),
    ("Please enter a profile name.", "Введите имя профиля."),
    ("Please select your Team Fortress 2 'tf' directory.\nThis is usually located in:\n• Steam/steamapps/common/Team Fortress 2/tf/", "Выберите каталог Team Fortress 2 'tf'.\nОбычно он находится здесь:\n• Steam/steamapps/common/Team Fortress 2/tf/"),
    ("Please wait for the current operation to complete.", "Дождитесь завершения текущей операции."),
    ("Preloader Settings", "Настройки прелоудера"),
    ("Preparing animations...", "Подготовка анимаций..."),
    ("Rewriting viewmodel skeletons...", "Переписывание скелетов моделей обзора..."),
    ("Writing preloader addon...", "Запись addon прелоудера..."),
    ("Installing preload map...", "Установка preload-карты..."),
    ("Viewmodel addon generated.", "Addon моделей обзора создан."),
    ("Installing addons...", "Установка аддонов..."),
    ("Installing addons... ({done}/{total} files)", "Установка аддонов... ({done}/{total} файлов)"),
    ("Compiling {class} viewmodel animations...", "Компиляция анимаций моделей обзора {class}..."),
    ("Processing sound mods...", "Обработка sound-модов..."),
    ("Processing particle files... ({done}/{total})", "Обработка файлов частиц... ({done}/{total})"),
    ("Copying particle files... ({done}/{total})", "Копирование файлов частиц... ({done}/{total})"),
    ("Disabling paint colors...", "Отключение цветов раскрасок..."),
    ("Making custom VPK", "Создание custom VPK"),
    ("Relocating model material paths...", "Перенос путей материалов моделей..."),
    ("Scanning for models to precache...", "Поиск моделей для precache..."),
    ("Configuring...", "Настройка..."),
    ("Finalizing...", "Завершение..."),
    ("Installation complete", "Установка завершена"),
    ("Preview", "Предпросмотр"),
    ("Preview unavailable", "Предпросмотр недоступен"),
    ("Previous userdata folder:", "Папка прежних пользовательских данных:"),
    ("Primary", "Основное"),
    ("Processing in Progress", "Обработка выполняется"),
    ("Processing...", "Обработка..."),
    ("Profile", "Профиль"),
    ("Profile Name:", "Имя профиля:"),
    ("Profile Settings", "Настройки профиля"),
    ("Purple", "Фиолетовый"),
    ("Pyro", "Поджигатель"),
    ("Radius", "Радиус"),
    ("Recommended Mods", "Рекомендуемые моды"),
    ("Red", "Красный"),
    ("Release Notes:", "Описание выпуска:"),
    ("Reload", "Перезагрузить"),
    ("Reloaded from the addon.", "Перечитано из аддона."),
    ("Remind Me Later", "Напомнить позже"),
    ("Remove all installed mods and restore the game to its original state.", "Удалить все установленные моды и восстановить исходное состояние игры."),
    ("Remove all mods from the load order?", "Убрать все моды из порядка загрузки?"),
    ("Remove the competitive viewmodels addon and the preload map from the game?", "Удалить addon Competitive Viewmodels и preload-карту из игры?"),
    ("Remove the generated laser trail addon and rebuild the preloader without it?", "Удалить созданный addon лазерного трейла и пересобрать прелоудер без него?"),
    ("Removed the generated laser trail addon.", "Созданный addon лазерного трейла удалён."),
    ("Removing addon...", "Удаление аддона..."),
    ("Removing competitive viewmodels...", "Удаление моделей обзора Competitive..."),
    ("Removing laser trail...", "Удаление лазерного трейла..."),
    ("Removing preload map...", "Удаление preload-карты..."),
    ("Removing the generated addon...", "Удаление созданного аддона..."),
    ("Reset sliders", "Сбросить ползунки"),
    ("Restore", "Восстановить"),
    ("Restore Game Files", "Восстановить файлы игры"),
    ("Restore Original", "Восстановить исходное"),
    ("Restore Original Laser Trail", "Восстановить исходный лазерный трейл"),
    ("Restore the bundled rockettrail.pcf files and discard every thickness/length/brightness/colour change?", "Восстановить встроенные rockettrail.pcf и отменить все изменения толщины, длины, яркости и цвета?"),
    ("Restored the original laser trail values.", "Исходные значения лазерного трейла восстановлены."),
    ("Restoring laser trail...", "Восстановление лазерного трейла..."),
    ("Restoring the original particle files...", "Восстановление исходных файлов частиц..."),
    ("Restoring {name}...", "Восстановление {name}..."),
    ("Russian", "Русский"),
    ("Save", "Сохранить"),
    ("Scout", "Скаут"),
    ("Search...", "Поиск..."),
    ("Secondary", "Дополнительное"),
    ("Select All", "Выбрать всё"),
    ("Select an addon to view details", "Выберите аддон, чтобы увидеть подробности"),
    ("Select at least one option on the CompVM tab before installing.", "Выберите хотя бы один параметр на вкладке CompVM перед установкой."),
    ("Select game directory containing gameinfo.txt...", "Выберите каталог игры с gameinfo.txt..."),
    ("Select your tf/ directory...", "Выберите каталог tf/..."),
    ("Settings", "Настройки"),
    ("Simple Mode: OFF", "Простой режим: ВЫКЛ"),
    ("Simple Mode: ON", "Простой режим: ВКЛ"),
    ("Skin", "Скин"),
    ("Skip QuickPrecache (advanced users only! May cause model unloading for map props!)", "Пропустить QuickPrecache (только для опытных! Может вызвать выгрузку моделей объектов карты!)"),
    ("Skip This Version", "Пропустить эту версию"),
    ("Sliders reset to the current file values.", "Ползунки сброшены к значениям текущего файла."),
    ("Sniper", "Снайпер"),
    ("Soldier", "Солдат"),
    ("Sound", "Звук"),
    ("Sourcemod (For auto detection, optional):", "Sourcemod (для автоопределения, необязательно):"),
    ("Spy", "Шпион"),
    ("Success", "Готово"),
    ("Successfully processed {count} items", "Обработано элементов: {count}"),
    ("Successfully processed {name}", "Обработано: {name}"),
    ("Suppress launch options cleanup reminder", "Не показывать напоминание об очистке параметров запуска"),
    ("Suppress launch options reminder", "Не показывать напоминание о параметрах запуска"),
    ("Suppress update notifications", "Отключить уведомления об обновлениях"),
    ("TF2 particles + addons personally fixed to work with this preloader (~77 MB)", "Частицы и аддоны TF2, исправленные для работы с этим прелоудером (~77 МБ)"),
    ("Team Fortress 2", "Team Fortress 2"),
    ("Texture", "Текстура"),
    ("The '{display}' addon is now at the top of the preloader load order.\n\nClick Install to pack and install it.", "Аддон «{display}» теперь на верхнем месте порядка загрузки прелоудера.\n\nНажмите «Установить», чтобы упаковать и установить его."),
    ("The '{name}' addon is now at the top of the preloader load order.\n\nClick Install to pack and install it.", "Аддон «{name}» теперь на верхнем месте порядка загрузки прелоудера.\n\nНажмите «Установить», чтобы упаковать и установить его."),
    ("The selected TF2 directory is not valid.\n\n{reason}", "Выбранный каталог TF2 недопустим.\n\n{reason}"),
    ("Thickness", "Толщина"),
    ("This will revert all changes made to {name} by this app.\nAre you sure?", "Будут отменены все изменения, внесённые этим приложением в {name}.\nПродолжить?"),
    ("Trail length", "Длина трейла"),
    ("Tune the laser projectile trails from laser-trail_tf2. The result is written to a normal preloader addon and installed at the top of the load order.", "Настройте лазерные трейлы снарядов из laser-trail_tf2. Результат записывается в обычный addon прелоудера и ставится на верхнее место порядка загрузки."),
    ("Type:", "Тип:"),
    ("Uninstall", "Удалить"),
    ("Uninstall Laser Trail", "Удалить лазерный трейл"),
    ("Uninstall Viewmodels", "Удалить модели обзора"),
    ("Unknown Addons", "Неизвестные аддоны"),
    ("Update", "Обновление"),
    ("Update Available: {name}", "Доступно обновление: {name}"),
    ("Update Now", "Обновить сейчас"),
    ("Update started; please restart the application.", "Обновление запущено; перезапустите приложение."),
    ("VPK filename:", "Имя VPK-файла:"),
    ("Valid Source mod directory detected!", "Найден допустимый каталог Source-мода!"),
    ("Validation Error", "Ошибка проверки"),
    ("Version:", "Версия:"),
    ("Version: {VERSION}", "Версия: {VERSION}"),
    ("Version: {v}", "Версия: {v}"),
    ("View on GameBanana", "Открыть на GameBanana"),
    ("Viewmodels generated", "Модели обзора созданы"),
    ("Viewmodels removed", "Модели обзора удалены"),
    ("Welcome to the casual pre-loader!", "Добро пожаловать в casual pre-loader!"),
    ("White", "Белый"),
    ("Writing particle files...", "Запись файлов частиц..."),
    ("Yes", "Да"),
    ("You must have at least one profile.", "Должен остаться хотя бы один профиль."),
    ("as in file", "как в файле"),
    ("core {core:.3} → {core_target:.3}     halo {halo:.3} → {halo_target:.3}; pending scale {alpha_scale:.3}×", "core {core:.3} → {core_target:.3}     ореол {halo:.3} → {halo_target:.3}; множитель {alpha_scale:.3}×"),
    ("core {core:.3} → {core_target:.3}     halo {halo:.3} → {halo_target:.3}; pending scale {pending_scale:.3}×", "core {core:.3} → {core_target:.3}     ореол {halo:.3} → {halo_target:.3}; множитель {pending_scale:.3}×"),
    ("core {core:.3}; halo {halo:.3}", "core {core:.3}; ореол {halo:.3}"),
    ("core {core:.3}; widest halo {widest:.3}", "core {core:.3}; самый широкий ореол {widest:.3}"),
    ("cueki's mods are already installed and up to date!", "Моды cueki уже установлены и обновлены!"),
    ("cueki's mods have been successfully downloaded and installed!", "Моды cueki успешно скачаны и установлены!"),
    ("cukei's casual pre-loader :)", "cukei's casual pre-loader :)"),
    ("currently {rate:.0}; lower is smoother, higher follows the path more closely (default 32)", "сейчас {rate:.0}; меньше — глаже, больше — точнее следовать траектории (по умолчанию 32)"),
    ("e.g. Main, Testing, Competitive...", "например Main, Testing, Competitive..."),
    ("e.g. Team Fortress 2...", "например Team Fortress 2..."),
    ("game", "игра"),
    ("gameinfo.txt not found - this doesn't appear to be a valid Source mod directory", "gameinfo.txt не найден — это не похоже на допустимый каталог Source-мода"),
    ("particles/s", "частиц/с"),
    ("s", "с"),
    ("tail ≈ {units:.0} units ({meters:.0} m); lifetime {min:.2}–{max:.2} s at ~{speed:.0} u/s", "хвост ≈ {units:.0} ед. ({meters:.0} м); время жизни {min:.2}–{max:.2} с при ~{speed:.0} ед./с"),
    ("widest", "ширина"),
    ("Rocket impact prediction", "Предсказание попадания ракеты"),
    ("Show predicted impact point and explosion preview", "Показывать точку попадания и предпросмотр взрыва"),
    ("Adds a marker at the rocket and a traced preview of the explosion at the impact point. Press Apply to rebuild the particle files.", "Добавляет маркер у ракеты и трассированный предпросмотр взрыва в точке попадания. Нажмите «Применить», чтобы пересобрать файлы частиц."),
    ("Show rocket marker", "Показывать маркер ракеты"),
    ("Traces the rocket path and previews the explosion at the impact point. Press Apply to rebuild the particle files.", "Трассирует путь ракеты и показывает предпросмотр взрыва в точке попадания. Нажмите «Применить», чтобы пересобрать файлы частиц."),
    ("The rocket marker is a spinning arrow drawn around the projectile.", "Маркер ракеты — вращающаяся стрелка, нарисованная вокруг снаряда."),
    ("Explosion ball size", "Размер шара взрыва"),
    ("Explosion ball colour", "Цвет шара взрыва"),
    ("{min:.3}–{max:.3} s; tail ≈ {units:.0} units", "{min:.3}–{max:.3} с; хвост ≈ {units:.0} ед."),
    ("{mod_name} ({checked_count}/{total_count})", "{mod_name} ({checked_count}/{total_count})"),
    ("{rate:.3} particles/s", "{rate:.3} частиц/с"),
    ("{selected_classes} class(es) selected", "Выбрано классов: {selected_classes}"),
];
