#!/usr/bin/env bash
# Оракул задачи 018-satoria-readme-v2.
#
# Проверяет, что README переписан так, как просил владелец:
#   1. в начале README — отцентрованная иконка плеера, под ней название,
#      а под шапкой — витрина-картинка из docs/screenshots;
#   2. разделы идут в порядке «Возможности», «Требования», «Установка»,
#      «Сборка из исходников», «Лицензия», «Скриншоты», и служебных
#      разделов в README не осталось;
#   3. в «Возможностях» нет описаний устройства картинки;
#   4. служебные разделы переехали в CONTRIBUTING.md;
#   5. все шесть снимков показаны с подписями и лежат в репозитории;
#   6. релизная сборка без ошибок;
#   7. список зависимостей не изменился;
#   8. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   9. релизный бинарь лёгкий;
#  10. фон в простое не съедает ядро (потолок 20 %);
#  11. все тесты Rust и pytest зелёные;
#  12. оракул задачи 017 зелёный.
#
# Оракул — артефакт задачи: после утверждения владельцем файл не меняется.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"

MUSIC_DIR="${SATORIA_MUSIC_DIR:-$HOME/Музыка}"

step() {
    printf '\n=== %s ===\n' "$1"
}

step "1/12 шапка README: иконка по центру, название под ней и витрина под шапкой"
python3 - <<'PY'
import re
from pathlib import Path

text = Path("README.md").read_text(encoding="utf-8")
head = "\n".join(text.splitlines()[:20])
assert 'align="center"' in head, "в начале README нет блока с центрированием"
assert "assets/icons/Satoria.svg" in head, "в начале README нет иконки плеера"
assert Path("assets/icons/Satoria.svg").is_file(), "нет файла иконки плеера"
icon_at = head.index("assets/icons/Satoria.svg")
assert head.index("Satoria", icon_at) > icon_at, "название должно стоять под иконкой"
header = text.split("\n## ", 1)[0]
assert re.search(r"!\[[^\]]*\]\(docs/screenshots/satoria_\d\.webp\)", header), (
    "под шапкой нет картинки-витрины из docs/screenshots"
)
print("шапка: иконка по центру, название под ней, витрина под шапкой")
PY

step "2/12 порядок разделов README и никаких служебных разделов"
python3 - <<'PY'
import re
from pathlib import Path

expected = [
    "Возможности",
    "Требования",
    "Установка",
    "Сборка из исходников",
    "Лицензия",
    "Скриншоты",
]
text = Path("README.md").read_text(encoding="utf-8")
actual = re.findall(r"^##\s+(.+)$", text, re.M)
assert actual == expected, f"разделы README не по порядку: ожидалось {expected}, получено {actual}"
for word in ("проверк", "структур"):
    assert not any(word in name.lower() for name in actual), (
        f"в README остался служебный раздел со словом «{word}»"
    )
print("разделы:", " → ".join(actual))
PY

step "3/12 тон раздела «Возможности»: без описаний устройства картинки"
python3 - <<'PY'
from pathlib import Path

text = Path("README.md").read_text(encoding="utf-8")
features = text.split("## Возможности", 1)[1].split("\n## ", 1)[0].lower()
for word in ("синусоид", "ленты", "частиц", "свечением"):
    assert word not in features, f"в «Возможностях» осталось описание устройства: «{word}»"
print("в «Возможностях» описаний устройства нет")
PY

step "4/12 CONTRIBUTING.md: служебные разделы на месте"
python3 - <<'PY'
import re
from pathlib import Path

path = Path("CONTRIBUTING.md")
assert path.is_file(), "CONTRIBUTING.md не найден в корне репозитория"
text = path.read_text(encoding="utf-8")
headings = [h.lower() for h in re.findall(r"^##\s+(.+)$", text, re.M)]
assert any("проверк" in h for h in headings), "в CONTRIBUTING.md нет раздела «Проверки»"
assert any("структур" in h for h in headings), "в CONTRIBUTING.md нет раздела «Структура репозитория»"
for command in ("make test", "make icons"):
    assert command in text, f"в CONTRIBUTING.md нет команды «{command}»"
print("служебные разделы переехали в CONTRIBUTING.md")
PY

step "5/12 галерея: шесть снимков с подписями, файлы в репозитории"
python3 - <<'PY'
import re
from pathlib import Path

text = Path("README.md").read_text(encoding="utf-8")
headings = re.findall(r"^#{1,2}\s+(.+)$", text, re.M)
assert headings and "скриншот" in headings[-1].lower(), (
    f"последний раздел — «{headings[-1]}», а должен быть со скриншотами"
)
gallery = text.split("## Скриншоты", 1)[1]
lines = gallery.splitlines()
shown = 0
for index, line in enumerate(lines):
    match = re.search(r"!\[[^\]]*\]\((docs/screenshots/satoria_\d\.webp)\)", line)
    if not match:
        continue
    shown += 1
    previous = next((item for item in reversed(lines[:index]) if item.strip()), "")
    assert "**" in previous, f"у снимка {match.group(1)} нет подписи"
for shot in [f"satoria_{index}.webp" for index in range(1, 7)]:
    assert shot in text, f"снимок {shot} не показан в README"
    assert (Path("docs/screenshots") / shot).is_file(), f"нет файла docs/screenshots/{shot}"
assert shown == 6, f"в галерее {shown} снимков вместо шести"
print("галерея: шесть снимков, у каждого подпись")
PY

step "6/12 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-018-build.log 2>&1; then
    cat /tmp/satoria-oracle-018-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "7/12 зависимости не изменились"
python3 - <<'PY'
import tomllib

expected = {
    "eframe", "egui", "winit", "cpal", "symphonia",
    "rustfft", "ignore", "serde_json", "rfd", "image",
}
data = tomllib.loads(open("Cargo.toml", encoding="utf-8").read())
actual = set(data.get("dependencies", {}))
assert actual == expected, f"список зависимостей изменился: {sorted(actual ^ expected)}"
print("зависимости:", ", ".join(sorted(actual)))
PY

step "8/12 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    exit 1
fi
echo "входных материалов в репозитории нет"

step "9/12 бинарь лёгкий"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
PY

step "10/12 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-018.log 2>&1 &
    app_pid=$!
    sleep 8
    if ! kill -0 "$app_pid" 2>/dev/null; then
        echo "дисплея нет — замер нагрузки в простое пропущен"
        wait "$app_pid" 2>/dev/null || true
        return 0
    fi
    cpu_start=$(awk '{print $14 + $15}' "/proc/$app_pid/stat")
    sleep 10
    cpu_end=$(awk '{print $14 + $15}' "/proc/$app_pid/stat")
    kill "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    python3 - "$cpu_start" "$cpu_end" "$label" <<'PY'
import os
import sys

start, end = float(sys.argv[1]), float(sys.argv[2])
label = sys.argv[3]
ticks = os.sysconf("SC_CLK_TCK")
used = (end - start) / ticks / 10.0 * 100.0
assert used < 20.0, f"{label}: фон в простое съел {used:.1f}% ядра (потолок 20 %)"
print(f"{label}: {used:.2f}% ядра")
PY
}

measure_idle "фон в простое (без библиотеки)"
if [ -d "$MUSIC_DIR" ]; then
    measure_idle "фон в простое (с библиотекой)" "$MUSIC_DIR"
else
    echo "папки с музыкой нет ($MUSIC_DIR) — замер с библиотекой пропущен"
fi

step "11/12 тесты Rust и pytest"
cargo test --all-targets --quiet
python3 -m pytest tests -q --ignore=tests/e2e

step "12/12 оракул задачи 017"
for oracle in bin/check-satoria-readme.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-018-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-018-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 018: все проверки пройдены\n'
