# Satoria — сборка, проверка и установка.
#
# Установка от пользователя (без прав root):
#   make install-user
# Установка в системный префикс:
#   sudo make install PREFIX=/usr/local
#
# Поддерживаются DESTDIR и PREFIX — как принято в GNU-проектах.

PREFIX ?= /usr/local
DESTDIR ?=
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
APPDIR ?= $(DATADIR)/applications
ICONDIR ?= $(DATADIR)/icons/hicolor/scalable/apps
CARGO ?= cargo
BIN := target/release/satoria

.PHONY: all build release test lint fmt check icons install install-user uninstall clean

all: release

build:
	$(CARGO) build

release:
	$(CARGO) build --release

test:
	$(CARGO) test --all-targets

fmt:
	$(CARGO) fmt --all

lint:
	$(CARGO) fmt --all -- --check

# Полная проверка задачи: сборка, тесты, headless-проверки, install-цели.
check: release
	bash bin/check-visual-core.sh

# Пересобрать растр иконок из исходных SVG.
# Нужен ImageMagick; в сборку приложения он не входит — растр уже в репозитории.
# Заглушки обложки перекрашиваются в белый: их цвет задаёт акцент темы.
icons:
	@mkdir -p assets/icons/png
	@for file in assets/icons/svg/*.svg; do \
		name=$$(basename "$$file" .svg); \
		case "$$name" in \
			satoria_no_cover|satoria_no_cover-mini) \
				sed -e 's/#FF4FCB/#FFFFFF/g' -e 's/#F4F2FA/#FFFFFF/g' "$$file" > "/tmp/$$name-tint.svg"; \
				source="/tmp/$$name-tint.svg"; \
				size=96x96; \
				[ "$$name" = "satoria_no_cover" ] && size=512x512;; \
				;; \
			*) source="$$file"; size=96x96;; \
		esac; \
		magick -background none "$$source" -resize $$size "assets/icons/png/$$name.png"; \
	done
	@echo "иконки пересобраны: assets/icons/png"

install: release
	install -d $(DESTDIR)$(BINDIR)
	install -m 0755 $(BIN) $(DESTDIR)$(BINDIR)/satoria
	install -d $(DESTDIR)$(APPDIR)
	install -m 0644 assets/Satoria.desktop $(DESTDIR)$(APPDIR)/Satoria.desktop
	install -d $(DESTDIR)$(ICONDIR)
	install -m 0644 assets/icons/Satoria.svg $(DESTDIR)$(ICONDIR)/Satoria.svg

install-user: release
	install -d $(HOME)/.local/bin
	install -m 0755 $(BIN) $(HOME)/.local/bin/satoria
	install -d $(HOME)/.local/share/applications
	install -m 0644 assets/Satoria.desktop $(HOME)/.local/share/applications/Satoria.desktop
	install -d $(HOME)/.local/share/icons/hicolor/scalable/apps
	install -m 0644 assets/icons/Satoria.svg $(HOME)/.local/share/icons/hicolor/scalable/apps/Satoria.svg

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/satoria
	rm -f $(DESTDIR)$(APPDIR)/Satoria.desktop
	rm -f $(DESTDIR)$(ICONDIR)/Satoria.svg

clean:
	$(CARGO) clean
