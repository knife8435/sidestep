# Code signing

Local builds and the [manual Windows CI workflow](../.github/workflows/package-windows.yml) are unsigned by default. CI keeps the two verified EXEs together in a build artifact. Publication is a separate [release step](RELEASING.md).

## Opt in on a trusted Windows x64 build host

Use a code signing certificate provisioned in the build account’s **Current User → Personal** store with access to its signing key through the signing provider. Keep keys in a hardware device or managed service. The package scripts never import, export or print private keys. Keep certificates, provider credentials and token PINs outside the checkout and logs.

Configure these variables in the packaging process only. Use the actual provider URL and the certificate’s 40-character hexadecimal thumbprint.

| Variable | Value |
| --- | --- |
| `SIDESTEP_SIGN_WINDOWS` | `1` enables Authenticode. Unset or `0` disables it. Other values stop packaging. |
| `SIDESTEP_SIGN_THUMBPRINT` | Exact certificate thumbprint with no spaces. |
| `SIDESTEP_SIGN_TIMESTAMP` | Provider’s HTTPS RFC 3161 timestamp endpoint. |
| `SIDESTEP_SIGN_TOOL` | Optional full path to a trusted x64 Windows SDK SignTool executable. Defaults to the newest installed version under Windows Kits. |

Run `./scripts/package.ps1 -Verify` and `./scripts/verify.ps1 -Artifacts ./dist` in PowerShell 7 on an isolated build desktop. The [SignTool](https://learn.microsoft.com/windows/win32/seccrypto/signtool) calls select the certificate by thumbprint, use SHA-256 for the file and timestamp digests, and verify each signature with `verify /pa /all /tw`. Any warning or error stops the build before promotion to the output directory. A previous build can remain in that directory after failure. Publish only after the current run succeeds.

1. Sign and verify the Portable EXE. Copy those bytes as the MSI source and pin their size and SHA-256 in Setup.
2. Build, sign and verify the MSI before embedding it.
3. Build, sign and verify Setup. Compute release hashes and run the package acceptance and rejection tests against the final EXEs.

Keep the final files unchanged. Re-signing Portable after packaging invalidates Setup’s pin. An Authenticode signature identifies a publisher and can help with [SmartScreen reputation](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation). Warnings are still possible. Test actual downloads and upgrades in a clean VM before broad distribution.

## CI for a protected release environment

The [signing template](../.github/templates/sign-windows.yml) lives outside the active workflows directory. Use it only in a trusted private release repository with protected version tags, review of all changes and a dedicated release runner. Restrict the runner group to approved signing workflows. Run pull requests and arbitrary branches on separate unsigned infrastructure.

Configure the environment `release-signing` with required reviewers and protected tags. Supply the thumbprint as an environment secret and the timestamp endpoint as an environment variable. Provision the same Windows build prerequisites and certificate access as above. Place the template in that repository’s workflows directory and dispatch it for the reviewed version tag. The job checks the tag against Cargo and requests read-only repository access. Neither workflow publishes releases.

`./scripts/test-signing.ps1` exercises the disabled path, malformed options, signing and verification failures, and packaging order with a mock. It runs as part of both verification scripts and requires no credentials or external timestamp service.

## macOS placeholder

`sh scripts/sign-macos.sh` skips signing by default. Setting `SIDESTEP_SIGN_MACOS=1` deliberately fails until Sidestep has a distributable macOS app bundle. The future release job should sign nested code and the bundle with a Developer ID identity, enable the hardened runtime and secure timestamps, submit using a protected `notarytool` keychain profile, then staple and validate the ticket before publication. See [Apple’s notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
