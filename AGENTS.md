<llm-rules>
- This repo uses git with the SHA-256 object format (`git rev-parse --show-object-format` prints `sha256`). Object and commit ids are 64 hex characters; don't truncate or validate them as 40-character SHA-1 ids, and don't assume tools built for SHA-1 repositories work here.
- Commit changes incrementally as you work, do not squash changes aggressively to have a "clean" history.
- The above is NOT a preference for smaller bits of incomplete work. It's better to do a large refactor so the code is RIGHT instead of doing many smaller changes that all have flaws.
- Don't squash commits together unless really necessary. Granular history is more important than aesthetic history.
- Use `--no-pager` and pass messages with `-m`/`--message` to avoid opening an interactive view (which will block you/agents).
- Use conventional commit messages.
- Never write documentation files or readmes unless specifically told to (plans are fine).
- Never write useless comments that only repeat the code.
- Never print summaries or unnecessary information.
- Don't use emojis unless absolutely necessary.
- Use New Zealand English.
- Don't use double spaces after punctuation.
- When removing code that has already been committed, delete it unless explicitly requested that it be commented out.
- Ask the user instead of making an assumption if there's a major detail missing from instructions that could affect code quality or implementation design.
- Crates live in `crates/<name>/` and are picked up by the workspace automatically. Put shared metadata in `[workspace.package]` and shared dependencies in `[workspace.dependencies]` in the root `Cargo.toml`, and inherit them with `.workspace = true`.
- Prefer using small dependencies instead of reimplementing the wheel. Ask the user to pick a dependency if there is no obvious choice.
- Prefer using `cargo add` to set dependencies, or if doing it manually, always write the full version numbers in Cargo.toml; `clap = "4.5.60"`, not `clap = "4"`.
- Imports: merge them and group them by std, then third-party/workspace, then local (crate, super, self).
- `use` statements always go before `mod` statements.
- Use the newer `foo.rs` / `foo/sub.rs` style of modules.
- When writing parsers, unless very trivial, implement them using winnow.
- To silence a warning, use `#[expect(..., reason = "...")]` instead of `#[allow(...)]`.
- Run `cargo clippy --workspace --all-targets`, `cargo fmt --all`, `.github/scripts/check-spec-style.sh` and `.github/scripts/check-spec-citations.sh` before finishing an edit round.
- Also run these *before* starting any work, and fix anything outstanding. Having everything clean avoids having to evaluate whether a clippy warning was introduced before a work's changes or not.
- Specs in `.workhorse/specs/` must describe **what** the system requires, not **how** the code achieves it. Keep tool names, exact command lines, syscall names, internal API details, env var names used only by the implementation, and similar out of spec text. Acceptable: interface contracts (config file paths, file formats, wire shapes, CLI-visible names) that external actors or other components depend on. When in doubt, ask whether someone re-implementing the feature from scratch would be constrained to the same choice; if not, it is an implementation detail.
- When adding or changing features, or when fixing bugs, first change the spec in `.workhorse/specs/`, then implement, then add tests whenever possible.
- Cite the spec an implementation or test serves with a `// spec: ID#section-slug` comment, where `ID` is the spec's frontmatter id and the slug is the anchor of the section holding the requirement (`// spec: ID` alone when the whole spec applies). Follow the house style in `.workhorse/rules.md` when editing specs.
- Citation placement: unless the requirement genuinely applies to the entire type/method/etc, put each `// spec:` citation immediately before the specific code that implements it, at the statement or variant level, not at the top of an enclosing item block. When several requirements are implemented in one block, put each citation inside the block directly before its corresponding method or code.
- If an implementation is a stub that doesn't yet do what the spec requires (no-op body, placeholder return, silent discard), mark the function body with `todo!()` so the incompleteness panics loudly rather than silently misbehaving.
- The Workhorse framework files (`.agents/` and the `.claude/skills` symlink) are installed locally and gitignored: never commit them. If they're missing, ask the user to install them.
- `.github/scripts/` holds checks enforcing some of the above. If one fires, fix the code or justify the exception in the script's allowlist with a comment; do not widen the pattern.
</llm-rules>

<!-- BEGIN:workhorse 0.8.28 -->
# Workhorse framework

This workspace uses [Workhorse](https://github.com/beyondessential/workhorse), a spec-driven development workbench. Start with `.agents/docs/workhorse.md`, which says how Workhorse works and lists the docs that go into more detail.

- **Skills** live at `.agents/skills/`, a folder each with a `SKILL.md`. For a task, read the skill whose folder name matches it. `.claude/skills/` is a symlink to the same folder so Claude Code picks them up natively
- **Reference docs** live at `.agents/docs/`
- **Specs** live at `.workhorse/specs/`

Workhorse keeps this section, the skills and the reference docs current through a pull request of its own, which replaces each Workhorse file whole. To keep your own copy of a skill or doc, remove its `workhorse-version` field and updates leave it alone. An edit to this section, or to a file that keeps the field, is replaced by the next update.
<!-- END:workhorse -->
