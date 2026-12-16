"""Клиент Subsonic: токен входа, разбор адреса, экранирование запросов.

Требования задачи 019: R1, R15.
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
    """Список id разбирается по запятой — так приходят треки плейлиста и очереди (R4, R6)."""
    cargo_test(project_root, "subsonic::tests::ids_are_split_by_comma")


def test_plain_http_warns_that_password_is_sent_open(project_root):
    """Соединение без шифрования помечается предупреждением (R15)."""
    cargo_test(project_root, "subsonic::tests::plain_http_warns_about_open_password")
