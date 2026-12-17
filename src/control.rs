//! Native automation in score beats, independent of MIDI CC1.
use crate::model::{Layer, object, objects, present, range, valid_id};
use serde::{Deserialize, Serialize, ser::SerializeMap};
use serde_json::{Value, json};

mod cursor;
mod params;
pub use cursor::Cursor;
pub(crate) use params::ANALOG;
pub use params::{Param, catalog};

pub(crate) const MAX_POINTS: usize = 8192;
pub(crate) const MAX_CURVE: usize = 1024;
/// The wire names of `Curve`, for `schema`.
pub(crate) const CURVES: [&str; 6] = ["linear", "hold", "smooth", "exponential", "log", "bezier"];
const RATE: f64 = 48_000.;

// One table for defaults, sparse persistence, validation and discovery.
macro_rules! performance_fields {
    ($($name:ident: $min:expr, $max:expr, $default:expr, $unit:literal, $voices:expr;)+) => {
        #[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
        #[serde(default, deny_unknown_fields)]
        pub struct Performance {
            pub stable: bool,
            pub legato: bool,
            $(pub $name: f64,)+
        }

        impl Default for Performance {
            fn default() -> Self {
                Self { stable: false, legato: false, $($name: $default,)+ }
            }
        }

        impl Serialize for Performance {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                let mut map = s.serialize_map(None)?;
                if self.stable { map.serialize_entry("stable", &true)?; }
                if self.legato { map.serialize_entry("legato", &true)?; }
                $(if self.$name != $default {
                    map.serialize_entry(stringify!($name), &self.$name)?;
                })+
                map.end()
            }
        }

        impl Performance {
            pub(crate) fn catalog() -> Value {
                json!({
                    "stable": {"default":false,"voices":crate::model::VOICES},
                    "legato": {"default":false,"voices":ANALOG},
                    $(stringify!($name): {
                        "min":$min,"max":$max,"default":$default,"unit":$unit,"voices":$voices
                    },)+
                })
            }
            fn validate(self, voice: &str) -> Result<(), String> {
                if self.legato && !ANALOG.contains(&voice) {
                    return Err(format!(
                        "performance.legato requires poly, round or velvet; this layer's voice is {voice}"
                    ));
                }
                if self.glide_ms != 0. && !self.legato {
                    return Err("performance.glide_ms requires legato: set legato true, or glide_ms 0".into());
                }
                $(
                    range(concat!("performance.", stringify!($name)), self.$name, $min, $max)?;
                    if self.$name != $default && !$voices.contains(&voice) {
                        return Err(format!(
                            "performance.{} unavailable on {voice}; it needs one of {} (or its default {})",
                            stringify!($name),
                            $voices.join(", "),
                            $default
                        ));
                    }
                )+
                Ok(())
            }
        }
    }
}

performance_fields! {
    glide_ms: 0., 2000., 0., "ms", ANALOG;
    decay_ms: 1., 5000., 250., "ms", ANALOG;
    sustain: 0., 1., 1., "fraction", ANALOG;
    filter_attack_ms: 1., 2500., 10., "ms", ANALOG;
    filter_decay_ms: 1., 5000., 300., "ms", ANALOG;
    filter_sustain: 0., 1., 0., "fraction", ANALOG;
    filter_release_ms: 10., 3000., 200., "ms", ANALOG;
    filter_octaves: -5., 5., 0., "octaves", ANALOG;
    drift: 0., 1., 1., "factor", ANALOG;
    scoop: 0., 1., 1., "factor", ANALOG;
    stack: 0., 1., 1., "factor", ["poly", "velvet"];
}

pub(crate) fn default_performance(p: &Option<Performance>) -> bool {
    p.as_ref().is_none_or(|v| *v == Performance::default())
}

pub(crate) fn performance<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Performance>, D::Error> {
    let p: Performance = object(d)?;
    Ok((p != Performance::default()).then_some(p))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    pub param: Param,
    #[serde(deserialize_with = "objects")]
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gesture {
    pub id: String,
    #[serde(deserialize_with = "objects")]
    pub points: Vec<Point>,
    #[serde(deserialize_with = "objects")]
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub param: Param,
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub beat: f64,
    pub value: f64,
    #[serde(
        default,
        skip_serializing_if = "Curve::linear",
        deserialize_with = "curve"
    )]
    pub curve: Curve,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub c1: Option<f64>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub c2: Option<f64>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    #[default]
    Linear,
    Hold,
    Smooth,
    Exponential,
    Log,
    Bezier,
}

impl Curve {
    fn linear(&self) -> bool {
        *self == Self::Linear
    }

    /// The wire name.
    fn name(self) -> &'static str {
        CURVES[self as usize]
    }
}

fn curve<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Curve, D::Error> {
    Curve::deserialize(serde::de::value::StringDeserializer::new(
        String::deserialize(d)?,
    ))
}

pub(crate) fn validate(
    layer: &Layer,
    beats: f64,
    bpm: f64,
    total: &mut usize,
) -> Result<(), String> {
    if let Some(p) = layer.performance {
        p.validate(&layer.voice)?;
    }
    let mut written: [Option<String>; Param::ALL.len()] = std::array::from_fn(|_| None);
    let mut claim = |param: Param, by: String| {
        let spec = param.spec();
        if !spec.voices.contains(&layer.voice.as_str()) {
            return Err(format!(
                "{by}: {param:?} unavailable on {}: {} needs one of {}",
                layer.voice,
                param.id(),
                spec.voices.join(", ")
            ));
        }
        if let Some(first) = written[param as usize].replace(by.clone()) {
            return Err(format!(
                "{by}: duplicate writer for {param:?}: {first} already writes {}; one lane or gesture link per target",
                param.id()
            ));
        }
        Ok(spec)
    };
    let mut check = |points: &[Point], min: f64, max: f64, range_of: &str| -> Result<(), String> {
        if !(1..=MAX_CURVE).contains(&points.len()) {
            return Err(format!(
                "points: expected 1..={MAX_CURVE} points, got {}",
                points.len()
            ));
        }
        *total += points.len();
        if *total > MAX_POINTS {
            return Err(format!(
                "points: maximum {MAX_POINTS} native points per project, {} with these",
                *total
            ));
        }
        let mut prev = None;
        for (i, p) in points.iter().enumerate() {
            range(&format!("points[{i}].beat"), p.beat, 0., beats)?;
            range(
                &format!("points[{i}].value ({range_of})"),
                p.value,
                min,
                max,
            )?;
            let frame = (p.beat * (60. * RATE / bpm)).round();
            if prev.is_some_and(|last| frame <= last) {
                return Err(format!(
                    "points[{i}]: native points must increase on distinct frames; beat {} is not after the previous point",
                    p.beat
                ));
            }
            prev = Some(frame);
            match (p.curve, p.c1, p.c2) {
                (Curve::Bezier, Some(a), Some(b)) => {
                    range(&format!("points[{i}].c1"), a, 0., 1.)?;
                    range(&format!("points[{i}].c2"), b, 0., 1.)?;
                }
                (Curve::Bezier, ..) => {
                    return Err(format!(
                        "points[{i}]: bezier requires c1 and c2 (each 0..=1)"
                    ));
                }
                (_, None, None) => {}
                _ => {
                    return Err(format!(
                        "points[{i}]: only bezier takes c1 and c2; this point's curve is {}",
                        p.curve.name()
                    ));
                }
            }
        }
        if !points.last().unwrap().curve.linear() {
            return Err(format!(
                "points[{}].curve: last point has no outgoing curve; omit curve (linear) on the last point",
                points.len() - 1
            ));
        }
        Ok(())
    };
    for (i, lane) in layer.lanes.iter().enumerate() {
        let here = format!("lanes[{i}] ({})", lane.param.id());
        let spec = claim(lane.param, here.clone())?;
        check(
            &lane.points,
            spec.min,
            spec.max,
            &format!("the range of {}", lane.param.id()),
        )
        .map_err(|e| format!("{here}: {e}"))?;
    }
    let mut ids = std::collections::HashSet::new();
    for (i, g) in layer.gestures.iter().enumerate() {
        if !valid_id(&g.id) {
            return Err(format!(
                "gestures[{i}]: {}",
                crate::model::id_rule("gesture", &g.id)
            ));
        }
        let here = format!("gestures[{i}] ({})", g.id);
        if !ids.insert(&g.id) {
            return Err(format!(
                "{here}: expected unique gesture id and nonempty links; {:?} is used twice",
                g.id
            ));
        }
        if g.links.is_empty() {
            return Err(format!(
                "{here}: links: expected unique gesture id and nonempty links: at least 1 link, got 0"
            ));
        }
        check(&g.points, 0., 1., "gesture position").map_err(|e| format!("{here}: {e}"))?;
        for (k, link) in g.links.iter().enumerate() {
            let spec = claim(
                link.param,
                format!("{here}: links[{k}] ({})", link.param.id()),
            )?;
            let of = link.param.id();
            range(
                &format!("{here}: links[{k}].from (the range of {of})"),
                link.from,
                spec.min,
                spec.max,
            )?;
            range(
                &format!("{here}: links[{k}].to (the range of {of})"),
                link.to,
                spec.min,
                spec.max,
            )?;
            if link.from == link.to {
                return Err(format!(
                    "{here}: links[{k}]: gesture link needs distinct endpoints; from and to are both {}",
                    link.from
                ));
            }
        }
    }
    Ok(())
}
