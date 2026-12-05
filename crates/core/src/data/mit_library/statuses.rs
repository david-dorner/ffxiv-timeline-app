//! The statuses barrier pools carry: one constructor per status, shared by the
//! job files. A lower priority absorbs damage first. Statuses that share a slot
//! never coexist on one recipient; inside a slot a higher dominance replaces a
//! lower one whatever the sizes.

use crate::domain::types::BarrierStatus;

/// The slot shared by the Scholar and Sage GCD barriers.
pub const HEALER_GCD_SLOT: &str = "healer_gcd";

fn status(key: &str, name: &str, priority: u8) -> BarrierStatus {
    BarrierStatus {
        key: key.into(),
        name: name.into(),
        priority,
        slot: None,
        dominance: 0,
    }
}

fn healer_gcd(key: &str, name: &str, priority: u8, dominance: u8) -> BarrierStatus {
    BarrierStatus {
        slot: Some(HEALER_GCD_SLOT.into()),
        dominance,
        ..status(key, name, priority)
    }
}

pub fn tempera_coat() -> BarrierStatus {
    status("tempera_coat", "Tempera Coat", 1)
}

pub fn arcane_crest() -> BarrierStatus {
    status("arcane_crest", "Crest of Time Borrowed", 1)
}

pub fn tempera_grassa() -> BarrierStatus {
    status("tempera_grassa", "Tempera Grassa", 2)
}

pub fn blackest_night() -> BarrierStatus {
    status("blackest_night", "Blackest Night", 3)
}

pub fn eukrasian_diagnosis() -> BarrierStatus {
    healer_gcd("eukrasian_diagnosis", "Eukrasian Diagnosis", 4, 2)
}

pub fn haima() -> BarrierStatus {
    status("haima", "Haima", 5)
}

pub fn panhaima() -> BarrierStatus {
    status("panhaima", "Panhaima", 6)
}

pub fn stem_the_tide() -> BarrierStatus {
    status("stem_the_tide", "Stem the Tide", 8)
}

pub fn guardian() -> BarrierStatus {
    status("guardian", "Guardian", 9)
}

pub fn divine_caress() -> BarrierStatus {
    status("divine_caress", "Divine Caress", 10)
}

pub fn manaward() -> BarrierStatus {
    status("manaward", "Manaward", 11)
}

pub fn shade_shift() -> BarrierStatus {
    status("shade_shift", "Shade Shift", 11)
}

pub fn divine_benison() -> BarrierStatus {
    status("divine_benison", "Divine Benison", 12)
}

pub fn intersection() -> BarrierStatus {
    status("intersection", "Intersection", 13)
}

pub fn the_spire() -> BarrierStatus {
    status("the_spire", "The Spire", 14)
}

pub fn eukrasian_prognosis() -> BarrierStatus {
    healer_gcd("eukrasian_prognosis", "Eukrasian Prognosis", 15, 2)
}

pub fn seraphic_veil() -> BarrierStatus {
    status("seraphic_veil", "Seraphic Veil", 16)
}

pub fn holosakos() -> BarrierStatus {
    status("holosakos", "Holosakos", 17)
}

pub fn radiant_aegis() -> BarrierStatus {
    status("radiant_aegis", "Radiant Aegis", 18)
}

pub fn shake_it_off() -> BarrierStatus {
    status("shake_it_off", "Shake It Off", 19)
}

pub fn divine_veil() -> BarrierStatus {
    status("divine_veil", "Divine Veil", 20)
}

pub fn neutral_sect() -> BarrierStatus {
    status("neutral_sect", "Neutral Sect", 21)
}

pub fn improvised_finish() -> BarrierStatus {
    status("improvised_finish", "Improvised Finish", 22)
}

pub fn galvanize() -> BarrierStatus {
    healer_gcd("galvanize", "Galvanize", 23, 1)
}

pub fn differential_diagnosis() -> BarrierStatus {
    status("differential_diagnosis", "Differential Diagnosis", 24)
}

pub fn catalyze() -> BarrierStatus {
    status("catalyze", "Catalyze", 25)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<BarrierStatus> {
        vec![
            tempera_coat(),
            arcane_crest(),
            tempera_grassa(),
            blackest_night(),
            eukrasian_diagnosis(),
            haima(),
            panhaima(),
            stem_the_tide(),
            guardian(),
            divine_caress(),
            manaward(),
            shade_shift(),
            divine_benison(),
            intersection(),
            the_spire(),
            eukrasian_prognosis(),
            seraphic_veil(),
            holosakos(),
            radiant_aegis(),
            shake_it_off(),
            divine_veil(),
            neutral_sect(),
            improvised_finish(),
            galvanize(),
            differential_diagnosis(),
            catalyze(),
        ]
    }

    #[test]
    fn keys_are_unique_and_priorities_ascend_in_table_order() {
        let all = all();
        assert_eq!(all.len(), 26);
        for (i, a) in all.iter().enumerate() {
            assert!(!a.name.is_empty(), "{}", a.key);
            for b in &all[i + 1..] {
                assert_ne!(a.key, b.key);
                assert!(a.priority <= b.priority, "{} before {}", a.key, b.key);
            }
        }
    }

    #[test]
    fn only_the_three_healer_gcd_statuses_share_a_slot() {
        let slotted: Vec<(String, u8)> = all()
            .into_iter()
            .filter(|s| s.slot.is_some())
            .map(|s| {
                assert_eq!(s.slot.as_deref(), Some(HEALER_GCD_SLOT));
                (s.key, s.dominance)
            })
            .collect();
        assert_eq!(
            slotted,
            vec![
                ("eukrasian_diagnosis".to_string(), 2),
                ("eukrasian_prognosis".to_string(), 2),
                ("galvanize".to_string(), 1),
            ]
        );
    }
}
