# Provenance

Sources from crates.io signalsmith-stretch 0.1.3 (Colin Marc, MIT), fetched 2026-11-08. Bundled Signalsmith Stretch/Linear C++ sources and their licenses are preserved. Local changes: replace build-time bindgen with fixed C ABI declarations corresponding to bundled src/wrapper.h; remove unused dasp dependency; disable C++ warning verbosity. No DSP algorithm changes. This allows building with MSVC without installing libclang. These sources are compiled and linked statically into the client.
