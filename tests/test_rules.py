import re

from pyproject_doctor.rules import RULES, RULES_BY_ID, RULES_BY_NAME, SEVERITIES, lookup_rule


def test_rule_ids_and_names_are_unique():
    ids = [rule.id for rule in RULES]
    names = [rule.name for rule in RULES]
    assert len(ids) == len(set(ids))
    assert len(names) == len(set(names))
    assert len(RULES) == 48


def test_rule_id_format_and_severity():
    for rule in RULES:
        assert re.match(r"^PDC\d{3}$", rule.id), rule.id
        assert rule.severity in SEVERITIES
        assert rule.title
        assert rule.description


def test_registry_lookups():
    assert RULES_BY_ID["PDC101"].name == "missing-pyproject"
    assert RULES_BY_NAME["missing-pyproject"].id == "PDC101"
    assert lookup_rule("pdc107") is RULES_BY_ID["PDC107"]
    assert lookup_rule("readme-too-short") is RULES_BY_ID["PDC110"]
    assert lookup_rule("PDC999") is None
    assert lookup_rule("no-such-rule") is None
    assert lookup_rule("") is None


def test_all_rule_groups_present():
    prefixes = {rule.id[:4] for rule in RULES}
    assert prefixes == {"PDC1", "PDC2", "PDC3", "PDC4", "PDC5"}
