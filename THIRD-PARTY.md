# Third-party notices

## Microsoft Visual C++ runtime

The Windows packages carry `msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` and `vcomp140.dll` in the `speech`
folder, unchanged. Copyright (c) Microsoft Corporation. They are distributable code of Visual Studio, under its license terms.

## Bundled models

Openfall uses Smart Turn to detect the end of speech on macOS, Windows, and Linux. The following license
covers the bundled model.

BSD 2-Clause License

Copyright (c) 2024-2025, Daily

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Model weights: https://github.com/pipecat-ai/smart-turn / https://huggingface.co/pipecat-ai/smart-turn-v3

### Request classifier

meant.bin was trained by main.swift in native/macos/meant on the lines that data.py writes. It holds only
numbers. The sentences come from:

- MASSIVE 1.0, Amazon.com Inc., CC BY 4.0, https://github.com/alexa/massive
  (with sentences from SLURP, Bastianelli et al., CC BY 4.0)
- Tatoeba, the Tatoeba contributors, CC BY 2.0 FR, https://tatoeba.org
- AMI Meeting Corpus and ICSI Meeting Corpus transcripts, CC BY 4.0, https://groups.inf.ed.ac.uk/ami/
- patterns written for Openfall, in data.py

## Local speech recognition (Windows and Linux)

Openfall invokes `whisper.cpp` (`whisper-cli` and, when available, `whisper-server`) and optionally Silero VAD locally for speech recognition and speech-end detection on Windows and Linux.

### whisper.cpp

```text
MIT License

Copyright (c) 2023-2024 The ggml authors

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

### Silero VAD

```text
MIT License

Copyright (c) 2024 snakers4 / Silero Team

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

## Rust dependencies

The engine and runner use the packages listed below. Each link opens the
source distribution for the version in Cargo.lock, including its license
information. The list includes build dependencies and optional features.
Which packages ship depends on the platform and build configuration.

- [ab_glyph 0.2.33](https://docs.rs/crate/ab_glyph/0.2.33/source/)
- [ab_glyph_rasterizer 0.1.10](https://docs.rs/crate/ab_glyph_rasterizer/0.1.10/source/)
- [accessibility-sys 0.2.0](https://docs.rs/crate/accessibility-sys/0.2.0/source/)
- [adler2 2.0.1](https://docs.rs/crate/adler2/2.0.1/source/)
- [adobe-cmap-parser 0.4.1](https://docs.rs/crate/adobe-cmap-parser/0.4.1/source/)
- [aead 0.6.1](https://docs.rs/crate/aead/0.6.1/source/)
- [aes 0.8.4](https://docs.rs/crate/aes/0.8.4/source/)
- [aes 0.9.2](https://docs.rs/crate/aes/0.9.2/source/)
- [aes-gcm 0.11.1](https://docs.rs/crate/aes-gcm/0.11.1/source/)
- [ahash 0.8.17](https://docs.rs/crate/ahash/0.8.17/source/)
- [allocator-api2 0.2.22](https://docs.rs/crate/allocator-api2/0.2.22/source/)
- [alsa 0.9.1](https://docs.rs/crate/alsa/0.9.1/source/)
- [alsa-sys 0.3.1](https://docs.rs/crate/alsa-sys/0.3.1/source/)
- [android-activity 0.6.2](https://docs.rs/crate/android-activity/0.6.2/source/)
- [android_system_properties 0.1.7](https://docs.rs/crate/android_system_properties/0.1.7/source/)
- [arboard 3.7.0](https://docs.rs/crate/arboard/3.7.0/source/)
- [arc-swap 1.9.5](https://docs.rs/crate/arc-swap/1.9.5/source/)
- [arrayvec 0.7.9](https://docs.rs/crate/arrayvec/0.7.9/source/)
- [as-raw-xcb-connection 1.0.1](https://docs.rs/crate/as-raw-xcb-connection/1.0.1/source/)
- [ash 0.38.0+1.3.281](https://docs.rs/crate/ash/0.38.0+1.3.281/source/)
- [async-broadcast 0.7.2](https://docs.rs/crate/async-broadcast/0.7.2/source/)
- [async-channel 2.5.0](https://docs.rs/crate/async-channel/2.5.0/source/)
- [async-executor 1.14.1](https://docs.rs/crate/async-executor/1.14.1/source/)
- [async-fs 2.3.0](https://docs.rs/crate/async-fs/2.3.0/source/)
- [async-io 2.7.0](https://docs.rs/crate/async-io/2.7.0/source/)
- [async-lock 3.5.0](https://docs.rs/crate/async-lock/3.5.0/source/)
- [async-process 2.6.0](https://docs.rs/crate/async-process/2.6.0/source/)
- [async-recursion 1.2.0](https://docs.rs/crate/async-recursion/1.2.0/source/)
- [async-signal 0.2.15](https://docs.rs/crate/async-signal/0.2.15/source/)
- [async-task 4.8.0](https://docs.rs/crate/async-task/4.8.0/source/)
- [async-trait 0.1.92](https://docs.rs/crate/async-trait/0.1.92/source/)
- [atomic-waker 1.1.2](https://docs.rs/crate/atomic-waker/1.1.2/source/)
- [autocfg 1.5.2](https://docs.rs/crate/autocfg/1.5.2/source/)
- [base16ct 1.0.0](https://docs.rs/crate/base16ct/1.0.0/source/)
- [base64ct 1.8.3](https://docs.rs/crate/base64ct/1.8.3/source/)
- [bit-set 0.8.0](https://docs.rs/crate/bit-set/0.8.0/source/)
- [bit-vec 0.8.0](https://docs.rs/crate/bit-vec/0.8.0/source/)
- [bitflags 1.3.2](https://docs.rs/crate/bitflags/1.3.2/source/)
- [bitflags 2.13.2](https://docs.rs/crate/bitflags/2.13.2/source/)
- [blake2 0.11.0](https://docs.rs/crate/blake2/0.11.0/source/)
- [blake3 1.8.9](https://docs.rs/crate/blake3/1.8.9/source/)
- [block 0.1.6](https://docs.rs/crate/block/0.1.6/source/)
- [block-buffer 0.10.4](https://docs.rs/crate/block-buffer/0.10.4/source/)
- [block-buffer 0.12.3](https://docs.rs/crate/block-buffer/0.12.3/source/)
- [block-padding 0.3.3](https://docs.rs/crate/block-padding/0.3.3/source/)
- [block2 0.5.1](https://docs.rs/crate/block2/0.5.1/source/)
- [blocking 1.7.0](https://docs.rs/crate/blocking/1.7.0/source/)
- [bumpalo 3.20.4](https://docs.rs/crate/bumpalo/3.20.4/source/)
- [bytecount 0.6.9](https://docs.rs/crate/bytecount/0.6.9/source/)
- [bytemuck 1.25.2](https://docs.rs/crate/bytemuck/1.25.2/source/)
- [bytemuck_derive 1.12.1](https://docs.rs/crate/bytemuck_derive/1.12.1/source/)
- [byteorder-lite 0.1.0](https://docs.rs/crate/byteorder-lite/0.1.0/source/)
- [bytes 1.12.2](https://docs.rs/crate/bytes/1.12.2/source/)
- [calloop 0.13.0](https://docs.rs/crate/calloop/0.13.0/source/)
- [calloop 0.14.5](https://docs.rs/crate/calloop/0.14.5/source/)
- [calloop-wayland-source 0.3.0](https://docs.rs/crate/calloop-wayland-source/0.3.0/source/)
- [calloop-wayland-source 0.4.2](https://docs.rs/crate/calloop-wayland-source/0.4.2/source/)
- [cbc 0.1.2](https://docs.rs/crate/cbc/0.1.2/source/)
- [cc 1.15.0](https://docs.rs/crate/cc/1.15.0/source/)
- [cesu8 1.1.0](https://docs.rs/crate/cesu8/1.1.0/source/)
- [cff-parser 0.1.0](https://docs.rs/crate/cff-parser/0.1.0/source/)
- [cfg-if 1.0.5](https://docs.rs/crate/cfg-if/1.0.5/source/)
- [cfg_aliases 0.2.2](https://docs.rs/crate/cfg_aliases/0.2.2/source/)
- [cgl 0.3.2](https://docs.rs/crate/cgl/0.3.2/source/)
- [chacha20 0.10.2](https://docs.rs/crate/chacha20/0.10.2/source/)
- [chacha20poly1305 0.11.0](https://docs.rs/crate/chacha20poly1305/0.11.0/source/)
- [chrono 0.4.46](https://docs.rs/crate/chrono/0.4.46/source/)
- [cipher 0.4.4](https://docs.rs/crate/cipher/0.4.4/source/)
- [cipher 0.5.3](https://docs.rs/crate/cipher/0.5.3/source/)
- [clipboard-win 5.5.0](https://docs.rs/crate/clipboard-win/5.5.0/source/)
- [cmov 0.5.4](https://docs.rs/crate/cmov/0.5.4/source/)
- [codespan-reporting 0.11.1](https://docs.rs/crate/codespan-reporting/0.11.1/source/)
- [combine 4.6.10](https://docs.rs/crate/combine/4.6.10/source/)
- [concurrent-queue 2.5.0](https://docs.rs/crate/concurrent-queue/2.5.0/source/)
- [const-oid 0.10.3](https://docs.rs/crate/const-oid/0.10.3/source/)
- [constant_time_eq 0.6.2](https://docs.rs/crate/constant_time_eq/0.6.2/source/)
- [core-foundation 0.10.1](https://docs.rs/crate/core-foundation/0.10.1/source/)
- [core-foundation 0.9.4](https://docs.rs/crate/core-foundation/0.9.4/source/)
- [core-foundation-sys 0.8.7](https://docs.rs/crate/core-foundation-sys/0.8.7/source/)
- [core-graphics 0.23.2](https://docs.rs/crate/core-graphics/0.23.2/source/)
- [core-graphics-types 0.1.3](https://docs.rs/crate/core-graphics-types/0.1.3/source/)
- [core_detect 1.0.0](https://docs.rs/crate/core_detect/1.0.0/source/)
- [coreaudio-rs 0.13.0](https://docs.rs/crate/coreaudio-rs/0.13.0/source/)
- [cpal 0.16.0](https://docs.rs/crate/cpal/0.16.0/source/)
- [cpubits 0.1.1](https://docs.rs/crate/cpubits/0.1.1/source/)
- [cpufeatures 0.2.17](https://docs.rs/crate/cpufeatures/0.2.17/source/)
- [cpufeatures 0.3.2](https://docs.rs/crate/cpufeatures/0.3.2/source/)
- [crc32fast 1.5.6](https://docs.rs/crate/crc32fast/1.5.6/source/)
- [crossbeam-deque 0.8.8](https://docs.rs/crate/crossbeam-deque/0.8.8/source/)
- [crossbeam-epoch 0.9.21](https://docs.rs/crate/crossbeam-epoch/0.9.21/source/)
- [crossbeam-utils 0.8.23](https://docs.rs/crate/crossbeam-utils/0.8.23/source/)
- [crunchy 0.2.4](https://docs.rs/crate/crunchy/0.2.4/source/)
- [crypto-bigint 0.7.12](https://docs.rs/crate/crypto-bigint/0.7.12/source/)
- [crypto-common 0.1.7](https://docs.rs/crate/crypto-common/0.1.7/source/)
- [crypto-common 0.2.2](https://docs.rs/crate/crypto-common/0.2.2/source/)
- [ctr 0.10.1](https://docs.rs/crate/ctr/0.10.1/source/)
- [ctutils 0.4.9](https://docs.rs/crate/ctutils/0.4.9/source/)
- [cursor-icon 1.2.0](https://docs.rs/crate/cursor-icon/1.2.0/source/)
- [curve25519-dalek 5.1.1](https://docs.rs/crate/curve25519-dalek/5.1.1/source/)
- [curve25519-dalek-derive 0.1.1](https://docs.rs/crate/curve25519-dalek-derive/0.1.1/source/)
- [dashmap 6.2.1](https://docs.rs/crate/dashmap/6.2.1/source/)
- [dasp_sample 0.11.0](https://docs.rs/crate/dasp_sample/0.11.0/source/)
- [data-encoding 2.11.1](https://docs.rs/crate/data-encoding/2.11.1/source/)
- [der 0.8.3](https://docs.rs/crate/der/0.8.3/source/)
- [digest 0.10.7](https://docs.rs/crate/digest/0.10.7/source/)
- [digest 0.11.3](https://docs.rs/crate/digest/0.11.3/source/)
- [dispatch 0.2.0](https://docs.rs/crate/dispatch/0.2.0/source/)
- [dispatch2 0.3.1](https://docs.rs/crate/dispatch2/0.3.1/source/)
- [displaydoc 0.2.7](https://docs.rs/crate/displaydoc/0.2.7/source/)
- [dlib 0.5.3](https://docs.rs/crate/dlib/0.5.3/source/)
- [document-features 0.2.12](https://docs.rs/crate/document-features/0.2.12/source/)
- [downcast-rs 1.2.1](https://docs.rs/crate/downcast-rs/1.2.1/source/)
- [dpi 0.1.2](https://docs.rs/crate/dpi/0.1.2/source/)
- [ecb 0.1.2](https://docs.rs/crate/ecb/0.1.2/source/)
- [ecdsa 0.17.1](https://docs.rs/crate/ecdsa/0.17.1/source/)
- [ecolor 0.31.1](https://docs.rs/crate/ecolor/0.31.1/source/)
- [ed25519 3.0.0](https://docs.rs/crate/ed25519/3.0.0/source/)
- [ed25519-dalek 3.0.0](https://docs.rs/crate/ed25519-dalek/3.0.0/source/)
- [eframe 0.31.1](https://docs.rs/crate/eframe/0.31.1/source/)
- [egui 0.31.1](https://docs.rs/crate/egui/0.31.1/source/)
- [egui-wgpu 0.31.1](https://docs.rs/crate/egui-wgpu/0.31.1/source/)
- [egui-winit 0.31.1](https://docs.rs/crate/egui-winit/0.31.1/source/)
- [egui_glow 0.31.1](https://docs.rs/crate/egui_glow/0.31.1/source/)
- [either 1.19.0](https://docs.rs/crate/either/1.19.0/source/)
- [elliptic-curve 0.14.3](https://docs.rs/crate/elliptic-curve/0.14.3/source/)
- [emath 0.31.1](https://docs.rs/crate/emath/0.31.1/source/)
- [encoding_rs 0.8.44](https://docs.rs/crate/encoding_rs/0.8.44/source/)
- [endi 1.1.1](https://docs.rs/crate/endi/1.1.1/source/)
- [enumflags2 0.7.12](https://docs.rs/crate/enumflags2/0.7.12/source/)
- [enumflags2_derive 0.7.12](https://docs.rs/crate/enumflags2_derive/0.7.12/source/)
- [epaint 0.31.1](https://docs.rs/crate/epaint/0.31.1/source/)
- [epaint_default_fonts 0.31.1](https://docs.rs/crate/epaint_default_fonts/0.31.1/source/)
- [equivalent 1.0.3](https://docs.rs/crate/equivalent/1.0.3/source/)
- [errno 0.3.15](https://docs.rs/crate/errno/0.3.15/source/)
- [error-code 3.4.0](https://docs.rs/crate/error-code/3.4.0/source/)
- [euclid 0.20.14](https://docs.rs/crate/euclid/0.20.14/source/)
- [event-listener 5.4.2](https://docs.rs/crate/event-listener/5.4.2/source/)
- [event-listener-strategy 0.5.4](https://docs.rs/crate/event-listener-strategy/0.5.4/source/)
- [fallible-iterator 0.3.0](https://docs.rs/crate/fallible-iterator/0.3.0/source/)
- [fallible-streaming-iterator 0.1.9](https://docs.rs/crate/fallible-streaming-iterator/0.1.9/source/)
- [fastrand 2.5.0](https://docs.rs/crate/fastrand/2.5.0/source/)
- [fax 0.2.7](https://docs.rs/crate/fax/0.2.7/source/)
- [fdeflate 0.3.7](https://docs.rs/crate/fdeflate/0.3.7/source/)
- [ff 0.14.0](https://docs.rs/crate/ff/0.14.0/source/)
- [fiat-crypto 0.3.0](https://docs.rs/crate/fiat-crypto/0.3.0/source/)
- [find-msvc-tools 0.1.18](https://docs.rs/crate/find-msvc-tools/0.1.18/source/)
- [flate2 1.1.11](https://docs.rs/crate/flate2/1.1.11/source/)
- [foldhash 0.1.5](https://docs.rs/crate/foldhash/0.1.5/source/)
- [foldhash 0.2.0](https://docs.rs/crate/foldhash/0.2.0/source/)
- [foreign-types 0.5.0](https://docs.rs/crate/foreign-types/0.5.0/source/)
- [foreign-types-macros 0.2.4](https://docs.rs/crate/foreign-types-macros/0.2.4/source/)
- [foreign-types-shared 0.3.1](https://docs.rs/crate/foreign-types-shared/0.3.1/source/)
- [form_urlencoded 1.2.3](https://docs.rs/crate/form_urlencoded/1.2.3/source/)
- [futures-core 0.3.34](https://docs.rs/crate/futures-core/0.3.34/source/)
- [futures-io 0.3.34](https://docs.rs/crate/futures-io/0.3.34/source/)
- [futures-lite 2.7.0](https://docs.rs/crate/futures-lite/2.7.0/source/)
- [futures-sink 0.3.34](https://docs.rs/crate/futures-sink/0.3.34/source/)
- [futures-task 0.3.34](https://docs.rs/crate/futures-task/0.3.34/source/)
- [futures-util 0.3.34](https://docs.rs/crate/futures-util/0.3.34/source/)
- [generic-array 0.14.7](https://docs.rs/crate/generic-array/0.14.7/source/)
- [gethostname 1.1.0](https://docs.rs/crate/gethostname/1.1.0/source/)
- [getrandom 0.2.17](https://docs.rs/crate/getrandom/0.2.17/source/)
- [getrandom 0.3.4](https://docs.rs/crate/getrandom/0.3.4/source/)
- [getrandom 0.4.4](https://docs.rs/crate/getrandom/0.4.4/source/)
- [ghash 0.6.0](https://docs.rs/crate/ghash/0.6.0/source/)
- [gl_generator 0.14.0](https://docs.rs/crate/gl_generator/0.14.0/source/)
- [glow 0.16.0](https://docs.rs/crate/glow/0.16.0/source/)
- [glutin 0.32.3](https://docs.rs/crate/glutin/0.32.3/source/)
- [glutin-winit 0.5.0](https://docs.rs/crate/glutin-winit/0.5.0/source/)
- [glutin_egl_sys 0.7.1](https://docs.rs/crate/glutin_egl_sys/0.7.1/source/)
- [glutin_glx_sys 0.6.1](https://docs.rs/crate/glutin_glx_sys/0.6.1/source/)
- [glutin_wgl_sys 0.6.1](https://docs.rs/crate/glutin_wgl_sys/0.6.1/source/)
- [gpu-alloc 0.6.2](https://docs.rs/crate/gpu-alloc/0.6.2/source/)
- [gpu-alloc-types 0.3.1](https://docs.rs/crate/gpu-alloc-types/0.3.1/source/)
- [gpu-descriptor 0.3.2](https://docs.rs/crate/gpu-descriptor/0.3.2/source/)
- [gpu-descriptor-types 0.2.0](https://docs.rs/crate/gpu-descriptor-types/0.2.0/source/)
- [group 0.14.0](https://docs.rs/crate/group/0.14.0/source/)
- [half 2.7.1](https://docs.rs/crate/half/2.7.1/source/)
- [hashbrown 0.14.5](https://docs.rs/crate/hashbrown/0.14.5/source/)
- [hashbrown 0.15.5](https://docs.rs/crate/hashbrown/0.15.5/source/)
- [hashbrown 0.16.1](https://docs.rs/crate/hashbrown/0.16.1/source/)
- [hashbrown 0.17.2](https://docs.rs/crate/hashbrown/0.17.2/source/)
- [hashlink 0.12.3](https://docs.rs/crate/hashlink/0.12.3/source/)
- [heck 0.5.0](https://docs.rs/crate/heck/0.5.0/source/)
- [hermit-abi 0.5.3](https://docs.rs/crate/hermit-abi/0.5.3/source/)
- [hex 0.4.3](https://docs.rs/crate/hex/0.4.3/source/)
- [hexf-parse 0.2.1](https://docs.rs/crate/hexf-parse/0.2.1/source/)
- [hkdf 0.13.0](https://docs.rs/crate/hkdf/0.13.0/source/)
- [hmac 0.13.0](https://docs.rs/crate/hmac/0.13.0/source/)
- [http 1.6.0](https://docs.rs/crate/http/1.6.0/source/)
- [httparse 1.10.1](https://docs.rs/crate/httparse/1.10.1/source/)
- [hybrid-array 0.4.16](https://docs.rs/crate/hybrid-array/0.4.16/source/)
- [iana-time-zone 0.1.65](https://docs.rs/crate/iana-time-zone/0.1.65/source/)
- [iana-time-zone-haiku 0.1.2](https://docs.rs/crate/iana-time-zone-haiku/0.1.2/source/)
- [icu_collections 2.4.0](https://docs.rs/crate/icu_collections/2.4.0/source/)
- [icu_locale_core 2.4.0](https://docs.rs/crate/icu_locale_core/2.4.0/source/)
- [icu_normalizer 2.4.0](https://docs.rs/crate/icu_normalizer/2.4.0/source/)
- [icu_normalizer_data 2.4.0](https://docs.rs/crate/icu_normalizer_data/2.4.0/source/)
- [icu_properties 2.4.0](https://docs.rs/crate/icu_properties/2.4.0/source/)
- [icu_properties_data 2.4.0](https://docs.rs/crate/icu_properties_data/2.4.0/source/)
- [icu_provider 2.4.0](https://docs.rs/crate/icu_provider/2.4.0/source/)
- [idna 1.1.0](https://docs.rs/crate/idna/1.1.0/source/)
- [idna_adapter 1.2.2](https://docs.rs/crate/idna_adapter/1.2.2/source/)
- [image 0.25.10](https://docs.rs/crate/image/0.25.10/source/)
- [indexmap 2.15.0](https://docs.rs/crate/indexmap/2.15.0/source/)
- [inout 0.1.4](https://docs.rs/crate/inout/0.1.4/source/)
- [inout 0.2.6](https://docs.rs/crate/inout/0.2.6/source/)
- [itoa 1.0.19](https://docs.rs/crate/itoa/1.0.19/source/)
- [jni 0.21.1](https://docs.rs/crate/jni/0.21.1/source/)
- [jni 0.22.5](https://docs.rs/crate/jni/0.22.5/source/)
- [jni-macros 0.22.5](https://docs.rs/crate/jni-macros/0.22.5/source/)
- [jni-sys 0.3.1](https://docs.rs/crate/jni-sys/0.3.1/source/)
- [jni-sys 0.4.1](https://docs.rs/crate/jni-sys/0.4.1/source/)
- [jni-sys-macros 0.4.1](https://docs.rs/crate/jni-sys-macros/0.4.1/source/)
- [jobserver 0.1.36](https://docs.rs/crate/jobserver/0.1.36/source/)
- [jpeg-encoder 0.6.1](https://docs.rs/crate/jpeg-encoder/0.6.1/source/)
- [js-sys 0.3.107](https://docs.rs/crate/js-sys/0.3.107/source/)
- [khronos-egl 6.0.0](https://docs.rs/crate/khronos-egl/6.0.0/source/)
- [khronos_api 3.1.0](https://docs.rs/crate/khronos_api/3.1.0/source/)
- [libc 0.2.192](https://docs.rs/crate/libc/0.2.192/source/)
- [libloading 0.8.9](https://docs.rs/crate/libloading/0.8.9/source/)
- [libredox 0.1.25](https://docs.rs/crate/libredox/0.1.25/source/)
- [libsqlite3-sys 0.38.2](https://docs.rs/crate/libsqlite3-sys/0.38.2/source/)
- [linux-raw-sys 0.12.1](https://docs.rs/crate/linux-raw-sys/0.12.1/source/)
- [linux-raw-sys 0.4.15](https://docs.rs/crate/linux-raw-sys/0.4.15/source/)
- [litemap 0.8.3](https://docs.rs/crate/litemap/0.8.3/source/)
- [litrs 1.1.0](https://docs.rs/crate/litrs/1.1.0/source/)
- [lock_api 0.4.14](https://docs.rs/crate/lock_api/0.4.14/source/)
- [log 0.4.35](https://docs.rs/crate/log/0.4.35/source/)
- [lopdf 0.38.0](https://docs.rs/crate/lopdf/0.38.0/source/)
- [mach2 0.4.3](https://docs.rs/crate/mach2/0.4.3/source/)
- [malloc_buf 0.0.6](https://docs.rs/crate/malloc_buf/0.0.6/source/)
- [md-5 0.10.6](https://docs.rs/crate/md-5/0.10.6/source/)
- [memchr 2.8.4](https://docs.rs/crate/memchr/2.8.4/source/)
- [memmap2 0.9.12](https://docs.rs/crate/memmap2/0.9.12/source/)
- [memoffset 0.9.1](https://docs.rs/crate/memoffset/0.9.1/source/)
- [metal 0.31.0](https://docs.rs/crate/metal/0.31.0/source/)
- [miniz_oxide 0.8.9](https://docs.rs/crate/miniz_oxide/0.8.9/source/)
- [miniz_oxide 0.9.1](https://docs.rs/crate/miniz_oxide/0.9.1/source/)
- [moxcms 0.8.2](https://docs.rs/crate/moxcms/0.8.2/source/)
- [multiversion_no_op 1.0.0](https://docs.rs/crate/multiversion_no_op/1.0.0/source/)
- [naga 24.0.0](https://docs.rs/crate/naga/24.0.0/source/)
- [ndk 0.9.0](https://docs.rs/crate/ndk/0.9.0/source/)
- [ndk-context 0.1.1](https://docs.rs/crate/ndk-context/0.1.1/source/)
- [ndk-sys 0.5.0+25.2.9519653](https://docs.rs/crate/ndk-sys/0.5.0+25.2.9519653/source/)
- [ndk-sys 0.6.0+11769913](https://docs.rs/crate/ndk-sys/0.6.0+11769913/source/)
- [nix 0.29.0](https://docs.rs/crate/nix/0.29.0/source/)
- [nohash-hasher 0.2.0](https://docs.rs/crate/nohash-hasher/0.2.0/source/)
- [nom 8.0.0](https://docs.rs/crate/nom/8.0.0/source/)
- [nom_locate 5.0.0](https://docs.rs/crate/nom_locate/5.0.0/source/)
- [num-derive 0.4.2](https://docs.rs/crate/num-derive/0.4.2/source/)
- [num-traits 0.2.19](https://docs.rs/crate/num-traits/0.2.19/source/)
- [num_cpus 1.17.0](https://docs.rs/crate/num_cpus/1.17.0/source/)
- [num_enum 0.7.6](https://docs.rs/crate/num_enum/0.7.6/source/)
- [num_enum_derive 0.7.6](https://docs.rs/crate/num_enum_derive/0.7.6/source/)
- [objc 0.2.7](https://docs.rs/crate/objc/0.2.7/source/)
- [objc-sys 0.3.5](https://docs.rs/crate/objc-sys/0.3.5/source/)
- [objc2 0.5.3](https://docs.rs/crate/objc2/0.5.3/source/)
- [objc2 0.6.5](https://docs.rs/crate/objc2/0.6.5/source/)
- [objc2-app-kit 0.2.2](https://docs.rs/crate/objc2-app-kit/0.2.2/source/)
- [objc2-app-kit 0.3.2](https://docs.rs/crate/objc2-app-kit/0.3.2/source/)
- [objc2-audio-toolbox 0.3.2](https://docs.rs/crate/objc2-audio-toolbox/0.3.2/source/)
- [objc2-cloud-kit 0.2.2](https://docs.rs/crate/objc2-cloud-kit/0.2.2/source/)
- [objc2-contacts 0.2.2](https://docs.rs/crate/objc2-contacts/0.2.2/source/)
- [objc2-core-audio 0.3.2](https://docs.rs/crate/objc2-core-audio/0.3.2/source/)
- [objc2-core-audio-types 0.3.2](https://docs.rs/crate/objc2-core-audio-types/0.3.2/source/)
- [objc2-core-data 0.2.2](https://docs.rs/crate/objc2-core-data/0.2.2/source/)
- [objc2-core-foundation 0.3.2](https://docs.rs/crate/objc2-core-foundation/0.3.2/source/)
- [objc2-core-graphics 0.3.2](https://docs.rs/crate/objc2-core-graphics/0.3.2/source/)
- [objc2-core-image 0.2.2](https://docs.rs/crate/objc2-core-image/0.2.2/source/)
- [objc2-core-location 0.2.2](https://docs.rs/crate/objc2-core-location/0.2.2/source/)
- [objc2-encode 4.1.0](https://docs.rs/crate/objc2-encode/4.1.0/source/)
- [objc2-foundation 0.2.2](https://docs.rs/crate/objc2-foundation/0.2.2/source/)
- [objc2-foundation 0.3.2](https://docs.rs/crate/objc2-foundation/0.3.2/source/)
- [objc2-io-surface 0.3.2](https://docs.rs/crate/objc2-io-surface/0.3.2/source/)
- [objc2-link-presentation 0.2.2](https://docs.rs/crate/objc2-link-presentation/0.2.2/source/)
- [objc2-metal 0.2.2](https://docs.rs/crate/objc2-metal/0.2.2/source/)
- [objc2-quartz-core 0.2.2](https://docs.rs/crate/objc2-quartz-core/0.2.2/source/)
- [objc2-symbols 0.2.2](https://docs.rs/crate/objc2-symbols/0.2.2/source/)
- [objc2-ui-kit 0.2.2](https://docs.rs/crate/objc2-ui-kit/0.2.2/source/)
- [objc2-uniform-type-identifiers 0.2.2](https://docs.rs/crate/objc2-uniform-type-identifiers/0.2.2/source/)
- [objc2-user-notifications 0.2.2](https://docs.rs/crate/objc2-user-notifications/0.2.2/source/)
- [once_cell 1.21.4](https://docs.rs/crate/once_cell/1.21.4/source/)
- [openssl-probe 0.2.2](https://docs.rs/crate/openssl-probe/0.2.2/source/)
- [orbclient 0.3.55](https://docs.rs/crate/orbclient/0.3.55/source/)
- [ordered-float 4.6.0](https://docs.rs/crate/ordered-float/4.6.0/source/)
- [ordered-stream 0.2.1](https://docs.rs/crate/ordered-stream/0.2.1/source/)
- [owned_ttf_parser 0.25.3](https://docs.rs/crate/owned_ttf_parser/0.25.3/source/)
- [p256 0.14.0](https://docs.rs/crate/p256/0.14.0/source/)
- [parking 2.2.1](https://docs.rs/crate/parking/2.2.1/source/)
- [parking_lot 0.12.5](https://docs.rs/crate/parking_lot/0.12.5/source/)
- [parking_lot_core 0.9.12](https://docs.rs/crate/parking_lot_core/0.9.12/source/)
- [paste 1.0.15](https://docs.rs/crate/paste/1.0.15/source/)
- [pdf-extract 0.10.0](https://docs.rs/crate/pdf-extract/0.10.0/source/)
- [percent-encoding 2.3.2](https://docs.rs/crate/percent-encoding/2.3.2/source/)
- [pin-project 1.2.0](https://docs.rs/crate/pin-project/1.2.0/source/)
- [pin-project-internal 1.2.0](https://docs.rs/crate/pin-project-internal/1.2.0/source/)
- [pin-project-lite 0.2.19](https://docs.rs/crate/pin-project-lite/0.2.19/source/)
- [piper 0.2.5](https://docs.rs/crate/piper/0.2.5/source/)
- [pkcs8 0.11.0](https://docs.rs/crate/pkcs8/0.11.0/source/)
- [pkg-config 0.3.34](https://docs.rs/crate/pkg-config/0.3.34/source/)
- [plain 0.2.3](https://docs.rs/crate/plain/0.2.3/source/)
- [png 0.18.1](https://docs.rs/crate/png/0.18.1/source/)
- [polling 3.12.0](https://docs.rs/crate/polling/3.12.0/source/)
- [poly1305 0.9.1](https://docs.rs/crate/poly1305/0.9.1/source/)
- [polyval 0.7.3](https://docs.rs/crate/polyval/0.7.3/source/)
- [pom 1.1.0](https://docs.rs/crate/pom/1.1.0/source/)
- [postscript 0.14.1](https://docs.rs/crate/postscript/0.14.1/source/)
- [potential_utf 0.1.6](https://docs.rs/crate/potential_utf/0.1.6/source/)
- [ppv-lite86 0.2.21](https://docs.rs/crate/ppv-lite86/0.2.21/source/)
- [primefield 0.14.0](https://docs.rs/crate/primefield/0.14.0/source/)
- [primeorder 0.14.0](https://docs.rs/crate/primeorder/0.14.0/source/)
- [proc-macro-crate 3.5.0](https://docs.rs/crate/proc-macro-crate/3.5.0/source/)
- [proc-macro2 1.0.107](https://docs.rs/crate/proc-macro2/1.0.107/source/)
- [profiling 1.0.18](https://docs.rs/crate/profiling/1.0.18/source/)
- [pxfm 0.2.2](https://docs.rs/crate/pxfm/0.2.2/source/)
- [qrcode 0.15.0](https://docs.rs/crate/qrcode/0.15.0/source/)
- [quick-error 2.0.1](https://docs.rs/crate/quick-error/2.0.1/source/)
- [quick-xml 0.41.0](https://docs.rs/crate/quick-xml/0.41.0/source/)
- [quote 1.0.47](https://docs.rs/crate/quote/1.0.47/source/)
- [r-efi 5.3.0](https://docs.rs/crate/r-efi/5.3.0/source/)
- [r-efi 7.2.0](https://docs.rs/crate/r-efi/7.2.0/source/)
- [rand 0.10.5](https://docs.rs/crate/rand/0.10.5/source/)
- [rand 0.8.8](https://docs.rs/crate/rand/0.8.8/source/)
- [rand 0.9.5](https://docs.rs/crate/rand/0.9.5/source/)
- [rand_chacha 0.3.1](https://docs.rs/crate/rand_chacha/0.3.1/source/)
- [rand_chacha 0.9.0](https://docs.rs/crate/rand_chacha/0.9.0/source/)
- [rand_core 0.10.1](https://docs.rs/crate/rand_core/0.10.1/source/)
- [rand_core 0.6.4](https://docs.rs/crate/rand_core/0.6.4/source/)
- [rand_core 0.9.5](https://docs.rs/crate/rand_core/0.9.5/source/)
- [rangemap 1.10.0](https://docs.rs/crate/rangemap/1.10.0/source/)
- [raw-window-handle 0.6.2](https://docs.rs/crate/raw-window-handle/0.6.2/source/)
- [rayon 1.12.0](https://docs.rs/crate/rayon/1.12.0/source/)
- [rayon-core 1.13.0](https://docs.rs/crate/rayon-core/1.13.0/source/)
- [redox_syscall 0.4.1](https://docs.rs/crate/redox_syscall/0.4.1/source/)
- [redox_syscall 0.5.18](https://docs.rs/crate/redox_syscall/0.5.18/source/)
- [redox_syscall 0.9.5](https://docs.rs/crate/redox_syscall/0.9.5/source/)
- [renderdoc-sys 1.1.0](https://docs.rs/crate/renderdoc-sys/1.1.0/source/)
- [ring 0.17.14](https://docs.rs/crate/ring/0.17.14/source/)
- [rquickjs 0.15.0](https://docs.rs/crate/rquickjs/0.15.0/source/)
- [rquickjs-core 0.15.0](https://docs.rs/crate/rquickjs-core/0.15.0/source/)
- [rquickjs-sys 0.15.0](https://docs.rs/crate/rquickjs-sys/0.15.0/source/)
- [rsqlite-vfs 0.1.1](https://docs.rs/crate/rsqlite-vfs/0.1.1/source/)
- [rten 0.28.0](https://docs.rs/crate/rten/0.28.0/source/)
- [rten-base 0.28.0](https://docs.rs/crate/rten-base/0.28.0/source/)
- [rten-gemm 0.28.0](https://docs.rs/crate/rten-gemm/0.28.0/source/)
- [rten-onnx 0.28.0](https://docs.rs/crate/rten-onnx/0.28.0/source/)
- [rten-parallel 0.28.0](https://docs.rs/crate/rten-parallel/0.28.0/source/)
- [rten-shape-inference 0.28.0](https://docs.rs/crate/rten-shape-inference/0.28.0/source/)
- [rten-simd 0.28.0](https://docs.rs/crate/rten-simd/0.28.0/source/)
- [rten-tensor 0.28.0](https://docs.rs/crate/rten-tensor/0.28.0/source/)
- [rten-vecmath 0.28.0](https://docs.rs/crate/rten-vecmath/0.28.0/source/)
- [rusqlite 0.40.2](https://docs.rs/crate/rusqlite/0.40.2/source/)
- [rustc-hash 1.1.0](https://docs.rs/crate/rustc-hash/1.1.0/source/)
- [rustc-hash 2.1.5](https://docs.rs/crate/rustc-hash/2.1.5/source/)
- [rustc_version 0.4.1](https://docs.rs/crate/rustc_version/0.4.1/source/)
- [rustix 0.38.44](https://docs.rs/crate/rustix/0.38.44/source/)
- [rustix 1.1.6](https://docs.rs/crate/rustix/1.1.6/source/)
- [rustls 0.23.49](https://docs.rs/crate/rustls/0.23.49/source/)
- [rustls-native-certs 0.8.5](https://docs.rs/crate/rustls-native-certs/0.8.5/source/)
- [rustls-pki-types 1.16.0](https://docs.rs/crate/rustls-pki-types/1.16.0/source/)
- [rustls-webpki 0.103.17](https://docs.rs/crate/rustls-webpki/0.103.17/source/)
- [rustversion 1.0.23](https://docs.rs/crate/rustversion/1.0.23/source/)
- [same-file 1.0.6](https://docs.rs/crate/same-file/1.0.6/source/)
- [schannel 0.1.31](https://docs.rs/crate/schannel/0.1.31/source/)
- [scoped-tls 1.0.1](https://docs.rs/crate/scoped-tls/1.0.1/source/)
- [scopeguard 1.2.0](https://docs.rs/crate/scopeguard/1.2.0/source/)
- [sec1 0.8.1](https://docs.rs/crate/sec1/0.8.1/source/)
- [security-framework 3.7.0](https://docs.rs/crate/security-framework/3.7.0/source/)
- [security-framework-sys 2.17.0](https://docs.rs/crate/security-framework-sys/2.17.0/source/)
- [semver 1.0.28](https://docs.rs/crate/semver/1.0.28/source/)
- [serde 1.0.230](https://docs.rs/crate/serde/1.0.230/source/)
- [serde_core 1.0.230](https://docs.rs/crate/serde_core/1.0.230/source/)
- [serde_derive 1.0.230](https://docs.rs/crate/serde_derive/1.0.230/source/)
- [serde_json 1.0.157](https://docs.rs/crate/serde_json/1.0.157/source/)
- [serde_repr 0.1.21](https://docs.rs/crate/serde_repr/0.1.21/source/)
- [serdect 0.4.3](https://docs.rs/crate/serdect/0.4.3/source/)
- [sha1 0.10.7](https://docs.rs/crate/sha1/0.10.7/source/)
- [sha1 0.11.0](https://docs.rs/crate/sha1/0.11.0/source/)
- [sha2 0.10.9](https://docs.rs/crate/sha2/0.10.9/source/)
- [sha2 0.11.3](https://docs.rs/crate/sha2/0.11.3/source/)
- [shlex 2.0.1](https://docs.rs/crate/shlex/2.0.1/source/)
- [signal-hook-registry 1.4.9](https://docs.rs/crate/signal-hook-registry/1.4.9/source/)
- [signature 3.0.0](https://docs.rs/crate/signature/3.0.0/source/)
- [simd-adler32 0.3.10](https://docs.rs/crate/simd-adler32/0.3.10/source/)
- [simd_cesu8 1.2.1](https://docs.rs/crate/simd_cesu8/1.2.1/source/)
- [simdutf8 0.1.5](https://docs.rs/crate/simdutf8/0.1.5/source/)
- [slab 0.4.12](https://docs.rs/crate/slab/0.4.12/source/)
- [slotmap 1.1.1](https://docs.rs/crate/slotmap/1.1.1/source/)
- [smallstr 0.3.1](https://docs.rs/crate/smallstr/0.3.1/source/)
- [smallvec 1.16.7](https://docs.rs/crate/smallvec/1.16.7/source/)
- [smithay-client-toolkit 0.19.2](https://docs.rs/crate/smithay-client-toolkit/0.19.2/source/)
- [smithay-client-toolkit 0.20.0](https://docs.rs/crate/smithay-client-toolkit/0.20.0/source/)
- [smithay-clipboard 0.7.3](https://docs.rs/crate/smithay-clipboard/0.7.3/source/)
- [smol_str 0.2.2](https://docs.rs/crate/smol_str/0.2.2/source/)
- [snow 0.10.3](https://docs.rs/crate/snow/0.10.3/source/)
- [spirv 0.3.0+sdk-1.3.268.0](https://docs.rs/crate/spirv/0.3.0+sdk-1.3.268.0/source/)
- [spki 0.8.1](https://docs.rs/crate/spki/0.8.1/source/)
- [sqlite-wasm-rs 0.5.5](https://docs.rs/crate/sqlite-wasm-rs/0.5.5/source/)
- [stable_deref_trait 1.2.1](https://docs.rs/crate/stable_deref_trait/1.2.1/source/)
- [static_assertions 1.1.0](https://docs.rs/crate/static_assertions/1.1.0/source/)
- [stringprep 0.1.5](https://docs.rs/crate/stringprep/0.1.5/source/)
- [strum 0.26.3](https://docs.rs/crate/strum/0.26.3/source/)
- [strum_macros 0.26.4](https://docs.rs/crate/strum_macros/0.26.4/source/)
- [subtle 2.6.1](https://docs.rs/crate/subtle/2.6.1/source/)
- [syn 2.0.119](https://docs.rs/crate/syn/2.0.119/source/)
- [syn 3.0.10](https://docs.rs/crate/syn/3.0.10/source/)
- [synstructure 0.14.0](https://docs.rs/crate/synstructure/0.14.0/source/)
- [tempfile 3.27.0](https://docs.rs/crate/tempfile/3.27.0/source/)
- [termcolor 1.4.1](https://docs.rs/crate/termcolor/1.4.1/source/)
- [thiserror 1.0.69](https://docs.rs/crate/thiserror/1.0.69/source/)
- [thiserror 2.0.21](https://docs.rs/crate/thiserror/2.0.21/source/)
- [thiserror-impl 1.0.69](https://docs.rs/crate/thiserror-impl/1.0.69/source/)
- [thiserror-impl 2.0.21](https://docs.rs/crate/thiserror-impl/2.0.21/source/)
- [tiff 0.11.3](https://docs.rs/crate/tiff/0.11.3/source/)
- [tinystr 0.8.5](https://docs.rs/crate/tinystr/0.8.5/source/)
- [tinyvec 1.13.3](https://docs.rs/crate/tinyvec/1.13.3/source/)
- [tokio 1.55.0](https://docs.rs/crate/tokio/1.55.0/source/)
- [toml_datetime 1.1.3+spec-1.1.0](https://docs.rs/crate/toml_datetime/1.1.3+spec-1.1.0/source/)
- [toml_edit 0.25.22+spec-1.1.0](https://docs.rs/crate/toml_edit/0.25.22+spec-1.1.0/source/)
- [toml_parser 1.1.7+spec-1.1.0](https://docs.rs/crate/toml_parser/1.1.7+spec-1.1.0/source/)
- [tracing 0.1.45](https://docs.rs/crate/tracing/0.1.45/source/)
- [tracing-attributes 0.1.32](https://docs.rs/crate/tracing-attributes/0.1.32/source/)
- [tracing-core 0.1.37](https://docs.rs/crate/tracing-core/0.1.37/source/)
- [ttf-parser 0.25.1](https://docs.rs/crate/ttf-parser/0.25.1/source/)
- [tungstenite 0.26.2](https://docs.rs/crate/tungstenite/0.26.2/source/)
- [tungstenite 0.30.0](https://docs.rs/crate/tungstenite/0.30.0/source/)
- [type-map 0.5.1](https://docs.rs/crate/type-map/0.5.1/source/)
- [type1-encoding-parser 0.1.1](https://docs.rs/crate/type1-encoding-parser/0.1.1/source/)
- [typeid 1.0.3](https://docs.rs/crate/typeid/1.0.3/source/)
- [typenum 1.20.1](https://docs.rs/crate/typenum/1.20.1/source/)
- [uds_windows 1.2.1](https://docs.rs/crate/uds_windows/1.2.1/source/)
- [uiautomation 0.24.4](https://docs.rs/crate/uiautomation/0.24.4/source/)
- [uiautomation_derive 0.7.11](https://docs.rs/crate/uiautomation_derive/0.7.11/source/)
- [unicode-bidi 0.3.18](https://docs.rs/crate/unicode-bidi/0.3.18/source/)
- [unicode-ident 1.0.27](https://docs.rs/crate/unicode-ident/1.0.27/source/)
- [unicode-normalization 0.1.26](https://docs.rs/crate/unicode-normalization/0.1.26/source/)
- [unicode-properties 0.1.5](https://docs.rs/crate/unicode-properties/0.1.5/source/)
- [unicode-segmentation 1.14.0](https://docs.rs/crate/unicode-segmentation/1.14.0/source/)
- [unicode-width 0.1.14](https://docs.rs/crate/unicode-width/0.1.14/source/)
- [unicode-xid 0.2.6](https://docs.rs/crate/unicode-xid/0.2.6/source/)
- [universal-hash 0.6.1](https://docs.rs/crate/universal-hash/0.6.1/source/)
- [untrusted 0.9.0](https://docs.rs/crate/untrusted/0.9.0/source/)
- [url 2.5.9](https://docs.rs/crate/url/2.5.9/source/)
- [utf-8 0.7.6](https://docs.rs/crate/utf-8/0.7.6/source/)
- [utf8_iter 1.1.0](https://docs.rs/crate/utf8_iter/1.1.0/source/)
- [utf_types 1.0.0](https://docs.rs/crate/utf_types/1.0.0/source/)
- [vcpkg 0.2.15](https://docs.rs/crate/vcpkg/0.2.15/source/)
- [version_check 0.9.5](https://docs.rs/crate/version_check/0.9.5/source/)
- [walkdir 2.5.0](https://docs.rs/crate/walkdir/2.5.0/source/)
- [wasi 0.11.1+wasi-snapshot-preview1](https://docs.rs/crate/wasi/0.11.1+wasi-snapshot-preview1/source/)
- [wasip2 1.0.4+wasi-0.2.12](https://docs.rs/crate/wasip2/1.0.4+wasi-0.2.12/source/)
- [wasm-bindgen 0.2.130](https://docs.rs/crate/wasm-bindgen/0.2.130/source/)
- [wasm-bindgen-futures 0.4.80](https://docs.rs/crate/wasm-bindgen-futures/0.4.80/source/)
- [wasm-bindgen-macro 0.2.130](https://docs.rs/crate/wasm-bindgen-macro/0.2.130/source/)
- [wasm-bindgen-macro-support 0.2.130](https://docs.rs/crate/wasm-bindgen-macro-support/0.2.130/source/)
- [wasm-bindgen-shared 0.2.130](https://docs.rs/crate/wasm-bindgen-shared/0.2.130/source/)
- [wayland-backend 0.3.17](https://docs.rs/crate/wayland-backend/0.3.17/source/)
- [wayland-client 0.31.15](https://docs.rs/crate/wayland-client/0.31.15/source/)
- [wayland-csd-frame 0.3.0](https://docs.rs/crate/wayland-csd-frame/0.3.0/source/)
- [wayland-cursor 0.31.14](https://docs.rs/crate/wayland-cursor/0.31.14/source/)
- [wayland-protocols 0.32.13](https://docs.rs/crate/wayland-protocols/0.32.13/source/)
- [wayland-protocols-experimental 20250721.0.1](https://docs.rs/crate/wayland-protocols-experimental/20250721.0.1/source/)
- [wayland-protocols-misc 0.3.12](https://docs.rs/crate/wayland-protocols-misc/0.3.12/source/)
- [wayland-protocols-plasma 0.3.12](https://docs.rs/crate/wayland-protocols-plasma/0.3.12/source/)
- [wayland-protocols-wlr 0.3.12](https://docs.rs/crate/wayland-protocols-wlr/0.3.12/source/)
- [wayland-scanner 0.31.11](https://docs.rs/crate/wayland-scanner/0.31.11/source/)
- [wayland-sys 0.31.11](https://docs.rs/crate/wayland-sys/0.31.11/source/)
- [web-sys 0.3.107](https://docs.rs/crate/web-sys/0.3.107/source/)
- [web-time 1.1.0](https://docs.rs/crate/web-time/1.1.0/source/)
- [webbrowser 1.2.8](https://docs.rs/crate/webbrowser/1.2.8/source/)
- [weezl 0.1.12](https://docs.rs/crate/weezl/0.1.12/source/)
- [wgpu 24.0.5](https://docs.rs/crate/wgpu/24.0.5/source/)
- [wgpu-core 24.0.5](https://docs.rs/crate/wgpu-core/24.0.5/source/)
- [wgpu-hal 24.0.4](https://docs.rs/crate/wgpu-hal/24.0.4/source/)
- [wgpu-types 24.0.0](https://docs.rs/crate/wgpu-types/24.0.0/source/)
- [winapi 0.3.9](https://docs.rs/crate/winapi/0.3.9/source/)
- [winapi-i686-pc-windows-gnu 0.4.0](https://docs.rs/crate/winapi-i686-pc-windows-gnu/0.4.0/source/)
- [winapi-util 0.1.11](https://docs.rs/crate/winapi-util/0.1.11/source/)
- [winapi-x86_64-pc-windows-gnu 0.4.0](https://docs.rs/crate/winapi-x86_64-pc-windows-gnu/0.4.0/source/)
- [windows 0.54.0](https://docs.rs/crate/windows/0.54.0/source/)
- [windows 0.58.0](https://docs.rs/crate/windows/0.58.0/source/)
- [windows 0.62.2](https://docs.rs/crate/windows/0.62.2/source/)
- [windows-capture 2.0.1](https://docs.rs/crate/windows-capture/2.0.1/source/)
- [windows-collections 0.3.2](https://docs.rs/crate/windows-collections/0.3.2/source/)
- [windows-core 0.54.0](https://docs.rs/crate/windows-core/0.54.0/source/)
- [windows-core 0.58.0](https://docs.rs/crate/windows-core/0.58.0/source/)
- [windows-core 0.62.2](https://docs.rs/crate/windows-core/0.62.2/source/)
- [windows-future 0.3.2](https://docs.rs/crate/windows-future/0.3.2/source/)
- [windows-implement 0.58.0](https://docs.rs/crate/windows-implement/0.58.0/source/)
- [windows-implement 0.60.2](https://docs.rs/crate/windows-implement/0.60.2/source/)
- [windows-interface 0.58.0](https://docs.rs/crate/windows-interface/0.58.0/source/)
- [windows-interface 0.59.3](https://docs.rs/crate/windows-interface/0.59.3/source/)
- [windows-link 0.100.0](https://docs.rs/crate/windows-link/0.100.0/source/)
- [windows-link 0.101.0](https://docs.rs/crate/windows-link/0.101.0/source/)
- [windows-link 0.2.1](https://docs.rs/crate/windows-link/0.2.1/source/)
- [windows-numerics 0.3.1](https://docs.rs/crate/windows-numerics/0.3.1/source/)
- [windows-result 0.1.2](https://docs.rs/crate/windows-result/0.1.2/source/)
- [windows-result 0.2.0](https://docs.rs/crate/windows-result/0.2.0/source/)
- [windows-result 0.4.1](https://docs.rs/crate/windows-result/0.4.1/source/)
- [windows-strings 0.1.0](https://docs.rs/crate/windows-strings/0.1.0/source/)
- [windows-strings 0.5.1](https://docs.rs/crate/windows-strings/0.5.1/source/)
- [windows-sys 0.101.0](https://docs.rs/crate/windows-sys/0.101.0/source/)
- [windows-sys 0.45.0](https://docs.rs/crate/windows-sys/0.45.0/source/)
- [windows-sys 0.52.0](https://docs.rs/crate/windows-sys/0.52.0/source/)
- [windows-sys 0.59.0](https://docs.rs/crate/windows-sys/0.59.0/source/)
- [windows-sys 0.61.2](https://docs.rs/crate/windows-sys/0.61.2/source/)
- [windows-targets 0.42.2](https://docs.rs/crate/windows-targets/0.42.2/source/)
- [windows-targets 0.52.6](https://docs.rs/crate/windows-targets/0.52.6/source/)
- [windows-threading 0.2.1](https://docs.rs/crate/windows-threading/0.2.1/source/)
- [windows_aarch64_gnullvm 0.42.2](https://docs.rs/crate/windows_aarch64_gnullvm/0.42.2/source/)
- [windows_aarch64_gnullvm 0.52.6](https://docs.rs/crate/windows_aarch64_gnullvm/0.52.6/source/)
- [windows_aarch64_msvc 0.42.2](https://docs.rs/crate/windows_aarch64_msvc/0.42.2/source/)
- [windows_aarch64_msvc 0.52.6](https://docs.rs/crate/windows_aarch64_msvc/0.52.6/source/)
- [windows_i686_gnu 0.42.2](https://docs.rs/crate/windows_i686_gnu/0.42.2/source/)
- [windows_i686_gnu 0.52.6](https://docs.rs/crate/windows_i686_gnu/0.52.6/source/)
- [windows_i686_gnullvm 0.52.6](https://docs.rs/crate/windows_i686_gnullvm/0.52.6/source/)
- [windows_i686_msvc 0.42.2](https://docs.rs/crate/windows_i686_msvc/0.42.2/source/)
- [windows_i686_msvc 0.52.6](https://docs.rs/crate/windows_i686_msvc/0.52.6/source/)
- [windows_x86_64_gnu 0.42.2](https://docs.rs/crate/windows_x86_64_gnu/0.42.2/source/)
- [windows_x86_64_gnu 0.52.6](https://docs.rs/crate/windows_x86_64_gnu/0.52.6/source/)
- [windows_x86_64_gnullvm 0.42.2](https://docs.rs/crate/windows_x86_64_gnullvm/0.42.2/source/)
- [windows_x86_64_gnullvm 0.52.6](https://docs.rs/crate/windows_x86_64_gnullvm/0.52.6/source/)
- [windows_x86_64_msvc 0.42.2](https://docs.rs/crate/windows_x86_64_msvc/0.42.2/source/)
- [windows_x86_64_msvc 0.52.6](https://docs.rs/crate/windows_x86_64_msvc/0.52.6/source/)
- [winit 0.30.13](https://docs.rs/crate/winit/0.30.13/source/)
- [winnow 1.0.5](https://docs.rs/crate/winnow/1.0.5/source/)
- [wit-bindgen 0.57.1](https://docs.rs/crate/wit-bindgen/0.57.1/source/)
- [wnaf 0.14.1](https://docs.rs/crate/wnaf/0.14.1/source/)
- [writeable 0.6.4](https://docs.rs/crate/writeable/0.6.4/source/)
- [x11-dl 2.21.0](https://docs.rs/crate/x11-dl/2.21.0/source/)
- [x11rb 0.13.2](https://docs.rs/crate/x11rb/0.13.2/source/)
- [x11rb-protocol 0.13.2](https://docs.rs/crate/x11rb-protocol/0.13.2/source/)
- [xcursor 0.3.12](https://docs.rs/crate/xcursor/0.3.12/source/)
- [xdg-home 1.3.0](https://docs.rs/crate/xdg-home/1.3.0/source/)
- [xkbcommon-dl 0.4.2](https://docs.rs/crate/xkbcommon-dl/0.4.2/source/)
- [xkeysym 0.2.1](https://docs.rs/crate/xkeysym/0.2.1/source/)
- [xml-rs 0.8.29](https://docs.rs/crate/xml-rs/0.8.29/source/)
- [yoke 0.8.4](https://docs.rs/crate/yoke/0.8.4/source/)
- [yoke-derive 0.8.4](https://docs.rs/crate/yoke-derive/0.8.4/source/)
- [yrs 0.26.0](https://docs.rs/crate/yrs/0.26.0/source/)
- [zbus 4.4.0](https://docs.rs/crate/zbus/4.4.0/source/)
- [zbus_macros 4.4.0](https://docs.rs/crate/zbus_macros/4.4.0/source/)
- [zbus_names 3.0.0](https://docs.rs/crate/zbus_names/3.0.0/source/)
- [zerocopy 0.8.66](https://docs.rs/crate/zerocopy/0.8.66/source/)
- [zerocopy-derive 0.8.66](https://docs.rs/crate/zerocopy-derive/0.8.66/source/)
- [zerofrom 0.1.8](https://docs.rs/crate/zerofrom/0.1.8/source/)
- [zerofrom-derive 0.1.8](https://docs.rs/crate/zerofrom-derive/0.1.8/source/)
- [zeroize 1.9.2](https://docs.rs/crate/zeroize/1.9.2/source/)
- [zerotrie 0.2.5](https://docs.rs/crate/zerotrie/0.2.5/source/)
- [zerovec 0.11.9](https://docs.rs/crate/zerovec/0.11.9/source/)
- [zerovec-derive 0.11.7](https://docs.rs/crate/zerovec-derive/0.11.7/source/)
- [zlib-rs 0.6.10](https://docs.rs/crate/zlib-rs/0.6.10/source/)
- [zmij 1.0.23](https://docs.rs/crate/zmij/1.0.23/source/)
- [zune-core 0.5.5](https://docs.rs/crate/zune-core/0.5.5/source/)
- [zune-jpeg 0.5.17](https://docs.rs/crate/zune-jpeg/0.5.17/source/)
- [zvariant 4.2.0](https://docs.rs/crate/zvariant/4.2.0/source/)
- [zvariant_derive 4.2.0](https://docs.rs/crate/zvariant_derive/4.2.0/source/)
- [zvariant_utils 2.1.0](https://docs.rs/crate/zvariant_utils/2.1.0/source/)

## Adapted source code

Parts of the batching, waiting, thinking and provider routing code are adapted
from a project under the following license.

MIT License

Copyright (c) 2026 Kenvero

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

## Desktop change notifications, wait limits, early opening and window placement

Adapted in the following files

- crates/desktop/src/platform/mac/changes.rs
- crates/desktop/src/platform/mac/arrange.rs
- crates/desktop/src/engine/session/verify.rs
- crates/desktop/src/engine/session/load.rs
- crates/desktop/src/agent/mod.rs
- crates/desktop/src/agent/early.rs
- crates/desktop/src/agent/early_arrange.rs
- crates/desktop/src/cli/run.rs

MIT License

Copyright (c) 2026 Kenvero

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

## Linked memory and relay

Notices for the new Rust dependencies follow. The Yrs and rsqlite-vfs packages declare MIT without a bundled notice. Their contributor attributions use the standard MIT text. SQLite itself is in the public domain.

### aead-0.6.1

```text
Copyright (c) 2019-2026 The RustCrypto Project Developers
Copyright (c) 2019 MobileCoin, LLC

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### aes-0.9.2

```text
Copyright (c) 2018-2024 The RustCrypto Project Developers
Copyright (c) 2018 Artyom Pavlov

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### aes-gcm-0.11.1, chacha20-0.10.2, chacha20poly1305-0.11.0, ghash-0.6.0, polyval-0.7.3

```text
Copyright (c) 2019-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### arc-swap-1.9.5

```text
Copyright (c) 2017 arc-swap developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### base16ct-1.0.0

```text
Copyright (c) 2014 Steve "Sc00bz" Thomas (steve at tobtu dot com)
Copyright (c) 2022-2025 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### base64ct-1.8.3

```text
Copyright (c) 2014 Steve "Sc00bz" Thomas (steve at tobtu dot com)
Copyright (c) 2021-2025 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### blake2-0.11.0

```text
Copyright (c) 2017-2026 The RustCrypto Project Developers
Copyright (c) 2017 Artyom Pavlov
Copyright (c) 2015-2016 The blake2-rfc Developers, Cesar Barros

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### blake3-1.8.9

```text
Creative Commons Legal Code

CC0 1.0 Universal

    CREATIVE COMMONS CORPORATION IS NOT A LAW FIRM AND DOES NOT PROVIDE
    LEGAL SERVICES. DISTRIBUTION OF THIS DOCUMENT DOES NOT CREATE AN
    ATTORNEY-CLIENT RELATIONSHIP. CREATIVE COMMONS PROVIDES THIS
    INFORMATION ON AN "AS-IS" BASIS. CREATIVE COMMONS MAKES NO WARRANTIES
    REGARDING THE USE OF THIS DOCUMENT OR THE INFORMATION OR WORKS
    PROVIDED HEREUNDER, AND DISCLAIMS LIABILITY FOR DAMAGES RESULTING FROM
    THE USE OF THIS DOCUMENT OR THE INFORMATION OR WORKS PROVIDED
    HEREUNDER.

Statement of Purpose

The laws of most jurisdictions throughout the world automatically confer
exclusive Copyright and Related Rights (defined below) upon the creator
and subsequent owner(s) (each and all, an "owner") of an original work of
authorship and/or a database (each, a "Work").

Certain owners wish to permanently relinquish those rights to a Work for
the purpose of contributing to a commons of creative, cultural and
scientific works ("Commons") that the public can reliably and without fear
of later claims of infringement build upon, modify, incorporate in other
works, reuse and redistribute as freely as possible in any form whatsoever
and for any purposes, including without limitation commercial purposes.
These owners may contribute to the Commons to promote the ideal of a free
culture and the further production of creative, cultural and scientific
works, or to gain reputation or greater distribution for their Work in
part through the use and efforts of others.

For these and/or other purposes and motivations, and without any
expectation of additional consideration or compensation, the person
associating CC0 with a Work (the "Affirmer"), to the extent that he or she
is an owner of Copyright and Related Rights in the Work, voluntarily
elects to apply CC0 to the Work and publicly distribute the Work under its
terms, with knowledge of his or her Copyright and Related Rights in the
Work and the meaning and intended legal effect of CC0 on those rights.

1. Copyright and Related Rights. A Work made available under CC0 may be
protected by copyright and related or neighboring rights ("Copyright and
Related Rights"). Copyright and Related Rights include, but are not
limited to, the following:

  i. the right to reproduce, adapt, distribute, perform, display,
     communicate, and translate a Work;
 ii. moral rights retained by the original author(s) and/or performer(s);
iii. publicity and privacy rights pertaining to a person's image or
     likeness depicted in a Work;
 iv. rights protecting against unfair competition in regards to a Work,
     subject to the limitations in paragraph 4(a), below;
  v. rights protecting the extraction, dissemination, use and reuse of data
     in a Work;
 vi. database rights (such as those arising under Directive 96/9/EC of the
     European Parliament and of the Council of 11 March 1996 on the legal
     protection of databases, and under any national implementation
     thereof, including any amended or successor version of such
     directive); and
vii. other similar, equivalent or corresponding rights throughout the
     world based on applicable law or treaty, and any national
     implementations thereof.

2. Waiver. To the greatest extent permitted by, but not in contravention
of, applicable law, Affirmer hereby overtly, fully, permanently,
irrevocably and unconditionally waives, abandons, and surrenders all of
Affirmer's Copyright and Related Rights and associated claims and causes
of action, whether now known or unknown (including existing as well as
future claims and causes of action), in the Work (i) in all territories
worldwide, (ii) for the maximum duration provided by applicable law or
treaty (including future time extensions), (iii) in any current or future
medium and for any number of copies, and (iv) for any purpose whatsoever,
including without limitation commercial, advertising or promotional
purposes (the "Waiver"). Affirmer makes the Waiver for the benefit of each
member of the public at large and to the detriment of Affirmer's heirs and
successors, fully intending that such Waiver shall not be subject to
revocation, rescission, cancellation, termination, or any other legal or
equitable action to disrupt the quiet enjoyment of the Work by the public
as contemplated by Affirmer's express Statement of Purpose.

3. Public License Fallback. Should any part of the Waiver for any reason
be judged legally invalid or ineffective under applicable law, then the
Waiver shall be preserved to the maximum extent permitted taking into
account Affirmer's express Statement of Purpose. In addition, to the
extent the Waiver is so judged Affirmer hereby grants to each affected
person a royalty-free, non transferable, non sublicensable, non exclusive,
irrevocable and unconditional license to exercise Affirmer's Copyright and
Related Rights in the Work (i) in all territories worldwide, (ii) for the
maximum duration provided by applicable law or treaty (including future
time extensions), (iii) in any current or future medium and for any number
of copies, and (iv) for any purpose whatsoever, including without
limitation commercial, advertising or promotional purposes (the
"License"). The License shall be deemed effective as of the date CC0 was
applied by Affirmer to the Work. Should any part of the License for any
reason be judged legally invalid or ineffective under applicable law, such
partial invalidity or ineffectiveness shall not invalidate the remainder
of the License, and in such case Affirmer hereby affirms that he or she
will not (i) exercise any of his or her remaining Copyright and Related
Rights in the Work or (ii) assert any associated claims and causes of
action with respect to the Work, in either case contrary to Affirmer's
express Statement of Purpose.

4. Limitations and Disclaimers.

 a. No trademark or patent rights held by Affirmer are waived, abandoned,
    surrendered, licensed or otherwise affected by this document.
 b. Affirmer offers the Work as-is and makes no representations or
    warranties of any kind concerning the Work, express, implied,
    statutory or otherwise, including without limitation warranties of
    title, merchantability, fitness for a particular purpose, non
    infringement, or the absence of latent or other defects, accuracy, or
    the present or absence of errors, whether or not discoverable, all to
    the greatest extent permissible under applicable law.
 c. Affirmer disclaims responsibility for clearing rights of other persons
    that may apply to the Work or any use thereof, including without
    limitation any person's Copyright and Related Rights in the Work.
    Further, Affirmer disclaims responsibility for obtaining any necessary
    consents, permissions or other rights required for any use of the
    Work.
 d. Affirmer understands and acknowledges that Creative Commons is not a
    party to this document and has no duty or obligation with respect to
    this CC0 or use of the Work.
```

### block-buffer-0.12.3

```text
Copyright (c) 2018-2025 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### cipher-0.5.3

```text
Copyright (c) 2016-2025 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### cmov-0.5.4, hybrid-array-0.4.16

```text
Copyright (c) 2022-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### const-oid-0.10.3, cpufeatures-0.3.2, der-0.8.3, pkcs8-0.11.0

```text
Copyright (c) 2020-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### constant_time_eq-0.6.2

```text
Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the
"Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish,
distribute, sublicense, and/or sell copies of the Software, and to
permit persons to whom the Software is furnished to do so.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

### cpubits-0.1.1

```text
Copyright (c) 2023-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### crypto-bigint-0.7.12, sec1-0.8.1, spki-0.8.1

```text
Copyright (c) 2021-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### crypto-common-0.2.2

```text
Copyright (c) 2021-2026 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### ctr-0.10.1

```text
Copyright (c) 2018-2022 RustCrypto Developers
Copyright (c) 2018 Artyom Pavlov

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### ctutils-0.4.9

```text
Copyright (c) 2025-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### curve25519-dalek-5.1.1

```text
Copyright (c) 2016-2021 isis agora lovecruft. All rights reserved.
Copyright (c) 2016-2021 Henry de Valence. All rights reserved.
Copyright (c) 2022-2026 Tony Arcieri. All rights reserved.
Copyright (c) 2022-2026 Michael Rosenberg. All rights reserved.
Copyright (c) 2025-2026 The Beneficial AI Foundation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

1. Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### curve25519-dalek-derive-0.1.1, group-0.14.0, serde-1.0.230, serde_json-1.0.157

```text
Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### dashmap-6.2.1

```text
MIT License

Copyright (c) 2019 Acrimon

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

### digest-0.11.3

```text
Copyright (c) 2017-2025 RustCrypto Developers
Copyright (c) 2017 Artyom Pavlov

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### ecdsa-0.17.1, signature-3.0.0

```text
Copyright (c) 2018-2026 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### elliptic-curve-0.14.3, p256-0.14.0

```text
Copyright (c) 2020-2026 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### fallible-iterator-0.3.0

```text
Copyright (c) 2015 The rust-openssl-verify Developers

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

### fallible-streaming-iterator-0.1.9

```text
Copyright (c) 2016 The fallible-streaming-iterator Developers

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

### ff-0.14.0

```text
The MIT License (MIT)

Copyright (c) 2017 Sean Bowe

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### fiat-crypto-0.3.0

```text
The MIT License (MIT)

Copyright (c) 2015-2020 the fiat-crypto authors (see the AUTHORS file).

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

### foldhash-0.2.0

```text
Copyright (c) 2024 Orson Peters

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software.

Permission is granted to anyone to use this software for any purpose, including
commercial applications, and to alter it and redistribute it freely, subject to
the following restrictions:

1. The origin of this software must not be misrepresented; you must not claim
    that you wrote the original software. If you use this software in a product,
    an acknowledgment in the product documentation would be appreciated but is
    not required.

2. Altered source versions must be plainly marked as such, and must not be
    misrepresented as being the original software.

3. This notice may not be removed or altered from any source distribution.
```

### getrandom-0.3.4

```text
Copyright (c) 2018-2025 The rust-random Project Developers
Copyright (c) 2014 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### hashbrown-0.14.5, hashbrown-0.16.1

```text
Copyright (c) 2016 Amanieu d'Antras

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### hashlink-0.12.3

```text
This work is derived in part from the `linked-hash-map` crate, Copyright (c)
2015 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### hkdf-0.13.0

```text
Copyright (c) 2015-2018 Vlad Filippov
Copyright (c) 2018-2021 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### hmac-0.13.0

```text
Copyright (c) 2017 Artyom Pavlov

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### inout-0.2.6

```text
Copyright (c) 2022-2025 The RustCrypto Project Developers
Copyright (c) 2022 Artyom Pavlov

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### windows-capture-2.0.1

```text
MIT License

Copyright (c) 2023 NiiightmareXD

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

### libsqlite3-sys-0.38.2, rusqlite-0.40.2

```text
Copyright (c) 2014 The rusqlite developers

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### poly1305-0.9.1

```text
Copyright (c) 2015-2026 The RustCrypto Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### primefield-0.14.0

```text
Copyright (c) 2024-2026 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### primeorder-0.14.0

```text
Copyright (c) 2020-2023 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### qrcode-0.15.0

```text
Copyright (c) 2016 kennytm

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

### rand-0.10.5

```text
Copyright 2018 Developers of the Rand project
Copyright (c) 2014 The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rand_core-0.10.1

```text
Copyright (c) 2018-2026 The Rand Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rsqlite-vfs-0.1.1

```text
MIT License

Copyright (c) rsqlite-vfs contributors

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

### serdect-0.4.3

```text
MIT License

Copyright (c) 2022-2025 The RustCrypto Project Developers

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

### sha1-0.11.0, sha2-0.11.3

```text
Copyright (c) 2016-2026 The RustCrypto Project Developers
Copyright (c) 2016 Artyom Pavlov
Copyright (c) 2009-2013 Mozilla Foundation
Copyright (c) 2006-2009 Graydon Hoare

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### smallstr-0.3.1

```text
Copyright (c) 2018-2020 Murarth

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### snow-0.10.3

```text
MIT License

Copyright (c) 2021 Jake McGinty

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

### sqlite-wasm-rs-0.5.5

```text
MIT License

Copyright (c) 2024 Spxg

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

### tungstenite-0.30.0

```text
Copyright (c) 2017 Alexey Galakhov
Copyright (c) 2016 Jason Housley

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### universal-hash-0.6.1

```text
Copyright (c) 2019-2025 RustCrypto Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### vcpkg-0.2.15

```text
Copyright (c) 2017 Jim McGrath

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### wnaf-0.14.1

```text
Copyright (c) 2026 RustCrypto Developers
Copyright (c) 2018-2025 `group` crate developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### yrs-0.26.0

```text
MIT License

Copyright (c) Kevin Jahns, Bartosz Sypytkowski and the Yrs contributors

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

### rustls-0.23.49

```text
Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rustls-native-certs-0.8.5

```text
Copyright (c) 2016 Joseph Birr-Pixton <jpixton@gmail.com>

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rustls-pki-types-1.16.0

```text
Copyright (c) 2023 Dirkjan Ochtman <dirkjan@ochtman.nl>

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rustls-webpki-0.103.17

```text
Except as otherwise noted, this project is licensed under the following
(ISC-style) terms:

Copyright 2015 Brian Smith.

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHORS DISCLAIM ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHORS BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

The files under third-party/chromium are licensed as described in
third-party/chromium/LICENSE.
```

## Sealed mini-app script engine (Windows and Linux)

### allocator-api2-0.2.22

```text
MIT License

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### rquickjs-0.15.0, rquickjs-core-0.15.0, rquickjs-sys-0.15.0

```text
MIT License

Copyright (c) 2020 Mees Delzenne
Copyright (c) 2025 Rquickjs Contributors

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

### QuickJS (bundled in rquickjs-sys-0.15.0)

```text
The MIT License (MIT)

Copyright (c) 2017-2026 Fabrice Bellard
Copyright (c) 2017-2024 Charlie Gordon
Copyright (c) 2023-2026 Ben Noordhuis
Copyright (c) 2023-2026 Saúl Ibarra Corretgé

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## C build support

The `cc` crate builds the local voice comparison code for the Rust desktop app.
It is a build dependency.

MIT License

Copyright (c) 2014 Alex Crichton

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

## Inter font

Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter)

This Font Software is licensed under the SIL Open Font License, Version 1.1.
This license is copied below, and is also available with a FAQ at:
http://scripts.sil.org/OFL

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

PERMISSION AND CONDITIONS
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

## Phosphor icons

MIT License

Copyright (c) 2020-2021 Phosphor Icons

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
