# P12 (M1-86) report — done; the run in the installed app is NOT RUN

## Files (SHA-256, in COPY)
```
b3ca31ae27657ce761943a7ef33e7440cce34f7168ec50ccb7dd51f9403c9c91  desktop/src/download.rs (new)
e24f3ae20e1050fb6cbe1ae029207ae169a5a38844cc32d5a5a6aef79dd2b603  desktop/src/lib.rs
0deafc164fb515f55c845eaa044fadc35350ffb0024c8aaf073187c86a867a3e  desktop/src/lifecycle.rs
5bc8c448e7816dab026d372c18718f6b76d7f4b6aeee5a6a43ab87ae3033ccd4  desktop/src/self_check.rs
513d9c2c852419c7f19e40e2f0f8263042f34aaa99aef39fcbdc0280d000614c  desktop/tests/security.rs
a20ca611657e356242e60ad340e2105d8cfe7da3eae4e311884e6997b4b73b9b  ui/src/shared/download.ts
256f42a1cb26473c6a2f68d3dfd998cb5769c540b5d90f722c37dfe3e7483fcb  ui/src/shared/download.test.ts (new)
```
No change to xtask, workflows, capabilities, dependencies or licences.
(`diff` against `m1/base` also lists files that are not mine: the two trees are of different states.
Apply only the seven above.)

## Gates
`cargo xtask check` exit 0 (930 passed, 0 failed, summed over its test runs) · `npm run check` exit 0
(1216 tests, 139 files) · `check-spec` PASS. `cargo fmt --all` was used to format.
Not run: the self-check in the installed app on any system, Playwright e2e.

## Tests
- `download.rs`: only a blob of an app page (other schemes, origins, data:, nested, dev port);
  name rules (both separators, plain characters, leading dot/space, length 100, endings, Windows
  devices); numbering up to 999, folder and dangling link count as taken; no/relative/missing
  folder; the answer to the web view; reasons are one line.
- `security.rs`: `may_follow` follows nothing of another origin; own blob only on Linux.
- `self_check.rs`: the four save scripts, about 1 MB with 1–4 byte characters; eight wrong
  outcomes each fail their check; no folder.
- `lifecycle.rs` source test: handler, folder order, permission handler only in a self-check.
- `download.test.ts`: link, name, content; address given back after 60 s and not before.

## Break trials (all caught)
scheme check removed → t_sec_002_only_a_blob · LONGEST+1 → the_name · is_absolute removed,
is_dir removed → without_a_folder · symlink_metadata→metadata, 0..NUMBERS → never_overwritten ·
two-digit COM → name tests · refusal answers true → web_view_gets · may_follow on every system →
security · only '.' trimmed, only '/' split → the_name · second export does not recheck the first,
leaves_none lax → a_download_that_is_not_as_asked · permission always, folder order swapped →
lifecycle source test · address given back at once → vitest.

Lines no test runs: the two `tracing::warn!` texts are not asserted; the closures in
`lifecycle::build` run only in the real window (source test only); `Refused::Folder` is not produced
by a test.

## Findings and readings (lead to decide)
1. Linux: WebKitGTK emits `decide-policy` for a download link before it downloads
   (wry `webkitgtk/mod.rs:568`; WebKit `HTMLAnchorElement::handleClick` → loader;
   `WebPageProxy::receivedNavigationActionPolicyDecision`, `forceDownloadFromDownloadAttribute`,
   read on the 2.44.0 tag on GitHub). Without an exception the export is cancelled. `may_follow`
   therefore follows a blob of an app page, on Linux only. A page could so also navigate to its own
   blob there (same origin, same CSP). `may_navigate` is unchanged.
2. The self-check alone allows WebView2's `AutomaticDownloads`: its saves have no click. Assumed
   from Chromium's behaviour, not measured. The shipped app for a person answers no such question,
   and `capabilities/` is unchanged.
3. Open until CI: whether WebKitGTK keeps the `download` name for a blob (it may give a UUID; the
   failing check lists the folder), and whether macOS/Windows behave as their sources say. If Linux
   loses the name, that needs a decision (the row's "saved" may still hold, the name would not).
4. macOS may ask once for access to Downloads at the first export (not verified).
5. Names are limited to ASCII letters, digits, space and `-_.()`; the rest becomes `_`; a Windows
   device name is refused, not renamed.

## Corrections after review and the GitHub run (supersede the hashes and counts above)
The lead reports that the real download works in the shipped app on Linux and Windows.
```
636b67b3cb0489b3a2b3c7f83176a3a248246161e229d7f8adb5b10ef0bc2a25  desktop/src/download.rs
c357003d8cb6a888d6449ac24f59fc71fd7778c3bd81ac36f47c17df31e9e5eb  desktop/src/lifecycle.rs
4151b239cc519d5f60843f0d39c57b64de12e299dbdeece33468e43634755504  desktop/src/self_check.rs
```
1. The dangling link has its own `#[cfg(unix)]` test; the numbers loop runs from 2.
2. The source test asserts `checking = own.is_some()`.
3. The self-check's two names carry the process id.
4. New cases: unreadable folder (Unix, rights put back), `a$b.json`, `NUL .tar.json`, a saved file
   of equal length with one byte changed.
5. Both log lines are asserted in `t_rel_016_…`, the one test that has the process's log.

`desktop` tests pass (37 lib, 16, 7), clippy `-D warnings` and fmt pass; whole gate not run by me.
Break trials, each caught: 0..NUMBERS; `metadata`; unreadable counted free; `$` kept; no
`trim_end`; each log line removed; `checking = true`; names without id; length-only compare.

**Still open for M1-86, on all three systems: the import.** Only a person can show it, because a
file window must be clicked. The Config page's words after a refused save belong to M1-81.

## Page text (not changed)
Config says "Exported version N with its checksum X." The page does not know whether the file
arrived. Proposed: "Export of version N started; look for it in your Downloads folder. Its checksum
is X." Portfolio says nothing after its export.
