# Third-party notices

## Windows Studio installer

The Windows Studio setup requires Microsoft Edge WebView2 Runtime. The setup
with an offline prerequisite includes the Evergreen Standalone Installer for
x64 Windows. The setup with an external prerequisite uses the runtime already
installed on Windows. WebView2 remains subject to Microsoft's terms. Microsoft
describes the installer and its offline use in its
[WebView2 deployment documentation](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution#offline-deployment).
WebView2 includes Microsoft Defender SmartScreen. SmartScreen collects and
sends end-user information to Microsoft as described in the
[Microsoft Privacy Statement](https://www.microsoft.com/en-us/privacy/privacystatement)
and the [Microsoft Edge Privacy Whitepaper](https://learn.microsoft.com/en-us/microsoft-edge/privacy-whitepaper#smartscreen).

The Studio setup uses NSIS with its zlib compression module. See the
[NSIS license](https://nsis.sourceforge.io/License) for the terms applicable to
NSIS and its components.

The Windows Studio, game launcher and delivery CLI link the static loader
from Microsoft WebView2 SDK 1.0.3650.58 through `webview2-com-sys` 0.38.2. The SDK loader's
BSD 3-Clause terms and copyright notice accompany the distribution.
[Microsoft WebView2 SDK license](third_party/webview2-sdk-1.0.3650.58/LICENSE.txt)

## Active source-derived renderer — 27 October 2026

The renderer includes code and WGSL substantially derived from Tidewater,
commit `1438b1abfcaee3267092b75573014f4d9b4a983c`, by DRG Software Solutions LLC.
Source headers retain their individual provenance when implementations move
from `forge_tidewater` into `forge_engine`. The complete upstream permission
text is retained in [third_party/tidewater/LICENSE](third_party/tidewater/LICENSE)
and reproduced below for distributions carrying these derived implementations.
Module media retain their own embedded provenance and licence inventory.

```text
MIT License

Copyright (c) 2026 DRG Software Solutions LLC

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Maintained dependency sources

The current manifests select these local dependency sources. Keep their
original licence texts with the generated dependency notices and preserve the
maintenance notes identifying the actual deltas and historical qualifications.

| Source | Licence texts | Maintenance/provenance |
| --- | --- | --- |
| Rerecast 0.4.0 laboratory fork | [MIT](third_party/rerecast-0.4.0/license-mit.txt), [Apache-2.0](third_party/rerecast-0.4.0/license-apache.txt) | [Navigation notice](third_party/navigation-NOTICE.md) |
| Rapier 0.35.0-glamx0.2 | [Apache-2.0](third_party/rapier3d-0.35.0-glamx0.2/LICENSE) | [Contact correction](third_party/rapier-normalization-NOTICE.md) |
| Bevy image 0.19.1 with ruzstd 0.9.1 | [MIT](third_party/bevy_image-0.19.1-ruzstd0.9.1/LICENSE-MIT), [Apache-2.0](third_party/bevy_image-0.19.1-ruzstd0.9.1/LICENSE-APACHE) | [Dependency correction](third_party/bevy-image-ruzstd-NOTICE.md) |
| GLib 0.18.5 with upstream VariantStrIter backport | [MIT](third_party/glib-0.18.5/LICENSE) | [Backport notice](third_party/glib-variant-iter-NOTICE.md) |
| Tachys 0.2.18 with upstream keyed-list change | [MIT](third_party/tachys-0.2.18/LICENSE) | [Backport notice](third_party/tachys-keyed-list-NOTICE.md) |
| Leptos macro 0.8.17 with direct case checks | [MIT](third_party/leptos_macro-0.8.17/LICENSE) | [Source notice](third_party/leptos-macro-case-NOTICE.md) |
| rstar 0.12.2 and 0.13.0 with heapless 0.9.4 | [0.12.2 MIT](third_party/rstar-0.12.2/LICENSE-MIT), [0.12.2 Apache-2.0](third_party/rstar-0.12.2/LICENSE-APACHE), [0.13.0 MIT](third_party/rstar-0.13.0/LICENSE-MIT), [0.13.0 Apache-2.0](third_party/rstar-0.13.0/LICENSE-APACHE) | Source and manifest change recorded in repository ADR-0065. |

This source notice is not a complete inventory of a distribution. Gate 7 still
requires notices collected from the actual Windows/Linux application graphs,
frontend and module payloads, with missing texts and rights resolved.

## Embedded notices in `const_soft_float` 0.1.4

The pinned Cargo package `const_soft_float` 0.1.4, revision `723b63e489c55359012b0c5c793b897c494c0bfa`,
contains math routines carrying the following file-level notices. Its own
MIT/Apache licence texts remain separate. Preserve both notices when packaging
the corresponding source or substantial portions, and review the actual linked
artifact and all other dependency notices before distribution.

### SunPro

```text
Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

Developed at SunPro, a Sun Microsystems, Inc. business.
Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.
```

Files: `src/soft_f32/cos.rs`, `src/soft_f32/helpers/k_cosf.rs`, `src/soft_f32/helpers/rem_pio2f.rs`, `src/soft_f32/sin.rs`, `src/soft_f64/cos.rs`, `src/soft_f64/helpers/rem_pio2.rs`, `src/soft_f64/sin.rs`.

The four `soft_f32` files identify their FreeBSD origins and credit Ian Lance
Taylor of Cygnus Support for conversion to float and Bruce D. Evans for
optimization or debugging and optimization. The `soft_f64` source headers
also identify their FreeBSD and, where given, Rust `libm` origins.

### SunSoft

```text
Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

Developed at SunSoft, a Sun Microsystems, Inc. business.
Permission to use, copy, modify, and distribute this
software is freely granted, provided that this notice
is preserved.
```

Files: `src/soft_f64/helpers/k_cos.rs`, `src/soft_f64/helpers/k_sin.rs`, `src/soft_f64/helpers/rem_pio2_large.rs`, `src/soft_f64/sqrt.rs`.

## Historical Gate C boundary

No Cadle source code, generated output or asset is incorporated into Forge at Gate C. The ignored
Cadle checkout is a development-only reference and is not part of a Forge source or binary
distribution. Consequently, this file records the notice that must accompany any later authorized
code reuse; it does not grant permission to distribute Cadle assets.

## Cadle code candidate notice

Cadle code is offered under the MIT License.

Copyright (c) 2026 Ian Cadle

Any later copy or substantial derivation must preserve the Cadle copyright and MIT permission text.
Before such a change is accepted, the exact source path, destination, derivation type and SPDX header
must be recorded in `docs/migration/CADLE_REUSE_MATRIX.md` and this notice must include the complete
MIT text shipped by the pinned snapshot.

Prepared source-header template (not applied during Gate C):

```text
SPDX-License-Identifier: MIT
Copyright (c) 2026 Ian Cadle
Derived from Cadle <exact pinned source path and commit>; see THIRD_PARTY_NOTICES.md.
```

Cadle's `public/assets/`, `docs/concepts/`, recorded audio, images, captures, models, textures and
other media are excluded from Forge reuse and must not be packaged or published.

## Dependency and technique boundary

The pinned npm lock currently includes MIT, Apache-2.0, MPL-2.0, BSD-3-Clause, ISC and Zlib packages.
It is incomplete relative to `package.json`, so this is not yet a redistribution-ready inventory.
In particular, future use of Sharp may introduce libvips components under LGPL-3.0-or-later. Cadle's
`TECHNIQUES.md` also cites moving upstream sources; any substantive reuse requires a commit-pinned,
file-level provenance review and the corresponding complete licence texts.

Evidence: `docs/security/CADLE_LICENSE_AUDIT.md` and
`docs/evidence/cadle-dependency-audit.json`.


## Fonts for native game menus

### Noto Sans

The unmodified Noto Sans Regular font is embedded in the native game UI. [Noto Sans v2.015 release](https://github.com/notofonts/latin-greek-cyrillic/releases/tag/NotoSans-v2.015).
Upstream file NotoSans/hinted/ttf/NotoSans-Regular.ttf. SHA-256 478c558ea716033cd60c03438f628dfa75694dcf6b5f6d505a2f05fd2b4f3823.

### Fira Mono

The native game UI embeds the unmodified Fira Mono Medium 3.206 as a fallback
when Bevy cannot register Noto Sans. Upstream file `ttf/FiraMono-Medium.ttf` from
commit `b6edc9e79c720c8151c553d22706bd24c3ef4d93`.
SHA-256 5f9173ce3d05fadef74c7eed06570d54e4f75bd0cd9860726fb2987a7f848292.
[Fira Mono 3.206 release](https://github.com/mozilla/Fira/releases/tag/4.106).

Bevy 0.19.1 separately embeds its `bevy_text/src/FiraMono-subset.ttf` as the
engine default font. SHA-256 45131c5e913a5c7b4311101303e3c320a97b93a27a64b7262b533ee0d31ae03c.
[Fira upstream license](https://github.com/mozilla/Fira/blob/b6edc9e79c720c8151c553d22706bd24c3ef4d93/LICENSE).

The upstream copyright notices and the license for both fonts follow.

~~~text
Copyright 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic)
Digitized data copyright (c) 2012-2015, The Mozilla Foundation and Telefonica S.A.
with Reserved Font Name < Fira >

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
https://scripts.sil.org/OFL


-----------------------------------------------------------
SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007
-----------------------------------------------------------

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.

The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply
to any document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may
include source files, build scripts and documentation.

"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).

"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).

"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.

"Author" refers to any designer, engineer, programmer, technical
writer or other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining
a copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components,
in Original or Modified Versions, may be sold by itself.

2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or
in the appropriate machine-readable metadata fields within text or
binary files as long as those fields can be easily viewed by the user.

3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.

4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any
Modified Version, except to acknowledge the contribution(s) of the
Copyright Holder(s) and the Author(s) or with their explicit written
permission.

5) The Font Software, modified or unmodified, in part or in whole,
must be distributed entirely under this license, and must not be
distributed under any other license. The requirement for fonts to
remain under this license does not apply to any document created
using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are
not met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT
OF COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM
OTHER DEALINGS IN THE FONT SOFTWARE.
~~~
