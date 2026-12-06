---
id: auth-session
aliases:
  - autenticação
  - authentication
  - sessão do usuário
depends_on:
  - user-identity
code_refs:
  - src/Services/AuthService.cs
doc_type: reference
---

# Session contract

The example service returns `true` only when the provided identity is nonempty and the supplied validity flag is true. See [identity](identity.md) for the conceptual distinction. This is a synthetic contract, not a production security implementation.
