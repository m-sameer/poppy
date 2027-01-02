"""The badges under the README header, in the colours of the apps."""

from readme_gen.data import LANGUAGES, dictionaries, golden_count

REPO = "https://github.com/m-sameer/poppy"


def _badge(label: str, value: str, color: str) -> str:
    source = (
        f"https://img.shields.io/badge/{label.replace(' ', '_')}-{value.replace(' ', '_')}-{color}"
    )
    return f'  <img src="{source}" alt="{label}: {value}" />'


def build_badges() -> str:
    """Generate the badges for the README header."""
    return "\n".join(
        [
            '<p align="center">',
            f'  <a href="{REPO}/actions/workflows/ci.yml">'
            f'<img src="{REPO}/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>',
            _badge("languages", str(len(LANGUAGES)), "800000"),
            _badge("dictionaries", str(len(dictionaries())), "800000"),
            _badge("golden tests", str(golden_count()), "76542E"),
            _badge("license", "GPL v3+", "1E1C19"),
            "</p>",
        ]
    )
