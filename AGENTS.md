# Notes for agents working on droidfacker

Every agent (Antigravity, Claude Code, subagents, Codex, others) reads this file before changing anything.
It defines where development documents and observations live, how every change must be recorded, how multiple
agents coordinate without losing work, and the rules that a new session gets wrong without being told.

## Read first

| What | Where | Use it for |
| :--- | :--- | :--- |
| Change record | [CHANGELOG.md](CHANGELOG.md) | What changed recently, why, and what was verified. Read the newest entries first. |
| Architecture & design | [docs/design.md](docs/design.md) | Scope, Phase 1/2/3 roadmap, crate responsibilities, `df-prop` invariants, threat model vs `droidtells`. |
| Dev environment & device facts | [docs/notes/environment.md](docs/notes/environment.md) | Host toolchain (Windows, Rust, NDK, Docker), AVD platform & SUSFS notes, real-device baseline reference traits. Always check here before re-probing the host or devices. |
| Reference projects research | [docs/notes/reference-projects.md](docs/notes/reference-projects.md) | Findings extracted from `device_faker`, `resetprop-rs`, `sensitive-props`, `Duck-ToolBox` — what we adopt and what we deliberately reject. |
| Overview & layout | [README.md](README.md) | High-level summary, crate table, roadmap. |
| Device profiles | `profiles/*.toml` | Coherent real-device TOML profiles (full partition metadata, matched to target Android API levels). |
| Counterpart repos (sibling workspaces) | `../droidtells`, `../avd-kernelsu-x86_64` | Detection rules/signals we counter (`droidtells`) and AVD LKM/SUSFS root platform (`avd-kernelsu-x86_64`). |

Also run `git log --oneline -15` once git is initialized to see what landed since the newest changelog entry.

If a document and the code disagree, the code is the current state; update the document in the same change
and note it in `CHANGELOG.md`.

## Record every change and measured fact

- **Every committed change gets an entry in [CHANGELOG.md](CHANGELOG.md) in the same branch before merging**:
  code, profiles, module scripts, build scripts, CI, docs, and architecture decisions. A change without a
  changelog entry is not done.
- **Changelog format**: newest date first; under the date, one `###` entry per change with **What**, **Why**,
  **Where** (paths or crates), **Verified** (exact commands run and their outcomes), and **Follow-ups** if any.
  Name the branch; commit hashes live in git and need not be copied.
- **Measured facts go into `docs/notes/`, not only into chat or `CHANGELOG.md`**:
  - Host toolchain changes (installed Rust version/targets, NDK version chosen, Docker image/build notes) →
    [docs/notes/environment.md](docs/notes/environment.md).
  - Real-device traits, partition layouts, AVD runtime behavior (e.g., API 36.0 `post-fs-data` vs `service`
    timing, `libndk_translation.so` behavior, SUSFS ioctl/procfs results, `droidtells` before/after scores) →
    [docs/notes/environment.md](docs/notes/environment.md) or a dedicated topic note under `docs/notes/`.
  - Never make the next agent re-investigate something already measured!

## Working with several agents

- **One branch and one git worktree per agent.** Never edit the main checkout directly from a parallel worker,
  and never let two agents edit the same files concurrently. The coordinator assigns crate/file ownership
  before dispatching.
- **Subagents** either add their own `CHANGELOG.md` entry and `docs/notes/` updates inside their branch, or
  return the exact entry text, measured facts, and touched file list to the coordinator, who records them
  before merging.
- **Changelog / note conflicts** between branches are resolved by keeping **both** entries/facts.
- **Hand-back reports** must state: files touched, commits, commands run with actual results, new facts
  recorded in `docs/notes/`, and anything skipped or unverified. The coordinator re-runs key verification
  checks before merging.
- Before finishing, leave no stray processes (`emulator`, `qemu`, orphaned `adb` servers) and no uncommitted
  files in the worktree.

## Scope & architecture guardrails

- **Pure on-device KernelSU / Magisk module**: Do not rely on host-side emulator wrapper scripts or emulator
  console injection to fake signals; all spoofing must run inside the Android guest.
- **Dual-ABI (`arm64-v8a` + `x86_64`) and 16 KB page-size safe**: Every Android binary and `.so` must build
  for both `aarch64-linux-android` and `x86_64-linux-android` with `-Wl,-z,max-page-size=16384`.
- **Rust Cargo workspace first**: Core logic lives in clean Rust crates compiled into `droidfackerd` (CLI +
  structured JSON output) and `df-zygisk` (Zygisk v4 cdylib). WebUI is deferred to Phase 3 and must consume
  `droidfackerd`'s JSON contracts.
- **No COW property areas and no `libc` property hooks**: Property spoofing is performed cleanly in
  `post-fs-data` directly on `/dev/__properties__/` (plus `appcompat_override/`) via pristine arena rebuild
  so all four read paths (`Build.*`, libc, raw `mmap`, `getprop`) agree and `spoof_traces` stays silent.
- **No keyboxes or hardware attestation forgery**: Out of scope.
- **Never edit `../droidtells` or `../avd-kernelsu-x86_64`** from `droidfacker` tasks unless the maintainer
  explicitly asks.

## Ask the maintainer first

Approval for one action does not carry over to the next.

- **Touching any real physical phone** (installs, root reads, dumps, scans) or committing real-device data.
  Always redact identifiers before recording anything from a real phone.
- **Rewriting pushed history**, force-pushing, deleting remote branches or tags, or pushing to a remote repo.
- **Changing core scope** (e.g., adding host-side dependencies, dropping x86_64 or arm64 support, changing
  module ID or on-device storage paths `/data/adb/droidfacker/`).

## Git conventions

- **Identity**: `leemikepop <42738180+leemikepop@users.noreply.github.com>`. Verify with
  `git log --format='%an <%ae>'` before pushing.
- **Commit messages**: Conventional style (`feat(prop): ...`, `fix(profile): ...`, `docs(notes): ...`),
  ending with `Co-Authored-By:` only. **No `Claude-Session:` trailer and no session URL** anywhere in
  commits, PR bodies, or docs.
- **Branching & merging**: Work on a feature branch and merge locally into `main` with
  `git merge --no-ff <branch>`. Do not use GitHub's merge button or `gh pr merge` (they use the wrong author
  email).
- **Explicit staging**: Always `git add <explicit paths>`.
- **Line endings**: `*.sh`, `*.rs`, `*.toml`, `*.prop`, `*.yml`, `*.md` MUST stay LF (enforced by
  `.gitattributes`). CRLF breaks Android shell scripts (`post-fs-data.sh`, `service.sh`, `customize.sh`).
- **Public-repo hygiene**: Never commit local machine user paths, ADB serials, IMEI/MEID, MAC/BSSID, ICCID,
  IMSI, Android IDs, phone numbers, emails, or account names.

## Dev host, build & test

- **Host environment**: Windows 11 with Android SDK/NDK, Rust (`rustup`), and Docker Desktop.
  - If Docker Desktop is needed and not running, agents may start it (maintainer approved, 2026-12-04).
- **Before merging any Rust change**, run and record in `CHANGELOG.md`:
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - Cross-compile check for both `aarch64-linux-android` and `x86_64-linux-android` (verify `PT_LOAD`
    `p_align >= 0x4000` for 16 KB compatibility).
- **AVD testing rules** (inherited from `avd-kernelsu-x86_64/AGENTS.md` — mandatory):
  - **Never modify the SDK `ramdisk.img`**. Always use `avd-ksu.py patch --out <file>` and boot with
    `emulator -avd <name> -ramdisk <file> -no-snapshot-load`.
  - Use `-wipe-data` **only** on throwaway AVDs created for the test and deleted afterwards. **Never touch**
    the maintainer's own `API<level>-GAPPS` AVDs.
  - On Android Emulator 37.2.13, do **not** rely on in-guest `adb reboot` in automated tests: run
    `adb shell sync`, kill the emulator cleanly, and cold-restart with `-ramdisk ... -no-snapshot-load`.
  - One emulator per port; check for leftover `emulator` / `qemu` processes before starting.
  - Under Git Bash, set `MSYS_NO_PATHCONV=1` for Android device paths and Docker volume paths.
