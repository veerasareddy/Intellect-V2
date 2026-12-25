# P08: M1-69, M1-87, M1-88

## State
Done in the copy `<old scratch folder>/m1/p08`. Nothing committed.

Gates (final run, after all changes and after the temporary files were removed):
- `cargo xtask check`: exit 0, 1347 Rust tests passed (log `m1/p08-xtask.log`).
- `npm run check`: green, 1348 unit tests.
- Browser tests (headless, port 5389): 309 passed, 12 skipped (the reference-picture tests, which
  run on Linux only).
- Not run: the app, the self-check of the app, the installer jobs, anything on Linux or Windows.

## What the owner will see differently (inside the app)
- No username, no Paper/Live picker, no connection probe or TWS notices: the password alone.
- The footer says "Runs on this computer"; "Encrypted · Local Only" and "Powered by Interactive
  Brokers" are gone (these also in the plain browser).
- The line under Secure Access says what to do in that state; it and the field labels are in
  `--text-muted` (app card only).
- "Later (you get a new code at the next sign-in)" under the recovery code (21 §5).
- In a low window the sign-in screen scrolls instead of cutting off the button.
- The control bar of the Dashboard shows "Owner" (the engine has no display name).

Pictures: `m1/p08-shots/` (11 states, 1280x800 and 1024x700; there is one theme, dark).

## For the lead to decide
1. **axe on the Config page (approved, not mine):** `color-contrast`, serious: #64748b on #0b1424
   3.87:1 (section headings and "N settings"), on #1e2328 3.32:1 (the chosen section), on #0a1120
   3.96:1 (the rows' "Takes effect" and "Default" lines), and #c9a84c on #fbf8f1 2.15:1 (one
   12 px gold text). 45 places at 1440 px. CR-159 makes a change the owner's decision. So that the
   gate is not red meanwhile, `ui/tests/a11y/pages.ts` names this one rule for this one page
   (`waits`). The test still requires the rule to be found, so the line has to go once fixed; every
   other serious rule fails. A new contrast fault on that page would not be seen until then.
2. **Contrast on the sign-in card is not judged by axe** (gradient backgrounds: 17 to 20 nodes
   "incomplete"). No serious finding, but that is not proof the dim text is readable:
   placeholders (#2d3748), the market pill, the footer and the disabled button are very dim, all
   as approved. Moderate findings only: `region` (content outside landmarks).
3. **The market pill of the sign-in page** still says "IBKR DIRECT" and works out market state from
   the computer's clock (19 forbids that for sessions). No row of mine names it; unchanged.
4. **Smallest window:** I measured 700 to 1280 px for the moved pages and nothing hangs over the
   side. I test 1024x700 as the smallest. `desktop/tauri.conf.json` sets no minimum, and 25 §4
   says the figure is written there after measuring on each system: neither is done.
5. **Reference pictures do not exist yet.** On Linux CI, a page without one saves it into
   `ui/test-results` (artifact `ui-playwright-linux-x64`) and the test is skipped, not passed.
   Copy each to `ui/tests/a11y/a11y.spec.ts-snapshots/<page>-<project>-linux.png` (the file name
   is in the test's folder name) and commit; from then on they are compared. Checked on this Mac
   with darwin pictures: 12 of 12 the same in four runs (the pictures were then removed).

## axe-core
4.14.1, exact, dev dependency, MPL-2.0, about 3.4 MB installed, no dependencies of its own; the
lock file diff holds it alone. Loaded into the test page from `node_modules/axe-core/axe.min.js`.
`vite build` into a scratch folder: no file contains `axe-core`, `dequeuniversity` or
"Deque Systems" (the marker is in `axe.min.js`). `npm install` printed audit warnings; `npm audit`
was not looked into.

## Files changed outside `ui/src/features/login`, and why
- `crates/runtime/tests/recordings.rs` (P01's): the four sign-in recordings; the config recordings
  now begin with a sign-in; secrets are written as "not stored"; a test that no sent password or
  code stands in a recording.
- `desktop/src/self_check.rs`, `desktop/src/self_check/pages.rs` (new): M1-87. `exports`, `keeps`,
  `leaves_none` untouched. (`desktop/gen`, `desktop/permissions` in the copy are build output.)
- `ui/src/app/App.tsx`, `ui/src/app/useEngineSession.ts` (new): app chooses engine or mock session.
- `ui/src/data/bridge.ts` (five session calls, `onLocked`), `owner.ts`, `owner.test.ts` (new),
  `auth.ts`, `auth.test.ts` (username gone).
- `ui/src/features/config/useKeep.ts`, `logic/keep.ts`: `forgetKeep()`, so that the next sign-in
  subscribes anew (the engine ends subscriptions at sign-out).
- `ui/src/replay.test.ts`, `ui/tests/replay/replay.ts`: the replay passes over the values of
  `password`, `password_again`, `recovery_code` only.
- `ui/tests/`: `signin.spec.ts`, `a11y/` (new); `login.spec.ts`, `replay.spec.ts`,
  `helpers.ts`, `dashboard.spec.ts` (one label) follow the page without a username;
  `fixtures/` (recorded).
- `ui/playwright.config.ts` (projects 1280 and smallest for `a11y/`), `ui/package.json`,
  `ui/package-lock.json` (axe-core).

## M1-87 in short
First step: after the banner and navigation checks it types a password drawn in the page (kept only
in the stand-in store of the temporary folder), presses Create Password and "I have written it
down", saves the setting and exports as before, then opens Config > System & profile > Advanced and
looks for the heading and "Backups kept" = 15. Second step: signs in with that password, reads the
setting, opens the same page. Both end with "no page raised a script error". 12 checks in the first
step. "Login" is opened by signing in; "Updates and backups" I read as the engine's section of that
name, whose row is on Config.

The page scripts were run as they stand against the real pages with a replay (temporary test, not
kept): both sequences passed, and this found one wrong script (the heading holds a PAPER badge).
No permanent test runs them in a browser; the installer job is the first to run them in the app.

## Tests and what they prove
- `signin.spec.ts`: each state of the card; the wait counted from the engine (system clock set
  back); sign-out then a second subscription and a setting change that arrives; session over;
  one confirmation however often pressed; Later confirms nothing; fields emptied; the two greys.
- `owner.test.ts`: command names and bodies, strict answer shapes, the 10 s limit, `onLocked`.
- `replay.test.ts`: only the three secret keys are passed over; a wrong field name fails.
- `a11y/`: names, Tab reaches every control, nothing over the window's side, axe, pictures, sign-in
  by keyboard alone, at 1440, 1280 and 1024.
- `self_check` (Rust, fake page): order of the steps, password kept and reused, each new check
  fails with its reason, no password in the result file.

## Break trials (each made, seen to fail, restored)
Self-check: "written" press removed; errors always accepted; password not stored; "Advanced" not
pressed. Sign-in: confirm sent twice allowed; subscription not forgotten (first survived: the
replay keeps the channel open, so the test now counts `subscribe` calls); app grey removed;
earlier-owner notice inverted; wait message kept after the wait; replay masks every key; 10 s limit
halved; `onLocked` never told; no second status question. A11y: a button's name removed; a link
taken out of the Tab order (first survived: the walk skipped such controls; fixed); card 1100 px
wide (first survived at first: measured during the fade-in; fixed).

Found by these and fixed: a double press sent `confirm` twice (now guarded for sign-in too).

## Lines no test runs
- The real `Page for WebviewWindow` against a window (as before this work).
- The page scripts against a real page (see above).
- The reference-picture comparison, until Linux pictures are committed.

## SHA-256
```
1701e4508983ca008836586f1bf6f7478d613b11a3971c2ac859c8fd8e4fce42  crates/runtime/tests/recordings.rs
1197a5570fb6450120da12b5e03ae40bd33e2292e0d07416eb3b79145d8e790f  desktop/src/self_check/pages.rs
76e129698235ba149a911570f8a76abb1c42ac9fb622a1093c2d4ffd93a42f18  desktop/src/self_check.rs
87fbc5587cad5379be9a99d34ef403e0a41edc0d61f50db6082394bfa6b6ac9b  ui/package-lock.json
098008a7544ad51b7f4d731afe4193ecd0ce6d83eed3d28d99d39f2ed0398bc9  ui/package.json
c47d629ca518823929f79b6ac36ce356011bcd3d9e13dc86a05d99f65b9a8edd  ui/playwright.config.ts
266d6eab2e6eefda3316a2aea776700b1bafb58da5e4c2160419b8ca684af32e  ui/src/app/App.tsx
9efd68930449a2437adf0af1726af73aa5242ad6385ecf67a369d6876d689666  ui/src/app/useEngineSession.ts
922abe1979be31c47e0e66314a6a68485c75e783194dc8070b34f30455532335  ui/src/data/auth.test.ts
f66ae2825bb4ad61625996f4a68e7aa32ed601bf5f2b6d069bc5cea07711bec5  ui/src/data/auth.ts
7ebd6aade88f25aa6b2224f926e3f1df8b8567a8dff0d7f9d2b915c40d370dc0  ui/src/data/bridge.ts
bbffc4303a3eedcf4d969c48e8c213bd05a669cde7aeb11337e4885e330e4df3  ui/src/data/owner.test.ts
ddac486323e6da907f4f7e604dd1f92c48a309f6c1e23b1782cac24047b32441  ui/src/data/owner.ts
762900164b4bf41e8a429d702ad87e7449eacf5917f991c803e20f5588b8e080  ui/src/features/config/logic/keep.ts
8522a2e35fc6c01629429a23faa353791bbaeab20a5231507597f7e5677fa866  ui/src/features/config/useKeep.ts
650a7f969f9a8c0d3e11f9c6fa6956bc794a544d88410ee5405c4b8793c24be6  ui/src/features/login/Card.module.css
df90b38ca1c1b13ebc05f60f74bb38a35ad48d9510437da04b1d9bb05644f6aa  ui/src/features/login/Card.tsx
5bcb6a6919cee44f636f72594baa868f032a423d757bebde8dcf1f1bea9ec55f  ui/src/features/login/EngineEntry.tsx
15290eea1234ac78c89f1ac2b0e9656262e17e395a2a55ca41ac96a1f573e155  ui/src/features/login/EngineLogin.module.css
3938861f0d94da7fb8b6fac014eeb161842d9632caee478211b2ed1bdffab4c5  ui/src/features/login/EngineLogin.tsx
2d644d83f5e91acb2b47f4b66c4de9f7cfa7f9d2391d4326bc5706d6aa6cf3d7  ui/src/features/login/Field.module.css
128e0c81847780651e21f9316658b8415ada8dc25d687ed9945cedee9d6fa5d5  ui/src/features/login/Footer.module.css
05b35efd5c8beecda0955265b281a7d27f21d3ff03997561dfad5ac8e7bb5585  ui/src/features/login/Footer.tsx
1967d5ae36d2a46455244142cdd474867faae0d9265afdcd636f45e29dc29de4  ui/src/features/login/LoginFrame.tsx
6a92887407c02b6e5305b5a825f7367effafee3cecb3fe80cd607b6345318d2a  ui/src/features/login/LoginPage.module.css
e7a513b86b3d372aaea158311acac31b55eeafe5b5f9cbb2d1d7c6e9e6ce76d4  ui/src/features/login/LoginPage.tsx
7c0e2a852ee01571eeba31d678c0f3986b5d9be61334a08ed1131cff4a837335  ui/src/features/login/PasswordField.tsx
4c94787a39110cff4c76390a20d7964f0bc53de5216889d4960c3475470d3ce7  ui/src/features/login/RecoveryCode.tsx
60aff985e4158933fec5362370cd0a7422c1f5ed3e847274c1db342a7b5f7b5b  ui/src/features/login/SubmitButton.tsx
96d36ab94ded13dd1cb11255ab5f237653aa51cb6a5405f7ca377d02984380cd  ui/src/features/login/useEngineStatus.ts
579235e419b4686b4b11f3bf723c09bc5f7c0152b6d91ad0bdab663cb16da683  ui/src/features/login/useEntry.ts
62cf00a7375cd290c39c2b05110b3254688419e1edc05444949194908211d198  ui/src/features/login/useLoginForm.test.ts
757798ca54e9d7c55550a8ff5a095e443bef8e296c3e264eb3a63e1af6015f02  ui/src/features/login/useLoginForm.ts
830c3c3b0fbc2e9a01e668fa31033a6fe06187fb992bc177f26e32ddc7e7237e  ui/src/features/login/useRefusal.ts
e7f5a1789db205b2145b816e5d04753c2badc86558ea9d9f4eeff485514a5f70  ui/src/features/login/version.test.ts
6732e0ea04c253275d31e56c6db0a15bdb042972e1b13b0fe8b93dd657f7b41e  ui/src/features/login/version.ts
850e6d68678ca13d7c1422a6e729417751d6c80e3b401735a9625c630f17c41b  ui/src/replay.test.ts
16294399f12d0773a3a8770883b0dd6406816576f88cd4c0672db12a4ff43437  ui/tests/a11y/a11y.spec.ts
b30d42cae858d486b63605077ba2358fb38c7f400bdd3f6a9c00432db9a13aaa  ui/tests/a11y/pages.ts
fcde8fe5fd2cfc734cbf559745f2e3289ae4bfc5ebd171cafdbde492831d63c0  ui/tests/a11y/still.css
fd0f01998854acefb5559d4c7a55d15f74e4050a329e7332c1af51b20ca784e0  ui/tests/dashboard.spec.ts
aa5ed275c928cfa60b3765383acd287f7e0fc6acb5f279ea3917b805cfd45f59  ui/tests/fixtures/config-apply.json
b36b2c39ff9d8a5d25db501c6866a7071d17917a0923be44fa70031a40c37dd2  ui/tests/fixtures/config-refused.json
023032b1acc68cb134c44fe8a9f8ee183607761f6bf32426e1c75cf40115f8b8  ui/tests/fixtures/config-rejected.json
b04c6bb48ce211ce17253e6ee8086a5fbd4d287b3635bae9c5edd3e5c0f99f1b  ui/tests/fixtures/sign-in-and-out.json
8af60eeb8b09313066afbe3d29906e3552c8d8a66a91014f5d5d2bba3671c78e  ui/tests/fixtures/sign-in-first.json
518a14dda305a09932138ea6a8218de976a194b075f039e2f9c66572baf50152  ui/tests/fixtures/sign-in-session-over.json
df19d11870ee0e48295faffcb14afd30dd3841c58985f8373991975f4f17010c  ui/tests/fixtures/sign-in-wrong-and-wait.json
30cdb6312ce788a16b055221011d55bc383b3510d2d4b3d60dc1e2fdb51dcc92  ui/tests/helpers.ts
46e11d4f9b6f9a9d85228cfa10c61538699373f08818f8b93c3bdd9743fc7abc  ui/tests/login.spec.ts
992b6ad65bc5535016229019e423d48dc2fb10dbd563ed27fe1d094f4aeb6938  ui/tests/replay/replay.ts
ea2711fa5bf890a75a9f10357e55e965a2899214cdc30c42cc8cc6166732afbc  ui/tests/replay.spec.ts
e718abe29a6d0526b966a56e573e03495b515db5e85b90945f0f0cbe2d4f16ea  ui/tests/signin.spec.ts
```
