//! Modo de efectos visuales.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FxMode {
    Off,
    #[default]
    Events,
    Full,
}

impl FxMode {
    pub fn next(self) -> Self {
        match self {
            FxMode::Off => FxMode::Events,
            FxMode::Events => FxMode::Full,
            FxMode::Full => FxMode::Off,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FxMode::Off => "off",
            FxMode::Events => "events",
            FxMode::Full => "full",
        }
    }
}

impl fmt::Display for FxMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FxMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "off" => Ok(FxMode::Off),
            "events" => Ok(FxMode::Events),
            "full" => Ok(FxMode::Full),
            other => Err(format!("fx desconocido: {other} (usa off, events o full)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_and_parses() {
        assert_eq!(FxMode::default(), FxMode::Events);
        assert_eq!(FxMode::Off.next().next().next(), FxMode::Off);
        for m in [FxMode::Off, FxMode::Events, FxMode::Full] {
            assert_eq!(m.as_str().parse::<FxMode>(), Ok(m));
        }
        assert!("loud".parse::<FxMode>().is_err());
    }
}
