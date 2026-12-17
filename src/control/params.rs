use super::Performance;
use crate::model::{Drum, Synth, VOICES};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const ALL: &[&str] = &VOICES;
pub(crate) const ANALOG: &[&str] = &["poly", "round", "velvet"];
const VELVET: &[&str] = &["velvet"];
const KIT: &[&str] = &["thump", "rim", "tick"];

#[derive(Serialize)]
#[serde(untagged)]
enum Base {
    Fixed(f64),
    Source(&'static str),
}
use Base::{Fixed, Source};

#[derive(Serialize)]
pub(crate) struct Spec {
    pub param: Param,
    pub min: f64,
    pub max: f64,
    unit: &'static str,
    pub scale: &'static str,
    pub scope: &'static str,
    pub voices: &'static [&'static str],
    default: Base,
}

// Keep wire names, lookup slots, limits and the discovery table in lockstep.
macro_rules! params {
    ($($key:ident: $id:literal, $min:expr, $max:expr, $unit:literal, $scale:literal,
       $scope:literal, $voices:ident, $default:expr;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
        #[serde(try_from = "String")]
        pub enum Param {
            $(#[serde(rename = $id)] $key,)+
        }
        impl TryFrom<String> for Param {
            type Error = String;
            fn try_from(s: String) -> Result<Self, String> {
                match s.as_str() {
                    $($id => Ok(Self::$key),)+
                    _ => Err(format!(
                        "unknown lane parameter: {:?}; allowed: {}",
                        crate::model::clip(&s),
                        [$($id,)+].join(", ")
                    )),
                }
            }
        }
        impl Param {
            pub const ALL: &[Param] = &[$(Param::$key,)+];
            /// The wire name, as in JSON.
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$key => $id,)+
                }
            }
            pub(crate) fn spec(self) -> Spec {
                match self {
                    $(Self::$key => Spec {
                        param: self, min: $min, max: $max, unit: $unit, scale: $scale,
                        scope: $scope, voices: $voices, default: $default,
                    },)+
                }
            }
        }
    }
}

params! {
    Tone: "tone", 0., 1., "fraction", "linear", "held", ANALOG, Source("layer.tone");
    Drive: "drive", 0., 1., "fraction", "linear", "held", ANALOG, Source("synth.drive");
    DetuneCents: "detune_cents", 0., 30., "cents", "linear", "held", ANALOG, Source("synth.detune_cents");
    LfoDepth: "lfo_depth", 0., 1., "fraction", "linear", "held", ANALOG, Source("synth.lfo_depth");
    LfoHz: "lfo_hz", 0.01, 12., "Hz", "log", "held", ANALOG, Source("synth.lfo_hz");
    Thickness: "thickness", 0., 1., "fraction", "linear", "held", VELVET, Source("synth.thickness");
    Pwm: "pwm", 0., 1., "fraction", "linear", "held", VELVET, Source("synth.pwm");
    CutoffHz: "cutoff_hz", 35., 16000., "Hz", "log", "held", ANALOG, Source("voice-derived");
    Resonance: "resonance", 0., 1., "fraction", "linear", "held", ANALOG, Source("voice-derived");
    Strike: "strike", 0., 1., "fraction", "linear", "onset", KIT, Source("drum.strike");
    Damping: "damping", 0., 1., "fraction", "linear", "onset", KIT, Source("drum.damping");
    Noise: "noise", 0., 1., "fraction", "linear", "onset", KIT, Source("drum.noise");
    Body: "body", 0., 1., "fraction", "linear", "onset", KIT, Source("drum.body");
    DecayMs: "decay_ms", 20., 600., "ms", "log", "onset", KIT, Source("drum.decay_ms");
    TuneSemitones: "tune_semitones", -12., 12., "semitones", "linear", "onset", KIT, Source("drum.tune_semitones");
    Gain: "gain", 0., 2., "amplitude", "linear", "mix", ALL, Source("layer.gain");
    Pan: "pan", -1., 1., "balance", "linear", "mix", ALL, Source("layer.pan");
    Width: "width", 0., 1.6, "factor", "linear", "mix", ALL, Source("layer.width");
    DelaySend: "delay_send", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.);
    RoomSend: "room_send", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.);
    ChorusSend: "chorus_send", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.);
    DelayMs: "delay_ms", 10., 1500., "ms", "log", "mix", ALL, Fixed(375.);
    DelayFeedback: "delay_feedback", 0., 0.85, "fraction", "linear", "mix", ALL, Fixed(0.32);
    DelayHz: "delay_hz", 200., 18000., "Hz", "log", "mix", ALL, Fixed(6000.);
    RoomDecay: "room_decay", 0.2, 8., "s", "log", "mix", ALL, Fixed(1.8);
    RoomDamping: "room_damping", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.5);
    EqDb: "eq_db", -12., 12., "dB", "linear", "mix", ALL, Fixed(0.);
    EqHz: "eq_hz", 40., 16000., "Hz", "log", "mix", ALL, Fixed(1500.);
    EqQ: "eq_q", 0.25, 6., "Q", "log", "mix", ALL, Fixed(0.8);
    CompMix: "comp_mix", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.);
    ThresholdDb: "threshold_db", -60., 0., "dB", "linear", "mix", ALL, Fixed(-18.);
    Ratio: "ratio", 1., 10., "ratio", "linear", "mix", ALL, Fixed(2.);
    CompAttackMs: "comp_attack_ms", 1., 200., "ms", "log", "mix", ALL, Fixed(25.);
    CompReleaseMs: "comp_release_ms", 10., 1500., "ms", "log", "mix", ALL, Fixed(180.);
    MakeupDb: "makeup_db", -12., 12., "dB", "linear", "mix", ALL, Fixed(0.);
    Color: "color", 0., 1., "fraction", "linear", "mix", ALL, Fixed(0.);
}

pub fn catalog() -> Value {
    let mut patches = json!({});
    for voice in VOICES {
        if let Some(p) = Synth::for_voice(voice) {
            patches[voice] = json!({"synth": p});
        }
        if let Some(p) = Drum::for_voice(voice) {
            patches[voice] = json!({"drum": p});
        }
    }
    json!({
        "version": env!("CARGO_PKG_VERSION"), "time": "beats", "voices": VOICES,
        "about": {
            "params": "lane targets: each control a lane or gesture can move over time, and the voices a lane can move it on. It is not the list of what `set` accepts.",
            "set": "what the `set` op accepts: `layer` fields (tone among them) on any layer of any voice; `synth` fields on poly, round and velvet; `drum` fields on thump, rim and tick. `static_only` fields are set, never laned.",
            "fixed_per_layer": "a layer's fixed controls are its `set` fields: the layer fields plus its voice's patch, whose defaults are in `patch_defaults`. `performance` lists the performance options and the voices each applies to."
        },
        "params": Param::ALL.iter().map(|p| p.spec()).collect::<Vec<_>>(),
        "patch_defaults": patches,
        "performance": Performance::catalog(),
        "curves": ["linear","smooth","hold","exponential","log","bezier"],
        "limits": {"native_points": super::MAX_POINTS, "points_per_curve": super::MAX_CURVE},
        "set": {
            "layer": ["gain","pan","width","tone","space","bass_mono_hz","mute","voice"],
            "synth": ["drive","detune_cents","lfo_depth","lfo_hz","lfo_target","lfo_wave","attack_ms","release_ms","thickness","pwm"],
            "drum": ["noise","strike","damping","body","decay_ms","tune_semitones"],
            "static_only": {
                "voice": {"choices": VOICES, "on_change": "reset synth and drum"},
                "mute": {"choices": [false,true]},
                "space": {"min":0,"max":1,"unit":"fraction"},
                "bass_mono_hz": {"min":40,"max":300,"off":0,"default":0,"unit":"Hz"},
                "lfo_target": {"choices":["pitch","filter"]},
                "lfo_wave": {"choices":["sine","triangle"]},
                "attack_ms": {"min":1,"max":2500,"unit":"ms"},
                "release_ms": {"min":10,"max":3000,"unit":"ms"}
            }
        }
    })
}
