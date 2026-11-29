// SPDX-License-Identifier: GPL-3.0-only
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

pub const COLORS: [(&str, u32); 4] = [
    ("Cyan", 0x00e4c410),
    ("Lime", 0x004bdd97),
    ("Amber", 0x0034b6ff),
    ("Violet", 0x00eb80bc),
];
pub const EFFECTS: [&str; 3] = ["Solid", "Pulse", "Rainbow"];
pub const PUMPS: [(&str, u16); 3] = [("Quiet", 1850), ("Balanced", 2270), ("Extreme", 2800)];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub fixed: bool,
    pub cpu_source: bool,
    pub fixed_percent: u8,
    pub curve: [u8; 3],
    pub pump: usize,
    pub effect: usize,
    pub color: usize,
    pub load: usize,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            fixed: false,
            cpu_source: false,
            fixed_percent: 45,
            curve: [30, 55, 90],
            pump: 1,
            effect: 0,
            color: 0,
            load: 0,
        }
    }
}

impl Profile {
    pub fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("OpenPeripheral")
                .join("simulation-profile-v1.json"),
        )
    }

    fn valid(self) -> bool {
        (20..=100).contains(&self.fixed_percent)
            && self.curve.iter().all(|point| (20..=100).contains(point))
            && self.curve.windows(2).all(|pair| pair[0] <= pair[1])
            && self.pump < PUMPS.len()
            && self.effect < EFFECTS.len()
            && self.color < COLORS.len()
            && self.load < 3
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let value: Self = serde_json::from_slice(&fs::read(path)?).map_err(io::Error::other)?;
        if !value.valid() {
            return Err(io::Error::other("invalid simulation profile"));
        }
        Ok(value)
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("missing profile directory"))?;
        fs::create_dir_all(parent)?;
        let temporary = parent.join(format!("simulation-profile-{}.tmp", std::process::id()));
        fs::write(
            &temporary,
            serde_json::to_vec_pretty(&self).map_err(io::Error::other)?,
        )?;
        let result = fs::rename(&temporary, path);
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }

    pub fn temperatures(self, baseline_coolant: i16) -> (i16, i16) {
        (
            baseline_coolant + [0, 59, 129][self.load],
            [420, 650, 840][self.load],
        )
    }

    pub fn curve_temperatures(self) -> [i16; 3] {
        if self.cpu_source {
            [40, 65, 85]
        } else {
            [28, 35, 43]
        }
    }

    pub fn duty(self, baseline_coolant: i16) -> u8 {
        if self.fixed {
            return self.fixed_percent;
        }
        let (coolant, cpu) = self.temperatures(baseline_coolant);
        let temperature = if self.cpu_source { cpu } else { coolant };
        let [a, b, c] = self.curve_temperatures().map(|t| t * 10);
        let [low, middle, high] = self.curve.map(i16::from);
        let interpolate =
            |start, end, from, to| from + (temperature - start) * (to - from) / (end - start);
        let duty = match temperature {
            t if t <= a => low,
            t if t <= b => interpolate(a, b, low, middle),
            t if t < c => interpolate(b, c, middle, high),
            _ => high,
        };
        duty as u8
    }

    pub fn swatch(self, elapsed: Duration) -> u32 {
        let color = COLORS[self.color].1;
        match self.effect {
            1 => {
                let phase = (elapsed.as_millis() % 1600) as u32;
                let brightness = 30 + 70 * (800 - phase.abs_diff(800)) / 800;
                [0, 8, 16]
                    .into_iter()
                    .map(|shift| ((((color >> shift) & 255) * brightness) / 100) << shift)
                    .sum()
            }
            2 => {
                COLORS[(self.color + (elapsed.as_millis() / 350 % COLORS.len() as u128) as usize)
                    % COLORS.len()]
                .1
            }
            _ => color,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_affect_duty_and_rgb_preview() {
        let mut profile = Profile::default();
        assert_eq!(profile.duty(280), 30);
        assert_eq!(profile.duty(350), 55);
        assert_eq!(profile.duty(440), 90);
        profile.cpu_source = true;
        profile.load = 1;
        assert_eq!(profile.duty(280), 55);
        profile.fixed = true;
        assert_eq!(profile.duty(280), 45);
        profile.effect = 1;
        assert_ne!(
            profile.swatch(Duration::ZERO),
            profile.swatch(Duration::from_millis(800))
        );
    }

    #[test]
    fn saved_profile_round_trips_and_invalid_values_are_rejected() {
        let path = std::env::temp_dir().join(format!(
            "openperipheral-profile-test-{}.json",
            std::process::id()
        ));
        let profile = Profile {
            fixed: true,
            pump: 2,
            ..Profile::default()
        };
        profile.save(&path).unwrap();
        assert_eq!(Profile::load(&path).unwrap(), profile);
        let invalid = Profile {
            pump: 99,
            ..profile
        };
        invalid.save(&path).unwrap();
        assert!(Profile::load(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
