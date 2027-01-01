"""Works taken from arabiclexicon.hawramani.com, which states: "All texts belong to the public
domain." Each was checked on its own: only authors who died more than 70 years ago are listed.

Left out, because their authors or publishers still hold rights. Add one only with the holder's
written permission, and record it in `SPEC.md §9.1`:
  29 al-Barakatī (d. 1975), 43 Aḥmad al-Badawī (d. c. 1968), 44 Maududi (d. 1979),
  49 Sultan Qaboos Encyclopedia (1985), 35 and 36 Aḥmad Mukhtār ʿUmar, 37 al-Muʿjam al-Wasīṭ,
  45 al-Hilālī, 46 ʿĀʾisha ʿAbd al-Raḥmān, 47 al-Dawsarī.
Left out because Poppy has them already: 8 al-Ṣiḥāḥ, 9 Maqāyīs, 33 al-Mufradāt, 50 Lane.
"""

from __future__ import annotations

from typing import NamedTuple


class Book(NamedTuple):
    slug: str
    title: str
    author: str
    language: str = "ar"


BOOKS: dict[int, Book] = {
    3: Book("ibn-manzur-lisan-al-arab", "Lisān al-ʿArab", "Ibn Manẓūr, d. 1311"),
    4: Book("al-asmai-ishtiqaq-al-asma", "Ishtiqāq al-Asmāʾ", "al-Aṣmaʿī, d. 831"),
    5: Book("al-khalil-b-ahmad-al-farahidi-kitab-al-ain", "Kitāb al-ʿAyn", "al-Khalīl b. Aḥmad, d. 786"),
    6: Book("abu-ubayd-al-qasim-bin-salam-gharib-al-hadith", "Gharīb al-Ḥadīth", "Abū ʿUbayd, d. 838"),
    7: Book("ghulam-thalab-al-asharat-fi-gharib-al-lugha", "al-ʿAsharāt fī Gharīb al-Lugha", "Ghulām Thaʿlab, d. 957"),
    10: Book("ibn-sida-al-mursi-al-muhkam-wa-l-muhit-al-aazam", "al-Muḥkam wa-l-Muḥīṭ al-Aʿẓam", "Ibn Sīda, d. 1066"),
    11: Book("al-zamakhshari-asas-al-balagha", "Asās al-Balāgha", "al-Zamakhsharī, d. 1143"),
    12: Book("abu-musa-al-madini-al-majmu-al-mughith-fi-gharibay-al-quran-wa-l-hadith", "al-Majmūʿ al-Mughīth", "Abū Mūsā al-Madīnī, d. 1185"),
    13: Book("ibn-al-athir-al-jazari-al-nihaya-fi-gharib-al-hadith-wa-l-athar", "al-Nihāya fī Gharīb al-Ḥadīth", "Ibn al-Athīr, d. 1210"),
    14: Book("al-mutarrizi-al-mughrib-fi-tartib-al-murib", "al-Mughrib fī Tartīb al-Muʿrib", "al-Muṭarrizī, d. 1213"),
    15: Book("al-saghani-al-shawarid", "al-Shawārid", "al-Ṣaghānī, d. 1252"),
    16: Book("zayn-al-din-al-razi-mukhtar-al-sihah", "Mukhtār al-Ṣiḥāḥ", "Zayn al-Dīn al-Rāzī, d. 1266"),
    17: Book("ibn-malik-al-alfaz-al-mukhtalifa-fi-l-maani-al-mutalifa", "al-Alfāẓ al-Mukhtalifa", "Ibn Mālik, d. 1274"),
    18: Book("abu-hayyan-al-gharnati-tuhfat-al-arib-bi-ma-fi-l-quran-min-al-gharib", "Tuḥfat al-Arīb", "Abū Ḥayyān al-Gharnāṭī, d. 1344"),
    19: Book("al-fayyumi-al-misbah-al-munir-fi-gharib-al-sharh-al-kabir", "al-Miṣbāḥ al-Munīr", "al-Fayyūmī, d. 1368"),
    20: Book("al-sharif-al-jurjani-kitab-al-tarifat", "Kitāb al-Taʿrīfāt", "al-Sharīf al-Jurjānī, d. 1413"),
    21: Book("firuzabadi-al-qamus-al-muhit", "al-Qāmūs al-Muḥīṭ", "al-Fīrūzābādī, d. 1414"),
    22: Book("al-suyuti-mujam-maqalid-al-ulum-fi-l-hudud-wa-l-rusum", "Muʿjam Maqālīd al-ʿUlūm", "al-Suyūṭī, d. 1505"),
    23: Book("al-fattini-majma-bihar-al-anwar-fi-gharaib-al-tanzil-wa-lataif-al-akhbar", "Majmaʿ Biḥār al-Anwār", "al-Fattinī, d. 1578"),
    24: Book("al-munawi-al-tawqif-ala-muhimmat-al-taarif", "al-Tawqīf ʿalā Muhimmāt al-Taʿārīf", "al-Munāwī, d. 1622"),
    25: Book("ahmadnagari-dastur-al-ulama-or-jami-al-ulum-fi-istilahat-al-funun", "Dastūr al-ʿUlamāʾ", "Aḥmadnagarī, 18th century"),
    26: Book("al-tahanawi-kashshaf-is%e1%b9%adilahat-al-funun-wa-l-ulum", "Kashshāf Iṣṭilāḥāt al-Funūn", "al-Tahānawī, d. 1777"),
    27: Book("murtada-al-zabidi-taj-al-arus-fi-jawahir-al-qamus", "Tāj al-ʿArūs", "Murtaḍā al-Zabīdī, d. 1790"),
    28: Book("ibn-abi-thabit-al-lughawi-al-farq", "al-Farq", "Ibn Abī Thābit, 9th century"),
    30: Book("ibn-qutayba-al-dinawari-risalat-al-khatt-wa-l-qalam", "Risālat al-Khaṭṭ wa-l-Qalam", "Ibn Qutayba, d. 885"),
    31: Book("ibn-al-tustari-al-mudhakkar-wa-l-muannath", "al-Mudhakkar wa-l-Muʾannath", "Ibn al-Tustarī, d. 896"),
    32: Book("ibn-malik-al-itimad-fi-nazair-al-za-wa-l-dad", "al-Iʿtimād fī Naẓāʾir al-Ẓāʾ wa-l-Ḍād", "Ibn Mālik, d. 1274"),
    34: Book("supplement-aux-dictionnaires-arabes-by-reinhart-dozy", "Supplément aux dictionnaires arabes", "Reinhart Dozy, d. 1883"),
    38: Book("al-sahib-bin-abbad-al-muhit-fi-l-lugha", "al-Muḥīṭ fī l-Lugha", "al-Ṣāḥib b. ʿAbbād, d. c. 995"),
    39: Book("al-saghani-al-ubab-al-zakhir-wa-l-lubab-al-fakhir", "al-ʿUbāb al-Zākhir", "al-Ṣaghānī, d. 1252"),
    40: Book("hamiduddin-farahi-mufradat-al-quran", "Mufradāt al-Qurʾān", "Ḥamīd al-Dīn al-Farāhī, d. 1930"),
    41: Book("abdullah-ibn-abbas-gharib-al-quran-fi-shir-al-arab", "Gharīb al-Qurʾān fī Shiʿr al-ʿArab", "ʿAbdullāh b. ʿAbbās, d. 687"),
    42: Book("al-suyuti-al-muhadhdhib-fi-ma-waqaa-fi-l-quran-min-al-muarrab", "al-Muhadhdhab", "al-Suyūṭī, d. 1505"),
    48: Book("siddiq-hasan-khan-abjad-al-ulum", "Abjad al-ʿUlūm", "Ṣiddīq Ḥasan Khān, d. 1890"),
    51: Book("katip-celebi-haji-khalifa-kashf-al-zunun", "Kashf al-Ẓunūn", "Ḥājī Khalīfa, d. 1657"),
    52: Book("habib-anthony-salmone-an-advanced-learners-arabic-english-dictionary", "An Advanced Learner's Arabic-English Dictionary", "H. Anthony Salmoné, 1889"),
    53: Book("yaqut-al-hamawi-mujam-al-buldan", "Muʿjam al-Buldān", "Yāqūt al-Ḥamawī, d. 1229"),
}  # fmt: skip
