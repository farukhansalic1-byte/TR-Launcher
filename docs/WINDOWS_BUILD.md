TR Launcher — Windows Build Guide

TürkiyeCraft TR Launcher için Windows 10/11 derleme, paketleme ve test rehberi.

1. Build Environment

Development environment:

- Rust stable
- Node.js 22 LTS
- Tauri 2
- React + TypeScript + Vite
- Windows MSVC build tools

Linux ortamında Windows kurulum paketi doğrudan üretilemez. Windows paketleri GitHub Actions veya yerel Windows bilgisayarı üzerinden hazırlanmalıdır.

2. GitHub Actions (Recommended)

The project uses:

".github/workflows/build.yml"

The workflow includes:

1. Frontend checks.
2. Rust tests.
3. Mojang integration checks.
4. Windows build.
5. NSIS installer generation.
6. Portable ZIP generation.
7. Installer discovery and installation tests.

Starting a build

1. Push the latest changes to the "main" branch.
2. Open the repository on GitHub.
3. Select the Actions tab.
4. Open the Windows build workflow.
5. Wait for the workflow to finish.
6. Open the completed workflow run.
7. Download the available artifacts.

Artifact names are determined by the workflow configuration. Check the actual uploaded artifact names in the Actions run.

3. Local Windows Build

Requirements:

- Windows 10 or Windows 11.
- Node.js 22 LTS.
- Rust stable.
- Visual Studio Build Tools.
- Desktop development with C++ workload.
- WebView2 Runtime.

Install dependencies:

npm ci

Build the application:

npx tauri build

The generated installer files are normally located under:

src-tauri/target/release/bundle/

Exact output formats depend on the Tauri configuration.

4. Windows Installer

The project uses NSIS for its Windows installer.

The installer should be tested for:

- Successful installation.
- Correct installation directory.
- Correct executable discovery.
- Successful application launch.
- Successful uninstallation.
- Preservation of user data where intended.

The installer is currently unsigned unless a code-signing certificate has been configured.

Windows SmartScreen warnings may therefore appear.

5. Portable ZIP

The CI workflow also prepares a portable ZIP package.

The portable package should be tested separately from the NSIS installer.

Verification should include:

- ZIP extraction.
- Application startup.
- Required runtime files.
- Configuration handling.
- Correct user-data behavior.

Do not assume that the portable package is fully functional until it has been tested on a clean Windows environment.

6. Java Runtime

The launcher is designed to manage the Java runtime required by supported Minecraft versions.

The intended runtime location is:

runtime/

The actual runtime download and launch behavior must be verified on Windows.

A successful frontend build alone does not prove that Minecraft can launch successfully.

7. Minecraft Version Testing

Test the following installation paths when supported:

- Vanilla
- Fabric
- Quilt
- Forge
- NeoForge

For each installation, verify:

1. Version metadata is available.
2. Required files download successfully.
3. File integrity checks pass where supported.
4. The game launches successfully.
5. Errors are reported without exposing authentication secrets.

8. CI Installer Tests

The project includes PowerShell scripts under:

scripts/ci/

Relevant scripts:

- "install-discovery.ps1"
- "windows-installer-test.ps1"
- "test-discovery.ps1"
- "ci-diagnostics.ps1"

These scripts support installer discovery, installation testing, application launch checks, uninstallation checks, and CI diagnostics.

Run the discovery test locally where PowerShell is available:

pwsh scripts/ci/test-discovery.ps1

Actual test coverage and results must be confirmed from the GitHub Actions logs.

9. Android Status

Android development is tracked separately from the Windows build process.

Windows build success does not confirm Android APK build success.

Android-specific configuration, runtime compatibility, and testing must be verified independently before an Android release is published.

10. Troubleshooting

Node.js or npm errors

Check:

node --version
npm --version

Rust errors

Check:

rustc --version
cargo --version

Tauri build errors

Review:

- Rust compiler output.
- Tauri configuration.
- Windows build tools.
- WebView2 Runtime.
- GitHub Actions logs.

Installer test errors

Review the logs produced by:

scripts/ci/windows-installer-test.ps1

Use "ci-diagnostics.ps1" to collect environment information.

Never include passwords, access tokens, refresh tokens, or other authentication secrets in diagnostic reports.

11. Release Checklist

- [ ] Frontend checks pass.
- [ ] Rust tests reviewed.
- [ ] Windows build succeeds.
- [ ] NSIS installer artifact exists.
- [ ] Portable ZIP artifact exists.
- [ ] Installer tested on Windows.
- [ ] Application launch tested.
- [ ] Uninstallation tested.
- [ ] User-data behavior checked.
- [ ] Minecraft launch tested.
- [ ] Authentication security reviewed.
- [ ] Release notes prepared.

---

Project: TürkiyeCraft TR Launcher
Platform: Windows 10/11
Build system: GitHub Actions + Tauri 2
Documentation status: Updated 2026-12-19
