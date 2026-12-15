# SECURITY.md — Enterprise Security Architecture

1. **Zero Secret Leakage**: `.gitignore` blocks `.env`, keys, tokens, cookies, and runtime DBs. CI includes automated secret scanning. Credentials belong in OS Credential Manager / Keychain / Encrypted Vault — never in APK assets or Git.
2. **Least-Privilege RBAC**: Each of the 37 agents has an explicit tool allowlist enforced by `security::authorize_tool`. Agents cannot escalate permissions, modify budgets, alter security files, or delete accounts.
3. **Prompt-Injection Defense**: External comments, web research, and user feedback pass through `security::sanitize_untrusted_input`, stripping tool-call impersonation and separating untrusted data from control instructions.
4. **Global Emergency Stop**: Single atomic kill-switch (`emergency_stop`) halts task dispatch, blocks external API calls, and cancels locally queued posts while explicitly flagging externally scheduled platform posts requiring manual cancellation.
5. **Local-First Lock**: In `LocalOnly` mode, inference requests to external AI hosts are blocked at the router boundary.
6. **Authenticated Local & Remote IPC**: `orivon-api` requires per-device bearer tokens issued via QR pairing, supporting read-only scopes and instant session revocation.
7. **Append-Only Audit Log**: Every tool authorization check, approval decision, emergency stop, model download verification (SHA-256), and config evolution is recorded in `audit_log`.
