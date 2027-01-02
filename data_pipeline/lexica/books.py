"""Arabic dictionaries taken from the Shamela library, by Shamela number.

Only works whose authors died more than 70 years ago are listed, so the texts are in the public
domain. Modern editors' footnotes are not used. Left out although Shamela has them:

- Modern works: al-Muʿjam al-Wasīṭ, Aḥmad Mukhtār ʿUmar, al-Barakatī (d. 1975), Qalʿajī, Jabal.
  Add one only with written permission of whoever holds the rights.
- 5186, Dozy: the text is a modern Arabic translation. 1485, 6493: modern rearrangements.
- Works arranged by subject (al-Mukhaṣṣaṣ, Fiqh al-Lugha): they have no headwords to look up.
"""

from __future__ import annotations

from typing import NamedTuple


class Book(NamedTuple):
    title: str
    author: str
    # How entries are marked; see `segment.py`.
    layout: str
    # What it covers, shown in the catalogue.
    kind: str
    # Arranged by root throughout, so a heading that is not one belongs to the introduction.
    roots_only: bool = False


BOOKS: dict[int, Book] = {
    # Dictionaries of the whole language
    1459: Book("Kitāb al-ʿAyn", "al-Khalīl b. Aḥmad, d. 786", "line", "General dictionary"),
    2504: Book("Jamharat al-Lugha", "Ibn Durayd, d. 933", "bracket", "General dictionary"),
    2503: Book("Tahdhīb al-Lugha", "al-Azharī, d. 980", "line", "General dictionary"),
    78: Book("al-Muḥīṭ fī l-Lugha", "al-Ṣāḥib b. ʿAbbād, d. 995", "line", "General dictionary"),
    3304: Book("Mujmal al-Lugha", "Ibn Fāris, d. 1004", "line", "General dictionary"),
    3498: Book("al-Muḥkam wa-l-Muḥīṭ al-Aʿẓam", "Ibn Sīda, d. 1066", "heading", "General dictionary", True),
    5737: Book("Asās al-Balāgha", "al-Zamakhsharī, d. 1143", "heading", "General dictionary", True),
    6064: Book("Shams al-ʿUlūm", "Nashwān al-Ḥimyarī, d. 1178", "heading", "General dictionary"),
    732: Book("al-ʿUbāb al-Zākhir", "al-Ṣaghānī, d. 1252", "heading", "General dictionary", True),
    5506: Book("al-Takmila wa-l-Dhayl wa-l-Ṣila", "al-Ṣaghānī, d. 1252", "heading", "General dictionary", True),
    6072: Book("al-Shawārid", "al-Ṣaghānī, d. 1252", "paren", "General dictionary"),
    6059: Book("Mukhtār al-Ṣiḥāḥ", "Zayn al-Dīn al-Rāzī, d. 1268", "heading", "General dictionary", True),
    1462: Book("Lisān al-ʿArab", "Ibn Manẓūr, d. 1311", "line", "General dictionary"),
    2558: Book("al-Qāmūs al-Muḥīṭ", "al-Fīrūzābādī, d. 1414", "qamus", "General dictionary"),
    2502: Book("Tāj al-ʿArūs", "Murtaḍā al-Zabīdī, d. 1790", "heading", "General dictionary", True),
    6546: Book("Muʿjam Matn al-Lugha", "Aḥmad Riḍā, d. 1953", "letters", "General dictionary"),
    8496: Book("Muʿjam Taymūr al-Kabīr", "Aḥmad Taymūr, d. 1930", "heading", "Colloquial Egyptian"),
    # Words of the Quran
    6106: Book("Masāʾil Nāfiʿ b. al-Azraq", "ʿAbdullāh b. ʿAbbās, d. 687", "heading", "Words of the Quran"),
    4963: Book("Tuḥfat al-Arīb", "Abū Ḥayyān al-Gharnāṭī, d. 1344", "heading", "Words of the Quran", True),
    6218: Book("al-Muhadhdhab", "al-Suyūṭī, d. 1505", "paren", "Words of the Quran"),
    8044: Book("Mufradāt al-Qurʾān", "Ḥamīd al-Dīn al-Farāhī, d. 1930", "heading", "Words of the Quran"),
    # Words of Hadith
    1186: Book("Gharīb al-Ḥadīth", "Abū ʿUbayd, d. 838", "heading", "Words of Hadith", True),
    4875: Book("Gharīb al-Ḥadīth (al-Ḥarbī)", "Ibrāhīm al-Ḥarbī, d. 898", "heading", "Words of Hadith", True),
    5232: Book("al-Gharībayn fī l-Qurʾān wa-l-Ḥadīth", "Abū ʿUbayd al-Harawī, d. 1011", "heading", "Words of Hadith", True),
    6861: Book("Majmaʿ al-Gharāʾib", "ʿAbd al-Ghāfir al-Fārisī, d. 1135", "heading", "Words of Hadith", True),
    2498: Book("al-Fāʾiq fī Gharīb al-Ḥadīth", "al-Zamakhsharī, d. 1143", "bare", "Words of Hadith"),
    3846: Book("Mashāriq al-Anwār", "al-Qāḍī ʿIyāḍ, d. 1149", "heading", "Words of Hadith", True),
    5305: Book("al-Majmūʿ al-Mughīth", "Abū Mūsā al-Madīnī, d. 1185", "heading", "Words of Hadith", True),
    6151: Book("al-Nihāya fī Gharīb al-Ḥadīth", "Ibn al-Athīr, d. 1210", "heading", "Words of Hadith", True),
    4992: Book("Majmaʿ Biḥār al-Anwār", "al-Fattinī, d. 1578", "heading", "Words of Hadith", True),
    # Words of law
    2082: Book("Ṭilbat al-Ṭalaba", "Abū Ḥafṣ al-Nasafī, d. 1142", "paren", "Words of law books"),
    2990: Book("al-Mughrib fī Tartīb al-Muʿrib", "al-Muṭarrizī, d. 1213", "paren", "Words of law books"),
    4518: Book("al-Miṣbāḥ al-Munīr", "al-Fayyūmī, d. 1368", "heading", "Words of law books", True),
    # Technical terms
    2570: Book("al-Taʿrīfāt", "al-Sharīf al-Jurjānī, d. 1413", "term", "Technical terms"),
    2508: Book("Muʿjam Maqālīd al-ʿUlūm", "al-Suyūṭī, d. 1505", "term", "Technical terms"),
    3879: Book("al-Tawqīf ʿalā Muhimmāt al-Taʿārīf", "al-Munāwī, d. 1622", "heading", "Technical terms"),
    2506: Book("al-Kulliyyāt", "Abū l-Baqāʾ al-Kafawī, d. 1683", "term", "Technical terms"),
    2507: Book("Dastūr al-ʿUlamāʾ", "Aḥmadnagarī, 18th century", "term", "Technical terms"),
    1649: Book("Kashshāf Iṣṭilāḥāt al-Funūn", "al-Tahānawī, d. 1777", "term", "Technical terms"),
    # Opposites, homonyms, places
    5288: Book("al-Aḍdād", "Ibn al-Anbārī, d. 940", "heading", "Words with two opposite meanings"),
    7416: Book("al-Munajjad fī l-Lugha", "Kurāʿ al-Naml, d. 922", "heading", "Words with several meanings"),
    4395: Book("Muʿjam Mā Istaʿjam", "al-Bakrī, d. 1094", "heading", "Places"),
    6159: Book("Muʿjam al-Buldān", "Yāqūt al-Ḥamawī, d. 1229", "heading", "Places"),
    4298: Book("Marāṣid al-Iṭṭilāʿ", "Ṣafī al-Dīn al-Baghdādī, d. 1338", "heading", "Places"),
}  # fmt: skip
