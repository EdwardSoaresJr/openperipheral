# Third-party notices

The Gate A code is original and uses the Windows PowerShell/.NET and operating system SetupAPI already installed on the host. No upstream protocol code, proprietary assets, SDK binaries, native libraries, or framework packages are redistributed. CI uses GitHub's checkout action under its own terms.

The [upstream audit](docs/upstream.md) identifies project authors through their source repositories and preserves source provenance. Any future imported file or package must have its precise revision, copyright notice, effective license, modifications and distribution obligations recorded before redistribution.

The LINK decoder and model mappings use GPLv3 protocol and model information from OpenLinkHub by Nikola Jurkovic and contributors and OpenLinkHubWindows by CodeCat04 and contributors. The [LINK implementation notes](docs/protocols/link-desktop-and-transition.md) identify the pinned sources and explain the Rust adaptation. The combined source is distributed under the repository GPL-3.0-only license.

See the [dependency license inventory](docs/dependency-licenses.md) for the pinned checkout action and platform prerequisites.
