# Embedded SPICE client

Unmodified spice-html5 **0.3.0**, LGPL-3.0-or-later, with third-party notices retained in each file. The independent host application and WebSocket/TLS bridge retain the repository's MIT license.

- Upstream: https://gitlab.freedesktop.org/spice/spice-html5
- Archive: https://deb.debian.org/debian/pool/main/s/spice-html5/spice-html5_0.3.0.orig.tar.xz
- SHA-256: `fb710df552f0a9a7ccab21534719d05a24b8650b6939796dd0f94a516a7420a6`
- Runtime files under `src`, `COPYING` and `COPYING.LESSER` are copied unchanged from that archive. The unused legacy ES-module polyfill is omitted because WebView2 supports native modules. Complete runtime source is installed alongside the app and may be inspected, modified or replaced without rebuilding the host.
- `index.html`, `client.js` and `client.css` form the application's integration wrapper.

Supports graphical display, keyboard and mouse, with upstream display/codec limitations. USB redirection and full Virt-Viewer feature parity are not provided.
