"""README.md dynamic content generators for Poppy.

Import these functions from cog blocks in README.md to keep inline comments minimal.
"""

from .pack_stats import build_pack_stats_table
from .licenses import build_licenses_table
from .badges import build_badges, build_supported_langs
from .performance import build_performance_table
from .sync import check_readme_sync, generate_full_readme

__all__ = [
    "build_pack_stats_table",
    "build_licenses_table",
    "build_badges",
    "build_supported_langs",
    "build_performance_table",
    "check_readme_sync",
    "generate_full_readme",
]
