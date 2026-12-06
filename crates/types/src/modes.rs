use std::cmp::Reverse;
use std::collections::BTreeMap;

const VALID: u32 = 0x1;
const SAFE: u32 = 0x2;
const DEFAULT: u32 = 0x4;
const REQUIRES_PAN: u32 = 0x20;
const INTERLACED: u32 = 0x40;
const NEVER_SHOW: u32 = 0x80;
const STRETCHED: u32 = 0x800;
const TELEVISION: u32 = 0x10_0000;
const NATIVE: u32 = 0x200_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Resolution {
    width: u32,
    height: u32,
    pixel_width: u32,
    pixel_height: u32,
}

impl Resolution {
    pub fn new(width: u32, height: u32, pixel_width: u32, pixel_height: u32) -> Self {
        Self {
            width,
            height,
            pixel_width,
            pixel_height,
        }
    }

    fn hidpi(&self) -> bool {
        self.width.checked_mul(2) == Some(self.pixel_width)
            && self.height.checked_mul(2) == Some(self.pixel_height)
    }

    fn one_x(&self) -> bool {
        self.width == self.pixel_width && self.height == self.pixel_height
    }

    fn pixels(&self) -> (u32, u32) {
        (self.pixel_width, self.pixel_height)
    }

    pub fn id(&self) -> String {
        format!(
            "{}x{}@{}x{}",
            self.width, self.height, self.pixel_width, self.pixel_height
        )
    }

    pub fn parse(id: &str) -> Option<Self> {
        fn size(value: &str) -> Option<(u32, u32)> {
            let (width, height) = value.split_once('x')?;
            let dimension = |value: &str| {
                value
                    .bytes()
                    .all(|byte| byte.is_ascii_digit())
                    .then(|| value.parse::<u32>().ok())
                    .flatten()
                    .filter(|value| *value > 0)
            };
            Some((dimension(width)?, dimension(height)?))
        }

        let (logical, pixels) = id.split_once('@')?;
        let (width, height) = size(logical)?;
        let (pixel_width, pixel_height) = size(pixels)?;
        Some(Self {
            width,
            height,
            pixel_width,
            pixel_height,
        })
    }

    pub fn label(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeInfo {
    pub id: i32,
    pub resolution: Resolution,
    pub refresh_mhz: u32,
    pub flags: u32,
    pub desktop: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeTarget {
    pub resolution: Resolution,
    pub refresh_mhz: u32,
    id: i32,
}

impl From<ModeInfo> for ModeTarget {
    fn from(mode: ModeInfo) -> Self {
        Self {
            resolution: mode.resolution,
            refresh_mhz: mode.refresh_mhz,
            id: mode.id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeChoice {
    pub target: ModeTarget,
    default: bool,
    native: bool,
    low_resolution: bool,
    current: bool,
}

impl ModeChoice {
    pub fn title(&self) -> String {
        let label = self.target.resolution.label();
        let suffix = if self.default {
            "Default"
        } else if self.native {
            "Native"
        } else if self.low_resolution {
            "Low Resolution"
        } else {
            return label;
        };
        format!("{label} — {suffix}")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModeList {
    pub choices: Vec<ModeChoice>,
    pub current: Option<ModeTarget>,
}

impl ModeList {
    pub fn with_current(mut self, target: ModeTarget) -> Self {
        self.current = Some(target);
        for choice in &mut self.choices {
            choice.current = choice.target.resolution == target.resolution;
            if choice.current {
                choice.target = target;
            }
        }
        self
    }

    pub fn current_choice(&self) -> Option<&ModeChoice> {
        self.choices.iter().find(|choice| choice.current)
    }
}

#[derive(Default)]
struct Curated<'a> {
    modes: Vec<&'a ModeInfo>,
    native: (u32, u32),
    hidpi: bool,
    restored_current: bool,
}

fn curate<'a>(modes: &'a [ModeInfo], current: Option<&'a ModeInfo>) -> Curated<'a> {
    let mut modes = modes
        .iter()
        .filter(|mode| {
            mode.desktop
                && mode.flags & (VALID | SAFE) == VALID | SAFE
                && mode.flags & (NEVER_SHOW | INTERLACED | TELEVISION | STRETCHED | REQUIRES_PAN)
                    == 0
        })
        .collect::<Vec<_>>();
    let Some(native) = modes.iter().max_by_key(|mode| {
        let (width, height) = mode.resolution.pixels();
        (
            mode.flags & NATIVE != 0,
            u64::from(width) * u64::from(height),
        )
    }) else {
        return Curated::default();
    };
    let native = native.resolution.pixels();
    modes.retain(|mode| {
        let (width, height) = mode.resolution.pixels();
        let actual = u128::from(width) * u128::from(native.1);
        let expected = u128::from(height) * u128::from(native.0);
        actual.abs_diff(expected) * 100 <= expected
    });

    let hidpi = modes.iter().any(|mode| mode.resolution.hidpi());
    if hidpi {
        modes.retain(|mode| {
            let resolution = mode.resolution;
            resolution.hidpi() || (resolution.one_x() && resolution.pixels() == native)
        });
    }

    let mut restored_current = false;
    if let Some(current) = current
        && !modes.contains(&current)
    {
        modes.push(current);
        restored_current = true;
    }
    Curated {
        modes,
        native,
        hidpi,
        restored_current,
    }
}

fn representative(modes: &[&ModeInfo], current: Option<&ModeInfo>) -> Option<ModeInfo> {
    modes
        .iter()
        .min_by_key(|mode| {
            let difference = current
                .map(|current| mode.refresh_mhz.abs_diff(current.refresh_mhz))
                .filter(|difference| *difference <= 500);
            (
                difference.unwrap_or(u32::MAX),
                Reverse(mode.refresh_mhz),
                mode.flags & DEFAULT == 0,
                current.is_none_or(|current| current.id != mode.id),
                mode.id,
            )
        })
        .map(|mode| **mode)
}

pub fn mode_list(modes: &[ModeInfo], current: Option<&ModeInfo>) -> ModeList {
    let curated = curate(modes, current);
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for mode in curated.modes {
        groups.entry(mode.resolution).or_default().push(mode);
    }
    let choices = groups
        .into_iter()
        .filter_map(|(resolution, group)| {
            let target = representative(&group, current)?.into();
            let is_current = current.is_some_and(|mode| mode.resolution == resolution);
            let native =
                curated.hidpi && resolution.one_x() && resolution.pixels() == curated.native;
            Some(ModeChoice {
                target,
                default: group.iter().any(|mode| mode.flags & DEFAULT != 0),
                native,
                low_resolution: curated.hidpi
                    && curated.restored_current
                    && is_current
                    && resolution.one_x()
                    && resolution.pixels() != curated.native,
                current: is_current,
            })
        })
        .collect();
    ModeList {
        choices,
        current: current.copied().map(Into::into),
    }
}

pub fn find(
    modes: &[ModeInfo],
    resolution: Resolution,
    current: Option<&ModeInfo>,
) -> Option<ModeInfo> {
    let group = curate(modes, current)
        .modes
        .into_iter()
        .filter(|mode| mode.resolution == resolution)
        .collect::<Vec<_>>();
    representative(&group, current)
}

pub fn refresh_label(mhz: u32) -> String {
    if mhz == 0 {
        return "Variable".to_owned();
    }
    let whole = mhz / 1000;
    let fraction = mhz % 1000;
    if fraction == 0 {
        format!("{whole} Hz")
    } else {
        let fraction = format!("{fraction:03}");
        format!("{whole}.{} Hz", fraction.trim_end_matches('0'))
    }
}

#[doc(hidden)]
pub mod fixtures;

#[cfg(test)]
mod tests;
