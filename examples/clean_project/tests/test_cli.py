import pytest

from clean_app import cli


class _Response:
    status_code = 204


def test_fetch_status(monkeypatch):
    monkeypatch.setattr(cli.requests, "get", lambda url, timeout: _Response())
    assert cli.fetch_status("https://example.com") == 204


def test_main_without_args(capsys):
    assert cli.main([]) == 2
    assert "usage" in capsys.readouterr().err


def test_main_with_url(monkeypatch, capsys):
    monkeypatch.setattr(cli, "fetch_status", lambda url: 200)
    assert cli.main(["https://example.com"]) == 0
    assert capsys.readouterr().out.strip() == "200"


@pytest.mark.parametrize("timeout", [5.0, 10.0])
def test_fetch_status_forwards_timeout(monkeypatch, timeout):
    seen = {}

    def fake_get(url, timeout):
        seen["timeout"] = timeout
        return _Response()

    monkeypatch.setattr(cli.requests, "get", fake_get)
    assert cli.fetch_status("https://example.com", timeout=timeout) == 204
    assert seen["timeout"] == timeout
