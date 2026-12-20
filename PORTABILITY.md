# Linux portability audit

## Current architecture

OpenSkyDrive is a Cargo workspace with shared command parsing, realtime model protocol,
input-command execution, capture-frame processing, overlay scene state, accessibility
rendering, and CPAL audio streams. macOS retains its full desktop-control runtime. Linux has
portal-backed screen snapshots, an opt-in RemoteDesktop portal input path, accessibility
inspection, credential management, audio-device checks, and XDG application launching. Linux
does not provide a global annotation overlay or full macOS-equivalent interruption handling.

| Area | Shared code | macOS backend | Linux status / intended backend |
|---|---|---|---|
| Commands and model protocol | `osd-command`, `osd-engine` | None required | Reuse unchanged |
| Screen capture | Frames, sizing, thumbnails, zoom regions | ScreenCaptureKit | `capture` and Linux `start` use user-selected XDG ScreenCast/PipeWire frames; `start` refreshes at session start and speech onset. No continuous change watcher or protected-app exclusion |
| Mouse and keyboard | Input executor, event sink, held-input tracking | CoreGraphics events | Wayland `--portal-input` uses explicit RemoteDesktop consent for absolute pointer, keyboard, and positioned scroll actions. Relative motion and click-without-coordinate are refused. X11 is unimplemented |
| Input interruption | Stop gesture state machine | CoreGraphics event tap; synthetic events carry a marker | Wayland portal input cannot observe physical user input. Voice interruption and Ctrl-C are supported; manual-input interruption is not |
| Overlay | Scene and cursor state | AppKit click-through window | Global click-through overlay is unavailable on Linux; use drawing tools in the target application |
| Accessibility | Snapshot model and text rendering | AXUIElement | AT-SPI over the accessibility bus; Linux `inspect` reads the active window and bounded accessible text |
| Audio | CPAL streams and sample conversion | AVAudio voice processing for echo cancellation | CPAL microphone; OpenCode voice mode transcribes locally with whisper.cpp and speaks locally through Speech Dispatcher. Linux echo cancellation is unavailable |
| Credentials | API-key type and environment override | macOS Keychain via `security` | `keyring` Secret Service backend; set/check/delete round trip verified on this GNOME host |
| Application launch | Command model | Launch Services and `.app` discovery | `launch` resolves exact names/IDs and delegates to GIO; live sessions accept `open APP NAME` and validated HTTP(S) addresses |
| Model provider | Realtime API client | OpenAI Realtime | `start --opencode` uses the OpenCode CLI; `start --codex` uses the Codex CLI. OpenAI Realtime remains the default path |
| Logs/configuration | Session record format | `~/Library/Logs/OpenSkyDrive` | Session logs use `$XDG_STATE_HOME/openskydrive`, falling back to `~/.local/state/openskydrive` |
| Permissions/diagnostics | CLI shape | Accessibility, Screen Recording, microphone prompts | `doctor` probes session type, ScreenCast and RemoteDesktop portals, PipeWire, AT-SPI, Secret Service, and GIO. Portal input is opt-in and requests permission at session start |

## Ubuntu build and install

The Linux scripts are separate from macOS packaging. Install Rust 1.90 or later with rustup
and the Ubuntu native dependencies listed in the [README](README.md), then run
`scripts/linux-build.sh release`. `scripts/linux-install.sh` builds the release binary and
installs it, the application icon, and the terminal-backed desktop entry under `~/.local` by
default; set `PREFIX` or pass an absolute prefix to change the destination. The prefix's `bin`
directory must be on `PATH` for the desktop entry to find `openskydrive`.

Store the Realtime API key with `openskydrive credentials set`; the prompt does not echo it
and Linux does not fall back to a plaintext file. Session logs use
`$XDG_STATE_HOME/openskydrive` or `~/.local/state/openskydrive`. The desktop entry launches
`openskydrive start` in a terminal so Ctrl-C remains available as a stop/release action.

## Linux screen-aware launch preview

`openskydrive start` connects to Realtime, accepts microphone input, or accepts one typed
request with `--no-audio --say "Open Google Chrome"`. Without `--portal-input`, it requests a
user-selected ScreenCast source, sends an initial image, refreshes the picture when speech
begins, and only allows application launching through XDG/GIO. With `--portal-input`, one
user-approved RemoteDesktop session supplies both screen and input access. The controlled
mode implements absolute-coordinate move/click/drag, text and mapped keys, scroll after a
positioned pointer action, app launching, and AT-SPI inspection. It rejects relative movement,
coordinate-free clicks, visual-target commands, zoom, drawing overlays, and shell commands.
The session is not equivalent to macOS: physical input is invisible to the app and cannot
interrupt it. Keep away from the mouse and keyboard while actions run; stop using voice or
Ctrl-C. Ctrl-C attempts to release held input before exit. Microphone samples are silenced
during assistant playback because Linux echo cancellation is unavailable. Typed no-audio mode
exits after the reply; voice mode stays active until Ctrl-C.

`start --opencode --portal-input` starts a repeated spoken-request loop without an OpenAI API
key. Whisper.cpp transcribes English locally; Speech Dispatcher speaks replies
locally. On first run, the app downloads a pinned, SHA-256-verified speech model (~148 MB) to
the XDG cache. Only recognized text and selected screen images go to the hosted OpenCode model,
after a session-level terminal confirmation; raw microphone audio is not uploaded. The model
defaults to `opencode/nemotron-3.5-super-vl-free`. The integration uses a private temporary
workspace and a no-tools agent, restricts returned actions to OpenSkyDrive's parsed command
language, and tries to delete the OpenCode session at the end. Provider retention, availability,
and rate limits still apply. Voice input is English-only, turn-based, and cannot interrupt a
model request or action; say “stop listening” between turns or press Ctrl-C. `--no-audio --say
"..."` still performs one typed request. Use `--portal-input` for approved pointer and keyboard
actions. The original OpenAI Realtime path remains unchanged and still needs its own API key.

`start --codex --portal-input` uses the locally installed Codex CLI and requires Codex
authentication. API-key authentication uses OpenAI API billing; an OpenRouter key is not
compatible. The app asks before sending recognized text and selected screen images. Codex runs
ephemerally with shell, web search, apps, hooks, and subagents disabled, a read-only sandbox,
and a strict JSON response schema. OpenSkyDrive validates every planned action using its
existing command parser before dispatch. Codex voice/text integration is implemented but has
not yet completed a live API request or a portal-authorized desktop session.

## Safety and compatibility boundaries

- Wayland applications are isolated from one another. A process cannot generally inspect
  arbitrary windows, capture the whole desktop without portal consent, or inject unrestricted
  global input.
- The ScreenCast portal gives a user-selected PipeWire stream. It does not provide the
  macOS-style ability to remove protected applications from a whole-desktop capture. Linux
  `capture` therefore warns before opening the source picker: prefer a single window and do not
  select a display while protected content is visible. The launch-only `start` mode refreshes
  with separate portal captures; the opt-in controlled mode reads from its active stream.
- RemoteDesktop portal input is permission-mediated, but it does not provide a complete feed
  of physical user input. Therefore it is explicitly opt-in and does not promise the macOS
  “any physical input interrupts” safety behavior. Speak to interrupt or press Ctrl-C in the
  launching terminal; do not touch the mouse or keyboard while actions run.
- Input is supported only in a detected Wayland session and only through the user's portal
  approval. Portal semantics, key mapping, and safe release still require an actual interactive
  desktop test; successful compilation is not evidence that these work on every compositor.
- After any command batch, the runtime attempts to release held input. On Ctrl-C it sets the
  cancellation flag, attempts to release held keys/buttons, then exits. Abrupt termination,
  compositor failure, or portal disconnection have not been verified to safely release input.
- Linux key chords use the current US-oriented key mapping; typed Unicode is separate. Other
  keyboard layouts may not interpret every chord as intended.
- XWayland is not an X11 desktop session. X11 support must be verified in a real X11 session;
  the presence of `DISPLAY` under Wayland is not sufficient evidence.
- The GNOME Wayland session examined during the audit exposes ScreenCast, RemoteDesktop, and
  GlobalShortcuts portal interfaces and has PipeWire running. The ScreenCast portal produced
  a 1280x720 frame on this host. Portal-authorized input has not been tested end to end.
- Linux echo cancellation, protected-window exclusion, foreground-app discovery, and
  click-through overlays do not have one portable implementation across desktop environments.
  Unsupported capabilities must fail explicitly rather than pretending they work.

## Migration sequence

1. **Done:** preserve macOS implementations and permissions while adding shared interfaces and
   Linux-specific modules.
2. **Done:** implement portal/PipeWire capture, AT-SPI inspection, Linux audio, Secret Service
   credentials, XDG paths, and application launching.
3. **Remaining:** validate RemoteDesktop input and safe release interactively on target Wayland
   desktops. The code is compiled and unit-tested, but not tested with an approved input session.
4. **Not implemented:** X11 input and global overlay. Add only where interruption and
   click-through behavior can be supported honestly.
5. **Done:** Linux build/run/install scripts, desktop entry, and Ubuntu troubleshooting
   instructions. Debian package metadata is optional future distribution work.
6. **Remaining:** test live Realtime plus portal-authorized input on Ubuntu Wayland and run
   end-to-end testing in a real X11 session before making compatibility claims.
7. **Implemented, not end-to-end verified:** continuous OpenCode and Codex voice sessions with
   local transcription and speech, hosted-model consent, strict command parsing, and optional
   Wayland input. Codex additionally disables model tools and validates a schema-constrained
   response.

## Validation status

The host examined during the audit is Ubuntu 26.04 running GNOME Wayland. The required portal
interfaces and PipeWire services are present. A real X11 session has not been verified.
The Linux `doctor` command reports desktop service availability and the opt-in input
limitations; `logs` reads records from the XDG state directory; `credentials` manages a key
using Secret Service without displaying it; `capture` requests one user-selected portal
stream and writes a downscaled JPEG; and `inspect` reads the active AT-SPI window. The
inspection smoke test returned the frontmost Chrome app and its window frame, but that app
exposed no child controls in the tested snapshot, so this is not evidence that every
application exposes a usable accessibility tree. `audio-check` opened the default CPAL input
and output streams on this Wayland host and received microphone callbacks while discarding
their samples; it confirmed that echo cancellation is unavailable. Mouse and keyboard control is implemented through `--portal-input`, but has not been tested
with a live portal grant; drawing overlays remain unavailable. Rust 1.90, `rustfmt`, `clippy`,
`pkg-config`, ALSA and PipeWire development headers, and `libclang-dev` were installed to
validate this increment. The XDG launcher also succeeded against a temporary desktop entry
whose `Exec` was `/usr/bin/true`, confirming lookup and GIO handoff without starting a real app.
The Secret Service `set`/`check`/`delete` flow passed with a unique disposable fake value; the
entry was removed and no real key was used or printed. Unit tests cover packed PipeWire pixel
conversion, row stride, malformed buffers, and JPEG sizing and portal cancellation. The
launch-only Realtime session and Linux CLI help compile, but no live OpenAI Realtime session
was attempted because no API key was configured. The new session screen-refresh integration
has not yet been smoke-tested through a Realtime session. After the restore-token change,
`scripts/linux-run.sh capture /tmp/openskydrive-screen-portal-check.jpg` succeeded on the
Wayland host with a 1280x720 frame; the temporary image was removed without viewing it. This
does not validate repeated token reuse. On this host, `scripts/linux-build.sh debug`
and `scripts/linux-run.sh doctor` succeeded;
`openskydrive doctor` reported Wayland,
ScreenCast portal, and PipeWire availability; `openskydrive capture
/tmp/openskydrive-portal-check.jpg` produced a valid 1280x720 JPEG through the GNOME Wayland
portal and PipeWire. The temporary image was removed without inspecting its contents. This
smoke test verifies one-shot capture only, not a persistent stream, protected-app exclusion,
input, or live sessions. X11 has not been tested. `cargo fmt --all --check`, `cargo test
--workspace --locked`, and `cargo build --workspace --locked` passed. `cargo clippy
--workspace --all-targets --locked` passed with one pre-existing `nonminimal_bool` warning in
`osd-command`; there are no new Clippy warnings. `scripts/linux-run.sh start --help` exposes
only supported Linux options, and `scripts/linux-run.sh start --no-audio` returned the expected
actionable error that `--say` is required.

OpenCode CLI v2.6.4 listed free models and returned one harmless text-only test response without
configured integrations. A later synthetic-image test of the default vision model was refused
with OpenCode's `Free usage limit reached` response; no real desktop image was sent. The
OpenSkyDrive OpenCode mode is covered by CLI, voice-activity, transcript-plan, tool-denial config,
and private-temp-file tests, but it has not completed a live voice/model turn or portal input
session. The user can retry after the provider's limit resets or use another model/provider they
are authorized to access.

For the Codex change, `cargo fmt --all --check`, `cargo test --workspace`, and
`cargo build --workspace` passed. `cargo clippy --workspace --all-targets` passed with the
pre-existing `nonminimal_bool` warning in `osd-command`. Codex CLI option support was checked
locally. No Codex API request was made, so model availability, API billing/authentication,
live vision output, and portal input remain unverified.

The app still lacks continuous screen-change watching, a global drawing overlay, and X11/Wayland
end-to-end testing of Realtime or OpenCode input. Neither launch-only nor controlled Realtime
sessions have been tested against the live API with a configured key; OpenCode vision has not
completed a live turn. The Linux runtime is not equivalent to the full macOS assistant. Linux
accessibility inspection is wired through
AT-SPI, but its process-name credential-app protection is not equivalent to macOS bundle
identifiers and must not be treated as a complete security boundary.
