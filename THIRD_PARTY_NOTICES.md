# Third-party notices

## HidHide (MIT)

- Source: https://github.com/nefarius/HidHide, file `Shared/HidHideIoctlContract.h`, read on 8 December 2026.
- Ported into `crates/hidhide-client/src/contract.rs`: the control-device contract, that is the IOCTL
  codes (`CTL_CODE(32769, 2048..=2057, METHOD_BUFFERED, FILE_READ_DATA)`) and the MULTI_SZ list format.
  The Rust code is written from scratch; no other HidHide source was copied.

```
MIT License

Copyright (c) 2020 Eric Korff de Gidts
Copyright (c) 2021-2024 Benjamin Höglinger-Stelzer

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

## Others

When code from permissively licensed sources is ported (SDL: zlib, Chromium: BSD-3-Clause,
ViGEmBus and DsHidMini: BSD-3-Clause, HidHide: MIT), add an entry here with the source file,
upstream license text and a note on what was ported. Code from GPL sources (DS4Windows,
InputPlumber, the Linux kernel, the VIIPER server) must never be copied.

Dependencies pulled in through Cargo are checked by `cargo deny check licenses`.
