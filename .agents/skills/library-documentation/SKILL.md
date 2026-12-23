---
name: library-documentation
description: Fetch upstream documentation when a task depends on this repository's library APIs, configuration, or version compatibility.
---

# Library Documentation

Use the package's own documentation to verify API choices for the requested task.
Open the relevant entry in [the library index](references/libraries.md).
Fetch only documentation needed for the current package or question.

## Versions

Check the version source that the index names.
Read the documentation of that version for implementation decisions.
Use the latest documentation for current capabilities and requested upgrade comparisons.
Change dependencies only when the requested work includes that change.

## Source Selection

Use the installed Blood toolchain for language and standard library questions. Its guides match the pinned version.
Use upstream source and release notes when the documentation does not answer the question.
State any unresolved behavior instead of inventing an interface.
Cite the specific documentation page when you explain an interface choice.

For DuckDB SQL, use the engine documentation in the index.
Check extension versions when extension behavior affects the answer.

## Index Maintenance

Use workspace source for local packages.
Update the index when you add, remove, or upgrade an external library.
Keep documentation as links. Do not copy manuals into this repository.
