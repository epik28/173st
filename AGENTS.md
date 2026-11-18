# 173st agent entry point

Start with the role-neutral [agent README](docs/agent-readme.md), then follow
the role-specific instructions in this file's worktree copy and
[docs/workflow.md](docs/workflow.md). The task queue, not this file, defines
the current task.

This is an unofficial Rust reimplementation of Minecraft Java Edition Beta 1.7.3.
The original client is the behavioral reference. Local game files are inputs for
read-only research and must never be committed or distributed.

## What exists now

The repository has a Rust core for Java-compatible RNG, NBT/McRegion and saved
world data, block geometry and edits, selected lighting, items/inventory/crafting,
health and survival callbacks, and bounded water simulation/movement. The viewer
loads a selected save, renders a fixed spawn-centered 5×5 chunk area, and provides
a main menu, movement, selected block interactions, inventory and crafting UI.

This is a partial implementation. On `main`, the current estimate is about 50%
in `docs/completion-estimate.md`; other worktrees may be ahead or behind. Full
world generation and streaming, complete
save writing, full block/entity/fluid/weather behavior, complete visual/audio
parity, and multiplayer are not done. Weather currently has a native-checked
core model but is not connected to the game loop. Known lighting discrepancies
remain tracked in `docs/tasks/LIGHT-UPDATE-002.md`; do not claim the user's
shadow issue is fixed without a matching interactive reproduction.

## Before working

1. Run `pwd`, `git status --short --branch`, and
   `python3 tools/agent_session.py status`. Work only in the assigned worktree
   and branch.
2. Read `docs/project-requirements.md`, `docs/workflow.md`,
   `docs/progress.md`, `docs/completion-estimate.md`, and
   `docs/tasks/queue.json`.
3. Ask the queue for the current task; never rely on an old task name in these
   instructions:
   `python3 tools/tasks.py next codex` or `python3 tools/tasks.py next agy`.
4. Read the returned task card and all contracts/fixtures it names. Check the
   peer role's committed status through the queue; do not infer it from a stale
   file in this worktree.
5. Start the session for your role if it is free:
   `python3 tools/agent_session.py start codex` or `... start agy`.
   If already occupied, verify you own that session and resume it; never clear
   another agent's session.

As of 2026-11-18, the queue reports Codex resuming
`LIGHT-UPDATE-002-C01` (native investigation of the edit-shadow regression)
and agy taking `MENU-PARITY-001-A01` (native main-menu presentation). Treat this
only as a snapshot; the queue is authoritative.

## Roles and handoff

- **Codex** owns independent Java oracles, parity runners, review, integration,
  overall progress and `main`.
- **agy** owns the assigned Rust implementation in `crates/beta-core/src/`
  and its examples. It reports implementation details in
  `docs/handoffs/agy.md`.
- Each role works in its own Git worktree and commits its own task. Do not edit
  the peer worktree, move its branch, or consume its uncommitted files.
- Only the task owner edits its role status JSON. Codex updates shared progress
  and accepts integration. Confirm shared API, fixture, dependency, workspace,
  and lockfile changes with Codex before an implementation depends on them.
- Follow the model, tools and concurrency explicitly assigned for the task.
  Do not spawn or delegate agents unless the current user request and system
  instructions explicitly permit it.

## Evidence and completion

Use the original pinned client for behavioral claims. Keep fixtures independent
of the Rust implementation. Do not loosen comparisons to make code pass.
Distinguish `pass`, `fail`, `skip`, `error` and
`not_implemented`; a missing JAR or oracle is not a pass. Unit tests establish
only the tested component, not game-loop integration or visual parity.

Run relevant targeted checks and, for broad changes, `python3 tools/check.py`.
Record the exact commands, results, commit, files, limitations and next step in
your role handoff. Commit completed work. Update the readiness estimate only
when verified gameplay capability changes; tests, documentation and commits
alone do not increase it. Push only according to the user's current checkpoint
instruction and after checking the published baseline.

Do not alter or play in the user's source save or Prism instance. Use the
disposable copies under ignored `artifacts/`. Never commit local JARs, extracted
assets, saves, credentials, or secrets. Reply to the user in Russian.
