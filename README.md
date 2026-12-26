<img src="assets/icon.png" width="128" height="128" alt="">

# Harness OpenSpec

A macOS desktop app that uses the agent CLIs installed on your machine and OpenSpec to take a change or a bug from its contract to a reviewed branch. The full plan is in [docs/PLAN.md](docs/PLAN.md) (in Spanish).

The app's interface is in Spanish. This document quotes its labels as they appear on screen, with a translation.

## Install

On a Mac with Apple Silicon:

1. Download the `.dmg` from the [latest release](https://github.com/jamartif/harness-openspec/releases/latest), open it and drag the app to Applications.
2. Open the app. It isn't notarized by Apple, so macOS blocks it the first time. If you trust this download, go to System Settings > Privacy & Security and choose **Open Anyway**.
3. Install the CLIs you want to use, as described in [Pausing, data and requirements for running changes](#pausing-data-and-requirements-for-running-changes).

Each release includes a `.sha256` file for checking the download with `shasum -a 256 -c`. There are no automatic updates.

## What it does today

1. You add a folder that contains a git repository. The app reads its manifests and continuous integration setup, and suggests the setup commands and the checks (for example, `npm test`). You review and save them, along with the base branch and the model for each role, chosen from those each installed CLI offers. If a model supports several effort levels, you also choose how much it reasons.
2. If you want, you point to folders of project **documents** (Markdown, text, PDFs with text and DOCX). The app searches them before drafting, the proposal cites what it relies on, and you get a warning if a document contradicts the code. The originals are never modified.
3. You choose «Cambio» (change) or «Bug» and describe it in your own words. It starts from the configured branch unless you pick another one for that request in «Partir de» (start from). One agent drafts the proposal with OpenSpec and two others review it without knowing the conversation. For a change, your checks run meanwhile on the starting code, to find out what was already failing. For a large change, choose the «Completa» (full) review: you approve the scope first, and then four agents review it (comprehension, simplicity, design and readiness).
4. You approve the proposal or request changes, with a comment or by selecting review findings.
   - If several reviewers point out the same thing, their findings are grouped. If the proposal is redone, the design reviewer focuses on what changed, and each open finding shows the round it dates from.
   - If a finding doesn't matter to you, mark it «No es un problema» (not a problem): it stops counting and reviewers don't repeat it. You can undo this.
   - For a small tweak you can tick «No volver a revisarla» (don't review it again). The app reminds you that nobody has reviewed that version, and you can request the review later.
   - When you request changes, you see what you have spent so far and what the last round cost.
   - If the agent made assumptions, you can answer each question and the proposal is redone with your answers. If it relied on an external fact it couldn't check, that is highlighted separately and next to the approve button.
   - If the change modifies a specification, you see which lines are removed and which are added.
5. Another agent implements it in a separate copy, the app runs your checks and a reviewer reads the diff. A check can have a command that fixes it, such as `cargo fmt --all` for formatting: it runs before the check, without using up another agent attempt. If a task fails twice, «Reintentar» (retry) keeps the work done and checks it again before calling the agent.
6. You see the complete diff and decide. Approving creates the `harness/<id>` branch in your repository, with no merge and without touching the active branch or your files.
7. If you want, you push that branch to the remote you choose, using your git session. The app never pushes anything unless you ask, and never forces a push.
   - On GitHub, the app also creates the pull request with your `gh` session: it suggests the title and description, you review and confirm them, and afterwards you see its state, checks and reviews.
   - If someone comments on it or a check fails on GitHub, «Corregir» (fix) lets you choose what to fix, with the end of the log in view, and starts a request based on that branch. When it finishes, you push it to the same pull request.
   - On GitLab and Azure DevOps, the app opens the page for creating the pull or merge request.

For a **bug**, the proposal also includes the diagnosis: what is expected, what happens and why. Once you approve it, the first thing written is a test that reproduces the bug. The app checks that it fails with the current code, and another agent reviews that it fails for that reason. The fix cannot change that test. If the bug can't be reproduced automatically, the proposal explains why and you decide.

If a task fails twice and you have chosen an **escalation model**, that model tries once more. It can be the same model that implements, with more effort. Without one, or if it also fails, the app stops and lets you retry, switch models, correct the proposal or discard the run.

Pink always marks what is waiting for your decision, and the Dock icon shows how many runs are waiting for you.

### New projects

With «Crear proyecto» (create project) you choose a name and a folder; the app creates the folder, a git repository and a first commit, and asks what you want to build.

1. An agent proposes the technology, the structure, a small first version and the setup and check commands, taking into account the tools installed on your Mac. It goes through the same reviews as any change.
2. You see every command before approving. None of them runs until you do.
3. The first task leaves a skeleton that works and has tests; the rest build on it. After each task the app runs the setup commands and the checks.
4. You get the branch. If the project isn't on GitHub, «Crear repositorio en GitHub» creates a **private** repository, pushes `main` and the branch, and lets you create the pull request. The app never merges it.

The approved commands are saved in the project, and from then on you can request changes and bug fixes. Merge the pull request and update your local `main` with `git pull` first, because requests start from your local branch.

### Skills

On each project's «Skills» screen you choose which **skills** accompany the agents: those you already have in Claude (including its plugins), Codex, Copilot or OpenCode, those in the repository, and those you create or import. None is enabled on its own. You see its content, origin and size, and choose whether it is for drafting, implementing or reviewing (or has no role, reserved for the custom agents that select it). The app supplies the text, so the same skill works with any CLI and grants no new permissions; its scripts are not run. The copy you enabled is used until you decide to update it.

### Custom agents

On each project's «Agentes» (agents) screen you can define **custom agents**, or start from one installed in your CLIs, in the repository or in another project. Each has a name, instructions, a model and the skills you choose. They can implement the tasks that touch certain paths instead of the usual implementer, or add their review to the proposal, the result or both, without replacing the built-in reviewers or getting extra permissions. For each request you can leave any of them out and, if one fails, change its model or continue without it.

### Azure DevOps and Jira

You can connect a project to **Azure DevOps** (a read-only «Work Items: Read» token) or **Jira Cloud** (account email and API token; if the token has scopes, `read:jira-work` is enough), search for a task or a bug and turn it into a request. Tokens are stored in the macOS keychain and agents never receive them.

### Limits, usage and specifications

You can set a **token limit** per run, which includes the tokens reported by failed calls. When a run reaches it, it stops between tasks and you decide whether it continues. Each project's «Uso» (usage) screen compares the models: tasks completed, how many at the first attempt, tokens and cost.

Each project's «Especificaciones» (specifications) screen compares what its specifications say with the code, when you ask it to. It shows each difference with its quote and prepares the request to correct the code or the specification; it changes nothing on its own.

### Pausing, data and requirements for running changes

You can pause or close the app midway: when you return, «Continuar» (continue) repeats only the interrupted step. Data is stored in `~/Library/Application Support/es.javiermartinez.harness-openspec`.

To run changes you need `git`, `openspec` 2.4.x and the CLIs you choose, signed in: **Claude**, **Codex**, **GitHub Copilot** and **OpenCode**. You can use a different one for drafting, reviewing and implementing. Every change uses quota from your accounts. To create repositories and pull requests on GitHub you also need `gh`, signed in.

**Risk:** the checks run agent-written code with your permissions, without a sandbox, and the project's code is sent to the providers of the models you choose.

## What is planned

Publishing comments and states to Azure DevOps and Jira, always with confirmation. See [docs/PLAN.md](docs/PLAN.md) for the scope and phases.

## Current limitations

- A check that already fails before starting can't detect new errors; the app warns you when you approve the proposal.
- Scanned PDFs are not read: they are marked as unreadable.
- Document fragments related to the request are sent to the provider of the drafting model.
- Codex and GitHub Copilot don't report cost; the summary shows their tokens.
- GitHub Copilot's models depend on the account: some only offer `auto`. In that case, the summary says which model answered. Copilot doesn't publish which effort levels each model supports, so you can't choose one there.
- The GitHub Copilot session always appears as unknown, because its CLI has no way to query it.
- «Sesión no iniciada» (not signed in) means there is no saved session visible to the app. If the CLI uses an external credential, the app can't know.
- CLIs installed with a Node version manager may not be found if they are outside the known search folders.

## Requirements

- macOS.
- Node 22.12 or later.
- Rust with `rustup` (`stable` channel with `clippy` and `rustfmt`).

If `cargo` is in `~/.cargo/bin` and that folder isn't in your `PATH`, add it in the terminal before running the Rust commands:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```

## Setup

From the repository root:

```sh
npm ci
npm --prefix ui ci
```

This installs the Tauri CLI at the root and the interface's dependencies in `ui/`.

### Optional tools for OpenSpec and EGM

You only need `scripts/setup-dev.sh` if you are going to work with OpenSpec and EGM (Elephant-Goldfish Model) in this repository. It isn't needed to run or build the app.

The script:

- installs OpenSpec 2.4.2 globally with `npm`;
- clones EGM into `~/.local/share/harness-openspec/egm` at a pinned commit and applies `patches/egm-openspec-2.patch`;
- registers the EGM marketplace in Claude Code and installs the `egm@egm` plugin with local scope.

## Run in development

From the root:

```sh
npm run tauri dev
```

Vite serves the interface at `http://localhost:5183` and Tauri opens the app window.

## Build

The interface is built before compiling Rust because Tauri reads `ui/dist` when it compiles `src-tauri`; without it, the Rust build has no interface to package. Tauri runs `npm run build` in `ui/` before compiling, and continuous integration builds the interface before the Rust commands.

From the root:

```sh
npm --prefix ui run build
npm run tauri build -- --debug
```

The development build is left in `target/debug/bundle/macos/Harness OpenSpec.app`.

### Package or update the app

```sh
scripts/package-macos.sh
```

This builds the release version, checks its signature and leaves it in `target/release/bundle/macos/Harness OpenSpec.app`. If there was already one, it is kept as `Harness OpenSpec (anterior).app` («anterior» means previous); only one is kept. If something fails or the app is open, nothing changes. Your projects and runs are not touched.

To put it in another folder: `scripts/package-macos.sh --destino /Applications`.

The signature is local (ad hoc): it works for your Mac, not for distributing the app. macOS may ask again for permission to access your folders after each update. Distributing it would require an Apple Developer account, Developer ID signing and notarization.

### Publish a version

1. Set the new version in `src-tauri/tauri.conf.json`, in the `Cargo.toml` files and in `ui/package.json`, update both lock files, and merge it into `main`.
2. Publish a GitHub release whose tag is `v` followed by that version, for example `v1.0.0`.

The [Release workflow](.github/workflows/release.yml) then builds the DMG, checks it and attaches it to the release, which takes several minutes. If the tag doesn't match the app's version, it fails without building anything. Draft releases don't trigger it.

To build the DMG on your Mac: `scripts/build-dmg.sh v1.0.0 dist`.

## Test and check

These are the same commands continuous integration runs, in the same order, plus the Tauri build. From the root:

```sh
npm --prefix ui ci
npm --prefix ui run check
npm --prefix ui test
npm --prefix ui run build
rustup show
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
npm run tauri build -- --debug --no-bundle
```

The Rust tests use fake CLIs in a temporary folder and the interface tests replace the call to Tauri, so they need no real accounts or CLIs.

## Try the engine from the terminal

The `crates/core/examples/run.rs` example runs the whole engine without the interface. It is a terminal program for testing the engine, and it uses real quota from your accounts in the CLIs you choose. Its messages are in Spanish.

It needs `git`, `openspec` 2.4.x and the agents' CLIs, installed and signed in. To try the demo improvement from the repository root:

```sh
tmp=$(mktemp -d)
cp -R fixtures/demo "$tmp/demo"
(
  cd "$tmp/demo"
  git init -q -b main
  git add -A
  git -c user.name=Harness -c user.email=harness@localhost commit -q -m initial
)
cargo run --locked -p harness-core --example run -- \
  "$tmp/demo" main \
  "Add free shipping when the cart total after the discount is 50 € or more. Keep the 4.95 € shipping fee below that amount and add tests that cover the threshold." \
  --check "tests=node --test"
```

With `--bug`, the request describes a bug and follows the reproduction flow. The other options are:

- `--setup "COMMAND"` and `--check "NAME=COMMAND"`, which can be repeated;
- `--drafter`, `--reviewer`, `--implementer` and `--escalation` to choose models (`cli:model` or `cli:model#effort`, with `claude`, `codex`, `copilot` or `opencode`);
- `--docs FOLDER` to add documents;
- `--token-limit N` to limit the tokens;
- `--data FOLDER` to change the data folder. Without it, data is stored in `~/Library/Application Support/harness-openspec-cli`.

The delivered branch is called `harness/<id>`; the active branch and the repository's files don't change.

During the run you see the events with their time and type. When the engine is waiting for approval, it shows the proposal or the result and accepts these commands on standard input:

- `a`: approve what is shown.
- `c <comment>`: request changes to the proposal or the code (depending on the phase).
- `e <comment>`: request changes to what was specified, only when viewing the result.
- `r`: retry when the engine needs help.
- `p [comment]`: correct the proposal when the implementation needs help.
- `d`: discard when it needs help (asks you to confirm by typing the id).
- `q`: quit without approving or discarding; end of input is equivalent to `q`.

When it starts, the program prints the id, the data folder and the exact command to resume, for example:

```sh
cargo run --locked -p harness-core --example run -- --resume <id> --data <folder>
```

The example prints that command with the path of the compiled executable. You can specify models when resuming: they apply when retrying, and those you leave out keep their saved value. `Ctrl-C` or `SIGTERM` cancels the running processes and leaves the run ready to resume.

**Risk:** the checks run agent-written code with the user's permissions, without a sandbox. The environment carries no secrets and only the commands you choose are run, but the risk is the same as running the tests of someone else's branch. The automated tests don't cover real agents: they use fake CLIs.

## Structure

```text
crates/agents/     agent detection and execution adapters
crates/runner/     process execution with limits, cancellation and cleanup
crates/workspace/  private copy, protection, commits, diff and delivery
crates/knowledge/  reading and searching the project's documents
crates/work-items/ Azure DevOps and Jira tasks and bugs, read-only
crates/core/       state, store, OpenSpec, checks, engine and run example
src-tauri/         app window, projects and active runs
ui/                Svelte 5, TypeScript and Vite
fixtures/demo/     demo project without .git
fixtures/README.md known tasks for the demo (in Spanish)
openspec/          changes and specifications (in Spanish)
docs/PLAN.md       application plan (in Spanish)
scripts/           OpenSpec and EGM setup, app packaging and DMG
```
