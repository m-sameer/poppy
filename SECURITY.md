# Security & Privacy Policy

## Privacy Guarantee

Poppy is designed as a **100% offline** application:

- `morph-core` links **zero HTTP clients** and performs **zero network I/O** at runtime.
- No selected text, surrounding context, or lookup history is ever transmitted off-device.
- On **macOS**, text capture reads `AXUIElement` only when the user explicitly triggers the global hotkey (`⌘⇧D`). The pasteboard fallback explicitly skips secure password fields (`kAXSecureTextFieldSubrole`) and restores the previous clipboard contents immediately after reading.
- On **Android**, Poppy uses the zero-permission `ACTION_PROCESS_TEXT` intent and only receives the text explicitly selected by the user.

## Reporting a Vulnerability

If you discover a security vulnerability (for example, in pack parsing, FST/SQLite loading, clipboard restoration, or native OS capture), please **do not** open a public issue.

Instead, report it privately via **GitHub Security Advisories**:
<https://github.com/m-sameer/poppy/security/advisories/new>

Please include:

1. A description of the vulnerability and its potential impact.
2. Steps to reproduce (including OS version and language pack if applicable).
3. Any suggested fix or mitigation.

We aim to acknowledge reports within 72 hours and coordinate a fix before public disclosure.
