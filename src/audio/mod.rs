//! Звуковой подсистема плеера.

pub mod analysis;
pub mod decode;
pub mod engine;
pub mod resample;

pub use analysis::{AnalysisFrame, Analyzer};
pub use decode::{probe, Decoder, TrackInfo};
pub use engine::AudioEngine;
pub use resample::Resampler;
