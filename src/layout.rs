use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Template {
    /// Projects on a rail, their chats as channels, the plan beside the conversation.
    #[default]
    Guild,
    Index,
    Relay,
    Mosaic,
    Bench,
    Console,
    Folio,
}
impl Template {
    pub const ALL: [Self; 7] = [Self::Guild, Self::Index, Self::Relay, Self::Mosaic, Self::Bench, Self::Console, Self::Folio];
    pub fn name(self) -> &'static str {
        match self {
            Self::Guild => "Guild",
            Self::Index => "Index",
            Self::Relay => "Relay",
            Self::Mosaic => "Mosaic",
            Self::Bench => "Workbench",
            Self::Console => "Console",
            Self::Folio => "Folio",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Guild => "Projects on a rail, chats as channels, the plan on the right.",
            Self::Index => "A chat index and ruled conversation ledger.",
            Self::Relay => "Follow handoffs along a single timeline.",
            Self::Mosaic => "Compare the team’s replies on a card board.",
            Self::Bench => "Keep project evidence beside the discussion.",
            Self::Console => "Compose at the top and scan a compact log.",
            Self::Folio => "Read a quiet document with margin bylines.",
        }
    }
    pub fn reading_width(self, preferred: f32) -> f32 {
        match self {
            Self::Folio => preferred.min(720.),
            Self::Relay => preferred.min(800.),
            Self::Console | Self::Mosaic => preferred.max(1050.),
            _ => preferred,
        }
    }
    pub fn apply(self, s: &mut crate::settings::Settings) {
        s.layout = self;
        s.side_open = matches!(self, Self::Index | Self::Console | Self::Guild);
        s.plan_open = self == Self::Guild;
        s.dock_open = self == Self::Bench;
        if s.dock_open {
            s.dock = "project".into();
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Silver,
    #[default]
    Citrus,
    Iris,
    Glacier,
    Coral,
    Rose,
}
impl Accent {
    pub const ALL: [Self; 6] = [Self::Silver, Self::Citrus, Self::Iris, Self::Glacier, Self::Coral, Self::Rose];
    pub fn name(self) -> &'static str {
        match self {
            Self::Silver => "Silver",
            Self::Citrus => "Citrus",
            Self::Iris => "Iris",
            Self::Glacier => "Glacier",
            Self::Coral => "Coral",
            Self::Rose => "Rose",
        }
    }
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Silver => [225, 225, 225],
            Self::Citrus => [209, 233, 142],
            Self::Iris => [180, 166, 255],
            Self::Glacier => [128, 208, 234],
            Self::Coral => [255, 168, 130],
            Self::Rose => [246, 157, 201],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn templates_and_accents_are_independent_and_persist() {
        let mut s = Settings::default();
        s.design_notes = "Earlier feedback".into();
        for layout in Template::ALL {
            for accent in Accent::ALL {
                s.accent = accent;
                layout.apply(&mut s);
                let palette = s.palette();
                assert_eq!(palette.accent, accent.rgb());
                for channel in [palette.bg, palette.panel, palette.raised, palette.line, palette.muted, palette.text] {
                    assert_eq!(channel[0], channel[1]);
                    assert_eq!(channel[1], channel[2]);
                }
                s.template_notes.insert(layout.name().into(), layout.description().into());
                let loaded: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                assert_eq!(loaded.layout, layout);
                assert_eq!(loaded.accent, accent);
                assert_eq!(loaded.template_notes[layout.name()], layout.description());
            }
        }
        assert_eq!(s.template_notes.len(), Template::ALL.len());
        assert_eq!(s.design_notes, "Earlier feedback");
    }
}
