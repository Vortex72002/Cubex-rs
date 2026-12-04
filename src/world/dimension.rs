use glam::IVec3;
use serde::{Deserialize, Serialize};

/// Active world dimension identifier. Each dimension owns independent chunks, lighting, and streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DimensionId {
    #[default]
    Overworld,
    Nether,
    End,
}

impl DimensionId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Overworld => "overworld",
            Self::Nether => "nether",
            Self::End => "end",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Overworld => "Overworld",
            Self::Nether => "The Nether",
            Self::End => "The End",
        }
    }

    pub fn display_label(self, wt: crate::world::WorldGenType) -> &'static str {
        match self {
            Self::Overworld => "Overworld",
            Self::Nether => {
                if wt == crate::world::WorldGenType::Progression3D {
                    "The Ash-Forge"
                } else {
                    "The Nether"
                }
            }
            Self::End => "The End",
        }
    }

    pub fn subdir(self) -> &'static str {
        self.as_str()
    }

    pub fn has_skylight(self) -> bool {
        matches!(self, Self::Overworld)
    }

    pub fn is_nether(self) -> bool {
        self == Self::Nether
    }

    pub fn is_end(self) -> bool {
        self == Self::End
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Self::Overworld => 0,
            Self::Nether => 1,
            Self::End => 2,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Nether,
            2 => Self::End,
            _ => Self::Overworld,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Overworld => Self::Nether,
            Self::Nether => Self::Overworld,
            Self::End => Self::Overworld,
        }
    }
}

/// Converts portal world coordinates between dimensions.
pub fn scale_portal_coords(pos: IVec3, from: DimensionId, to: DimensionId) -> IVec3 {
    match (from, to) {
        (DimensionId::Overworld, DimensionId::Nether) => IVec3::new(
            pos.x.div_euclid(8),
            pos.y.clamp(36, 116),
            pos.z.div_euclid(8),
        ),
        (DimensionId::Nether, DimensionId::Overworld) => IVec3::new(
            pos.x.saturating_mul(8),
            pos.y.clamp(64, 120),
            pos.z.saturating_mul(8),
        ),
        (_, DimensionId::End) => IVec3::new(0, 58, 42),
        (DimensionId::End, DimensionId::Overworld) => IVec3::new(0, 28, 0),
        _ => pos,
    }
}
