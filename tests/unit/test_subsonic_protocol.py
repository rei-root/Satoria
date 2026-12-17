"""Клиент Subsonic: токен входа, разбор адреса, экранирование запросов.

Требования задачи 019: R1, R2, R3, R7, R9, R10, R11, R15, R18.
"""

from __future__ import annotations

from conftest import cargo_test


def test_token_is_md5_of_password_and_salt(project_root):
    """Токен входа — md5 от пароля и соли (R1)."""
    cargo_test(project_root, "subsonic::tests::md5_matches_known_vectors")


def test_address_is_parsed_with_scheme_host_and_port(project_root):
    """Адрес сервера разбирается на схему, хост, порт и путь (R1, R15)."""
    cargo_test(project_root, "subsonic::tests::address_is_parsed")


def test_address_without_scheme_is_rejected(project_root):
    """Адрес без схемы и неизвестная схема — ошибка (R15)."""
    cargo_test(project_root, "subsonic::tests::address_without_scheme_is_rejected")


def test_query_values_are_escaped(project_root):
    """Значения запроса экранируются, кириллица не ломает адрес (R1)."""
    cargo_test(project_root, "subsonic::tests::query_values_are_escaped")


def test_ids_are_split_by_comma(project_root):
    """Список id разбирается по запятой — так приходят треки плейлиста и очереди (R2)."""
    cargo_test(project_root, "subsonic::tests::ids_are_split_by_comma")


def test_plain_http_warns_that_password_is_sent_open(project_root):
    """Соединение без шифрования помечается предупреждением (R15)."""
    cargo_test(project_root, "subsonic::tests::plain_http_warns_about_open_password")


def test_unsupported_format_is_asked_as_mp3(project_root):
    """Формат, который плеер не декодирует, запрашивается в mp3 (R18)."""
    cargo_test(project_root, "subsonic::tests::unsupported_format_is_asked_as_mp3")


def test_layout_keeps_server_folders(project_root):
    """Раскладка выгрузки повторяет путь на сервере (R10)."""
    cargo_test(project_root, "subsonic::tests::layout_keeps_server_folders")


def test_layout_refuses_to_leave_the_folder(project_root):
    """Путь с сервера не выводит файл за пределы папки выгрузки (R9)."""
    cargo_test(project_root, "subsonic::tests::layout_refuses_to_leave_the_folder")


def test_password_never_goes_into_settings(project_root):
    """Пароль сервера не попадает в файл настроек (R11)."""
    cargo_test(project_root, "subsonic::tests::password_never_goes_into_settings")


def test_settings_keep_server_address_and_login(project_root):
    """Адрес и логин сервера в настройках сохраняются (R11)."""
    cargo_test(project_root, "subsonic::tests::settings_keep_server_address_and_login")


def test_cache_limit_has_a_default_and_can_be_overridden(project_root):
    """Лимит кэша настраиваемый, по умолчанию два гигабайта (R7)."""
    cargo_test(project_root, "subsonic::tests::cache_limit_has_a_default_and_can_be_overridden")


def test_music_mode_offers_local_and_server(project_root):
    """В панели есть переключатель источника «Локально» / «Сервер» (R3)."""
    cargo_test(project_root, "app::tests::music_mode_offers_local_and_server")


def test_music_mode_is_restored_from_settings(project_root):
    """Выбранный источник переживает перезапуск (R3)."""
    cargo_test(project_root, "app::tests::music_mode_is_restored_from_settings")
