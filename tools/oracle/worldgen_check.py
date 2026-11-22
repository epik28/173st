#!/usr/bin/env python3
"""Acceptance alias for the pinned WORLDGEN-001 native corpus check."""

import sys

from worldgen_corpus import main

if __name__ == "__main__":
    # The offline fixture check is the default; --check is accepted as a no-op
    # alias by this wrapper and is not passed to the corpus parser.
    raise SystemExit(main([arg for arg in sys.argv[1:] if arg != "--check"]))
