# Laser Trail — функционал и инструкция

Полная документация по локализованному Casual Preloader со встроенным редактором **Laser Trail**.

- **Репозиторий:** <https://github.com/vadlo/casual-pre-loader-on-RUST>
- **Исходный мод:** <https://github.com/vadlo/laser-trail_tf2> v1.0.8
- **Версия прелоудера:** `2.5.0`
- **Платформа:** Windows / Team Fortress 2
- **Поставка:** один self-contained `.exe`; встроенные materials/PCFs, CompVM assets и `_QuickPrecache.vpk` не требуют внешней папки
- **Release:** без console window
- **Интерфейс:** русский по умолчанию, переключатель **Русский / English** вверху

---

## Screenshots

### Laser Trail

![Вкладка Laser Trail](screenshots/01-laser-trail.png)

Текущие и применённые значения PCF, thickness, length, brightness, density, colour, live preview, layers, Apply / Reload / Restore Original / Uninstall / Open Folder, auto-install.

### Particles

![Вкладка Particles](screenshots/03-particles.png)

Conflict matrix, Simple Mode, generated **Laser Trail** block, отдельные particle packs и particle effects.

### Addons / Load Order

![Вкладка Addons и load order](screenshots/04-addons-load-order.png)

Available Addons, details, load order, Enable / Disable, reorder, conflicts, context menus; **Laser Trail** регистрируется как addon и ставится на верхнее место.

### CompVM

![Вкладка CompVM](screenshots/02-compvm.png)

Competitive Viewmodels: 9 классов, группы/параметры hide options, guide previews, preload map, generated `compviewmodels`, Install / Uninstall, auto-install.

### Settings

![Вкладка Settings](screenshots/05-settings.png)

Language, profiles, console, updates, launch-option reminders, advanced options, recommended mods, restore.

---

## Полный список функционала

### Casual Preloader

- Загрузка custom **particles, models, materials, animations, VGUI, skyboxes, decals, sounds, HUD/addons** по возможностям импортера и обычного pipeline.
- Обработка **VPK / ZIP / folder**; drag & drop.
- **Particle Selection** с conflict matrix, groups, Simple Mode, saved selections, select/deselect, conflict warnings.
- **Addons**:
  - поиск, группировка и type/filter display;
  - checkbox enable/disable;
  - **load order**, reorder, priority;
  - conflict warnings;
  - details;
  - edit `mod.json`;
  - export VPK;
  - open folder;
  - refresh;
  - delete;
  - **right-click context menus** для addon и particle mods.
- **Profiles**, sourcemod, game directory, profile edit/create/delete.
- **Install** через нормальный preloader pipeline; **Restore Game Files**; uninstall generated addons.
- **First-time Setup**, auto-detect TF2, import previous userdata.
- Update checks / recommended mods / localization.

### Laser Trail

Генерация отдельного addon:

```text
<addons_dir>/lasertrail/
```

По умолчанию портативный путь:

```text
K:\preloud\userdata\data\mods\addons\lasertrail
```

Но корень определяется конфигурацией приложения; внешняя `K:\preloud\custom\trails` не нужна.

Встроенные файлы из официального **laser-trail_tf2 v1.0.8**:

```text
particles/rockettrail.pcf
particles/rockettrail_dx80.pcf
particles/halloween.pcf
materials/effects/...
materials/particle/...
materials/particle/transformers_devastation/...
```

**42 embedded assets** входят в `.exe`.

#### Настройки

1. **Толщина луча — самый широкий ореол**
   Абсолютное текущее значение widest halo. Core и widest halo scale proportionally. Readout показывает current → target.
2. **Длина трейла**
   Текущий `lifetime_max`; min/max ratio сохраняется. Output показывает tail length, min/max, speed. Длина задаётся временем жизни частиц; реальный rocket speed используется только для оценки.
3. **Яркость / свечение — core**
   Абсолютный `core_alpha` `0.0..1.0`. Core/halo и current → target показываются отдельно. `halo` scales proportionally; результат clamped.
4. **Плотность / jitter**
   `emission_rate`, particles/s. `max_particles` автоматически увеличивается только когда меняется length/density; не уменьшается без необходимости.
5. **Цвет**
   Color picker, `#RRGGBB`, presets: Red, Blue, Green, Cyan, Orange, Purple, White. `Color Random.color1/color2`, `color`, shading: **core lighter than halo**; отдельные layer factors соответствуют upstream.
6. **Currently applied in PCF**
   Thickness, trail length, brightness, density, colour, actual saved values.
7. **Layers**
   Пять `laser_*` rope layers:
   - `laser_core_purple`
   - `laser_halo1_purple`
   - `laser_halo2_purple`
   - `laser_halo3_purple`
   - `laser_halo4_purple`

   Для каждого показываются radius, projected radius, alpha start → end, max particles. Имена legacy `purple` не означают, что текущий цвет обязательно фиолетовый.
8. **Live preview**
   Halo bands + lighter core; текущий цвет и thickness.
9. **Apply**
   Записывает **оба** `rockettrail.pcf`, `rockettrail_dx80.pcf`. `halloween.pcf` также устанавливается; Halloween/airstrike ссылается на те же `laser_*`. После Apply state перечитывается из PCF, ползунки показывают применённое.
10. **Reload**
    Перечитать currently saved PCF.
11. **Restore Original**
    Восстановить встроенные исходные `rockettrail.pcf`, `rockettrail_dx80.pcf`, отменить изменения thickness/length/brightness/colour и т.д. После restore обычно запускается Install, если auto-install включён. `.bak` внутри addon не создаются.
12. **Uninstall**
    Удалить generated `lasertrail`, убрать из load order, пересобрать preloader без мода если auto-install включён.
13. **Open Folder**
    Открыть generated addon.
14. **Install after applying**
    После Apply / Restore Original автоматически `start_install`; generated addon уже на top load order. Если выключено, нажмите **Install**.
15. **Particles**
    Отдельный read-only **Laser Trail** блок показывает, что generated addon изменяет `rockettrail`, `rockettrail_dx80`, `halloween`; 5 `laser_*`; переход в Laser Trail. Это не отдельный particle pack для conflict matrix.

### CompVM

CompVMInstaller-style generated `compviewmodels` addon.

- Scout, Sniper, Soldier, Demoman, Medic, Heavy, Pyro, Spy, Engineer.
- Скрытие viewmodels / weapon animations.
- Primary / Secondary / Melee / PDA и weapon-specific options.
- Hover guide previews.
- `compviewmodels` at top load order.
- `preload_room.bsp` + `map_background preload_room; wait 10; disconnect`.
- `autoexec.cfg` `+exec w/config.cfg` flow / generated preloader config.
- **Install preload map**.
- **Install after generating**.
- **Install Viewmodels** / **Uninstall**.
- Hidden disabled options сохраняются; applies restored state.
- Selections persist per profile.

### Localization

- **Русский / English** switch at top.
- Saved `language` (`ru` / `en`); Russian default.
- Interface labels, buttons, menus, CompVM, Laser Trail, confirmations, progress, generated status.
- Windows Cyrillic fonts fallback.
- Technical names, paths, commands, addon names, release notes and backend errors без готового перевода не искажаются.

---

## Пошаговая инструкция

### 1. Скачать / собрать

Готовый Windows single-exe:

```text
casual-preloader.exe
```

Или собрать:

```powershell
git clone https://github.com/vadlo/casual-pre-loader-on-RUST.git
cd casual-pre-loader-on-RUST
cargo build --release
```

Cargo output:

```text
target\release\casual-preloader-rs.exe
```

Локальная сборка репозитория копируется в:

```text
casual-preloader.exe
```

**Ничего кроме `.exe` копировать не нужно.** Assets embedded. Для работы не нужны:

```text
K:\preloud\custom\trails
K:\preloud\custom\tools\laser-trail-gui.exe
assets/...
```

### 2. Первый запуск

1. Запустить `.exe`.
2. Выбрать **Русский** или **English** вверху.
3. В **First Time Setup** указать папку `Team Fortress 2\tf`, содержащую `gameinfo.txt`.
   Обычно:

   ```text
   Steam\steamapps\common\Team Fortress 2\tf
   ```

4. Нажать **Auto-Detect TF2 Installation** или выбрать папку через **Browse**.
5. Нажать **Finish Setup**.
6. По желанию создать / выбрать profile.

### 3. Laser Trail

1. Открыть sidebar **Laser Trail**.
2. Проверить **Currently applied in PCF**.
3. Настроить:
   - **Толщина луча — самый широкий ореол**;
   - **Длина трейла**;
   - **Яркость / свечение — core**;
   - **Плотность / jitter**;
   - **Цвет** или preset.
4. Проверить **Preview** и **Layers**.
5. Оставить **Install after applying** включённым.
6. Нажать **Apply**.
7. Дождаться завершения install/progress.
8. Проверить:
   - **Particles → Laser Trail**;
   - **Addons → Laser Trail enabled**;
   - **Addons → Load Order → Laser Trail**, preferably top/highest priority.
9. Если auto-install выключен, нажать **Install**.

**Reset sliders** возвращает ползунки к текущим PCF, но **не меняет PCF**.
**Reload** перечитывает PCF.
**Restore Original** возвращает embedded original + reinstall.
**Uninstall** удаляет addon + rebuild.

### 4. Launch options Team Fortress 2

В Steam:

```text
Library
  → Team Fortress 2
  → Properties
  → General / Launch Options
```

Добавить:

```text
+exec w/config.cfg
```

Это **обязательно**. Без `+exec w/config.cfg` generated preload config не выполняется. Полноценный rendering требует этой launch option.

### 5. Преload-сценарий

Generated `w/config.cfg` выполняет preloader startup, включая `sv_pure -1`, offline `map itemtest`, `wait`, `disconnect`, generated extras и `+exec w/config.cfg` flow. Для **CompVM** также `map_background preload_room; wait 10; disconnect`.

Рекомендуемый smoke test:

1. Полностью перезапустить TF2.
2. `+exec w/config.cfg`.
3. Дождаться `map itemtest`, `wait`, `disconnect`, `map_background preload_room` (если CompVM preload map).
4. `map itemtest`.
5. `join_class soldier`.
6. Выбрать Rocket Launcher (`slot1`).
7. Стрельнуть ракетой.
8. Проверить Laser Trail.
9. Зайти в Casual server.
10. Если конфликты, поставить **Laser Trail** выше конфликтующих модов.

### 6. CompVM

1. Открыть **CompVM**.
2. Выбрать class tab.
3. Включить нужные hide options.
4. Включить **Install preload map**, если нужен `preload_room`.
5. Включить **Install after generating**.
6. Нажать **Install Viewmodels**.
7. `+exec w/config.cfg`.
8. **Uninstall** удаляет `compviewmodels`, preload map и пересобирает без него.

---

## Где лежат файлы

Addon:

```text
<addons_dir>/lasertrail/
  mod.json
  particles/rockettrail.pcf
  particles/rockettrail_dx80.pcf
  particles/halloween.pcf
  materials/...
```

Patched game output:

```text
tf\tf2_misc_dir.vpk
tf\tf2_misc_000.vpk       (backup/restore + patching handled by preloader)
tf\custom\_casual_preloader_dir.vpk
tf\custom\_casual_preloader_000.vpk
```

Custom materials / PCF pipeline:

- PCFs processed into `tf2_misc_dir.vpk`.
- Materials packaged into `_casual_preloader_*`.
- `rockettrail`, `rockettrail_dx80`, `halloween` are included.
- `laser_*` systems are preserved.
- Required custom `effects/trails_laser_*`, `particle/*`, `transformers_devastation/*` are embedded.

---

## Troubleshooting

### В Particles не видно Laser Trail

1. Нажмите Apply.
2. Проверьте **Addons**.
3. **Particles → Laser Trail** показывается только если `rockettrail.pcf` + `rockettrail_dx80.pcf` существуют.
4. **Particles conflict matrix** показывает *Particle Mods*; Laser Trail — generated addon, а не отдельный `actual_particles`.
5. Нажмите refresh / Reload / Open Folder.

### Trails не рендерятся в игре

1. Проверьте `+exec w/config.cfg`.
2. Полностью перезапустите TF2.
3. Laser Trail должен быть enabled и installed.
4. Поставьте Laser Trail на верхнее место load order.
5. Проверьте, что конфликтующий rockettrail / halloween / materials mod не перекрывает.
6. Проверьте Soldier + Rocket Launcher test, а не только viewmodels.
7. Попробуйте Restore Original + Apply.
8. Попробуйте Uninstall + Apply.
9. Приложите:
   - screenshot;
   - `tf\console.log`;
   - currently applied Laser Trail values;
   - активный profile/load order;
   - какой rocket trail ожидается: rockettrail, halloween/airstrike, other.

### Laser Trail показывает старые значения

- **Reload**.
- Проверить **Currently applied in PCF**, не `×1.00`.
- После Apply thickness/brightness слайдеры должны показывать применённые absolute values, не reset-to-neutral.
- Внешне изменённый PCF нужно Reload.
- Если PCF повреждён, Restore Original.

### Другие моды

- **No laser_* particle systems were found in rockettrail.pcf** → Restore Original или проверить файлы.
- **Invalid target directory** → проверить `tf\gameinfo.txt`.
- **Please close Team Fortress 2** → закрыть TF2.
- **Installation failed + cleanup failed** → Steam → Verify integrity of game files.
- **No particle mods** → Particles conflict matrix требует `mods/particles`; Laser Trail не обязателен.
- **No addons selected** → выбрать Laser Trail / Install; empty rebuild возможен через confirmation.

---

## Build / tests

```powershell
$env:CARGO_TARGET_DIR='K:\cargo-target-casual'
cargo test
cargo build --release
```

Current checks:

```text
37 passed; 0 failed; 1 ignored
release build OK
single-exe launch OK
Windows GUI / no console
```

## Source attribution

- Laser Trail editing logic + assets: **vadlo/laser-trail_tf2** v1.0.8.
- Original mod based on `toon_rocket_trails`.
- CompVM: **CompVMInstaller** v1.4.1.
- Preloader: **cueki/casual-pre-loader** + Rust rewrite.

---

## Краткая шпаргалка

```text
1. +exec w/config.cfg
2. Laser Trail → adjust → Apply
3. Particles / Addons → verify Laser Trail enabled + top
4. Restart TF2
5. map itemtest → Soldier → rocket
6. Casual server
```
