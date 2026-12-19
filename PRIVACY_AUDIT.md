TR Launcher — Privacy & Security Audit

Project: TürkiyeCraft TR Launcher
Repository: farukhansalic1-byte/TR-Launcher
Audit date: 2026-12-19
Status: Documentation review — technical verification required

1. Purpose

This document describes the privacy and security considerations for TR Launcher, a Minecraft Java and Bedrock launcher developed for TürkiyeCraft.

This document is not a legal compliance certification or an independent security audit.

2. Data Categories

The launcher may process the following data:

- Microsoft account authentication tokens.
- Xbox Live and XSTS authentication responses.
- Minecraft profile information, including UUID and username.
- Minecraft version and installation information.
- Local launcher settings and preferences.
- Download metadata and file integrity information.
- Diagnostic information generated during application errors.

Only information necessary for the launcher's functionality should be processed.

3. Authentication

TR Launcher uses Microsoft authentication for eligible Minecraft accounts.

Authentication may involve:

- Microsoft Identity Platform.
- Xbox Live authentication.
- XSTS authentication.
- Minecraft Services.
- Minecraft profile services.

Authentication tokens must never be printed in application logs, exposed in the frontend, or committed to the Git repository.

The implementation must be verified to ensure tokens are stored securely using an appropriate operating-system credential store.

4. Local Data Storage

The launcher may store:

- Account-related information.
- Game installation files.
- Launcher settings.
- Selected Minecraft versions.
- Logs and diagnostic files.

Sensitive authentication data must not be stored in plain-text configuration files.

Users should be able to understand where local launcher data is stored and how to remove it.

5. Network Connections

The launcher may connect to external services required for authentication, game downloads, version metadata, and updates.

These services may include:

- Microsoft authentication services.
- Xbox authentication services.
- Minecraft Services.
- Mojang version metadata and download services.
- Modrinth, if its integration is enabled.
- GitHub Actions for project builds and CI testing.

Connections should use HTTPS wherever supported.

6. Logging and Diagnostics

Logs must not contain:

- Passwords.
- Access tokens.
- Refresh tokens.
- Client secrets.
- Sensitive authentication responses.

Diagnostic output should contain only information needed to investigate errors.

7. Analytics and Telemetry

No analytics or telemetry collection should be enabled without an explicit, documented purpose and appropriate user transparency.

The actual source code must be reviewed to verify whether any third-party analytics or telemetry services are present.

8. Security Requirements

The project should maintain the following protections:

- Never commit secrets or authentication tokens.
- Validate downloaded files using trusted hashes when available.
- Validate download destinations and file paths.
- Avoid executing untrusted downloaded content.
- Keep dependencies updated.
- Review authentication and account-handling code.
- Avoid exposing sensitive information to frontend components.
- Use secure network connections.

9. User Privacy

Users should be informed about:

- Which external services the launcher communicates with.
- Which account information is required.
- Where local data is stored.
- How to remove local account information.
- What diagnostic information may be generated.

10. Verification Checklist

- [ ] Microsoft authentication implementation reviewed.
- [ ] Token storage implementation verified.
- [ ] No authentication tokens exposed in logs.
- [ ] No secrets committed to GitHub.
- [ ] External network requests reviewed.
- [ ] Analytics and telemetry dependencies reviewed.
- [ ] Download integrity checks verified.
- [ ] Local data deletion process tested.
- [ ] Privacy information reviewed before public release.

11. Audit Limitations

This document records intended privacy and security requirements. It does not claim that every requirement has already been implemented or independently tested.

Items in the verification checklist must be checked against the actual source code and tested application before being marked complete.

---

TürkiyeCraft TR Launcher
Privacy and Security Documentation
