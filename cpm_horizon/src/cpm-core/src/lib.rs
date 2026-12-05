//! cpm-core: the Customizable Player Models file format, animation engine and model posing.
//!
//! From Scrapper1824/CustomPlayerModels-Horizon (`native/cpm/mixins/cpm/cpm-core`, `8ba0d94`,
//! MIT), itself a port of tom5454's CustomPlayerModels (MIT). Changed for cpm_horizon: no registry
//! crates (`glam`, `png` and `base64` are replaced by the small modules below), and the
//! `.cpmproject` reader, the exporter and the skin-storage codec are behind the `project` and
//! `skin` features, which the mod build leaves off.

pub mod base64;
pub mod glam;
pub mod png;

pub mod io;
pub mod write;
pub mod link;
pub mod format;
pub mod effects;
pub mod model;
pub mod anim;
pub mod mesh;
#[cfg(feature = "project")]
pub mod project;
#[cfg(feature = "project")]
pub mod export;
#[cfg(feature = "skin")]
pub mod skin;

pub use anim::engine::{CapeState, Engine, Equipment, Frame, Hand, PartDelta, PoseInput, UseKind, FALL_DISTANCE};
pub use io::{CpmError, Result};
pub use mesh::{load, Limits, ArmorSlot, BoxSource, BoxTexture, FaceQuad, ItemAnchor, ItemSlot, LoadedModel, Posed, PosedBox, Sheet, ShoulderAnchor};
