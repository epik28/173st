# Agent README

This guide is for Codex, agy, and other coding agents working on 173st. It
explains the project and the expected task cycle. Repository policy lives in
`AGENTS.md`; collaboration details and file ownership live in
[`workflow.md`](workflow.md). A task's contract and acceptance checks live in
its card under [`tasks/`](tasks/).

## Project and current state

173st is an independent Rust reimplementation of Minecraft Java Edition Beta
1.7.3. The original pinned client is the behavioral reference. The goal is to
match its behavior and appearance while improving performance without changing
gameplay. Do not add behavior from later Minecraft versions unless the user
asks for it.

The main branch currently contains a partial client: Java-compatible core
primitives, reading Beta NBT/McRegion saves and chunks, a menu and save
selection, a wgpu viewer of a bounded spawn-centered 5×5 chunk area, movement,
some block interactions, inventory and crafting, and selected survival,
lighting, and water behavior. This is not yet a complete game. World
generation and streaming, complete save writing, broad block/entity support,
full weather and fluid behavior, complete audio/visual parity, and networking
remain incomplete. Read [`progress.md`](progress.md) and
[`completion-estimate.md`](completion-estimate.md) before making claims.

Worktrees can be at different revisions. On 2026-11-18 the estimates were
approximately 50% on `main`, 53% on `codex/verification`, and 36% on
`agy/development`. These are snapshots, not goals or guarantees. A commit in
one worktree is not available to another until integrated. Use the exact
revisions printed by the task queue.

## Repository layout

| Path | Purpose |
| --- | --- |
| `crates/beta-core/` | Rust game/data behavior and bounded simulation |
| `crates/beta-view/` | Scene and rendering data |
| `crates/beta-viewer/` | Interactive client, UI and adapters |
| `tools/oracle/` | Independent adapters that query the pinned original client |
| `tools/parity/` | Inputs, runners and exact comparison reports |
| `tests/fixtures/` | Frozen evidence and regression inputs |
| `docs/tasks/` | Work queue, contracts and task acceptance criteria |
| `docs/handoffs/` | Per-role implementation and review records |
| `config/local.toml` | Local-only game/resource paths; do not commit it |

Typical local layout has three worktrees under a common directory: `main/`,
`codex/` on `codex/verification`, and `agy/` on `agy/development`. Worktree
paths can differ on another machine. Always run Git commands from the assigned
worktree. Do not put two agents in the same checkout.

## Start the assigned task

First verify where you are and whether the tree has someone else's changes:

```sh
pwd
git status --short --branch
python3 tools/agent_session.py status
```

Read these project sources before coding:

1. `AGENTS.md` and `docs/workflow.md` for rules and ownership.
2. `docs/project-requirements.md` and `docs/parity-testing.md` for target
   behavior and evidence standards.
3. `docs/progress.md` and `docs/completion-estimate.md` for accepted state and
   open limitations.
4. `docs/tasks/queue.json`, the role index (`docs/tasks/CODEX.md` or
   `docs/tasks/AGY.md`), and the exact card returned by the queue.

Ask the queue what your role should do now:

```sh
python3 tools/tasks.py next codex
# or
python3 tools/tasks.py next agy
```

As of the 2026-11-18 queue snapshot, Codex resumes
`LIGHT-UPDATE-002-C01` (investigate the edit-shadow regression), and agy works
on `MENU-PARITY-001-A01` (match the original main-menu presentation). The
queue output is authoritative if it differs from this example.

Check the session status. If your role is free and the branch is correct, start
it with `python3 tools/agent_session.py start codex` or `start agy`. If a
session is already marked active, resume only when it is yours. Never clear a
peer's session or switch a branch to make the command pass.

## Work by role

**Codex** builds independent native Java evidence and parity tools, reviews
agy's commits, performs integration checks, maintains overall progress, and
integrates accepted work into `main`. It owns `tools/oracle/`, `tools/parity/`,
`tests/python/`, `docs/handoffs/codex.md`, and
`docs/tasks/status/codex.json`. Codex does not edit agy's status file or use
uncommitted files from agy's worktree.

**agy** implements the assigned Rust behavior, usually in
`crates/beta-core/src/` and its examples. It owns `docs/handoffs/agy.md` and
`docs/tasks/status/agy.json`. It does not edit Codex's oracle, fixtures, queue,
contracts, status, or shared workspace configuration unless the task contract
and Codex explicitly allow it.

The role names are queue labels; they do not determine which model an agent
uses. Follow the model and tools explicitly specified for the current task.
Do not delegate or spawn more agents unless the current instructions explicitly
authorize that.

## Behavioral evidence

- Treat the pinned original Beta 1.7.3 client as the authority. Wikis and other
  implementations are useful research references, not ground truth.
- Keep the oracle independent of the Rust implementation. Freeze original
  output as a fixture, record source/JAR hashes, and compare ordered observable
  state, including raw floating-point bits where the card requires it.
- Run both sides for a parity claim. Missing JAR, missing adapter, or skipped
  execution is not a pass. Report `pass`, `fail`, `skip`, `error`, and
  `not_implemented` distinctly.
- A unit test for a helper does not prove that the feature is connected to the
  viewer/game loop. A successful build does not establish gameplay or visual
  parity. Say exactly what was covered and what remains open.
- Do not weaken a native expectation to make Rust pass. If evidence suggests
  the oracle is wrong, preserve the failing input/output and review the
  original method before changing the fixture.

## Checks, commits, and reporting

Use targeted checks while developing. The broad offline workspace check is:

```sh
python3 tools/doctor.py
python3 tools/check.py
```

Run any strict parity command required by the task card separately; the
workspace check does not imply that every parity group ran. Build the viewer
with `cargo run --locked --offline -p beta-viewer` when the task needs an
interactive check and local assets are configured. Respect the user's requested
window system and use disposable copies under ignored `artifacts/`.

Before finishing a card:

1. Re-read the diff and run `git diff --check` plus the required checks.
2. Update only your role's status JSON with factual evidence.
3. Add the task, commit SHA, changed files, exact commands/results, limitations,
   and next step to your role handoff.
4. Commit the completed work. Codex then reviews and accepts the exact commit;
   agy's completion message alone is not acceptance.
5. When the queue has no available work, the tree is clean, and you own the
   active session, run `python3 tools/agent_session.py finish <role>`.

Only Codex updates shared progress and the completion estimate at integration.
Increase the estimate only for verified gameplay capability, not for tests,
documentation, or commits. Push at the checkpoint requested by the user, after
checking the last published baseline. Never commit local JARs, extracted game
assets, saves, credentials, or secrets. Do not edit or play in the user's
original save or Prism instance.

## Agent handoff format

Reply in Russian. State the result first, then include:

- task ID and commit SHA;
- files changed and why;
- exact checks and whether they passed, failed, or were skipped;
- what the evidence proves and what it does not prove;
- open mismatches or limitations;
- next task from the queue and the overall readiness estimate when a package
  changes gameplay capability.
