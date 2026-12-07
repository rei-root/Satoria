//! Звуковой подсистема плеера.

pub mod analysis;
pub mod artwork;
pub mod decode;
pub mod engine;
pub mod resample;

pub use analysis::{AnalysisFrame, Analyzer};
pub use artwork::embedded_artwork;
pub use decode::{probe, Decoder, TrackInfo};
pub use engine::AudioEngine;
pub use resample::Resampler;
