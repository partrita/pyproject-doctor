"""Small helpers used by the broken demo app."""


def slugify(text: str) -> str:
    return "-".join(text.strip().lower().split())
