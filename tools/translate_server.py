#!/usr/bin/env python3
"""Run the page's glue.py outside the browser, for tools/test_lessons.mjs.

    python tools/translate_server.py COBOL2RUST_CHECKOUT

Reads one JSON object per line, {"src", "ast", "ast_plain"}, and answers
each with one line: what glue.translate returns.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path[:0] = [os.path.abspath(sys.argv[1]), os.path.join(os.path.dirname(HERE), "site")]
import glue  # noqa: E402

for line in sys.stdin:
    print(json.dumps(glue.translate(**json.loads(line))), flush=True)
