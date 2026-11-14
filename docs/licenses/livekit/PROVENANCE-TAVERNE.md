# LiveKit Rust SDK — local stereo patch

Upstream crate: `livekit` 0.10.1, [crates.io](https://crates.io/crates/livekit/0.10.1), [official repository](https://github.com/livekit/rust-sdks).

Original crate SHA-256 from Cargo registry lockfile: `9ae9e2c73d80a565c359ceb014552f84a588f7b14f6817103c1a1715c8cda00c`.

License: Apache-2.0; upstream copyright headers and LICENSE retained. The license text was retrieved from the official repository. The local patch is recorded in `taverne-stereo.patch`.

Only `src/room/participant/local_participant.rs` is modified. An audio publication now announces two-channel NativeAudioSource through the protocol's stereo flag and `TF_STEREO` audio feature. Previously, those protocol fields remained at their mono defaults although a two-channel PCM source was supplied. No public Rust API, codec implementation, C++ ABI, native dependency or server source is changed.

Two unit tests cover mono/stereo publication fields. The application additionally has a real local LiveKit transport test with independent 220 Hz left and 660 Hz right signals; its final outcome must be recorded in the project validation report. A compile or synthetic DSP result alone does not validate stereo transport.

This is a **modified local copy of LiveKit 0.10.1**, not an unmodified upstream release. WebRTC and Opus remain provided by the SDK's native C++ libwebrtc dependency. Review/remove this patch when a future upstream version handles the publication channel declaration itself.
