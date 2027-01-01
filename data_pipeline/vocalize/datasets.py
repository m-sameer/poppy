"""The model behind `vocalize.bin`, and the vowelled texts that measure it."""

from __future__ import annotations

from pathlib import Path

from data_pipeline.common.download import DatasetSpec, download_dataset

_REF = "e083579c03e489936200b69d792fd426bb576743"
_SHA256 = {
    "train": "f8ce279b6788f6a4fd756075a087616c36d7803de46e48938e81c7d79cfcfcb5",
    "val": "0fde23882c51fa41248324ff9a5e1cc2a921714389d7c3cba419fd5eeae9c710",
    "test": "4e851ff836f0a178abb15d9f4a8bcf92748b77cc0d67030d9fae2fbe698baa12",
}

SPLITS = {
    split: DatasetSpec(
        id=f"tashkeela-fadel-{split}",
        name=f"Tashkeela diacritization benchmark ({split})",
        lang="ar",
        url=f"https://raw.githubusercontent.com/AliOsm/arabic-text-diacritization/{_REF}/dataset/{split}.txt",
        filename=f"tashkeela-fadel/{split}.txt",
        license="MIT (benchmark); GPL-2.0 (Tashkeela corpus)",
        attribution="Fadel et al. 2019, from the Tashkeela corpus (Zerrouki and Balla 2017)",
        pinned_ref=_REF,
        sha256=sha256,
    )
    for split, sha256 in _SHA256.items()
}

_CATT = "fa4ecd09be963a8b9620d5d41c219146cd8f7b52"
# Modern news; the other splits are classical. Never compiled into a pack.
SPLITS["wikinews"] = DatasetSpec(
    id="wikinews-vowelled",
    name="WikiNews diacritization test set",
    lang="ar",
    url=f"https://raw.githubusercontent.com/abjadai/catt/{_CATT}/benchmarking/all_models_WikiNews_data/WikiNews_data_gt.txt",
    filename="wikinews/gt.txt",
    license="Apache-2.0",
    attribution="Darwish et al. 2017 (QCRI); copy from abjadai/catt",
    pinned_ref=_CATT,
    sha256="7639173c6e92365e9b0f623e813ecd793ca0dfc9c59c8480e64b0dcff6797711",
)

_ICHKIL = "ff8783fff6f6986929d8986983279d2f307d7bed"
ICHKIL = DatasetSpec(
    id="ichkil",
    name="Ichkil v0.3.0 (Arabic vowelling model)",
    lang="ar",
    url=f"https://huggingface.co/ichkil/ichkil/resolve/{_ICHKIL}/model.onnx",
    filename="ichkil/model.onnx",
    license="MIT",
    attribution="Maaouia BenHamed, ichkil/ichkil",
    pinned_ref=_ICHKIL,
    sha256="9779e1aca89cebc77a9b92037b7d700c422cdf6c3774d4883f4652f641f3f705",
)
ICHKIL_CONFIG = DatasetSpec(
    id="ichkil-config",
    name="Ichkil v0.3.0 vocabulary",
    lang="ar",
    url=f"https://huggingface.co/ichkil/ichkil/resolve/{_ICHKIL}/config.json",
    filename="ichkil/config.json",
    license="MIT",
    attribution="Maaouia BenHamed, ichkil/ichkil",
    pinned_ref=_ICHKIL,
    sha256="3d2621240e612d86cc483edeb84340f681b626b52eb992435e61b43e2b26731d",
)


def text(split: str) -> Path:
    return download_dataset(SPLITS[split]).path
