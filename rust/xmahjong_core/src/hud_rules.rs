use crate::schema::MjaiEvent;
use mortal_obs::mjai::Event as MortalEvent;
use mortal_obs::state::PlayerState;
use tracing::debug;

/// Tracks Mahjong Soul rules for the existing HUD's operations, wins and furiten.
pub struct HudRules {
    state: PlayerState,
    seat: u8,
}

impl HudRules {
    pub fn new(seat: u8) -> Self {
        mortal_obs::ensure_tables_init();
        Self {
            state: PlayerState::new(seat),
            seat,
        }
    }

    pub fn seat(&self) -> u8 {
        self.seat
    }

    pub fn feed(&mut self, ev: &MjaiEvent) -> bool {
        let Some(event) = convert_event(ev) else {
            return false;
        };
        match self.state.update(&event) {
            Ok(actions) => actions.can_act(),
            Err(e) => {
                debug!("HUD rules skipped event: {e:#}");
                false
            }
        }
    }

    pub fn can_win(&self, tsumo: bool) -> bool {
        let cans = self.state.last_cans();
        if tsumo {
            cans.can_tsumo_agari
        } else {
            cans.can_ron_agari
        }
    }

    pub fn is_furiten(&self) -> bool {
        self.state.at_furiten()
    }

    /// Returns the Majsoul action button names currently offered to our seat.
    /// In Majsoul, whenever ANY action button is shown, slot 0 is always "pass".
    pub fn available_ops(&self) -> Vec<String> {
        let c = self.state.last_cans();
        let mut ops = Vec::new();
        if c.can_chi() {
            ops.push("chi".into());
        }
        if c.can_pon {
            ops.push("pon".into());
        }
        if c.can_ankan {
            ops.push("ankan".into());
        }
        if c.can_daiminkan {
            ops.push("daiminkan".into());
        }
        if c.can_kakan {
            ops.push("kakan".into());
        }
        if c.can_riichi {
            ops.push("reach".into());
        }
        if c.can_tsumo_agari {
            ops.push("zimo".into());
        }
        if c.can_ron_agari {
            ops.push("ron".into());
        }
        if c.can_ryukyoku {
            ops.push("kyushu".into());
        }
        if !ops.is_empty() || c.can_pass() {
            ops.push("pass".into());
        }
        ops
    }

}

fn convert_event(ev: &MjaiEvent) -> Option<MortalEvent> {
    match ev {
        MjaiEvent::None => return None,
        MjaiEvent::EndKyoku => return Some(MortalEvent::EndKyoku),
        MjaiEvent::EndGame { .. } => return Some(MortalEvent::EndGame),
        MjaiEvent::StartGame { names, .. } => {
            let mut arr: [String; 4] = Default::default();
            for (i, n) in names.iter().take(4).enumerate() {
                arr[i] = n.clone();
            }
            return Some(MortalEvent::StartGame {
                names: arr,
                seed: None,
            });
        }
        _ => {}
    }
    let val = serde_json::to_value(ev).ok()?;
    serde_json::from_value::<MortalEvent>(val).ok()
}
