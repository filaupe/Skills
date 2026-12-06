---
doc_type: how-to
depends_on:
  - auth-session
code_refs:
  - src/Services/AuthService.cs
---

# Check a session

Use `AuthService.IsValid(identity, sessionValid)` with the identity and the supplied session validity flag. Accept the session only if the result is true. Consult the [contract](session.md) for the exact conditions.
