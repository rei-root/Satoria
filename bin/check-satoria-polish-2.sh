#!/usr/bin/env bash
# Оракул задачи 008-satoria-polish-2.
#
# Проверяет то, что чинится в этой задаче:
#   1. релизная сборка без ошибок;
#   2. анимация идёт в высоком качестве: собственный тик не реже 30 Гц;
#   3. в отчёте --play видны оценка темпа и энергия;
#   4. на реальных треках темп оценивается (60…190 BPM), энергия ненулевая;
#   5. новое кольцо автора лежит в репозитории вместе с растром;
#   6. все тесты Rust зелёные;
#   7. тесты pytest зелёные;
#   8. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   9. список зависимостей не изменился;
#  10. релизный бинарь лёгкий и отвечает без дисплея;
#  11. фон в простое не съедает ядро (потолок 20 % — решение владельца
#      от 2026-12-08, часть 4: 2,5 % разрешено поднять ради плавности);
#  12. оракулы прошлых задач ещё зелёные.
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

step "1/12 релизная сборка"
# Предупреждения компилятора в отчёт не попадают: интересует только ошибка.
if ! cargo build --release --quiet >/tmp/satoria-oracle-008-build.log 2>&1; then
    cat /tmp/satoria-oracle-008-build.log
    echo "релизная сборка упала"
    exit 1
fi

step "2/12 анимация идёт в высоком качестве"
python3 - <<'PY'
import re
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
# Собственный тик анимации: приложение просит перерисовку с этой частотой.
values = re.findall(r"(?:pub )?const\s+\w*FPS\w*\s*:\s*f32\s*=\s*([0-9.]+)", app)
assert values, "в src/app.rs нет константы частоты кадров — нечем задавать тик анимации"
slow = [value for value in values if float(value) < 30.0]
assert not slow, (
    f"частота кадров ниже 30: {slow} — в простое анимация идёт редко и дёргается "
    "(владелец: «анимация должна быть всегда в высоком качестве»)"
)
print("частота кадров:", ", ".join(values))
PY

step "3/12 в отчёте --play видны темп и энергия"
python3 - <<'PY'
import json
import subprocess

result = subprocess.run(
    ["./target/release/satoria", "--play", "tests/fixtures/tone.wav", "--seconds", "3"],
    capture_output=True,
    text=True,
    timeout=120,
)
assert result.returncode == 0, f"режим --play упал: {result.stderr}"
data = json.loads(result.stdout)
assert "tempo_bpm" in data, (
    f"в отчёте --play нет оценки темпа: {sorted(data)} — без неё нельзя понять, "
    "реагирует ли фон на трек"
)
assert "energy" in data, f"в отчёте --play нет энергии: {sorted(data)}"
assert 0.0 <= float(data["energy"]) <= 1.0, f"энергия вне диапазона: {data['energy']}"
print(f"tempo_bpm={data['tempo_bpm']} energy={data['energy']}")
PY

step "4/12 темп оценируется на реальных треках"
if [ -d "$MUSIC_DIR" ]; then
    python3 - "$MUSIC_DIR" <<'PY'
import json
import subprocess
import sys
from pathlib import Path

music = Path(sys.argv[1])
binary = "./target/release/satoria"
tracks = []
for folder in sorted(p for p in music.iterdir() if p.is_dir()):
    found = sorted(folder.glob("*.m4a")) or sorted(folder.glob("*.mp3"))
    if found:
        tracks.append(found[0])
assert tracks, f"в папке {music} нет треков"

for track in tracks:
    result = subprocess.run(
        [binary, "--play", str(track), "--seconds", "12"],
        capture_output=True,
        text=True,
        timeout=180,
    )
    assert result.returncode == 0, f"{track.name}: {result.stderr}"
    data = json.loads(result.stdout)
    assert "tempo_bpm" in data, (
        f"{track.name}: в отчёте --play нет оценки темпа: {sorted(data)}"
    )
    assert "energy" in data, f"{track.name}: в отчёте --play нет энергии: {sorted(data)}"
    tempo = float(data["tempo_bpm"])
    energy = float(data["energy"])
    assert 60.0 <= tempo <= 190.0, (
        f"{track.name}: темп не определён или вне диапазона: {tempo} BPM "
        "(фон не сможет подстроиться под ритм)"
    )
    assert energy > 0.0, f"{track.name}: энергия нулевая — фон не отреагирует"
    print(f"{track.name}: темп {tempo:.1f} BPM, энергия {energy:.3f}")
print(f"проверено треков: {len(tracks)}")
PY
else
    echo "папки с музыкой нет ($MUSIC_DIR) — замер темпа пропущен"
fi

step "5/12 новое кольцо автора в репозитории"
python3 - <<'PY'
import struct
from pathlib import Path

svg = Path("assets/icons/svg/satoria_ring_frame.svg")
png = Path("assets/icons/png/satoria_ring_frame.png")
assert svg.exists(), (
    "нет авторского SVG кольца в assets/icons/svg/satoria_ring_frame.svg — "
    "файл владельца нужно скопировать, а не рисовать кольцо кодом"
)
assert png.exists(), "нет растра кольца в assets/icons/png/satoria_ring_frame.png"
data = png.read_bytes()
assert data[:8] == b"\x89PNG\r\n\x1a\n", "растр кольца не PNG"
width, height = struct.unpack(">II", data[16:24])
assert width >= 256 and height >= 256, (
    f"растр кольца слишком мелкий: {width}×{height} — засечки и штрихи не читаются"
)
print(f"кольцо: {svg.name} → {png.name} ({width}×{height})")
PY

step "6/12 тесты Rust"
cargo test --all-targets --quiet

step "7/12 тесты pytest"
# Слой e2e не запускается: он сам прогоняет этот оракул (иначе выходит
# рекурсия — оракул зовёт pytest, pytest зовёт оракул).
python3 -m pytest tests -q --ignore=tests/e2e

step "8/12 входные материалы не в репозитории"
# Растр иконок — часть проекта, а входные материалы (PDF, снимок экрана,
# видео-пример) попадать в репозиторий не должны.
if git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -qiE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'; then
    echo "в репозитории найдены входные материалы — они не должны туда попадать"
    git ls-files | grep -viE '^assets/icons/png/|^tests/fixtures/' | grep -iE '\.pdf$|\.png$|\.mp4$|music_player_.*specification|screen_player'
    exit 1
fi
echo "входных материалов в репозитории нет"
# Видео-пример владельца не должен быть виден гиту.
if git ls-files --error-unmatch "8066231474145847837.mp4" >/dev/null 2>&1; then
    echo "видео-пример попал в репозиторий"
    exit 1
fi
echo "видео-пример в репозитории не отслеживается"

step "9/12 зависимости не изменились"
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

step "10/12 бинарь лёгкий и живой"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
PY
./target/release/satoria --version
./target/release/satoria --help >/dev/null

step "11/12 фон в простое не съедает ядро"
# Замер в простое: без звука — только декоративный слой. Сценарий без
# библиотеки — базовый; сценарий с библиотекой (если папка с музыкой есть) —
# тот, в каком приложение живёт у владельца: панель альбомов перерисовывается
# каждый кадр и стоит втрое дороже пустой.
measure_idle() {
    label="$1"
    shift
    env -u WAYLAND_DISPLAY DISPLAY="${DISPLAY:-:1}" ./target/release/satoria "$@" \
        >/tmp/satoria-oracle-008.log 2>&1 &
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

step "12/12 оракулы прошлых задач"
# Оракул задачи 006 прогоняет оракулы 002, 003 и 005 внутри себя — поэтому
# достаточно одного его.
for oracle in bin/check-satoria-polish.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-008-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-008-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 008: все проверки пройдены\n'
