# Navigation examples

- [Small project](small-project/docs/README.md): a flat index with four documents.
- [Larger project](large-project/docs/README.md): an area-based index with 45 synthetic documents; only the relevant area's index needs to be read.
- [Metadata project](metadata-project/docs/README.md): declared aliases, document dependencies, and code references.

The data are fictional fixtures generated for retrieval benchmarks. Examples remain outside the installed package to avoid expanding skill context. No real company documentation was used. Existing multilingual catalog headings and aliases intentionally remain as compatibility and historical reproduction fixtures.

Validate from the source repository root:

```powershell
cargo run --locked -- validate --force --root examples/doc-atlas/small-project
cargo run --locked -- validate --force --root examples/doc-atlas/large-project
cargo run --locked -- validate --force --root examples/doc-atlas/metadata-project
```
