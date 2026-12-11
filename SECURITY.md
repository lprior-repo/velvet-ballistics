# Security Policy

## Supported Versions

`velvet-ballistics` is currently in pre-1.0 development (`0.1.x`). Security fixes are applied to the latest release and the `main` branch.

| Version | Supported |
| --- | --- |
| `0.1.x` / `main` | Yes |
| `< 0.1.0` | No |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues, discussions, or pull requests.**

Instead, report vulnerabilities privately through GitHub Security Advisories for `lprior-repo/velvet-ballistics`:

- **Private Advisory Portal:** https://github.com/lprior-repo/velvet-ballistics/security/advisories/new

When submitting a report, please include as much of the following as possible:

- A clear description of the vulnerability and the affected crate(s) or subsystem(s)
- Minimal reproduction steps, workflow YAML, IR artifact, or fuzz/crash input
- The version or commit hash tested and your Rust toolchain/environment details
- Potential impact (e.g., taint bypass, resource bound exhaustion, panic/DoS, storage corruption)
- Any suggested fix or mitigation, if you have one

### Response Process

- **Acknowledgment:** Maintainers aim to acknowledge receipt of private reports within **3 business days**.
- **Triage & Assessment:** We will validate the report, determine severity and affected components, and coordinate a remediation plan.
- **Remediation & Disclosure:** Once a fix is ready and tested, we will coordinate a release and publish a GitHub Security Advisory crediting the reporter (unless anonymity is requested). Please refrain from public disclosure until a fix has been released or an agreed disclosure window has elapsed.

## Scope

Security reports are especially welcome for issues affecting `velvet-ballistics`'s core safety and isolation guarantees:

- **Taint Tracking & Information Flow (`vb_validate`, `vb_runtime`, `vb_core`):** Bypasses of data-flow taint enforcement, provenance loss, secret-tainted values influencing disallowed sinks or actions, or unintended leakage through control flow.
- **Resource & Execution Bounds (`vb_core`, `vb_expr`, `vb_runtime`, `vb_compile`, `vb_yaml`, `vb_http`):** Unbounded memory allocation, expression stack overflows (beyond bounded frame/slot/stack budgets), unchecked arithmetic or overflow bugs, infinite loops, panics (`unwrap`/`expect`/`panic`), or denial-of-service via crafted YAML, expressions, or IR artifacts.
- **Unix Domain Socket IPC (`vb_ipc`):** Binary protocol framing/decoding flaws, queue or concurrent-client bound bypasses (256-client limit), malformed message crashes, or privilege/isolation issues on the socket boundary.
- **Storage, Envelopes & Recovery (`vb_storage`):** Fjall journal integrity bypasses, `blake3`/`crc32c` envelope verification failures, tampering or silent corruption during persistence, snapshot, or crash recovery.

### Out of Scope

- Vulnerabilities in third-party dependencies that do not have a demonstrated impact on `velvet-ballistics` (though actionable dependency advisories flagged by `cargo audit` are welcome)
- Issues arising solely from user-authored workflow logic that does not violate `velvet-ballistics`'s documented taint, validation, or resource-bound contracts
- Physical access or local host compromise outside the documented IPC and storage threat model
