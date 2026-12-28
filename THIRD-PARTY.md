# Third-party notices

## macOS models

Openfall uses Smart Turn to detect the end of speech. The following license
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

## Rust dependencies

The engine and runner use the packages listed below. Each link opens the
source distribution for the version in Cargo.lock, including its license
information. The list includes build dependencies and optional features.
Which packages ship depends on the platform and build configuration.

- [ab_glyph 0.2.33](https://docs.rs/crate/ab_glyph/0.2.33/source/)
- [ab_glyph_rasterizer 0.1.10](https://docs.rs/crate/ab_glyph_rasterizer/0.1.10/source/)
- [accessibility-sys 0.2.0](https://docs.rs/crate/accessibility-sys/0.2.0/source/)
- [adler2 2.0.1](https://docs.rs/crate/adler2/2.0.1/source/)
- [ahash 0.8.17](https://docs.rs/crate/ahash/0.8.17/source/)
- [alsa 0.9.1](https://docs.rs/crate/alsa/0.9.1/source/)
- [alsa-sys 0.3.1](https://docs.rs/crate/alsa-sys/0.3.1/source/)
- [android-activity 0.6.2](https://docs.rs/crate/android-activity/0.6.2/source/)
- [android_system_properties 0.1.7](https://docs.rs/crate/android_system_properties/0.1.7/source/)
- [arboard 3.7.0](https://docs.rs/crate/arboard/3.7.0/source/)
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
- [bit-set 0.8.0](https://docs.rs/crate/bit-set/0.8.0/source/)
- [bit-vec 0.8.0](https://docs.rs/crate/bit-vec/0.8.0/source/)
- [bitflags 1.3.2](https://docs.rs/crate/bitflags/1.3.2/source/)
- [bitflags 2.13.2](https://docs.rs/crate/bitflags/2.13.2/source/)
- [block 0.1.6](https://docs.rs/crate/block/0.1.6/source/)
- [block-buffer 0.10.4](https://docs.rs/crate/block-buffer/0.10.4/source/)
- [block2 0.5.1](https://docs.rs/crate/block2/0.5.1/source/)
- [blocking 1.7.0](https://docs.rs/crate/blocking/1.7.0/source/)
- [bumpalo 3.20.4](https://docs.rs/crate/bumpalo/3.20.4/source/)
- [bytemuck 1.25.2](https://docs.rs/crate/bytemuck/1.25.2/source/)
- [bytemuck_derive 1.12.1](https://docs.rs/crate/bytemuck_derive/1.12.1/source/)
- [byteorder-lite 0.1.0](https://docs.rs/crate/byteorder-lite/0.1.0/source/)
- [bytes 1.12.2](https://docs.rs/crate/bytes/1.12.2/source/)
- [calloop 0.13.0](https://docs.rs/crate/calloop/0.13.0/source/)
- [calloop 0.14.5](https://docs.rs/crate/calloop/0.14.5/source/)
- [calloop-wayland-source 0.3.0](https://docs.rs/crate/calloop-wayland-source/0.3.0/source/)
- [calloop-wayland-source 0.4.2](https://docs.rs/crate/calloop-wayland-source/0.4.2/source/)
- [cc 1.15.0](https://docs.rs/crate/cc/1.15.0/source/)
- [cesu8 1.1.0](https://docs.rs/crate/cesu8/1.1.0/source/)
- [cfg-if 1.0.5](https://docs.rs/crate/cfg-if/1.0.5/source/)
- [cfg_aliases 0.2.2](https://docs.rs/crate/cfg_aliases/0.2.2/source/)
- [cgl 0.3.2](https://docs.rs/crate/cgl/0.3.2/source/)
- [chrono 0.4.46](https://docs.rs/crate/chrono/0.4.46/source/)
- [clipboard-win 5.5.0](https://docs.rs/crate/clipboard-win/5.5.0/source/)
- [codespan-reporting 0.11.1](https://docs.rs/crate/codespan-reporting/0.11.1/source/)
- [combine 4.6.10](https://docs.rs/crate/combine/4.6.10/source/)
- [concurrent-queue 2.5.0](https://docs.rs/crate/concurrent-queue/2.5.0/source/)
- [core-foundation 0.9.4](https://docs.rs/crate/core-foundation/0.9.4/source/)
- [core-foundation 0.10.1](https://docs.rs/crate/core-foundation/0.10.1/source/)
- [core-foundation-sys 0.8.7](https://docs.rs/crate/core-foundation-sys/0.8.7/source/)
- [core-graphics 0.23.2](https://docs.rs/crate/core-graphics/0.23.2/source/)
- [core-graphics-types 0.1.3](https://docs.rs/crate/core-graphics-types/0.1.3/source/)
- [coreaudio-rs 0.13.0](https://docs.rs/crate/coreaudio-rs/0.13.0/source/)
- [cpal 0.16.0](https://docs.rs/crate/cpal/0.16.0/source/)
- [cpufeatures 0.2.17](https://docs.rs/crate/cpufeatures/0.2.17/source/)
- [crc32fast 1.5.6](https://docs.rs/crate/crc32fast/1.5.6/source/)
- [crossbeam-utils 0.8.23](https://docs.rs/crate/crossbeam-utils/0.8.23/source/)
- [crunchy 0.2.4](https://docs.rs/crate/crunchy/0.2.4/source/)
- [crypto-common 0.1.7](https://docs.rs/crate/crypto-common/0.1.7/source/)
- [cursor-icon 1.2.0](https://docs.rs/crate/cursor-icon/1.2.0/source/)
- [dasp_sample 0.11.0](https://docs.rs/crate/dasp_sample/0.11.0/source/)
- [data-encoding 2.11.1](https://docs.rs/crate/data-encoding/2.11.1/source/)
- [digest 0.10.7](https://docs.rs/crate/digest/0.10.7/source/)
- [dispatch 0.2.0](https://docs.rs/crate/dispatch/0.2.0/source/)
- [dispatch2 0.3.1](https://docs.rs/crate/dispatch2/0.3.1/source/)
- [displaydoc 0.2.7](https://docs.rs/crate/displaydoc/0.2.7/source/)
- [dlib 0.5.3](https://docs.rs/crate/dlib/0.5.3/source/)
- [document-features 0.2.12](https://docs.rs/crate/document-features/0.2.12/source/)
- [downcast-rs 1.2.1](https://docs.rs/crate/downcast-rs/1.2.1/source/)
- [dpi 0.1.2](https://docs.rs/crate/dpi/0.1.2/source/)
- [ecolor 0.31.1](https://docs.rs/crate/ecolor/0.31.1/source/)
- [eframe 0.31.1](https://docs.rs/crate/eframe/0.31.1/source/)
- [egui 0.31.1](https://docs.rs/crate/egui/0.31.1/source/)
- [egui-wgpu 0.31.1](https://docs.rs/crate/egui-wgpu/0.31.1/source/)
- [egui-winit 0.31.1](https://docs.rs/crate/egui-winit/0.31.1/source/)
- [egui_glow 0.31.1](https://docs.rs/crate/egui_glow/0.31.1/source/)
- [emath 0.31.1](https://docs.rs/crate/emath/0.31.1/source/)
- [endi 1.1.1](https://docs.rs/crate/endi/1.1.1/source/)
- [enumflags2 0.7.12](https://docs.rs/crate/enumflags2/0.7.12/source/)
- [enumflags2_derive 0.7.12](https://docs.rs/crate/enumflags2_derive/0.7.12/source/)
- [epaint 0.31.1](https://docs.rs/crate/epaint/0.31.1/source/)
- [epaint_default_fonts 0.31.1](https://docs.rs/crate/epaint_default_fonts/0.31.1/source/)
- [equivalent 1.0.3](https://docs.rs/crate/equivalent/1.0.3/source/)
- [errno 0.3.15](https://docs.rs/crate/errno/0.3.15/source/)
- [error-code 3.4.0](https://docs.rs/crate/error-code/3.4.0/source/)
- [event-listener 5.4.2](https://docs.rs/crate/event-listener/5.4.2/source/)
- [event-listener-strategy 0.5.4](https://docs.rs/crate/event-listener-strategy/0.5.4/source/)
- [fastrand 2.5.0](https://docs.rs/crate/fastrand/2.5.0/source/)
- [fax 0.2.7](https://docs.rs/crate/fax/0.2.7/source/)
- [fdeflate 0.3.7](https://docs.rs/crate/fdeflate/0.3.7/source/)
- [find-msvc-tools 0.1.18](https://docs.rs/crate/find-msvc-tools/0.1.18/source/)
- [flate2 1.1.11](https://docs.rs/crate/flate2/1.1.11/source/)
- [foldhash 0.1.5](https://docs.rs/crate/foldhash/0.1.5/source/)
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
- [half 2.7.1](https://docs.rs/crate/half/2.7.1/source/)
- [hashbrown 0.15.5](https://docs.rs/crate/hashbrown/0.15.5/source/)
- [hashbrown 0.17.2](https://docs.rs/crate/hashbrown/0.17.2/source/)
- [heck 0.5.0](https://docs.rs/crate/heck/0.5.0/source/)
- [hermit-abi 0.5.3](https://docs.rs/crate/hermit-abi/0.5.3/source/)
- [hex 0.4.3](https://docs.rs/crate/hex/0.4.3/source/)
- [hexf-parse 0.2.1](https://docs.rs/crate/hexf-parse/0.2.1/source/)
- [http 1.6.0](https://docs.rs/crate/http/1.6.0/source/)
- [httparse 1.10.1](https://docs.rs/crate/httparse/1.10.1/source/)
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
- [linux-raw-sys 0.4.15](https://docs.rs/crate/linux-raw-sys/0.4.15/source/)
- [linux-raw-sys 0.12.1](https://docs.rs/crate/linux-raw-sys/0.12.1/source/)
- [litemap 0.8.3](https://docs.rs/crate/litemap/0.8.3/source/)
- [litrs 1.1.0](https://docs.rs/crate/litrs/1.1.0/source/)
- [lock_api 0.4.14](https://docs.rs/crate/lock_api/0.4.14/source/)
- [log 0.4.35](https://docs.rs/crate/log/0.4.35/source/)
- [mach2 0.4.3](https://docs.rs/crate/mach2/0.4.3/source/)
- [malloc_buf 0.0.6](https://docs.rs/crate/malloc_buf/0.0.6/source/)
- [memchr 2.8.4](https://docs.rs/crate/memchr/2.8.4/source/)
- [memmap2 0.9.12](https://docs.rs/crate/memmap2/0.9.12/source/)
- [memoffset 0.9.1](https://docs.rs/crate/memoffset/0.9.1/source/)
- [metal 0.31.0](https://docs.rs/crate/metal/0.31.0/source/)
- [miniz_oxide 0.8.9](https://docs.rs/crate/miniz_oxide/0.8.9/source/)
- [miniz_oxide 0.9.1](https://docs.rs/crate/miniz_oxide/0.9.1/source/)
- [moxcms 0.8.2](https://docs.rs/crate/moxcms/0.8.2/source/)
- [naga 24.0.0](https://docs.rs/crate/naga/24.0.0/source/)
- [ndk 0.9.0](https://docs.rs/crate/ndk/0.9.0/source/)
- [ndk-context 0.1.1](https://docs.rs/crate/ndk-context/0.1.1/source/)
- [ndk-sys 0.5.0+25.2.9519653](https://docs.rs/crate/ndk-sys/0.5.0+25.2.9519653/source/)
- [ndk-sys 0.6.0+11769913](https://docs.rs/crate/ndk-sys/0.6.0+11769913/source/)
- [nix 0.29.0](https://docs.rs/crate/nix/0.29.0/source/)
- [nohash-hasher 0.2.0](https://docs.rs/crate/nohash-hasher/0.2.0/source/)
- [num-derive 0.4.2](https://docs.rs/crate/num-derive/0.4.2/source/)
- [num-traits 0.2.19](https://docs.rs/crate/num-traits/0.2.19/source/)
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
- [parking 2.2.1](https://docs.rs/crate/parking/2.2.1/source/)
- [parking_lot 0.12.5](https://docs.rs/crate/parking_lot/0.12.5/source/)
- [parking_lot_core 0.9.12](https://docs.rs/crate/parking_lot_core/0.9.12/source/)
- [paste 1.0.15](https://docs.rs/crate/paste/1.0.15/source/)
- [percent-encoding 2.3.2](https://docs.rs/crate/percent-encoding/2.3.2/source/)
- [pin-project 1.2.0](https://docs.rs/crate/pin-project/1.2.0/source/)
- [pin-project-internal 1.2.0](https://docs.rs/crate/pin-project-internal/1.2.0/source/)
- [pin-project-lite 0.2.19](https://docs.rs/crate/pin-project-lite/0.2.19/source/)
- [piper 0.2.5](https://docs.rs/crate/piper/0.2.5/source/)
- [pkg-config 0.3.34](https://docs.rs/crate/pkg-config/0.3.34/source/)
- [plain 0.2.3](https://docs.rs/crate/plain/0.2.3/source/)
- [png 0.18.1](https://docs.rs/crate/png/0.18.1/source/)
- [polling 3.12.0](https://docs.rs/crate/polling/3.12.0/source/)
- [potential_utf 0.1.6](https://docs.rs/crate/potential_utf/0.1.6/source/)
- [ppv-lite86 0.2.21](https://docs.rs/crate/ppv-lite86/0.2.21/source/)
- [proc-macro-crate 3.5.0](https://docs.rs/crate/proc-macro-crate/3.5.0/source/)
- [proc-macro2 1.0.107](https://docs.rs/crate/proc-macro2/1.0.107/source/)
- [profiling 1.0.18](https://docs.rs/crate/profiling/1.0.18/source/)
- [pxfm 0.2.2](https://docs.rs/crate/pxfm/0.2.2/source/)
- [quick-error 2.0.1](https://docs.rs/crate/quick-error/2.0.1/source/)
- [quick-xml 0.41.0](https://docs.rs/crate/quick-xml/0.41.0/source/)
- [quote 1.0.47](https://docs.rs/crate/quote/1.0.47/source/)
- [r-efi 5.3.0](https://docs.rs/crate/r-efi/5.3.0/source/)
- [r-efi 7.2.0](https://docs.rs/crate/r-efi/7.2.0/source/)
- [rand 0.8.8](https://docs.rs/crate/rand/0.8.8/source/)
- [rand 0.9.5](https://docs.rs/crate/rand/0.9.5/source/)
- [rand_chacha 0.3.1](https://docs.rs/crate/rand_chacha/0.3.1/source/)
- [rand_chacha 0.9.0](https://docs.rs/crate/rand_chacha/0.9.0/source/)
- [rand_core 0.6.4](https://docs.rs/crate/rand_core/0.6.4/source/)
- [rand_core 0.9.5](https://docs.rs/crate/rand_core/0.9.5/source/)
- [raw-window-handle 0.6.2](https://docs.rs/crate/raw-window-handle/0.6.2/source/)
- [redox_syscall 0.4.1](https://docs.rs/crate/redox_syscall/0.4.1/source/)
- [redox_syscall 0.5.18](https://docs.rs/crate/redox_syscall/0.5.18/source/)
- [redox_syscall 0.9.5](https://docs.rs/crate/redox_syscall/0.9.5/source/)
- [renderdoc-sys 1.1.0](https://docs.rs/crate/renderdoc-sys/1.1.0/source/)
- [ring 0.17.14](https://docs.rs/crate/ring/0.17.14/source/)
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
- [security-framework 3.7.0](https://docs.rs/crate/security-framework/3.7.0/source/)
- [security-framework-sys 2.17.0](https://docs.rs/crate/security-framework-sys/2.17.0/source/)
- [semver 1.0.28](https://docs.rs/crate/semver/1.0.28/source/)
- [serde 1.0.230](https://docs.rs/crate/serde/1.0.230/source/)
- [serde_core 1.0.230](https://docs.rs/crate/serde_core/1.0.230/source/)
- [serde_derive 1.0.230](https://docs.rs/crate/serde_derive/1.0.230/source/)
- [serde_json 1.0.157](https://docs.rs/crate/serde_json/1.0.157/source/)
- [serde_repr 0.1.21](https://docs.rs/crate/serde_repr/0.1.21/source/)
- [sha1 0.10.7](https://docs.rs/crate/sha1/0.10.7/source/)
- [shlex 2.0.1](https://docs.rs/crate/shlex/2.0.1/source/)
- [signal-hook-registry 1.4.9](https://docs.rs/crate/signal-hook-registry/1.4.9/source/)
- [simd-adler32 0.3.10](https://docs.rs/crate/simd-adler32/0.3.10/source/)
- [simd_cesu8 1.2.1](https://docs.rs/crate/simd_cesu8/1.2.1/source/)
- [simdutf8 0.1.5](https://docs.rs/crate/simdutf8/0.1.5/source/)
- [slab 0.4.12](https://docs.rs/crate/slab/0.4.12/source/)
- [slotmap 1.1.1](https://docs.rs/crate/slotmap/1.1.1/source/)
- [smallvec 1.16.7](https://docs.rs/crate/smallvec/1.16.7/source/)
- [smithay-client-toolkit 0.19.2](https://docs.rs/crate/smithay-client-toolkit/0.19.2/source/)
- [smithay-client-toolkit 0.20.0](https://docs.rs/crate/smithay-client-toolkit/0.20.0/source/)
- [smithay-clipboard 0.7.3](https://docs.rs/crate/smithay-clipboard/0.7.3/source/)
- [smol_str 0.2.2](https://docs.rs/crate/smol_str/0.2.2/source/)
- [spirv 0.3.0+sdk-1.3.268.0](https://docs.rs/crate/spirv/0.3.0+sdk-1.3.268.0/source/)
- [stable_deref_trait 1.2.1](https://docs.rs/crate/stable_deref_trait/1.2.1/source/)
- [static_assertions 1.1.0](https://docs.rs/crate/static_assertions/1.1.0/source/)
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
- [tokio 1.55.0](https://docs.rs/crate/tokio/1.55.0/source/)
- [toml_datetime 1.1.3+spec-1.1.0](https://docs.rs/crate/toml_datetime/1.1.3+spec-1.1.0/source/)
- [toml_edit 0.25.22+spec-1.1.0](https://docs.rs/crate/toml_edit/0.25.22+spec-1.1.0/source/)
- [toml_parser 1.1.7+spec-1.1.0](https://docs.rs/crate/toml_parser/1.1.7+spec-1.1.0/source/)
- [tracing 0.1.45](https://docs.rs/crate/tracing/0.1.45/source/)
- [tracing-attributes 0.1.32](https://docs.rs/crate/tracing-attributes/0.1.32/source/)
- [tracing-core 0.1.37](https://docs.rs/crate/tracing-core/0.1.37/source/)
- [ttf-parser 0.25.1](https://docs.rs/crate/ttf-parser/0.25.1/source/)
- [tungstenite 0.26.2](https://docs.rs/crate/tungstenite/0.26.2/source/)
- [type-map 0.5.1](https://docs.rs/crate/type-map/0.5.1/source/)
- [typenum 1.20.1](https://docs.rs/crate/typenum/1.20.1/source/)
- [uds_windows 1.2.1](https://docs.rs/crate/uds_windows/1.2.1/source/)
- [uiautomation 0.24.4](https://docs.rs/crate/uiautomation/0.24.4/source/)
- [uiautomation_derive 0.7.11](https://docs.rs/crate/uiautomation_derive/0.7.11/source/)
- [unicode-ident 1.0.27](https://docs.rs/crate/unicode-ident/1.0.27/source/)
- [unicode-segmentation 1.14.0](https://docs.rs/crate/unicode-segmentation/1.14.0/source/)
- [unicode-width 0.1.14](https://docs.rs/crate/unicode-width/0.1.14/source/)
- [unicode-xid 0.2.6](https://docs.rs/crate/unicode-xid/0.2.6/source/)
- [untrusted 0.9.0](https://docs.rs/crate/untrusted/0.9.0/source/)
- [url 2.5.9](https://docs.rs/crate/url/2.5.9/source/)
- [utf-8 0.7.6](https://docs.rs/crate/utf-8/0.7.6/source/)
- [utf8_iter 1.1.0](https://docs.rs/crate/utf8_iter/1.1.0/source/)
- [utf_types 1.0.0](https://docs.rs/crate/utf_types/1.0.0/source/)
- [version_check 0.9.5](https://docs.rs/crate/version_check/0.9.5/source/)
- [walkdir 2.5.1](https://docs.rs/crate/walkdir/2.5.1/source/)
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
- [windows-collections 0.3.2](https://docs.rs/crate/windows-collections/0.3.2/source/)
- [windows-core 0.54.0](https://docs.rs/crate/windows-core/0.54.0/source/)
- [windows-core 0.58.0](https://docs.rs/crate/windows-core/0.58.0/source/)
- [windows-core 0.62.2](https://docs.rs/crate/windows-core/0.62.2/source/)
- [windows-future 0.3.2](https://docs.rs/crate/windows-future/0.3.2/source/)
- [windows-implement 0.58.0](https://docs.rs/crate/windows-implement/0.58.0/source/)
- [windows-implement 0.60.2](https://docs.rs/crate/windows-implement/0.60.2/source/)
- [windows-interface 0.58.0](https://docs.rs/crate/windows-interface/0.58.0/source/)
- [windows-interface 0.59.3](https://docs.rs/crate/windows-interface/0.59.3/source/)
- [windows-link 0.2.1](https://docs.rs/crate/windows-link/0.2.1/source/)
- [windows-link 0.100.0](https://docs.rs/crate/windows-link/0.100.0/source/)
- [windows-link 0.101.0](https://docs.rs/crate/windows-link/0.101.0/source/)
- [windows-numerics 0.3.1](https://docs.rs/crate/windows-numerics/0.3.1/source/)
- [windows-result 0.1.2](https://docs.rs/crate/windows-result/0.1.2/source/)
- [windows-result 0.2.0](https://docs.rs/crate/windows-result/0.2.0/source/)
- [windows-result 0.4.1](https://docs.rs/crate/windows-result/0.4.1/source/)
- [windows-strings 0.1.0](https://docs.rs/crate/windows-strings/0.1.0/source/)
- [windows-strings 0.5.1](https://docs.rs/crate/windows-strings/0.5.1/source/)
- [windows-sys 0.45.0](https://docs.rs/crate/windows-sys/0.45.0/source/)
- [windows-sys 0.52.0](https://docs.rs/crate/windows-sys/0.52.0/source/)
- [windows-sys 0.59.0](https://docs.rs/crate/windows-sys/0.59.0/source/)
- [windows-sys 0.61.2](https://docs.rs/crate/windows-sys/0.61.2/source/)
- [windows-sys 0.101.0](https://docs.rs/crate/windows-sys/0.101.0/source/)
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
