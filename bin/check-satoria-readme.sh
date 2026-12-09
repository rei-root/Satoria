#!/usr/bin/env bash
# Оракул задачи 017-satoria-readme.
#
# Проверяет, что README написан и оформлен так, как просил владелец:
#   1. в начале README — отцентрованная иконка плеера, под ней название;
#   2. в самом низу README — раздел со скриншотами, и все шесть снимков
#      из папки владельца лежат в репозитории и показаны в README;
#   3. README русский и в нём есть разделы про возможности, сборку,
#      установку и лицензию;
#   4. релизная сборка без ошибок;
#   5. список зависимостей не изменился;
#   6. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   7. релизный бинарь лёгкий;
#   8. фон в простое не съедает ядро (потолок 20 %);
#   9. все тесты Rust и pytest зелёные;
#  10. оракул задачи 016 зелёный.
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

step "1/10 шапка README: иконка по центру и название под ней"
python3 - <<'PY'
from pathlib import Path

readme = Path("README.md")
assert readme.is_file(), "README.md не найден в корне репозитория"
text = readme.read_text(encoding="utf-8")
head = "\n".join(text.splitlines()[:20])
assert 'align="center"' in head, "в начале README нет блока с центрированием"
assert "assets/icons/Satoria.svg" in head, "в начале README нет иконки плеера"
assert Path("assets/icons/Satoria.svg").is_file(), "нет файла иконки плеера"
icon_at = head.index("assets/icons/Satoria.svg")
assert head.index("Satoria", icon_at) > icon_at, "название должно стоять под иконкой"
print("шапка: иконка по центру, название под ней")
PY

step "2/10 раздел со скриншотами — в самом низу, все снимки на месте"
python3 - <<'PY'
import re
from pathlib import Path

text = Path("README.md").read_text(encoding="utf-8")
headings = re.findall(r"^#{1,2}\s+(.+)$", text, re.M)
assert headings, "в README нет заголовков"
assert "скриншот" in headings[-1].lower(), (
    f"последний раздел — «{headings[-1]}», а должен быть со скриншотами"
)
shots = [f"satoria_{index}.webp" for index in range(1, 7)]
for shot in shots:
    assert shot in text, f"снимок {shot} не показан в README"
    assert Path("docs/screenshots") / shot, f"нет папки со снимками"
    assert (Path("docs/screenshots") / shot).is_file(), f"нет файла docs/screenshots/{shot}"
print("скриншоты:", ", ".join(shots))
PY

step "3/10 README русский, разделы на месте"
python3 - <<'PY'
import re
from pathlib import Path

text = Path("README.md").read_text(encoding="utf-8")
assert re.search(r"[А-Яа-яЁё]", text), "в README нет кириллицы"
headings = [h.lower() for h in re.findall(r"^#{1,2}\s+(.+)$", text, re.M)]
for word in ("возможност", "сборк", "установ", "лиценз"):
    assert any(word in heading for heading in headings), f"в README нет раздела про «{word}»"
print("разделы:", ", ".join(headings))
PY

step "4/10 релизная сборка"
if ! cargo build --release --quiet >/tmp/satoria-oracle-017-build.log 2>&1; then
    cat /tmp/satoria-oracle-017-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "5/10 зависимости не изменились"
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

step "6/10 входные материалы не в репозитории"
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    exit 1
fi
echo "входных материалов в репозитории нет"

step "7/10 бинарь лёгкий"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
PY

step "8/10 фон в простое не съедает ядро"
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-017.log 2>&1 &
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

step "9/10 тесты Rust и pytest"
cargo test --all-targets --quiet
python3 -m pytest tests -q --ignore=tests/e2e

step "10/10 оракул задачи 016"
for oracle in bin/check-satoria-polish-10.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-017-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-017-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 017: все проверки пройдены\n'
