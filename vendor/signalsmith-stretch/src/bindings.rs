// Fixed declarations for the bundled wrapper.h. C ABI sizes use Rust usize,
// f32/f64, i32 and bool corresponding exactly to size_t/float/double/int/bool.
#[repr(C)]
pub struct signalsmith_stretch_t {
    _private: [u8; 0],
}
extern "C" {
    pub fn signalsmith_stretch_create(
        channel_count: i32,
        block_length: usize,
        interval: usize,
    ) -> *mut signalsmith_stretch_t;
    pub fn signalsmith_stretch_create_preset_default(
        channel_count: i32,
        sample_rate: f32,
    ) -> *mut signalsmith_stretch_t;
    pub fn signalsmith_stretch_create_preset_cheaper(
        channel_count: i32,
        sample_rate: f32,
    ) -> *mut signalsmith_stretch_t;
    pub fn signalsmith_stretch_destroy(handle: *mut signalsmith_stretch_t);
    pub fn signalsmith_stretch_reset(handle: *mut signalsmith_stretch_t);
    pub fn signalsmith_stretch_input_latency(handle: *mut signalsmith_stretch_t) -> usize;
    pub fn signalsmith_stretch_output_latency(handle: *mut signalsmith_stretch_t) -> usize;
    pub fn signalsmith_stretch_seek(
        handle: *mut signalsmith_stretch_t,
        input: *mut f32,
        len: usize,
        rate: f64,
    );
    pub fn signalsmith_stretch_set_transpose_factor(
        handle: *mut signalsmith_stretch_t,
        multiplier: f32,
        tonality: f32,
    );
    pub fn signalsmith_stretch_set_transpose_factor_semitones(
        handle: *mut signalsmith_stretch_t,
        semitones: f32,
        tonality: f32,
    );
    pub fn signalsmith_stretch_set_formant_factor(
        handle: *mut signalsmith_stretch_t,
        multiplier: f32,
        compensate: i32,
    );
    pub fn signalsmith_stretch_set_formant_factor_semitones(
        handle: *mut signalsmith_stretch_t,
        semitones: f32,
        compensate: i32,
    );
    pub fn signalsmith_stretch_set_formant_base(handle: *mut signalsmith_stretch_t, frequency: f32);
    pub fn signalsmith_stretch_process(
        handle: *mut signalsmith_stretch_t,
        input: *mut f32,
        input_len: usize,
        output: *mut f32,
        output_len: usize,
    );
    pub fn signalsmith_stretch_exact(
        handle: *mut signalsmith_stretch_t,
        input: *mut f32,
        input_len: usize,
        output: *mut f32,
        output_len: usize,
    ) -> bool;
    pub fn signalsmith_stretch_flush(
        handle: *mut signalsmith_stretch_t,
        output: *mut f32,
        output_len: usize,
    );
}
