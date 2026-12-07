#!/usr/bin/env bash
# Оракул задачи 007-satoria-fixes.
#
# Проверяет то, что чинится в этой задаче:
#   1. релизная сборка без ошибок;
#   2. все тесты Rust зелёные;
#   3. тесты pytest зелёные;
#   4. входные материалы (PDF, PNG, видео) не попали в репозиторий;
#   5. список зависимостей не изменился;
#   6. релизный бинарь лёгкий и отвечает без дисплея;
#   7. потерь данных нет на реальных треках;
#   8. инварианты исходников: clip-область не заменяется, обложка вписывается
#      целиком, полосы визуализации не зависят от качества, фон соответствует
#      спецификации;
#   9. оракулы задач 002, 003, 005 и 006 ещё зелёные.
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

step "1/9 релизная сборка"
cargo build --release --quiet

step "2/9 тесты Rust"
cargo test --all-targets --quiet

step "3/9 тесты pytest"
# Слой e2e не запускается: он сам прогоняет этот оракул (иначе выходит
# рекурсия — оракул зовёт pytest, pytest зовёт оракул).
python3 -m pytest tests -q --ignore=tests/e2e

step "4/9 входные материалы не в репозитории"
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

step "5/9 зависимости не изменились"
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

step "6/9 бинарь лёгкий и живой"
python3 - <<'PY'
from pathlib import Path

size = Path("target/release/satoria").stat().st_size
megabytes = size / (1024 * 1024)
assert megabytes < 15.0, f"релизный бинарь вырос: {megabytes:.1f} МБ"
print(f"релизный бинарь: {megabytes:.1f} МБ")
PY
./target/release/satoria --version
./target/release/satoria --help >/dev/null

step "7/9 потерь данных нет на реальных треках"
if [ -d "$MUSIC_DIR" ]; then
    python3 - "$MUSIC_DIR" <<'PY'
import json
import subprocess
import sys
from pathlib import Path

music = Path(sys.argv[1])
binary = "./target/release/satoria"
# По одному треку из каждой папки библиотеки: эмбиент, рок, брейккор,
# пост-панк и прочее — темп и битрейт у них разные.
tracks = []
for folder in sorted(p for p in music.iterdir() if p.is_dir()):
    found = sorted(folder.glob("*.m4a")) or sorted(folder.glob("*.mp3"))
    if found:
        tracks.append(found[0])
assert tracks, f"в папке {music} нет треков"

for track in tracks:
    result = subprocess.run(
        [binary, "--play", str(track), "--seconds", "10"],
        capture_output=True,
        text=True,
        timeout=120,
    )
    assert result.returncode == 0, f"{track.name}: {result.stderr}"
    data = json.loads(result.stdout)
    report = data.get("underrun_report")
    assert report is not None, (
        f"{track.name}: в отчёте нет журнала потерь — позиция потери не видна"
    )
    assert data["underruns"] == 0, (
        f"{track.name}: потери данных {data['underruns']} — {report}"
    )
    print(f"{track.name}: потерь нет, позиция {data['position_seconds']:.1f} с")
print(f"проверено треков: {len(tracks)}")
PY
else
    echo "папки с музыкой нет ($MUSIC_DIR) — замер потерь пропущен"
fi

step "8/9 инварианты исходников"
python3 - <<'PY'
from pathlib import Path

app = Path("src/app.rs").read_text(encoding="utf-8")
render = Path("src/render.rs").read_text(encoding="utf-8")
state = Path("src/state.rs").read_text(encoding="utf-8")
engine = Path("src/audio/engine.rs").read_text(encoding="utf-8")
resample = Path("src/audio/resample.rs").read_text(encoding="utf-8")
backdrop = Path("src/backdrop.rs").read_text(encoding="utf-8")

# Clip-область не заменяется: обрезка только пересечением.
assert "set_clip_rect" not in app, "clip-область заменяется вместо пересечения"
assert "set_clip_rect" not in render, "clip-область заменяется вместо пересечения"

# Обложка вписывается целиком, а не обрезается по принципу cover.
assert "cover_uv" not in app, "обложка всё ещё обрезается по принципу cover"
assert "contain_rect" in app, "обложка не вписывается целиком"
assert "full_uv" in app, "обложка рисуется не целиком"

# Число полос визуализации не зависит от качества.
assert "pub fn spectrum_bands" not in state, "качество всё ещё задаёт число полос"
assert "quality.spectrum_bands" not in app, "качество всё ещё задаёт число полос"

# Зона статуса в футере исчезла: имя устройства больше не рисуется.
assert "engine.device_name()" not in app, "в футере снова есть строка «устройство: …»"
assert 'format!("устройство:' not in app, "в футере снова есть строка «устройство: …»"

# Шаг колеса пропорционален прокрутке.
assert "signum() * 0.05" not in app, "шаг колеса снова по знаку"
assert "VOLUME_WHEEL_STEP" in app, "шаг колеса не задан константой"

# Фон соответствует спецификации: плотность и скорости в диапазонах.
assert "SYMBOL_SPEED: (f32, f32) = (2.0, 7.0)" in backdrop
assert "STREAK_SPEED: (f32, f32) = (8.0, 20.0)" in backdrop
assert "ELEMENT_CYCLE: (f32, f32) = (5.0, 15.0)" in backdrop

# Темп меняет скорость фона: диапазон шире прежнего.
assert "TEMPO_FACTOR_MIN" in Path("src/audio/analysis.rs").read_text(encoding="utf-8")

# Кадры анализа публикуются по часам, а не по темпу декодирования.
assert "ANALYSIS_FPS" in engine, "нет фиксированной частоты кадров анализа"
assert "analysis_worker" in engine, "анализ не вынесен в отдельный поток"

# Ресемплер берёт сэмпла с запасом.
assert "missing" in resample

print("инварианты исходников на месте")
PY

step "9/9 оракулы прошлых задач"
# Оракул задачи 006 прогоняет оракулы 002, 003 и 005 внутри себя — поэтому
# достаточно одного его.
for oracle in bin/check-satoria-polish.sh; do
    printf '\n--- %s ---\n' "$oracle"
    bash "$oracle" >/tmp/satoria-oracle-$(basename "$oracle").log 2>&1 || {
        cat /tmp/satoria-oracle-$(basename "$oracle").log
        echo "оракул $oracle не прошёл"
        exit 1
    }
    echo "$oracle — зелёный"
done

printf '\nоракул задачи 007: все проверки пройдены\n'
