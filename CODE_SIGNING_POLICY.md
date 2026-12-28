# Code signing policy

> **Status:** Myanglish releases are not signed yet. We plan to apply to SignPath Foundation.
> The rest of this page applies from the first signed release.

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

Windows will show **SignPath Foundation** as the publisher of a signed Myanglish release.

## What is signed

- The installer, `Myanglish-Setup-<version>.exe`.
- The keyboard itself, `myanglish_tsf.dll`, in its 64-bit and 32-bit versions.

Only files built from this repository are signed. Their product name is `Myanglish`, and their
product version is the version of the release.

## How a release is built and signed

1. A version tag, such as `v0.1.0-alpha`, starts the
   [release workflow](.github/workflows/release.yml) on GitHub Actions. It runs the tests and
   builds the files from the source code at that tag. Files built on a private computer are never
   signed.
2. An approver checks the release and approves its signing request by hand. Every release needs
   its own approval.
3. The signed files are published on the
   [Releases page](https://github.com/zeyarwinthu/myanglish/releases) with their SHA-256
   checksums.

## Team roles

| Role | What they do | Members |
| --- | --- | --- |
| Authors | Change the source code | [zeyarwinthu](https://github.com/zeyarwinthu) |
| Reviewers | Review every change that comes from outside the team | [zeyarwinthu](https://github.com/zeyarwinthu) |
| Approvers | Approve each signing request | [zeyarwinthu](https://github.com/zeyarwinthu) |

Every team member must use multi-factor authentication for GitHub and SignPath.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it.

The [privacy page](https://myanglish.zeyoapp.com/privacy) says what Myanglish stores on your PC.

## Changes to your system

The installer needs administrator permission. It copies Myanglish to `Program Files` and registers
it as a Windows keyboard. [Uninstalling](docs/install.md#uninstall) it removes both, and asks
whether to keep the words it learned from you.

## Report a problem

If you think a signed file is not a real Myanglish release, or that it breaks this policy, email
[hello@zeyoapp.com](mailto:hello@zeyoapp.com?subject=Myanglish) or
[open an issue](https://github.com/zeyarwinthu/myanglish/issues/new/choose).
