---
doc_type: tutorial
depends_on:
  - auth-session
---

# First session check

This exercise illustrates the two conditions in the [reference](session.md).

1. Inspect `IsValid` in the sample source.
2. Trace the expression with identity `demo` and flag `true`; it evaluates to true.
3. Trace it with identity `demo` and flag `false`; it evaluates to false.

You have now distinguished an identified user from a valid session.
