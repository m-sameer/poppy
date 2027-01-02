"""The tables of README.md."""

from readme_gen.data import LANGUAGES, dictionaries, manifests

# Upper estimates of `./scripts/check-latency.sh` on an Apple M1 Pro, 2027-01-02: the slowest
# single word of the language, and a sentence of 128 words.
LATENCY = {
    "ar": ("0.04 ms", "7.4 ms"),
    "de": ("0.07 ms", "2.2 ms"),
    "fa": ("0.01 ms", "6.0 ms"),
}


def build_packs_table() -> str:
    """What each language pack holds, and how fast it answers."""
    lines = [
        "| Language | Words | Inflected forms | Origins | Examples | Size | One word | 128 words |",
        "| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
    ]
    for code, manifest in manifests().items():
        counts = manifest["counts"]
        size = manifest["total_bytes"] / (1024 * 1024)
        word, sentence = LATENCY[code]
        lines.append(
            f"| **{LANGUAGES[code]}** | {counts['lemmas']:,} | {counts['morph_forms']:,} "
            f"| {counts['etymologies']:,} | {counts['literary_examples']:,} "
            f"| {size:.0f} MB | {word} | {sentence} |"
        )
    return "\n".join(lines)


def build_dictionaries_table() -> str:
    """Every dictionary that can be downloaded."""
    lines = [
        "| Dictionary | Author | About | License |",
        "| :--- | :--- | :--- | :--- |",
    ]
    for item in dictionaries():
        meta = item["meta"]
        lines.append(
            f"| [{meta['title']}]({meta['url']}) | {meta['author']} "
            f"| {item['summary']} | {meta['license']} |"
        )
    return "\n".join(lines)


def build_licenses_table() -> str:
    """The datasets in each language pack, with their licenses."""
    lines = ["| Language | Datasets | Licenses |", "| :--- | :--- | :--- |"]
    for code, manifest in manifests().items():
        names = ", ".join(dataset["name"] for dataset in manifest["datasets"])
        lines.append(f"| **{LANGUAGES[code]}** | {names} | {manifest['licenses_summary']} |")
    return "\n".join(lines)
